"""Fit and compare path-loss engines against the measured-link dataset.

Usage::

    python -I tools/rf-calibration/calibrate.py [--work-dir DIR] [--links PATH]
        [--region norway|world|all] [--folds 5] [--block-km 20] [--seed 8695]

Reads ``<work>/dataset/links.jsonl``, ``<work>/predictions/*.jsonl`` and,
if present, ``<work>/path_features.jsonl`` and ``<work>/dataset/nodes.jsonl``.
Writes ``<work>/report/results.json`` and ``<work>/report/report.md``.
See ``docs/RF_CALIBRATION.md`` for the method.
"""

from __future__ import annotations

import argparse
import json
import math
import os
import sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

import calib_model as cm  # noqa: E402

# Planner defaults (rf-core RfSettings::default): 22 dBm, 2.15 dBi and 1 dB
# feed loss at each end, 3 m antennas.
PLANNER_BUDGET_DB = 22.0 + 2 * (2.15 - 1.0)
PLANNER_HEIGHT_M = 3.0

EXCLUDE_LINK_FLAGS = {
    "over_300km",
    "mqtt_suspect",
    "via_mqtt",
    "relayed",
    "self_link",
    "radio_mismatch",
    "implausible_signal",
    "implausible_distance",
}
EXCLUDE_ENDPOINT_FLAGS = {"default_position", "moved"}
SNR_SATURATION_DB = 9.0
DEFAULT_SIGMA_T = 2.5
DEFAULT_NOISE_DBM = -117.0

# Block constants: prior mean and sd (inf = flat). SNR blocks absorb the noise
# floor, so their constant is not a hardware budget and gets a flat prior.
BLOCKS = {
    "corescope_signal": (PLANNER_BUDGET_DB, 4.0),
    "meshtastic_signal": (PLANNER_BUDGET_DB, 5.0),
    "meshtastic_snr": (0.0, math.inf),
    "corescope_trace_snr": (0.0, math.inf),
    "corescope_neighbor_snr": (0.0, math.inf),
}
RELAY = "corescope_relay_hop"
CORE_SNR_BLOCKS = {
    "corescope_trace_hop": "corescope_trace_snr",
    "corescope_neighbor_report": "corescope_neighbor_snr",
}
NEW_EVIDENCE = (RELAY, *CORE_SNR_BLOCKS)
SNR_BLOCKS = {"meshtastic_snr", *CORE_SNR_BLOCKS.values()}
RELAY_ANCHORS = {"corescope_last_hop", "corescope_zero_hop", "corescope_non_detection"}

ROLE_HEIGHT_PRIOR = {
    "repeater": 6.0,
    "room": 6.0,
    "router": 6.0,
    "router_client": 6.0,
    "router_late": 6.0,
    "observer": 4.0,
    "companion": 2.0,
    "client": 2.0,
    "client_mute": 2.0,
    "client_base": 4.0,
    "tracker": 1.5,
    "sensor": 2.0,
}
UNKNOWN_HEIGHT_PRIOR = 4.0


def default_work_dir() -> Path:
    if os.environ.get("RF_CALIBRATION_DIR"):
        return Path(os.environ["RF_CALIBRATION_DIR"])
    base = os.environ.get("LOCALAPPDATA") or os.environ.get("XDG_DATA_HOME")
    if not base:
        base = str(Path.home() / ".local" / "share")
    return Path(base) / "RepeaterNet" / "calibration"


def refuse_user_data(path: Path) -> None:
    base = os.environ.get("LOCALAPPDATA") or os.environ.get("XDG_DATA_HOME")
    if not base:
        return
    real = (Path(base) / "RepeaterNet" / "data").resolve()
    p = path.resolve()
    if p == real or real in p.parents:
        raise SystemExit(f"refusing to use {path}: inside the real RepeaterNet data directory")


