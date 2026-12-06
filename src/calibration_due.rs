//! One-job historical due lookup. No storage, notifications or external IO.
use crate::contract_whale_monitor::{
    impact_forecast::{
        ContractWhaleHorizonOutcome, CONTRACT_WHALE_IMPACT_FORECAST_VERSION, HORIZONS_SEC,
    },
    impact_v4_2::CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
};

#[derive(Clone)]
pub(super) enum DueMode {
    Indexed,
    #[cfg(test)]
    Legacy,
    #[cfg(test)]
    IndexedWitness(std::sync::Arc<DueWitness>),
}

#[cfg(test)]
#[derive(Default)]
pub(super) struct DueWitness {
    pub due: std::sync::atomic::AtomicU64,
    pub skipped: std::sync::atomic::AtomicU64,
}

#[cfg(test)]
impl DueWitness {
    pub(super) fn record(&self, due: bool) {
        use std::sync::atomic::Ordering;
        if due {
            self.due.fetch_add(1, Ordering::Relaxed);
        } else {
            self.skipped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[derive(Default)]
struct Evidence {
    any_complete: bool,
    max_evaluated_at: Option<i64>,
}

pub(super) struct DueLookup {
    events: std::collections::BTreeMap<String, std::collections::BTreeMap<(u64, u8), Evidence>>,
    #[cfg(test)]
    visited: std::cell::Cell<usize>,
}
impl DueLookup {
    pub(super) fn new(history: &[ContractWhaleHorizonOutcome]) -> Self {
        let mut events = std::collections::BTreeMap::<
            String,
            std::collections::BTreeMap<(u64, u8), Evidence>,
        >::new();
        for row in history {
            let version = if row.outcome_version == CONTRACT_WHALE_IMPACT_FORECAST_VERSION {
                0
            } else if row.outcome_version == CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION {
                1
            } else {
                continue;
            };
            let value = events
                .entry(row.event_id.clone())
                .or_default()
                .entry((row.horizon_sec, version))
                .or_default();
            value.any_complete |= row.state == "complete";
            value.max_evaluated_at = Some(
                value
                    .max_evaluated_at
                    .map_or(row.evaluated_at, |at| at.max(row.evaluated_at)),
            );
        }
        Self {
            events,
            #[cfg(test)]
            visited: std::cell::Cell::new(history.len()),
        }
    }
    pub(super) fn due(&self, event_id: &str, event_ts: i64, now: i64) -> bool {
        HORIZONS_SEC.iter().any(|seconds| {
            let mature_at = event_ts.saturating_add(*seconds as i64 * 1000);
            if now < mature_at {
                return false;
            }
            [0, 1].into_iter().any(|version| {
                #[cfg(test)]
                self.visited.set(self.visited.get() + 1);
                !self
                    .events
                    .get(event_id)
                    .and_then(|rows| rows.get(&(*seconds, version)))
                    .is_some_and(|row| {
                        row.any_complete
                            || row.max_evaluated_at.is_some_and(|at| {
                                at >= mature_at.saturating_add(600_000)
                                    || now.saturating_sub(at) < 60_000
                            })
                    })
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(
        id: &str,
        seconds: u64,
        version: &str,
        state: &str,
        evaluated: i64,
    ) -> ContractWhaleHorizonOutcome {
        serde_json::from_value(serde_json::json!({
            "eventId":id,"episodeId":"distinct-episode","signalId":"source","symbol":"BTC",
            "eventTs":-123,"horizonSec":seconds,"direction":"bullish","behavior":"unknown",
            "marketRegime":"ranging","intensityBucket":"low","state":state,"dataQuality":90,
            "evaluatedAt":evaluated,"outcomeVersion":version
        }))
        .unwrap()
    }

    #[test]
    fn r33_due_lookup_amortizes_repeated_complete_history_scans() {
        let now = 100_000_000;
        let mut history = Vec::new();
        for event in 0..256 {
            for seconds in HORIZONS_SEC {
                for version in [
                    CONTRACT_WHALE_IMPACT_FORECAST_VERSION,
                    CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
                ] {
                    history.push(row(
                        &format!("event-{event}"),
                        seconds,
                        version,
                        "complete",
                        1,
                    ));
                }
            }
        }
        let lookup = DueLookup::new(&history);
        for event in 0..256 {
            let id = format!("event-{event}");
            assert_eq!(
                lookup.due(&id, 0, now),
                super::super::contract_calibration_due(&id, 0, &history, now)
            );
        }
        assert!(lookup.visited.get() <= history.len()+256*8,
            "repeated full-history scans remain: {} rows visited for {} retained rows and256 candidates",
            lookup.visited.get(), history.len());
    }

    #[test]
    fn r33_due_lookup_retains_original_clock_identity_and_duplicate_semantics() {
        let base = CONTRACT_WHALE_IMPACT_FORECAST_VERSION;
        let hybrid = CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION;
        let mut histories = vec![vec![]];
        for state in ["complete", "unknown", "COMPLETE"] {
            for evaluated in [
                i64::MIN,
                -1,
                0,
                840_000,
                840_001,
                900_000,
                1_500_000,
                i64::MAX,
            ] {
                histories.push(vec![
                    row("", 900, base, state, evaluated),
                    row("e", 900, base, state, evaluated),
                    row("e", 900, hybrid, state, evaluated),
                ]);
            }
        }
        let complete = HORIZONS_SEC
            .into_iter()
            .flat_map(|s| [base, hybrid].map(|v| row("e", s, v, "complete", i64::MIN)))
            .collect::<Vec<_>>();
        histories.push(complete.clone());
        let mut conflicting = complete;
        conflicting.extend(
            HORIZONS_SEC
                .into_iter()
                .flat_map(|s| [base, hybrid].map(|v| row("e", s, v, "unknown", i64::MAX))),
        );
        conflicting.push(row("e", 900, "wrong-version", "complete", i64::MAX));
        histories.push(conflicting);
        for history in histories {
            let lookup = DueLookup::new(&history);
            for id in ["e", "E", "", "missing"] {
                for event_ts in [i64::MIN, -900_000, 0, 1, i64::MAX - 900_000, i64::MAX] {
                    for now in [
                        i64::MIN,
                        -1,
                        0,
                        899_999,
                        900_000,
                        900_001,
                        959_999,
                        960_000,
                        1_499_999,
                        1_500_000,
                        i64::MAX,
                    ] {
                        assert_eq!(
                            lookup.due(id, event_ts, now),
                            super::super::contract_calibration_due(id, event_ts, &history, now),
                            "id={id:?}, event_ts={event_ts}, now={now}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn r33_due_lookup_cost_includes_one_index_build() {
        let mut history = Vec::new();
        for event in 0..1024 {
            for seconds in HORIZONS_SEC {
                for version in [
                    CONTRACT_WHALE_IMPACT_FORECAST_VERSION,
                    CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
                ] {
                    history.push(row(
                        &format!("cost-{event}"),
                        seconds,
                        version,
                        "complete",
                        1,
                    ));
                }
            }
        }
        let ids = (0..1024).map(|n| format!("cost-{n}")).collect::<Vec<_>>();
        let old = std::time::Instant::now();
        let expected = ids
            .iter()
            .map(|id| super::super::contract_calibration_due(id, 0, &history, 100_000_000))
            .collect::<Vec<_>>();
        let old_us = old.elapsed().as_micros();
        let start = std::time::Instant::now();
        let lookup = DueLookup::new(&history);
        let actual = ids
            .iter()
            .map(|id| lookup.due(id, 0, 100_000_000))
            .collect::<Vec<_>>();
        let new_us = start.elapsed().as_micros();
        assert_eq!(expected, actual);
        assert_eq!(lookup.visited.get(), history.len() + ids.len() * 8);
        eprintln!("r33_due_same_input rows={} candidates={} old_us={} indexed_build_and_lookup_us={} debug_only_not_production_acceptance",history.len(),ids.len(),old_us,new_us);
    }

    #[test]
    fn r33_due_lookup_isolates_target_key_at_exact_boundaries() {
        let base = CONTRACT_WHALE_IMPACT_FORECAST_VERSION;
        let hybrid = CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION;
        let others = HORIZONS_SEC
            .into_iter()
            .flat_map(|s| [base, hybrid].map(move |v| row("e", s, v, "complete", i64::MIN)))
            .filter(|r| !(r.horizon_sec == 900 && r.outcome_version == base))
            .collect::<Vec<_>>();
        for (event_ts, now, evaluated, expected) in [
            (0, 899_999, 0, false),
            (0, 900_000, 840_000, true),
            (0, 900_000, 840_001, false),
            (0, 1_500_000, 1_500_000, false),
            (0, 1_560_000, 1_500_000, false),
            (0, 2_000_000, 0, true),
            (0, 2_000_000, i64::MIN, true),
            (0, 2_000_000, i64::MAX, false),
            (i64::MAX - 900_000, i64::MAX, i64::MAX - 60_000, true),
            (i64::MAX - 900_000, i64::MAX, i64::MAX - 59_999, false),
            (i64::MIN, i64::MIN, i64::MAX, false),
        ] {
            let mut history = others.clone();
            history.push(row("e", 900, base, "unknown", evaluated));
            let indexed = DueLookup::new(&history).due("e", event_ts, now);
            let old = super::super::contract_calibration_due("e", event_ts, &history, now);
            assert_eq!(
                old, expected,
                "baseline boundary event_ts={event_ts} now={now} evaluated={evaluated}"
            );
            assert_eq!(indexed, expected);
        }
        let mut history = others;
        history.push(row("e", 900, base, "COMPLETE", 0));
        history.push(row("e", 900, "wrong-version", "complete", i64::MAX));
        assert!(DueLookup::new(&history).due("e", 0, 2_000_000));
        history.push(row("e", 900, base, "complete", i64::MIN));
        assert!(!DueLookup::new(&history).due("e", 0, 2_000_000));
    }
}
