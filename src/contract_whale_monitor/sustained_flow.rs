//! Bounded public-flow observations. These identify persistent pressure, not accounts.
use super::{
    aggregator::{rolling_window_stats_with_config, RollingWindowStatsOptions},
    config::ContractWhaleRuntimeConfig,
    types::{ContractFlowBucket, ContractWhaleMarketContext, ContractWhaleSignal},
};
use std::collections::BTreeMap;

pub const VERSION: &str = "sustained_public_flow_v2";
pub const WINDOWS_SEC: [u64; 4] = [60, 300, 900, 3600];

/// All horizons use the same last closed minute and therefore one causal context.
pub fn closed_window_end(at: i64) -> i64 {
    at.div_euclid(60_000) * 60_000
}

fn valid_flow(row: &ContractFlowBucket) -> bool {
    row.trade_count > 0
        && [
            row.buy_notional_usd,
            row.sell_notional_usd,
            row.buy_volume_btc,
            row.sell_volume_btc,
        ]
        .iter()
        .all(|value| value.is_finite() && *value >= 0.0)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SustainedFlowEvidence {
    pub version: String,
    pub window_sec: u64,
    pub observed_bins: usize,
    pub expected_bins: usize,
    pub baseline_bins: usize,
    pub coverage: f64,
    pub aligned_bin_fraction: f64,
    pub net_participation: f64,
    pub anomaly_percentile: f64,
    pub status: String,
    pub attribution: String,
    #[serde(default)]
    pub admission_reason: String,
    #[serde(default)]
    pub baseline_participation_p95: f64,
    #[serde(default)]
    pub process_id: Option<String>,
    #[serde(default)]
    pub process_observations: u32,
}

#[derive(Default)]
struct Bin {
    buy: f64,
    sell: f64,
    seconds: usize,
}

pub fn observations(
    buckets: &[ContractFlowBucket],
    symbol: &str,
    at: i64,
    config: &ContractWhaleRuntimeConfig,
) -> Vec<SustainedFlowEvidence> {
    // Database identity is exchange/symbol/second. Repeated inputs never grow volume.
    let mut unique = BTreeMap::new();
    for row in buckets.iter().filter(|row| {
        row.symbol.eq_ignore_ascii_case(symbol)
            && config.exchange_enabled(&row.exchange)
            && row.ts_bucket < at
            && row.ts_bucket >= at.saturating_sub(3 * 3_600_000)
            && valid_flow(row)
    }) {
        unique
            .entry((row.ts_bucket, row.exchange.as_str()))
            .or_insert(row);
    }
    WINDOWS_SEC
        .into_iter()
        .map(|window| {
            let bin_ms = if window == 60 { 10_000 } else { 60_000 };
            let end = closed_window_end(at);
            let start = end - window as i64 * 1000;
            let mut bins = BTreeMap::<i64, Bin>::new();
            let mut seconds = std::collections::BTreeSet::new();
            for row in unique.values().filter(|row| row.ts_bucket < end) {
                let key = row.ts_bucket.div_euclid(bin_ms) * bin_ms;
                let bin = bins.entry(key).or_default();
                bin.buy += row.buy_notional_usd;
                bin.sell += row.sell_notional_usd;
                if seconds.insert(row.ts_bucket) {
                    bin.seconds += 1;
                }
            }
            let complete = |bin: &&Bin| {
                bin.seconds as f64 >= bin_ms as f64 / 1000.0 * 0.8 && bin.buy + bin.sell > 0.0
            };
            let history = bins
                .range(..start)
                .map(|(_, bin)| bin)
                .filter(complete)
                .collect::<Vec<_>>();
            let current = bins
                .range(start..end)
                .map(|(_, bin)| bin)
                .filter(complete)
                .collect::<Vec<_>>();
            let expected = window as usize * 1000 / bin_ms as usize;
            let coverage = current.len() as f64 / expected as f64;
            let buy = current.iter().map(|bin| bin.buy).sum::<f64>();
            let sell = current.iter().map(|bin| bin.sell).sum::<f64>();
            let net = buy - sell;
            let participation = if buy + sell > 0.0 {
                net.abs() / (buy + sell)
            } else {
                0.0
            };
            let aligned = current
                .iter()
                .filter(|bin| (bin.buy - bin.sell) * net > 0.0)
                .count();
            let aligned_fraction = if current.is_empty() {
                0.0
            } else {
                aligned as f64 / current.len() as f64
            };
            let mean_abs_net = if current.is_empty() {
                0.0
            } else {
                net.abs() / current.len() as f64
            };
            let percentile = if history.is_empty() {
                0.0
            } else {
                history
                    .iter()
                    .filter(|bin| (bin.buy - bin.sell).abs() < mean_abs_net)
                    .count() as f64
                    / history.len() as f64
                    * 100.0
            };
            let mut historical_participation = history
                .iter()
                .map(|bin| (bin.buy - bin.sell).abs() / (bin.buy + bin.sell))
                .collect::<Vec<_>>();
            historical_participation.sort_by(f64::total_cmp);
            let p95 = historical_participation
                .get(
                    (historical_participation.len() as f64 * 0.95)
                        .ceil()
                        .max(1.0) as usize
                        - 1,
                )
                .copied()
                .unwrap_or(0.0);
            // Low participation must persist across independent closed minutes and
            // exceed its own prior normalized baseline, not just raw volume.
            let slow = window >= 900
                && current.len() >= 15
                && coverage >= 0.95
                && aligned_fraction >= 0.90
                && participation >= 0.03
                && participation >= p95 + 0.02
                && percentile >= 97.5;
            let concentrated = participation >= 0.15 && percentile >= 95.0;
            let candidate = history.len() >= 60
                && current.len() >= 3
                && coverage >= 0.9
                && aligned_fraction >= 0.8
                && (concentrated || slow);
            SustainedFlowEvidence {
                version: VERSION.into(),
                window_sec: window,
                observed_bins: current.len(),
                expected_bins: expected,
                baseline_bins: history.len(),
                coverage,
                aligned_bin_fraction: aligned_fraction,
                net_participation: participation,
                anomaly_percentile: percentile,
                admission_reason: if candidate && !concentrated {
                    "low_participation_persistent_excess"
                } else if candidate {
                    "concentrated_directional_flow"
                } else {
                    "not_admitted"
                }
                .into(),
                baseline_participation_p95: p95,
                process_id: None,
                process_observations: 0,
                status: if candidate {
                    "candidate"
                } else if history.len() < 60 || coverage < 0.9 {
                    "insufficient_evidence"
                } else {
                    "ordinary"
                }
                .into(),
                attribution: if net > 0.0 {
                    "persistent_buy_pressure_unattributed"
                } else if net < 0.0 {
                    "persistent_sell_pressure_unattributed"
                } else {
                    "unknown"
                }
                .into(),
            }
        })
        .collect()
}

pub fn candidates(
    buckets: &[ContractFlowBucket],
    symbol: &str,
    at: i64,
    booted: i64,
    context: &ContractWhaleMarketContext,
    config: &ContractWhaleRuntimeConfig,
) -> Vec<ContractWhaleSignal> {
    let observations = observations(buckets, symbol, at, config);
    // One selected horizon per scan; overlapping horizons are evidence, not additive volume.
    let Some(evidence) = observations
        .into_iter()
        .rev()
        .find(|row| row.status == "candidate")
    else {
        return Vec::new();
    };
    let end = closed_window_end(at);
    // No cached historical alerts/signals immediately after restart; collect a full new window.
    if end - evidence.window_sec as i64 * 1000 < booted {
        return Vec::new();
    }
    let start = end - evidence.window_sec as i64 * 1000;
    let mut unique = BTreeMap::new();
    for row in buckets.iter().filter(|row| {
        row.symbol.eq_ignore_ascii_case(symbol)
            && config.exchange_enabled(&row.exchange)
            && row.ts_bucket >= start
            && row.ts_bucket < end
            && valid_flow(row)
    }) {
        unique
            .entry((row.ts_bucket, row.exchange.as_str()))
            .or_insert_with(|| row.clone());
    }
    let selected = unique.into_values().collect::<Vec<_>>();
    // Incomplete bins cannot reverse or wash out the direction admitted by covered bins.
    let buy = selected.iter().map(|row| row.buy_notional_usd).sum::<f64>();
    let sell = selected
        .iter()
        .map(|row| row.sell_notional_usd)
        .sum::<f64>();
    let net = buy - sell;
    let admitted_buy = evidence.attribution == "persistent_buy_pressure_unattributed";
    if !net.is_finite()
        || !((buy + sell).is_finite())
        || buy + sell <= 0.0
        || (net > 0.0) != admitted_buy
        || net.abs() / (buy + sell)
            < if evidence.admission_reason == "low_participation_persistent_excess" {
                (evidence.baseline_participation_p95 + 0.02).max(0.03)
            } else {
                0.15
            }
    {
        return Vec::new();
    }
    // Never interpret a change of venue/basis as a price move.
    let mut venue_volume = BTreeMap::<&str, f64>::new();
    for row in &selected {
        *venue_volume.entry(&row.exchange).or_default() +=
            row.buy_notional_usd + row.sell_notional_usd;
    }
    let price_venue = venue_volume
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(venue, _)| venue);
    let prices = selected
        .iter()
        .filter(|row| Some(row.exchange.as_str()) == price_venue)
        .filter_map(|row| {
            row.vwap
                .filter(|p| p.is_finite() && *p > 0.0)
                .map(|p| (row.ts_bucket, p))
        })
        .collect::<Vec<_>>();
    let price_move = prices
        .first()
        .zip(prices.last())
        .filter(|(a, b)| a.0 < b.0 && a.0 <= start + 5_000 && b.0 >= end - 5_000)
        .map(|(a, b)| (b.1 / a.1 - 1.0) * 100.0);
    let Some(mut stats) = rolling_window_stats_with_config(
        &selected,
        symbol,
        evidence.window_sec,
        end - 1,
        RollingWindowStatsOptions {
            price_move_pct: price_move,
            dynamic_multiple: None,
            dynamic_baseline_btc: None,
            dynamic_threshold_level: "sustained_net_flow_candidate".into(),
            data_quality: (evidence.coverage * 95.0) as u8,
            config,
        },
    ) else {
        return Vec::new();
    };
    stats.market_context = context.clone();
    stats.startup_age_ms = Some(end - booted);
    let Some(mut signal) = super::detector::sustained_candidate_signal(&stats, config) else {
        return Vec::new();
    };
    signal = super::event_lifecycle::apply_contract_whale_event_lifecycle(
        vec![signal],
        super::event_lifecycle::ContractWhaleLifecycleClock::Live { now_ms: at },
    )
    .pop()
    .expect("one candidate");
    signal.sustained_flow = Some(evidence);
    set_episode_identity(&mut signal);
    signal.discord_eligible = false;
    signal.discord_would_send = false;
    signal.discord_reason = "sustained_candidate_display_only".into();
    vec![signal]
}