def read_jsonl(path: Path):
    with path.open(encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if line:
                yield json.loads(line)


# ---------------------------------------------------------------------------
# Observations
# ---------------------------------------------------------------------------


def link_block(rec: dict) -> str | None:
    ev = rec["evidence"]
    if ev in CORE_SNR_BLOCKS:
        return CORE_SNR_BLOCKS[ev] if rec.get("snr_db") else None
    if ev.startswith("corescope"):
        return "corescope_signal"
    if rec.get("signal_dbm"):
        return "meshtastic_signal"
    if rec.get("snr_db"):
        return "meshtastic_snr"
    return None


def usable(rec: dict) -> tuple[bool, str]:
    flags = set(rec.get("flags", []))
    bad = flags & EXCLUDE_LINK_FLAGS
    if bad:
        return False, sorted(bad)[0]
    for end in ("tx", "rx"):
        bad = set(rec[end].get("flags", [])) & EXCLUDE_ENDPOINT_FLAGS
        if bad:
            return False, f"{end}_{sorted(bad)[0]}"
    if rec["distance_m"] < 30:
        return False, "too_short"
    if rec["evidence"] != "corescope_non_detection" and rec.get("n", 0) < 1:
        return False, "no_samples"
    return True, ""


def build_observations(links: list[dict], nodes_meta: dict) -> tuple[list[dict], dict]:
    """Turn link records into censored link-level observations."""
    drops: dict[str, int] = defaultdict(int)
    # Receiver noise from detected links (median of per-link noise medians).
    noise_by_rx: dict[tuple[str, str], list[float]] = defaultdict(list)
    for rec in links:
        if rec.get("noise_dbm"):
            noise_by_rx[rec["source"], rec["rx"]["node"]].append(rec["noise_dbm"]["median"])
    # Reference detection rate per receiver: what a strong link achieves.
    ref_p: dict[tuple[str, str], float] = {}
    strong: dict[tuple[str, str], list[float]] = defaultdict(list)
    for rec in links:
        det = rec.get("detection")
        snr = rec.get("snr_db")
        if det and det["opportunities"] >= 20 and snr and snr["median"] > 5:
            strong[rec["source"], rec["rx"]["node"]].append(det["heard"] / det["opportunities"])
    for rx, ps in strong.items():
        ref_p[rx] = float(np.quantile(ps, 0.9))

    observations = []
    for rec in links:
        ok, why = usable(rec)
        if not ok:
            drops[why] += 1
            continue
        block = link_block(rec)
        if block is None:
            drops["no_signal"] += 1
            continue
        rx = rec["rx"]["node"]
        receiver = (rec["source"], rx)
        evidence = rec["evidence"]
        sf = (rec.get("radio") or {}).get("sf")
        configured_noise = rec.get("receiver_noise_floor_dbm")
        if configured_noise is None:
            configured_noise = nodes_meta.get(receiver, {}).get("noise_floor_dbm")
        noise = DEFAULT_NOISE_DBM if configured_noise is None else float(configured_noise)
        if evidence != RELAY and noise_by_rx.get(receiver):
            noise = float(np.median(noise_by_rx[receiver]))
        floor = noise + cm.detection_floor_snr(sf)
        obs = {
            "link_id": rec["link_id"],
            "path_id": None,
            "tx": rec["tx"]["node"],
            "rx": rx,
            "block": block,
            "evidence": evidence,
            "floor": floor,
            "source": rec["source"],
            "witness_sources": rec.get("witness_sources") or [rec["source"]],
            "region": rec["region"],
            "distance_m": rec["distance_m"],
            "tx_role": rec["tx"].get("role"),
            "rx_role": rx_role(rec),
            "tx_pos": (rec["tx"]["lat"], rec["tx"]["lon"]),
            "rx_pos": (rec["rx"]["lat"], rec["rx"]["lon"]),
            "coarse": "coarse_position" in rec["tx"].get("flags", []) + rec["rx"].get("flags", []),
            "n": rec.get("n", 0),
            "sigma_t": None,
            "censoring_corrected": False,
        }
        if rec["evidence"] == "corescope_non_detection":
            det = rec.get("detection") or {}
            m_eff = det.get("opportunities", 0) * ref_p.get(receiver, 0.5)
            if m_eff < 5:
                drops["non_detection_few_opportunities"] += 1
                continue
            obs.update(y=float("nan"), cens=-1, bound=cm.non_detection_bound(floor, DEFAULT_SIGMA_T, m_eff))
        elif evidence == RELAY:
            obs.update(y=float("nan"), cens=1, bound=floor)
        elif evidence in CORE_SNR_BLOCKS:
            s = rec["snr_db"]
            # Express known receivers' SNR on a common noise reference. The
            # receive offset absorbs the noise contribution where it is unknown.
            shift = 0.0 if configured_noise is None else float(configured_noise) - DEFAULT_NOISE_DBM
            obs.update(y=float(s["median"]) + shift, cens=0, bound=float("nan"))
            obs["sigma_t"] = max(s.get("mad") or 0.0, 1.0)
        elif block == "meshtastic_snr":
            s = rec["snr_db"]
            if s["median"] >= SNR_SATURATION_DB:
                obs.update(y=float("nan"), cens=1, bound=SNR_SATURATION_DB)
            else:
                obs.update(y=float(s["median"]), cens=0, bound=float("nan"))
            obs["sigma_t"] = max(s.get("mad") or 0.0, 1.0)
        else:
            s = rec.get("signal_dbm")
            if not s:
                drops["no_signal"] += 1
                continue
            sigma_t = max(s.get("mad") or 0.0, (s["p90"] - s["median"]) / 1.2816, 1.0)
            y = float(s["median"])
            det = rec.get("detection")
            if det and det["opportunities"] >= 10:
                p = det["heard"] / det["opportunities"]
                reference = ref_p.get(receiver, 1.0)
                p_adj = min(1.0, p / reference) if reference else 1.0
                if p_adj < 0.95:
                    y = cm.censoring_corrected_mean(y, sigma_t, p_adj)
                    obs["censoring_corrected"] = True
            obs.update(y=y, cens=0, bound=float("nan"), sigma_t=sigma_t)
        observations.append(obs)
    return observations, dict(drops)


def observation_key(obs: dict) -> tuple:
    evidence = obs["evidence"]
    return (obs["tx"], obs["rx"], obs["block"], evidence if evidence in NEW_EVIDENCE else None)


def select_observations(observations: list[dict], predicted: set[str]) -> list[dict]:
    """Select one eligible record per fit term after checking prediction coverage."""
    best = {}
    for obs in sorted(observations, key=lambda o: (-o["n"], o["cens"] != 0, o["link_id"])):
        if obs["link_id"] in predicted:
            best.setdefault(observation_key(obs), obs)
    return sorted(best.values(), key=lambda o: o["link_id"])


def rx_role(rec: dict) -> str | None:
    role = rec["rx"].get("role")
    if role:
        return role
    if rec["evidence"] in RELAY_ANCHORS or rec["evidence"] == "corescope_neighbor_report":
        return "observer"
    return None


# ---------------------------------------------------------------------------
# Predictions
# ---------------------------------------------------------------------------


FREE_SPACE = "free_space|-|none|-|-"


def config_key(p: dict) -> str:
    return f"{p['engine']}|{p['surface']}|{p['clutter']}|{round(p['step_m']):g}|{p['k_factor']:.3g}"


def load_predictions(pred_dir: Path, wanted: set[str]):
    """Return {config: {link_id: (total grid, excess grid, v grid)}} and path ids."""
    hidx = {h: i for i, h in enumerate(cm.GRID_HEIGHTS)}
    grids: dict[str, dict[str, np.ndarray]] = defaultdict(dict)
    path_of: dict[str, str] = {}
    for f in sorted(pred_dir.glob("*.jsonl")):
        for p in read_jsonl(f):
            lid = p["link_id"]
            if lid not in wanted:
                continue
            a = hidx.get(float(p["tx_height_m"]))
            b = hidx.get(float(p["rx_height_m"]))
            if a is None or b is None:
                continue
            key = config_key(p)
            g = grids[key].get(lid)
            if g is None:
                g = np.full((3, 4, 4), np.nan)
                grids[key][lid] = g
            fs = grids[FREE_SPACE].get(lid)
            if fs is None:
                fs = np.full((3, 4, 4), np.nan)
                fs[1] = 0.0
                grids[FREE_SPACE][lid] = fs
            fs[0, a, b] = p["fspl_db"]
            g[0, a, b] = p["total_db"]
            g[1, a, b] = p["excess_db"] + p.get("clutter_db", 0.0)
            g[2, a, b] = np.nan if p.get("v_max") is None else p["v_max"]
            path_of[lid] = p["path_id"]
    return grids, path_of


def edge_fill(grid: np.ndarray) -> np.ndarray:
    """Fill missing heights from the nearest available height on each axis."""
    g = grid.copy()
    for _ in range(2):
        for axis in (0, 1):
            for i in range(4):
                for j in range(4):
                    idx = (i, j) if axis == 1 else (j, i)
                    if np.isnan(g[idx]):
                        line = g[i, :] if axis == 1 else g[:, i]
                        ok = np.where(~np.isnan(line))[0]
                        if ok.size:
                            near = ok[np.argmin(np.abs(ok - j))]
                            g[idx] = line[near]
    return g


# ---------------------------------------------------------------------------
# Spatial folds
# ---------------------------------------------------------------------------


def node_positions(obs: list[dict]) -> dict[str, tuple[float, float]]:
    pos = {}
    for o in obs:
        pos.setdefault(o["tx"], o["tx_pos"])
        pos.setdefault(o["rx"], o["rx_pos"])
    return pos


def spatial_folds(pos: dict, block_km: float, k: int, seed: int) -> dict[str, int]:
    lat0 = np.median([p[0] for p in pos.values()]) if pos else 60.0
    kx = 111.32 * math.cos(math.radians(lat0))
    blocks = {}
    for node, (lat, lon) in pos.items():
        blocks[node] = (math.floor(lon * kx / block_km), math.floor(lat * 110.57 / block_km))
    uniq = sorted(set(blocks.values()))
    rng = np.random.default_rng(seed)
    perm = rng.permutation(len(uniq))
    fold_of_block = {b: int(perm[i] % k) for i, b in enumerate(uniq)}
    return {node: fold_of_block[b] for node, b in blocks.items()}


# ---------------------------------------------------------------------------
# Evaluation of one configuration
# ---------------------------------------------------------------------------


def prior_heights(obs: list[dict], node_ix: dict[str, int]) -> np.ndarray:
    h = np.full(len(node_ix), UNKNOWN_HEIGHT_PRIOR)
    for o in obs:
        for end in ("tx", "rx"):
            role = (o[f"{end}_role"] or "").lower()
            if role in ROLE_HEIGHT_PRIOR:
                h[node_ix[o[end]]] = ROLE_HEIGHT_PRIOR[role]
    return h


def make_data(obs, node_ix, block_ix, pl):
    n = len(obs)
    return cm.LinkData(
        y=np.array([0.0 if math.isnan(o["y"]) else o["y"] for o in obs]),
        cens=np.array([o["cens"] for o in obs], int),
        bound=np.array([0.0 if math.isnan(o["bound"]) else o["bound"] for o in obs]),
        block=np.array([block_ix[o["block"]] for o in obs], int),
        tx=np.array([node_ix[o["tx"]] for o in obs], int),
        rx=np.array([node_ix[o["rx"]] for o in obs], int),
        pl=pl if pl is not None else np.zeros(n),
        n_blocks=len(block_ix),
        n_nodes=len(node_ix),
    )


def priors_for(block_ix: dict, budget_sd_scale: float = 1.0) -> cm.Priors:
    names = sorted(block_ix, key=block_ix.get)
    return cm.Priors(
        c_mean=np.array([BLOCKS[b][0] for b in names]),
        c_sd=np.array([BLOCKS[b][1] * budget_sd_scale for b in names]),
    )


def evaluate_config(obs, grids_total, grids_excess, folds, args, evidence=None):
    node_ids = sorted({o["tx"] for o in obs} | {o["rx"] for o in obs})
    node_ix = {n: i for i, n in enumerate(node_ids)}
    block_names = sorted({o["block"] for o in obs})
    block_ix = {b: i for i, b in enumerate(block_names)}
    d = make_data(obs, node_ix, block_ix, None)
    h_prior = prior_heights(obs, node_ix)
    pri = priors_for(block_ix)

    # In-sample: node offsets and fitted heights (engine skill given the nodes).
    f_in, h_fit = cm.fit_with_heights(d, grids_total, h_prior, pri)
    d_in = d.subset(np.ones(d.y.size, bool), pl=cm.interp_pl(grids_total, h_fit[d.tx], h_fit[d.rx]))
    res_in = np.where(d.cens == 0, d.y - f_in.predict(d_in), np.nan)

    # Planner as configured: default budget, 3 m antennas, no fitting at all.
    pl_cfg = cm.interp_pl(grids_total, np.full(d.y.size, PLANNER_HEIGHT_M), np.full(d.y.size, PLANNER_HEIGHT_M))
    c_cfg = np.array([BLOCKS[b][0] for b in block_names])
    mu_cfg = c_cfg[d.block] - pl_cfg

    # Spatial-block CV: fit on training nodes, predict unseen nodes with prior
    # heights and no node offsets (what a planner faces at a new site).
    pl_prior = cm.interp_pl(grids_total, h_prior[d.tx], h_prior[d.rx])
    mu_cv = np.full(d.y.size, np.nan)
    sd_cv = np.full(d.y.size, np.nan)  # predictive sd for unseen nodes
    sd_cv_scaled = np.full(d.y.size, np.nan)
    mu_cv_scaled = np.full(d.y.size, np.nan)
    c_folds, scale_folds = [], []
    fold_tx = np.array([folds[node_ids[i]] for i in d.tx])
    fold_rx = np.array([folds[node_ids[i]] for i in d.rx])
    focus = np.array([evidence is None or o["evidence"] == evidence for o in obs])
    relay = np.array([o["evidence"] == RELAY for o in obs])
    floors = np.array([o["floor"] for o in obs])
    exc_prior = cm.interp_pl(grids_excess, h_prior[d.tx], h_prior[d.rx])
    # Fold pairs: test links whose endpoint folds are {k, j}; train on links that
    # touch neither fold, so no test node is seen in training.
    min_train = 5 if evidence in CORE_SNR_BLOCKS else 20
    for k in range(args.folds):
        for j in range(k, args.folds):
            test = ((fold_tx == k) & (fold_rx == j)) | ((fold_tx == j) & (fold_rx == k))
            train = (fold_tx != k) & (fold_rx != k) & (fold_tx != j) & (fold_rx != j)
            eligible = train if evidence == RELAY else train & (d.cens == 0)
            if not test.any() or eligible.sum() < min_train:
                continue
            dtr = d.subset(train)
            f_tr, _ = cm.fit_with_heights(dtr, grids_total[train], h_prior, pri, rounds=2)
            c_folds.append(f_tr.c.tolist())
            mu_cv[test] = f_tr.c[d.block[test]] - pl_prior[test]
            sd_cv[test] = np.sqrt(f_tr.sigma**2 + f_tr.sigma_u**2 + f_tr.sigma_w**2)
            # Correction: scale the excess loss (PL = FSPL + a * excess), fitted on train.
            dtr_x = dtr.subset(np.ones(dtr.y.size, bool))
            dtr_x.pl = pl_prior[train]
            dtr_x.x = exc_prior[train][:, None]
            f_sc = cm.fit(dtr_x, pri)
            scale_folds.append(1.0 - float(f_sc.beta[0]))
            mu_cv_scaled[test] = f_sc.c[d.block[test]] - pl_prior[test] + f_sc.beta[0] * exc_prior[test]
            sd_cv_scaled[test] = np.sqrt(f_sc.sigma**2 + f_sc.sigma_u**2 + f_sc.sigma_w**2)

    observed = (d.cens == 0) & focus
    out = {
        "n_links": int(focus.sum()),
        "n_observed": int(observed.sum()),
        "n_non_detection": int((d.cens == -1).sum()),
        "n_saturated": int(((d.cens == 1) & ~relay).sum()),
        "n_detected_only": int(relay.sum()),
        "n_nodes": len(node_ids),
        "in_sample": {
            "c": dict(zip(block_names, f_in.c.tolist())),
            "sigma": f_in.sigma,
            "sigma_tx": f_in.sigma_u,
            "sigma_rx": f_in.sigma_w,
            "loglik": f_in.loglik,
            "residual": cm.summarize(res_in[observed]),
            "height_counts": {f"{h:g}": int(np.sum(h_fit == h)) for h in cm.CANDIDATE_HEIGHTS},
        },
        "as_configured": {},
        "cv": {},
        "cv_scaled": {},
        "cv_fold_c": c_folds,
        "cv_excess_scale": scale_folds,
    }
    log_scores = {}
    for b, bi in block_ix.items():
        sel = observed & (d.block == bi)
        if b not in SNR_BLOCKS:
            out["as_configured"][b] = cm.summarize(d.y[sel] - mu_cfg[sel])
        tested = sel & np.isfinite(mu_cv)
        out["cv"][b] = cm.summarize(d.y[tested] - mu_cv[tested])
        out["cv_scaled"][b] = cm.summarize(d.y[tested] - mu_cv_scaled[tested])
        # Held-out log score per link, including both censoring directions,
        # under the predictive distribution for unseen nodes.
        sel_all = focus & (d.block == bi) & np.isfinite(mu_cv)
        if sel_all.any():
            sub = d.subset(sel_all)
            per_link = np.full(d.y.size, np.nan)
            per_link[sel_all] = cm.loglik_terms(sub, mu_cv[sel_all], sd_cv[sel_all])
            log_scores[b] = per_link
            out["cv"][b]["log_score"] = float(np.nanmean(per_link))
            out["cv_scaled"][b]["log_score"] = float(
                np.mean(cm.loglik_terms(sub, mu_cv_scaled[sel_all], sd_cv_scaled[sel_all]))
            )
            out["cv"][b]["n_scored"] = int(sel_all.sum())
        # Detection discrimination on held-out links: predicted margin over floor.
        nd = (d.cens == -1) & (d.block == bi) & np.isfinite(mu_cv)
        heard = tested
        scores = mu_cv
        if evidence == RELAY:
            heard = (d.cens != -1) & (d.block == bi) & np.isfinite(mu_cv)
            scores = mu_cv - floors
        if nd.any() and heard.any():
            out["cv"][b]["auc_heard_vs_unheard"] = cm.auc(scores[heard], scores[nd])
            out["cv"][b]["n_unheard_tested"] = int(nd.sum())
    out["_arrays"] = {
        "log_scores": log_scores,
        "link_ids": [o["link_id"] for o in obs],
        "res_in": res_in,
        "err_cv": np.where(observed, d.y - mu_cv, np.nan),
        "err_cfg": np.where(observed, d.y - mu_cfg, np.nan),
        "h_fit": h_fit,
        "node_ids": node_ids,
        "d": d,
    }
    return out


# ---------------------------------------------------------------------------
# Binning
# ---------------------------------------------------------------------------

BINS = {
    "distance_km": [0, 2, 5, 10, 20, 50, 1e9],
    "v_max": [-1e9, -0.78, 0, 1, 3, 6, 1e9],
    "delta_h_m": [0, 20, 50, 100, 200, 1e9],
    "terminal_clutter_m": [-1e9, 1, 3, 8, 15, 1e9],
}


def bin_table(values: np.ndarray, err: np.ndarray, edges) -> list[dict]:
    rows = []
    for lo, hi in zip(edges[:-1], edges[1:]):
        sel = (values >= lo) & (values < hi) & np.isfinite(err)
        s = cm.summarize(err[sel])
        s["lo"], s["hi"] = lo, hi
        rows.append(s)
    return rows


# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--work-dir", type=Path, default=None)
    ap.add_argument("--links", type=Path, default=None)
    ap.add_argument("--region", choices=["norway", "world", "all"], default="all")
    ap.add_argument("--folds", type=int, default=5)
    ap.add_argument("--block-km", type=float, default=20.0)
    ap.add_argument("--seed", type=int, default=8695)
    ap.add_argument("--configs", default="", help="comma-separated substrings to select configs")
    ap.add_argument("--reference", default="rfcore_bullington|dom|none", help="config prefix used for v bins")
    ap.add_argument("--evidence", default="", help="comma-separated evidence types to keep (default all)")
    ap.add_argument("--exclude-flag", action="append", default=[], help="also drop links with this flag")
    ap.add_argument("--report-name", default="report", help="output directory name under the work dir")
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 2), help="worker processes for config fits (1 = serial)")
    ap.add_argument("--baseline", help="config prefix for paired log-score differences (default Bullington DTM at the region's native step and k=1)")
    args = ap.parse_args(argv)
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
        sys.stderr.reconfigure(encoding="utf-8")

    work = args.work_dir or default_work_dir()
    refuse_user_data(work)
    links_path = args.links or work / "dataset" / "links.jsonl"
    links = list(read_jsonl(links_path))
    nodes_meta = {}
    if (work / "dataset" / "nodes.jsonl").exists():
        nodes_meta = {(n["source"], n["node"]): n for n in read_jsonl(work / "dataset" / "nodes.jsonl")}
    features = {}
    if (work / "path_features.jsonl").exists():
        features = {f["path_id"]: f for f in read_jsonl(work / "path_features.jsonl")}

    keep_ev = {e for e in args.evidence.split(",") if e}
    extra = set(args.exclude_flag)
    if keep_ev or extra:
        before = len(links)
        links = [
            link
            for link in links
            if (not keep_ev or link["evidence"] in keep_ev or link["evidence"] == "corescope_non_detection" and "corescope_last_hop" in keep_ev)
            and not (extra & set(link.get("flags", [])))
        ]
        print(f"subset: kept {len(links)} of {before} link records", file=sys.stderr)
    datasets = {}
    legacy = [link for link in links if link["evidence"] not in NEW_EVIDENCE]
    if not keep_ev or legacy:
        datasets[None] = build_observations(legacy, nodes_meta)
    for evidence in NEW_EVIDENCE:
        if keep_ev and evidence not in keep_ev:
            continue
        relevant = {evidence} | (RELAY_ANCHORS if evidence == RELAY else set())
        datasets[evidence] = build_observations(
            [link for link in links if link["evidence"] in relevant], nodes_meta
        )
    wanted = {o["link_id"] for obs, _ in datasets.values() for o in obs}
    grids, path_of = load_predictions(work / "predictions", wanted)
    if not grids:
        raise SystemExit(f"no predictions for these links in {work / 'predictions'}")
    sel = [s for s in args.configs.split(",") if s]
    configs = sorted(k for k in grids if not sel or any(s in k for s in sel))

    regions = ["norway", "world"] if args.region == "all" else [args.region]
    results = {
        "links_file": str(links_path),
        "subset": {"evidence": sorted(keep_ev), "exclude_flags": sorted(extra)},
        "drops": datasets.get(None, ([], {}))[1],
        "regions": {},
        "evidence": {
            evidence: {"drops": drops, "regions": {}}
            for evidence, (_, drops) in datasets.items() if evidence is not None
        },
    }
    for evidence, (obs_all, _) in datasets.items():
        regional = results["regions"] if evidence is None else results["evidence"][evidence]["regions"]
        for region in regions:
            reg = evaluate_region(region, evidence, obs_all, grids, path_of, configs, args, features)
            if reg is not None:
                regional[region] = reg

    out_dir = work / args.report_name
    out_dir.mkdir(parents=True, exist_ok=True)
    clean = strip_arrays(results)
    tmp = out_dir / "results.json.partial"
    tmp.write_text(json.dumps(clean, indent=1, default=float), encoding="utf-8")
    tmp.replace(out_dir / "results.json")
    md = render_markdown(clean)
    tmp = out_dir / "report.md.partial"
    tmp.write_text(md, encoding="utf-8")
    tmp.replace(out_dir / "report.md")
    print(md)
    return 0


