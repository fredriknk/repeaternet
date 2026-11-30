//! Calibrated RF defaults from docs/RF_CALIBRATION.md. The first run was on
//! 2026-11-22. The 2026-11-30 rerun pooled overlapping CoreScope captures:
//! 188 heard and 1,493 never-heard links in Norway (Kartverket 10 m) and 5,236
//! and 26,824 elsewhere (Copernicus GLO-30). Change the calibrated values only
//! here.

use serde::{Deserialize, Serialize};

use crate::{DiffractionModel, ObstacleSurface, TerminalClutter};

/// Elevation model a prediction runs on. It selects the calibrated engine and
/// budget correction.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroundModel {
    /// Bare-earth terrain such as Kartverket's 10 m DTM, or uploaded ground files.
    #[default]
    BareEarth,
    /// A surface model used as ground, such as Copernicus GLO-30. Trees and
    /// buildings are part of the terrain.
    SurfaceModel,
}

/// What a prediction is used for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelUse {
    /// Route search, link checks and placement.
    RouteCertification,
    /// Live coverage, saved coverage runs, targets and point inspection.
    Coverage,
}

/// Engine when the terrain is unknown, and the coverage engine.
pub const DEFAULT_DIFFRACTION_MODEL: DiffractionModel = DiffractionModel::DeltaBullington;
/// Deygout led every Rust engine on Kartverket terrain in 2026-11-30: +0.049
/// held-out log score against Bullington, and +0.084 ± 0.007 with P.2108
/// terminal clutter. Delta-Bullington scored +0.017 and +0.059.
pub const ROUTE_MODEL_BARE_EARTH: DiffractionModel = DiffractionModel::Deygout3;
/// On GLO-30 Deygout scored −0.005 and delta-Bullington +0.003 (+0.023 to
/// +0.026 in Benelux and Denmark). Surface clutter in the DEM acts as many
/// knife edges, which Deygout over-counts.
pub const ROUTE_MODEL_SURFACE_MODEL: DiffractionModel = DiffractionModel::DeltaBullington;
/// Live coverage updates rays incrementally while sites are dragged. Deygout
/// cannot, so every coverage product uses delta-Bullington.
pub const COVERAGE_MODEL: DiffractionModel = DiffractionModel::DeltaBullington;
/// Diffraction over DOM was about 21 dB too pessimistic (2026-11-22). DOM
/// obstacles scored higher in 2026-11-30 only by separating heard from unheard
/// links; their held-out bias was +16 to +18 dB.
pub const DEFAULT_OBSTACLE_SURFACE: ObstacleSurface = ObstacleSurface::Ground;
/// P.2108 terminal clutter improved Deygout and delta-Bullington in Norway
/// (+0.035 and +0.042). It applies only where a surface model (DOM) covers the site.
pub const DEFAULT_TERMINAL_CLUTTER: TerminalClutter = TerminalClutter::P2108Dom;
/// Budget correction on bare-earth terrain, also used when the terrain is
/// unknown. With planner defaults (24.3 dB budget, 3 m antennas) heard
/// Kartverket links were +0.4 dB pessimistic under Deygout before correction,
/// but the budget constant fitted with never-heard pairs sat 3.4–3.8 dB below
/// the planner budget. Heard links are truncated towards strong signals, so
/// 3 dB is kept.
pub const MODEL_CORRECTION_DB: f64 = 3.0;
/// Budget correction on a surface model used as ground (GLO-30). Heard links
/// were 5.0 dB optimistic under delta-Bullington before correction (7.0 dB up
/// to 100 km) and the fitted budget constant sat 13 dB low. 8 dB matches the
/// Norwegian heard-link bias after its 3 dB correction.
pub const MODEL_CORRECTION_SURFACE_MODEL_DB: f64 = 8.0;
/// Coarser sampling misses ridges, so the recommendation retains 10 m for certification.
pub const CERTIFICATION_MAX_STEP_M: f64 = 10.0;
/// Measured optimism above the 10 m baseline at the tested nominal steps.
pub const COARSE_STEP_ALLOWANCE_DB: [(f64, f64); 3] = [(10.0, 0.0), (50.0, 1.6), (200.0, 4.2)];
/// The terminal correction used DOM minus DTM within 30 m of the terminal.
pub const TERMINAL_CLUTTER_RADIUS_M: f64 = 30.0;
/// The P.2108 comparison used the same 27 m street width for forest and urban terminals.
pub const P2108_STREET_WIDTH_M: f64 = 27.0;
/// Median within-link time variability was 3.2 dB in Norway and 2.7 dB
/// elsewhere in 2026-11-30 (P90 5.4 and 5.1 dB).
pub const TIME_VARIABILITY_SIGMA_DB: f64 = 3.0;
/// Receive-side siting spread was 14–16 dB, with 20–23 dB held-out new-site error.
pub const NEW_SITE_SIGMA_DB: f64 = 15.0;
/// Raising k to 4/3 never improved a calibration score.
pub const K_FACTOR: f64 = 1.0;

/// Calibrated engine for a ground model and use.
pub const fn calibrated_diffraction_model(
    ground: GroundModel,
    usage: ModelUse,
) -> DiffractionModel {
    match (usage, ground) {
        (ModelUse::Coverage, _) => COVERAGE_MODEL,
        (ModelUse::RouteCertification, GroundModel::BareEarth) => ROUTE_MODEL_BARE_EARTH,
        (ModelUse::RouteCertification, GroundModel::SurfaceModel) => ROUTE_MODEL_SURFACE_MODEL,
    }
}

/// Calibrated budget correction in dB of extra path loss for a ground model.
pub const fn calibrated_model_correction_db(ground: GroundModel) -> f64 {
    match ground {
        GroundModel::BareEarth => MODEL_CORRECTION_DB,
        GroundModel::SurfaceModel => MODEL_CORRECTION_SURFACE_MODEL_DB,
    }
}

/// Extra optimism from coarsening beyond native resolution, based on the 50 m and 200 m findings.
pub fn step_allowance_db(step_m: f64, terrain_resolution_m: f64) -> f64 {
    fn table(step_m: f64) -> f64 {
        let [low, middle, high] = COARSE_STEP_ALLOWANCE_DB;
        if step_m <= low.0 {
            return low.1;
        }
        let ((start, start_db), (end, end_db)) = if step_m <= middle.0 {
            (low, middle)
        } else {
            (middle, high)
        };
        let fraction = (step_m / start).ln() / (end / start).ln();
        (start_db + fraction * (end_db - start_db)).min(8.0)
    }

    (table(step_m.max(terrain_resolution_m)) - table(terrain_resolution_m)).max(0.0)
}