fn sampled_bucket_valid(row: &ContractFlowBucket) -> bool {
    let volume = row.buy_volume_btc + row.sell_volume_btc;
    let notional = row.buy_notional_usd + row.sell_notional_usd;
    valid_flow(row)
        && row.ts_bucket >= 0
        && row.ts_bucket.rem_euclid(1_000) == 0
        && row.product_id.as_deref().is_none_or(|id| id.eq_ignore_ascii_case("BTCUSDT"))
        && volume.is_finite()
        && volume > 0.0
        && notional.is_finite()
        && notional > 0.0
        && row.max_single_trade_btc.is_finite()
        && row.max_single_trade_btc >= 0.0
        && row.max_single_trade_btc <= volume
        && row.vwap.is_none_or(|price| {
            // Aggregate VWAP describes the combined bucket, not each side's
            // individual execution price. Allow a cent/one-ppm representation
            // tolerance, without weakening any anomaly or quality threshold.
            let implied = volume * price;
            price.is_finite() && price > 0.0 && implied.is_finite()
                && (implied - notional).abs() <= 0.01_f64.max(notional * 0.000_001)
        })
}

fn normalized_sampled_bucket(row: &ContractFlowBucket) -> ContractFlowBucket {
    let mut normalized = row.clone();
    normalized.exchange = "binance".into();
    normalized.symbol = "BTC".into();
    normalized.product_id = row.product_id.as_ref().map(|_| "BTCUSDT".into());
    normalized
}