def evaluate_region(region, evidence, obs_all, grids, path_of, configs, args, features):
    robs_all = [o for o in obs_all if o["region"] == region]
    candidates = [o for o in robs_all if evidence is None or o["evidence"] == evidence]
    if not candidates:
        return None
    # Use links that every selected config predicts, so engines are compared
    # on the same set.
    key_of = {o["link_id"]: observation_key(o) for o in candidates}
    n_candidates = len(set(key_of.values()))
    predicted_keys = {
        key_of[lid] for c in configs for lid in grids[c].keys() & key_of.keys()
    }
    rconfigs = []
    for c in configs:
        covered = {key_of[lid] for lid in grids[c].keys() & key_of.keys()}
        cov = len(covered) / len(predicted_keys) if predicted_keys else 0.0
        if cov < 0.8:
            print(f"[{region}] dropping {c}: covers {cov:.0%} of links", file=sys.stderr)
        else:
            rconfigs.append(c)
    common = set.intersection(*[set(grids[c]) for c in rconfigs]) if rconfigs else set()
    robs = select_observations(robs_all, common)
    focus = [o for o in robs if evidence is None or o["evidence"] == evidence]
    reg = {
        "n_candidates": n_candidates,
        "n_common": len(focus),
        "time_sigma_db": time_variability(focus),
        "configs": {},
    }
    if evidence is not None:
        reg["instances"] = dict(Counter(host for o in focus for host in o["witness_sources"]))
    if not focus:
        return reg
    for o in robs:
        o["path_id"] = path_of.get(o["link_id"])
    pos = node_positions(robs)
    folds = spatial_folds(pos, args.block_km, args.folds, args.seed)
    ref_cfg = next((c for c in rconfigs if c.startswith(args.reference)), rconfigs[0])

    def config_grids(cfg):
        tot = np.stack([edge_fill(grids[cfg][o["link_id"]][0]) for o in robs])
        exc = np.stack([edge_fill(grids[cfg][o["link_id"]][1]) for o in robs])
        if np.isnan(tot).any():
            keep = ~np.isnan(tot).reshape(len(robs), -1).any(axis=1)
            print(f"[{region}] {cfg}: {np.sum(~keep)} links with missing predictions", file=sys.stderr)
        return tot, exc

    # Configs are independent fits, so evaluate them in worker processes and
    # collect the results in config order to keep the report deterministic.
    jobs = min(max(1, args.jobs), len(rconfigs))
    pool = ProcessPoolExecutor(max_workers=jobs) if jobs > 1 else None
    try:
        pending = []
        for cfg in rconfigs:
            tot, exc = config_grids(cfg)
            if pool is None:
                pending.append((cfg, evaluate_config(robs, tot, exc, folds, args, evidence=evidence)))
            else:
                pending.append((cfg, pool.submit(evaluate_config, robs, tot, exc, folds, args, evidence)))
        for cfg, result in pending:
            r = result if pool is None else result.result()
            reg["configs"][cfg] = r
            print(
                f"[{region}] {cfg:55s} n={r['n_observed']:4d} insample sd={r['in_sample']['sigma']:.2f} "
                f"cv={fmt_block(r['cv'])} cfg={fmt_block(r['as_configured'])}",
                file=sys.stderr,
                flush=True,
            )
    finally:
        if pool is not None:
            pool.shutdown()
    # Paired held-out log-score difference against the planner's current
    # engine, per block. SE ignores clustering by node, so read it as a floor.
    step = 10 if region == "norway" else 30
    base = args.baseline
    if base is None:
        native = f"rfcore_bullington|dtm|none|{step}|1"
        base = native if native in rconfigs else None
    else:
        base = next((c for c in rconfigs if c.startswith(base)), None)
    if base is not None:
        reg["baseline_config"] = base
    score_breakdown(reg, robs, focus, base)
    if evidence is not None:
        return reg
    # Bins for the reference config, in-sample and CV.
    ref = reg["configs"][ref_cfg]["_arrays"]
    vgrid = np.stack([edge_fill(grids[ref_cfg][o["link_id"]][2]) for o in robs])
    h = ref["h_fit"]
    d = ref["d"]
    vals = {
        "distance_km": np.array([o["distance_m"] / 1000 for o in robs]),
        "v_max": cm.interp_pl(vgrid, h[d.tx], h[d.rx]),
        "delta_h_m": np.array([features.get(o["path_id"], {}).get("delta_h_m", np.nan) for o in robs]),
        "terminal_clutter_m": np.array([terminal_clutter(features.get(o["path_id"])) for o in robs]),
    }
    reg["bins"] = {}
    for cfg in rconfigs:
        arr = reg["configs"][cfg]["_arrays"]
        reg["bins"][cfg] = {
            name: {
                "in_sample": bin_table(v, arr["res_in"], BINS[name]),
                "cv": bin_table(v, arr["err_cv"], BINS[name]),
                "as_configured": bin_table(v, arr["err_cfg"], BINS[name]),
            }
            for name, v in vals.items()
        }
    reg["reference_config"] = ref_cfg
    return reg


