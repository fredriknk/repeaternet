use std::collections::{BTreeMap, BTreeSet};

use repeaternet_terrain::LonLat;

use super::{
    model::{Sample, Source},
    quality::distance,
};
use crate::dataset::Evidence;

pub(super) type Pair = (String, String);

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum EventId {
    Reception(String),
    Relay(String),
    Trace(String, usize),
    Neighbor(i64),
    Unkeyed,
}

pub(super) struct Event {
    pub pair: Pair,
    pub id: EventId,
    pub evidence: Evidence,
    pub sample: Sample,
    pub short_prefix: bool,
}

impl Event {
    pub fn hop(
        tx: &str,
        rx: &str,
        id: EventId,
        evidence: Evidence,
        ms: i64,
        snr: Option<f64>,
    ) -> Self {
        Self {
            pair: (tx.into(), rx.into()),
            id,
            evidence,
            sample: Sample {
                ms,
                rssi: None,
                snr,
                region: None,
            },
            short_prefix: false,
        }
    }
}

struct LocatedSample {
    host: usize,
    sample: Sample,
    flags: BTreeSet<&'static str>,
}

#[derive(Default)]
struct Series {
    samples: Vec<LocatedSample>,
    hosts: BTreeSet<usize>,
}

type SeriesMap = BTreeMap<(Pair, Evidence), BTreeMap<usize, Series>>;
type EventCopies = BTreeMap<(Pair, EventId), Vec<(Evidence, LocatedSample)>>;

/// Aggregate physical events before picking the source for a link's metadata.
pub(super) fn pool(sources: &mut [Source], events: Vec<Vec<Event>>) -> BTreeSet<Pair> {
    let mut series = SeriesMap::new();
    let mut copies = EventCopies::new();
    let mut witnesses = BTreeMap::<_, BTreeSet<_>>::new();
    for (host, events) in events.into_iter().enumerate() {
        for Event {
            pair,
            id,
            evidence,
            sample,
            short_prefix,
        } in events
        {
            let source = &mut sources[host];
            let Some(mut flags) = source.sample_flags(&pair.0, &pair.1, sample.ms) else {
                source.count("receptions_missing_position");
                if id != EventId::Unkeyed {
                    witnesses.entry((pair, id)).or_default().insert(host);
                }
                continue;
            };
            if short_prefix {
                flags.insert("short_relay_prefix");
            }
            let sample = LocatedSample {
                host,
                sample,
                flags,
            };
            if id == EventId::Unkeyed {
                let group = series
                    .entry((pair, evidence))
                    .or_default()
                    .entry(host)
                    .or_default();
                group.samples.push(sample);
                group.hosts.insert(host);
            } else {
                copies
                    .entry((pair, id))
                    .or_default()
                    .push((evidence, sample));
            }
        }
    }
    for ((pair, id), mut rows) in copies {
        // A reception key can have several copies at a single observer.
        // Match the host lists as a multiset and keep the largest multiplicity.
        // Hop and report keys, by contrast, identify one event even on one host.
        let hosts = rows
            .iter()
            .map(|(_, row)| row.host)
            .collect::<BTreeSet<_>>();
        if matches!(id, EventId::Reception(_)) {
            let selected = rows
                .chunk_by(|(_, a), (_, b)| a.host == b.host)
                .max_by_key(|rows| (rows.len(), std::cmp::Reverse(rows[0].1.host)))
                .unwrap()[0]
                .1
                .host;
            rows.retain(|(_, row)| row.host == selected);
        } else {
            rows.truncate(1);
        }
        let unlocated = witnesses.remove(&(pair.clone(), id));
        for (evidence, row) in rows {
            let group = series
                .entry((pair.clone(), evidence))
                .or_default()
                .entry(row.host)
                .or_default();
            group.samples.push(row);
            group.hosts.extend(&hosts);
            group.hosts.extend(unlocated.iter().flatten());
        }
    }
    let mut heard = BTreeSet::new();
    for ((pair, evidence), by_host) in series {
        if matches!(
            evidence,
            Evidence::CorescopeRelayHop | Evidence::CorescopeTraceHop
        ) {
            heard.insert(pair.clone());
        }
        for mut series in group_by_position(sources, &pair, by_host) {
            series.samples.sort_by_key(|row| (row.sample.ms, row.host));
            let host = series.samples[series.samples.len() / 2].host;
            let witness_sources = series
                .hosts
                .into_iter()
                .map(|i| sources[i].id.clone())
                .collect();
            let group = sources[host]
                .links
                .entry((pair.0.clone(), pair.1.clone(), evidence))
                .or_default();
            group.witness_sources = witness_sources;
            for row in series.samples {
                group.flags.extend(row.flags);
                group.samples.push(row.sample);
            }
        }
    }
    heard
}

fn group_by_position(
    sources: &[Source],
    pair: &Pair,
    by_host: BTreeMap<usize, Series>,
) -> impl Iterator<Item = Series> + use<> {
    let mut groups: Vec<(Vec<[LonLat; 2]>, Series)> = Vec::new();
    for (host, mut series) in by_host {
        series.samples.sort_by_key(|row| row.sample.ms);
        let ms = series.samples[series.samples.len() / 2].sample.ms;
        let ends =
            [&pair.0, &pair.1].map(|id| sources[host].nodes[id].position(ms, false).unwrap().point);
        // Keep conflicting site histories available as separate fit candidates.
        let compatible = groups.iter_mut().find(|(positions, _)| {
            positions.iter().all(|other| {
                ends.into_iter()
                    .zip(*other)
                    .all(|(a, b)| distance(a, b) <= 5.0)
            })
        });
        if let Some((positions, group)) = compatible {
            positions.push(ends);
            group.samples.extend(series.samples);
            group.hosts.extend(series.hosts);
        } else {
            groups.push((vec![ends], series));
        }
    }
    groups.into_iter().map(|(_, series)| series)
}