/// Actual valid, nonconflicting primary activity seconds in the most recent
/// closed minute. Older history and other venues cannot stand in for coverage.
pub(crate) fn sampled_current_seconds(
    buckets: &[ContractFlowBucket],
    symbol: &str,
    at: i64,
    config: &ContractWhaleRuntimeConfig,
) -> usize {
    use super::types::{ContractWhaleMarketType, ContractWhaleSourceRole};
    let end = closed_window_end(at);
    if end <= 0 || !symbol.eq_ignore_ascii_case("BTC") || !config.symbol_enabled("BTC")
        || !config.market_enabled("binance", ContractWhaleMarketType::Perp)
        || config.exchanges.binance.perp.role != ContractWhaleSourceRole::Primary
    { return 0; }
    let mut seconds = BTreeMap::<i64, Option<ContractFlowBucket>>::new();
    for row in buckets.iter().filter(|row| {
        row.symbol.eq_ignore_ascii_case("BTC") && row.exchange.eq_ignore_ascii_case("binance")
            && row.market_type == ContractWhaleMarketType::Perp
            && row.source_role == ContractWhaleSourceRole::Primary
            && row.ts_bucket >= end.saturating_sub(60_000) && row.ts_bucket < end
    }) {
        let valid = sampled_bucket_valid(row).then(|| normalized_sampled_bucket(row));
        seconds.entry(row.ts_bucket).and_modify(|previous| {
            if previous.as_ref().zip(valid.as_ref()).is_none_or(|(old,new)| {
                serde_json::to_value(old).ok() != serde_json::to_value(new).ok()
            }) { *previous = None; }
        }).or_insert(valid);
    }
    seconds.values().filter(|row| row.is_some()).count()
}