def terminal_clutter(f: dict | None) -> float:
    if not f:
        return float("nan")
    vals = [f.get(k) for k in ("a_clutter_m", "b_clutter_m", "clutter_a_m", "clutter_b_m") if f.get(k) is not None]
    return max(vals) if vals else float("nan")


def paired_score(diff: np.ndarray) -> dict:
    diff = diff[np.isfinite(diff)]
    return {
        "n_paired": int(diff.size),
        "delta_log_score": float(diff.mean()) if diff.size else None,
        "delta_log_score_se": float(diff.std(ddof=1) / np.sqrt(diff.size)) if diff.size > 1 else None,
    }


def score_breakdown(reg: dict, obs: list[dict], focus: list[dict], baseline: str | None) -> None:
    """Summarize the region's existing held-out scores for each witness host."""
    configs = reg["configs"]
    baseline_scores = configs[baseline]["_arrays"]["log_scores"] if baseline else {}
    hosts = sorted({
        host for o in focus for host in o["witness_sources"] if host.startswith("corescope:")
    })
    focus_ids = {o["link_id"] for o in focus}
    by_host = {host: {} for host in hosts}
    host_masks = {
        host: np.array([o["link_id"] in focus_ids and host in o["witness_sources"] for o in obs])
        for host in hosts
    }
    empty = np.full(len(obs), np.nan)
    for config, result in configs.items():
        log_scores = result["_arrays"]["log_scores"]
        for block, cv in result["cv"].items():
            scores = log_scores.get(block, empty)
            diff = scores - baseline_scores.get(block, empty)
            if block in baseline_scores:
                cv.update(paired_score(diff))
            for host, mask in host_masks.items():
                members = mask & np.array([o["block"] == block for o in obs])
                if not members.any():
                    continue
                terms = scores[members]
                terms = terms[np.isfinite(terms)]
                by_host[host].setdefault(config, {})[block] = {
                    "n_scored": int(terms.size),
                    "log_score": float(terms.mean()) if terms.size else None,
                    **paired_score(diff[members]),
                }
    reg["corescope_hosts"] = by_host


def time_variability(obs: list[dict]) -> dict:
    s = np.array([o["sigma_t"] for o in obs if o["sigma_t"] is not None and o["n"] >= 10])
    if s.size == 0:
        return {"n": 0}
    return {"n": int(s.size), "median": float(np.median(s)), "p90": float(np.quantile(s, 0.9))}


def fmt_block(blocks: dict) -> str:
    parts = []
    for b, s in blocks.items():
        if s.get("n"):
            parts.append(f"{b.split('_')[0][:2]}:{s['bias']:+.1f}/{s['rmse']:.1f}")
    return " ".join(parts)


def strip_arrays(obj):
    if isinstance(obj, dict):
        return {k: strip_arrays(v) for k, v in obj.items() if k != "_arrays"}
    if isinstance(obj, list):
        return [strip_arrays(v) for v in obj]
    if isinstance(obj, float) and not math.isfinite(obj):
        return None
    return obj


def fmt_delta(cv: dict) -> str:
    delta = cv.get("delta_log_score")
    se = cv.get("delta_log_score_se")
    if delta is None:
        return "—"
    return f"{delta:+.3f}" if se is None else f"{delta:+.3f} ± {se:.3f}"


def render_hosts(reg: dict) -> list[str]:
    if not reg.get("corescope_hosts"):
        return []
    lines = [
        "CoreScope held-out scores by witness host. A shared link appears under each host that witnessed it.",
        "",
        "| Host | Config | Block | Scored links | Paired links | Log score | Δ log score (±SE) |",
        "|---|---|---|---:|---:|---:|---:|",
    ]
    for source, configs in reg["corescope_hosts"].items():
        for config, blocks in configs.items():
            for block, score in blocks.items():
                mean = score["log_score"]
                mean_text = "—" if mean is None else f"{mean:.3f}"
                lines.append(
                    f"| {source.removeprefix('corescope:')} | `{config}` | {block} | "
                    f"{score['n_scored']} | {score['n_paired']} | {mean_text} | {fmt_delta(score)} |"
                )
    return lines + [""]