/// Independent shadow carrier from the actual primary Binance BTC perpetual
/// buckets. The caller owns persistence and actual observation time; the closed
/// source time here never means the monitor knew this evidence at that time.
/// This entry deliberately leaves the formal `candidates` path unchanged.
pub fn sampled_sustained_candidates(
    buckets: &[ContractFlowBucket],
    symbol: &str,
    at: i64,
    booted: i64,
    context: &ContractWhaleMarketContext,
    config: &ContractWhaleRuntimeConfig,
) -> Vec<ContractWhaleSignal> {
    use super::types::{ContractWhaleMarketType, ContractWhaleSourceRole};

    let end = closed_window_end(at);
    if !symbol.eq_ignore_ascii_case("BTC")
        || !config.symbol_enabled("BTC")
        || end <= 0
        || booted < 0
        || booted > at
        || !config.market_enabled("binance", ContractWhaleMarketType::Perp)
        || config.exchanges.binance.perp.role != ContractWhaleSourceRole::Primary
    {
        return Vec::new();
    }

    // One authoritative source/market only. Normalize before comparing complete
    // snapshots: case aliases are duplicates, conflicting evidence is unknown.
    let mut unique = BTreeMap::<i64, ContractFlowBucket>::new();
    for row in buckets.iter().filter(|row| {
        row.symbol.eq_ignore_ascii_case("BTC")
            && row.exchange.eq_ignore_ascii_case("binance")
            && row.market_type == ContractWhaleMarketType::Perp
            && row.source_role == ContractWhaleSourceRole::Primary
            && row.ts_bucket >= end.saturating_sub(3 * 3_600_000)
            && row.ts_bucket < end
    }) {
        if !sampled_bucket_valid(row) {
            return Vec::new();
        }
        let normalized = normalized_sampled_bucket(row);
        if let Some(previous) = unique.get(&row.ts_bucket) {
            if serde_json::to_value(previous).ok() != serde_json::to_value(&normalized).ok() {
                return Vec::new();
            }
        } else {
            unique.insert(row.ts_bucket, normalized);
        }
    }
    let history = unique.into_values().collect::<Vec<_>>();
    let Some(evidence) = observations(&history, "BTC", end, config)
        .into_iter()
        .rev()
        .find(|row| {
            row.status == "candidate"
                && end.saturating_sub(row.window_sec as i64 * 1_000) >= booted
        })
    else {
        return Vec::new();
    };
    let start = end - evidence.window_sec as i64 * 1_000;
    let selected = history
        .iter()
        .filter(|row| row.ts_bucket >= start)
        .collect::<Vec<_>>();
    let buy = selected.iter().map(|row| row.buy_notional_usd).sum::<f64>();
    let sell = selected.iter().map(|row| row.sell_notional_usd).sum::<f64>();
    let net = buy - sell;
    let minimum = if evidence.admission_reason == "low_participation_persistent_excess" {
        (evidence.baseline_participation_p95 + 0.02).max(0.03)
    } else {
        0.15
    };
    if !buy.is_finite()
        || !sell.is_finite()
        || !(buy + sell).is_finite()
        || buy + sell <= 0.0
        || (net > 0.0) != (evidence.attribution == "persistent_buy_pressure_unattributed")
        || net.abs() / (buy + sell) < minimum
    {
        return Vec::new();
    }
    // Both endpoint prices belong to the same single venue and actual window.
    // Missing endpoints remain unavailable; no flat price or interpolation.
    let prices = selected
        .iter()
        .filter_map(|row| row.vwap.map(|price| (row.ts_bucket, price)))
        .collect::<Vec<_>>();
    let price_move = prices
        .first()
        .zip(prices.last())
        .filter(|(a, b)| a.0 < b.0 && a.0 <= start + 5_000 && b.0 >= end - 5_000)
        .map(|(a, b)| (b.1 / a.1 - 1.0) * 100.0)
        .filter(|movement| movement.is_finite());
    // Aggregation restricts event volume to `window_sec`; the full validated
    // history supplies its independent trailing five-minute micro volatility.
    let Some(mut stats) = rolling_window_stats_with_config(
        &history,
        "BTC",
        evidence.window_sec,
        end - 1,
        RollingWindowStatsOptions {
            price_move_pct: price_move,
            dynamic_multiple: None,
            dynamic_baseline_btc: None,
            dynamic_threshold_level: "sampled_sustained_net_flow_candidate".into(),
            data_quality: (evidence.coverage * 95.0) as u8,
            config,
        },
    ) else {
        return Vec::new();
    };
    if !stats.total_volume_btc.is_finite()
        || !stats.net_volume_btc.is_finite()
        || !stats.total_notional_usd.is_finite()
    {
        return Vec::new();
    }
    stats.market_context = context.clone();
    stats.startup_age_ms = Some(end - booted);
    let Some(mut signal) = super::detector::sustained_candidate_signal(&stats, config) else {
        return Vec::new();
    };
    signal = super::event_lifecycle::apply_contract_whale_event_lifecycle(
        vec![signal],
        super::event_lifecycle::ContractWhaleLifecycleClock::Live { now_ms: at },
    )
    .pop()
    .expect("one sampled candidate");
    signal.id = format!("cwm-raw-sustained:BTC:{}:{end}", evidence.window_sec);
    signal.event_lifecycle.event_id = signal.id.clone();
    signal.sustained_flow = Some(evidence);
    signal.discord_eligible = false;
    signal.discord_would_send = false;
    signal.discord_reason = "raw_sustained_shadow_only".into();
    vec![signal]
}

/// Reapply after event-aligned enrichment so the final hypothesis owns the key.
pub fn set_episode_identity(signal: &mut ContractWhaleSignal) {
    let Some(evidence) = signal.sustained_flow.as_ref() else {
        return;
    };
    let end = signal.ts.saturating_add(1);
    if let Some(episode) = &evidence.process_id {
        signal.id = format!("{episode}:{end}");
        signal.event_lifecycle.event_id = episode.clone();
        return;
    }
    let behavior = super::behavior_assessment::build_detection_behavior(&signal, None, signal.ts);
    let hypothesis = serde_json::to_value(behavior.hypothesis).expect("serializable hypothesis");
    let episode = format!(
        "cwm-sustained:{}:{}:{}:{}:{}",
        signal.symbol.to_ascii_uppercase(),
        evidence.window_sec,
        end.div_euclid(evidence.window_sec as i64 * 1000),
        if evidence.attribution == "persistent_buy_pressure_unattributed" {
            "buy"
        } else {
            "sell"
        },
        hypothesis.as_str().unwrap_or("unclear")
    );
    signal.id = format!("{episode}:{end}");
    signal.event_lifecycle.event_id = episode;
}

/// Bounded anonymous execution-process continuity. Overlapping windows are never
/// added together; only the observation count and stable identity are carried.
#[derive(Default)]
pub struct SustainedProcessTracker {
    active: BTreeMap<String, Process>,
}
struct Process {
    key: String,
    id: String,
    first: i64,
    last: i64,
    observations: u32,
}
impl SustainedProcessTracker {
    pub fn attach(&mut self, signal: &mut ContractWhaleSignal) {
        let Some(evidence) = signal.sustained_flow.as_ref() else {
            return;
        };
        let symbol = signal.symbol.to_ascii_uppercase();
        if !matches!(symbol.as_str(), "BTC" | "ETH") {
            return;
        }
        let behavior =
            super::behavior_assessment::build_detection_behavior(signal, None, signal.ts);
        let key = format!("{}:{:?}", evidence.attribution, behavior.hypothesis);
        if let Some(process) = self.active.get(&symbol) {
            if signal.ts <= process.last {
                // Each producer pass reconstructs a fresh signal. Reattaching the
                // same closed end is idempotent, rather than minting a fallback
                // episode id or counting the same observation twice.
                if signal.ts == process.last && process.key == key {
                    let evidence = signal.sustained_flow.as_mut().expect("checked evidence");
                    evidence.process_id = Some(process.id.clone());
                    evidence.process_observations = process.observations;
                    set_episode_identity(signal);
                }
                return;
            }
        }
        let compatible = self.active.get(&symbol).is_some_and(|p| {
            p.key == key && signal.ts - p.last <= 180_000 && signal.ts - p.first < 14_400_000
        });
        if !compatible {
            self.active.insert(
                symbol.clone(),
                Process {
                    key,
                    id: format!("cwm-process:{symbol}:{}", signal.ts),
                    first: signal.ts,
                    last: signal.ts,
                    observations: 0,
                },
            );
        }
        let process = self.active.get_mut(&symbol).expect("inserted process");
        process.last = signal.ts;
        process.observations = process.observations.saturating_add(1);
        let evidence = signal.sustained_flow.as_mut().expect("checked evidence");
        evidence.process_id = Some(process.id.clone());
        evidence.process_observations = process.observations;
        set_episode_identity(signal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_signal_same_closed_end_reuses_process_identity_without_extra_observation() {
        let make = || {
            candidates(
                &rows(),
                "BTC",
                10_800_000,
                0,
                &Default::default(),
                &Default::default(),
            )
            .pop()
            .unwrap()
        };
        let mut tracker = SustainedProcessTracker::default();
        let mut first = make();
        tracker.attach(&mut first);
        let mut same_end = make();
        assert!(same_end
            .sustained_flow
            .as_ref()
            .unwrap()
            .process_id
            .is_none());
        tracker.attach(&mut same_end);
        assert_eq!(same_end.id, first.id);
        assert_eq!(
            same_end.event_lifecycle.event_id,
            first.event_lifecycle.event_id
        );
        assert_eq!(
            same_end
                .sustained_flow
                .as_ref()
                .unwrap()
                .process_observations,
            1
        );
        assert_eq!(same_end.total_volume_btc, first.total_volume_btc);

        // A late earlier snapshot must not borrow the current process identity.
        let mut older = make();
        older.ts -= 60_000;
        tracker.attach(&mut older);
        assert!(older.sustained_flow.as_ref().unwrap().process_id.is_none());
        // Nor may a contradictory same-time hypothesis reuse this identity.
        let mut opposed = make();
        opposed.sustained_flow.as_mut().unwrap().attribution =
            "persistent_sell_pressure_unattributed".into();
        tracker.attach(&mut opposed);
        assert!(opposed
            .sustained_flow
            .as_ref()
            .unwrap()
            .process_id
            .is_none());
    }

    #[test]
    fn main_force_process_continuity_is_bounded_and_never_sums_overlapping_volume() {
        let mut tracker = SustainedProcessTracker::default();
        let mut signal = candidates(
            &rows(),
            "BTC",
            10_800_000,
            0,
            &Default::default(),
            &Default::default(),
        )
        .pop()
        .unwrap();
        tracker.attach(&mut signal);
        let original = signal.event_lifecycle.event_id.clone();
        let volume = signal.total_volume_btc;
        signal.ts += 60_000;
        signal.sustained_flow.as_mut().unwrap().window_sec = 900;
        tracker.attach(&mut signal);
        assert_eq!(signal.event_lifecycle.event_id, original);
        assert_eq!(
            signal.sustained_flow.as_ref().unwrap().process_observations,
            2
        );
        assert_eq!(signal.total_volume_btc, volume);
        tracker.attach(&mut signal);
        assert_eq!(
            signal.sustained_flow.as_ref().unwrap().process_observations,
            2
        );
        signal.ts += 240_000;
        tracker.attach(&mut signal);
        assert_ne!(signal.event_lifecycle.event_id, original);
        let after_gap = signal.event_lifecycle.event_id.clone();
        signal.ts += 60_000;
        signal.sustained_flow.as_mut().unwrap().attribution =
            "persistent_sell_pressure_unattributed".into();
        tracker.attach(&mut signal);
        assert_ne!(signal.event_lifecycle.event_id, after_gap);
    }

    #[test]
    fn main_force_low_participation_requires_long_consistent_abnormal_flow() {
        let config = ContractWhaleRuntimeConfig::default();
        let mut input = rows();
        for row in input.iter_mut().filter(|row| row.ts_bucket >= 7_200_000) {
            row.buy_notional_usd = 678.0;
            row.buy_volume_btc = 678.0 / 60_000.0;
        }
        let result = observations(&input, "BTC", 10_800_000, &config);
        assert_eq!(
            result
                .iter()
                .find(|row| row.window_sec == 3600)
                .unwrap()
                .status,
            "candidate"
        );
        assert!(result
            .iter()
            .filter(|row| row.window_sec <= 300)
            .all(|row| row.status != "candidate"));
        let signals = candidates(&input, "BTC", 10_800_000, 0, &Default::default(), &config);
        assert_eq!(signals.len(), 1);
        assert!(!signals[0].discord_eligible);
        // A permanent ordinary buy bias with no change versus history is not a new parent order.
        for row in &mut input {
            row.buy_notional_usd = 678.0;
            row.buy_volume_btc = 678.0 / 60_000.0;
        }
        assert!(observations(&input, "BTC", 10_800_000, &config)
            .iter()
            .all(|row| row.status != "candidate"));
    }
    fn rows() -> Vec<ContractFlowBucket> {
        (0..10800)
            .map(|second| {
                let active = second >= 7200;
                ContractFlowBucket {
                    ts_bucket: second * 1000,
                    exchange: "binance".into(),
                    symbol: "BTC".into(),
                    buy_volume_btc: if active { 0.02 } else { 0.0101 },
                    sell_volume_btc: 0.01,
                    buy_notional_usd: if active { 1200.0 } else { 606.0 },
                    sell_notional_usd: 600.0,
                    trade_count: 10,
                    vwap: Some(60000.0),
                    ..Default::default()
                }
            })
            .collect()
    }
    #[test]
    fn split_small_trades_form_sustained_candidate_without_double_counting() {
        let config = ContractWhaleRuntimeConfig::default();
        let mut input = rows();
        let first = observations(&input, "BTC", 10800000, &config);
        assert_eq!(first.last().unwrap().status, "candidate");
        assert_eq!(first.last().unwrap().observed_bins, 60);
        input.extend(rows());
        assert_eq!(
            serde_json::to_value(&first).unwrap(),
            serde_json::to_value(observations(&input, "BTC", 10800000, &config)).unwrap()
        );
    }
    #[test]
    fn missing_history_and_future_data_cannot_create_candidate() {
        let config = ContractWhaleRuntimeConfig::default();
        assert!(observations(&[], "BTC", 10800000, &config)
            .iter()
            .all(|row| row.status == "insufficient_evidence"));
        let mut input = rows();
        for row in &mut input {
            row.ts_bucket += 10800000;
        }
        assert!(observations(&input, "BTC", 10800000, &config)
            .iter()
            .all(|row| row.status != "candidate"));
    }
    #[test]
    fn restart_does_not_emit_cached_sustained_candidates() {
        assert!(candidates(
            &rows(),
            "BTC",
            10800000,
            10700000,
            &Default::default(),
            &ContractWhaleRuntimeConfig::default()
        )
        .is_empty());
    }

    #[test]
    fn full_live_window_has_stable_identity_and_stays_display_only() {
        let config = ContractWhaleRuntimeConfig::default();
        let result = candidates(&rows(), "BTC", 10800000, 0, &Default::default(), &config);
        assert_eq!(result.len(), 1);
        let signal = &result[0];
        assert_eq!(signal.sustained_flow.as_ref().unwrap().window_sec, 3600);
        assert!(!signal.discord_eligible);
        assert!(signal.read_only && signal.analysis_only && !signal.execution_enabled);
        assert_eq!(signal.price_move_pct, Some(0.0));
        assert_eq!(
            signal.event_lifecycle.latest_window_volume_btc,
            signal.total_volume_btc
        );
        let repeat = candidates(&rows(), "BTC", 10800000, 0, &Default::default(), &config);
        assert_eq!(signal.id, repeat[0].id);
        assert_eq!(
            signal.event_lifecycle.event_id,
            repeat[0].event_lifecycle.event_id
        );
    }

    #[test]
    fn ordinary_balanced_and_invalid_flow_never_becomes_sustained_evidence() {
        let config = ContractWhaleRuntimeConfig::default();
        let mut input = rows();
        for row in &mut input {
            row.buy_notional_usd = row.sell_notional_usd;
        }
        assert!(observations(&input, "BTC", 10800000, &config)
            .iter()
            .all(|row| row.status != "candidate"));
        for row in &mut input {
            row.buy_notional_usd = f64::INFINITY;
        }
        assert!(candidates(&input, "BTC", 10800000, 0, &Default::default(), &config).is_empty());
    }

    #[test]
    fn opposing_sustained_hypotheses_never_share_episode_identity() {
        let config = ContractWhaleRuntimeConfig::default();
        let buy = candidates(&rows(), "BTC", 10800000, 0, &Default::default(), &config);
        let mut sell_rows = rows();
        for row in &mut sell_rows {
            std::mem::swap(&mut row.buy_notional_usd, &mut row.sell_notional_usd);
            std::mem::swap(&mut row.buy_volume_btc, &mut row.sell_volume_btc);
        }
        let sell = candidates(&sell_rows, "BTC", 10800000, 0, &Default::default(), &config);
        assert_eq!(buy.len(), 1);
        assert_eq!(sell.len(), 1);
        assert_ne!(
            buy[0].event_lifecycle.event_id,
            sell[0].event_lifecycle.event_id
        );
    }

    #[test]
    fn incomplete_bin_reversal_cannot_relabel_persistent_buy_flow_as_sell() {
        let config = ContractWhaleRuntimeConfig::default();
        let mut input = rows();
        // Only the final fifteen minutes are anomalous; fourteen complete buy bins qualify.
        for row in input.iter_mut().filter(|row| row.ts_bucket < 9_900_000) {
            row.buy_notional_usd = 606.0;
            row.buy_volume_btc = 0.0101;
        }
        input.retain(|row| row.ts_bucket < 10_740_000 || row.ts_bucket == 10_740_000);
        let last = input.last_mut().unwrap();
        last.sell_notional_usd = 100_000_000.0;
        last.sell_volume_btc = last.sell_notional_usd / 60_000.0;
        let evidence = observations(&input, "BTC", 10800000, &config);
        let admitted = evidence.iter().find(|row| row.window_sec == 900).unwrap();
        assert_eq!(admitted.status, "candidate");
        assert_eq!(admitted.attribution, "persistent_buy_pressure_unattributed");
        assert!(candidates(&input, "BTC", 10800000, 0, &Default::default(), &config).is_empty());
    }

    #[test]
    fn unsupported_price_window_is_unavailable_not_flat() {
        let config = ContractWhaleRuntimeConfig::default();
        for valid_seconds in [vec![9_000], vec![8_990, 9_010]] {
            let mut input = rows();
            for row in &mut input {
                if !valid_seconds.contains(&(row.ts_bucket / 1000)) {
                    row.vwap = None;
                }
            }
            let result = candidates(&input, "BTC", 10800000, 0, &Default::default(), &config);
            assert!(result.iter().all(|signal| signal.price_move_pct.is_none()));
        }
    }
}