def render_markdown(res: dict) -> str:
    lines = ["# RF calibration report", ""]
    lines.append(f"Dropped observations: {json.dumps(res['drops'], sort_keys=True)}")
    lines.append("")
    for region, reg in res["regions"].items():
        lines.append(f"## {region.title()}")
        lines.append("")
        lines.append(
            f"{reg['n_common']} links predicted by every engine (of {reg['n_candidates']} usable). "
            f"Within-link time variability (σ_t, links with n ≥ 10): {json.dumps(reg['time_sigma_db'])}."
        )
        lines.append("")
        if not reg["configs"]:
            continue
        lines.append(
            "Errors are measured minus predicted signal, in dB. Positive means the link is better than "
            "predicted, so the engine is pessimistic."
        )
        lines.append("")
        lines.append(
            "| Config | Obs | Unheard | In-sample σ | σ tx / rx | As configured bias / RMSE | "
            "CV bias / RMSE / sd | CV P10 | AUC heard | CV log score | Δ log score vs baseline (±SE) | Scaled log score | CV excess scale |"
        )
        lines.append("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
        rows = []
        for cfg, r in reg["configs"].items():
            for b in r["cv"]:
                cv = r["cv"][b]
                ac = r["as_configured"].get(b, {})
                if not cv.get("n"):
                    continue
                scale = r["cv_excess_scale"]
                rows.append(
                    (
                        -cv["log_score"] if cv.get("log_score") is not None else 99,
                        f"| `{cfg}` {b} | {r['n_observed']} | {r['n_non_detection']} | {r['in_sample']['sigma']:.2f} | "
                        f"{r['in_sample']['sigma_tx']:.1f} / {r['in_sample']['sigma_rx']:.1f} | "
                        + (f"{ac['bias']:+.1f} / {ac['rmse']:.1f}" if ac.get("n") else "—")
                        + f" | {cv['bias']:+.1f} / {cv['rmse']:.1f} / {cv['sd']:.1f} (n={cv['n']}) | {cv['p10']:+.1f} | "
                        + (f"{cv['auc_heard_vs_unheard']:.2f}" if cv.get("auc_heard_vs_unheard") is not None else "—")
                        + " | "
                        + (f"{cv['log_score']:.3f}" if cv.get("log_score") is not None else "—")
                        + " | "
                        + fmt_delta(cv)
                        + " | "
                        + (f"{r['cv_scaled'][b]['log_score']:.3f}" if r["cv_scaled"][b].get("log_score") is not None else "—")
                        + " | "
                        + (f"{np.mean(scale):.2f}" if scale else "—")
                        + " |",
                    )
                )
        lines += [r for _, r in sorted(rows)]
        lines.append("")
        lines.extend(render_hosts(reg))
        ref = reg["reference_config"]
        for name in ("distance_km", "v_max"):
            lines.append(f"### Residuals by {name} (`{ref}`, in-sample with node offsets / CV)")
            lines.append("")
            lines.append("| Bin | n | In-sample bias | In-sample sd | CV n | CV bias | CV sd |")
            lines.append("|---|---:|---:|---:|---:|---:|---:|")
            b = reg["bins"][ref][name]
            for ins, cv in zip(b["in_sample"], b["cv"]):
                lines.append(
                    f"| {fmt_edge(ins['lo'])}–{fmt_edge(ins['hi'])} | {ins['n']} | {fmtv(ins.get('bias'))} | "
                    f"{fmtv(ins.get('sd'))} | {cv['n']} | {fmtv(cv.get('bias'))} | {fmtv(cv.get('sd'))} |"
                )
            lines.append("")
    titles = {
        RELAY: "CoreScope relay detections",
        "corescope_trace_hop": "CoreScope TRACE hop SNR",
        "corescope_neighbor_report": "CoreScope observer neighbour SNR",
    }
    for evidence, report in res.get("evidence", {}).items():
        lines.extend([f"## {titles[evidence]}", ""])
        if report["drops"]:
            lines.extend([f"Dropped observations ({json.dumps(report['drops'], sort_keys=True)}).", ""])
        if not report["regions"]:
            lines.extend(["No usable links.", ""])
        for region, reg in report["regions"].items():
            lines.extend([
                f"### {region.title()}",
                "",
                f"{reg['n_common']} links predicted by every engine (of {reg['n_candidates']} usable).",
                "",
                ", ".join(f"{source} ({count})" for source, count in sorted(reg["instances"].items())),
                "",
            ])
            if not reg["configs"]:
                continue
            lines.extend([
                "| Config | Scored | CV bias (dB) | CV RMSE (dB) | CV log score | AUC heard |",
                "|---|---:|---:|---:|---:|---:|",
            ])
            for cfg, result in reg["configs"].items():
                cv = next(iter(result["cv"].values()))
                score = cv.get("log_score")
                auc = cv.get("auc_heard_vs_unheard")
                score_text = "—" if score is None else f"{score:.3f}"
                auc_text = "—" if auc is None else f"{auc:.2f}"
                lines.append(
                    f"| `{cfg}` | {cv.get('n_scored', 0)} | {fmtv(cv.get('bias'))} | "
                    f"{fmtv(cv.get('rmse'))} | {score_text} | {auc_text} |"
                )
            lines.append("")
            lines.extend(render_hosts(reg))
    return "\n".join(lines)


def fmt_edge(x):
    if x <= -1e8:
        return "−∞"
    if x >= 1e8:
        return "∞"
    return f"{x:g}"


def fmtv(x):
    return "—" if x is None or (isinstance(x, float) and not math.isfinite(x)) else f"{x:+.1f}"


if __name__ == "__main__":
    raise SystemExit(main())
