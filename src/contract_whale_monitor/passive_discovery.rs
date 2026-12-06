//! Independent anonymous replenishment carriers from measured visible executions.
//! Never writes formal signals or invokes notification/execution admission.
use std::collections::BTreeMap;

use super::{
    aggregator::{rolling_window_stats_with_config, RollingWindowStatsOptions},
    config::ContractWhaleRuntimeConfig,
    passive_execution::PassiveExecutionEvidence,
    sustained_flow::closed_window_end,
    types::{
        ContractFlowBucket, ContractWhaleMarketContext, ContractWhaleMarketType,
        ContractWhaleSignal, ContractWhaleSourceRole,
    },
};

fn valid_bucket(row: &ContractFlowBucket) -> bool {
    let volume = row.buy_volume_btc + row.sell_volume_btc;
    let notional = row.buy_notional_usd + row.sell_notional_usd;
    row.trade_count > 0
        && row.ts_bucket.rem_euclid(1_000) == 0
        && row
            .product_id
            .as_deref()
            .is_none_or(|id| id.eq_ignore_ascii_case("BTCUSDT"))
        && [
            row.buy_volume_btc,
            row.sell_volume_btc,
            row.buy_notional_usd,
            row.sell_notional_usd,
        ]
        .iter()
        .all(|v| v.is_finite() && *v >= 0.0)
        && volume.is_finite()
        && volume > 0.0
        && notional.is_finite()
        && notional > 0.0
        && row.max_single_trade_btc.is_finite()
        && (0.0..=volume).contains(&row.max_single_trade_btc)
        && row.vwap.is_none_or(|price| {
            price.is_finite()
                && price > 0.0
                && (volume * price - notional).abs() <= 0.01_f64.max(notional * 0.000_001)
        })
}

pub fn sampled_passive_candidates(
    buckets: &[ContractFlowBucket],
    symbol: &str,
    at: i64,
    booted: i64,
    context: &ContractWhaleMarketContext,
    config: &ContractWhaleRuntimeConfig,
    evidence: &[PassiveExecutionEvidence],
) -> Vec<ContractWhaleSignal> {
    if !symbol.eq_ignore_ascii_case("BTC")
        || !config.symbol_enabled("BTC")
        || at <= 0
        || booted < 0
        || booted > at
        || !config.market_enabled("binance", ContractWhaleMarketType::Perp)
        || config.exchanges.binance.perp.role != ContractWhaleSourceRole::Primary
    {
        return Vec::new();
    }
    let end = closed_window_end(at);
    let mut unique = BTreeMap::<i64, ContractFlowBucket>::new();
    for row in buckets.iter().filter(|r| {
        r.symbol.eq_ignore_ascii_case("BTC")
            && r.exchange.eq_ignore_ascii_case("binance")
            && r.market_type == ContractWhaleMarketType::Perp
            && r.source_role == ContractWhaleSourceRole::Primary
            && r.ts_bucket >= end.saturating_sub(3 * 3_600_000)
            && r.ts_bucket < end
    }) {
        if !valid_bucket(row) {
            return Vec::new();
        }
        let mut normalized = row.clone();
        normalized.exchange = "binance".into();
        normalized.symbol = "BTC".into();
        normalized.product_id = row.product_id.as_ref().map(|_| "BTCUSDT".into());
        if let Some(previous) = unique.get(&row.ts_bucket) {
            if serde_json::to_value(previous).ok() != serde_json::to_value(&normalized).ok() {
                return Vec::new();
            }
        } else {
            unique.insert(row.ts_bucket, normalized);
        }
    }
    let history: Vec<_> = unique.into_values().collect();
    let mut selected = BTreeMap::<String, (bool, ContractWhaleSignal)>::new();
    // Conflicting measurements for one identity are unknown, never last-writer wins.
    let mut measurements = BTreeMap::<(String, u64), Option<&PassiveExecutionEvidence>>::new();
    for e in evidence
        .iter()
        .filter(|e| matches!(e.window_sec, 60 | 300) && e.assessed_at_ms == end - 1)
    {
        let slot = measurements
            .entry((e.side.clone(), e.window_sec))
            .or_insert(Some(e));
        if slot.is_some_and(|old| serde_json::to_value(old).ok() != serde_json::to_value(e).ok()) {
            *slot = None;
        }
    }
    for e in measurements.into_values().flatten() {
        let start = end - e.window_sec as i64 * 1_000;
        if start < booted {
            continue;
        }
        let rows: Vec<_> = history.iter().filter(|r| r.ts_bucket >= start).collect();
        let coverage = rows.len() as f64 / e.window_sec as f64;
        if coverage < 0.9 {
            continue;
        }
        let prices: Vec<_> = rows
            .iter()
            .filter_map(|r| r.vwap.map(|p| (r.ts_bucket, p)))
            .collect();
        let price_move = prices
            .first()
            .zip(prices.last())
            .filter(|(a, b)| a.0 < b.0 && a.0 <= start + 5_000 && b.0 >= end - 5_000)
            .map(|(a, b)| (b.1 / a.1 - 1.0) * 100.0)
            .filter(|v| v.is_finite());
        let Some(mut stats) = rolling_window_stats_with_config(
            &history,
            "BTC",
            e.window_sec,
            end - 1,
            RollingWindowStatsOptions {
                price_move_pct: price_move,
                dynamic_multiple: None,
                dynamic_baseline_btc: None,
                dynamic_threshold_level: "sampled_passive_replenishment_candidate".into(),
                // This is an integer heuristic score, not measured coverage.
                // Nearest representation preserves normal book-phase fractions;
                // all exact physical coverage and final source gates still apply.
                data_quality: (coverage.min(e.coverage) * 95.0).round() as u8,
                config,
            },
        ) else {
            continue;
        };
        if [
            stats.total_volume_btc,
            stats.net_volume_btc,
            stats.total_notional_usd,
        ]
        .iter()
        .any(|v| !v.is_finite())
        {
            continue;
        }
        stats.market_context = context.clone();
        stats.startup_age_ms = Some(end - booted);
        let Some(mut signal) = super::detector::passive_candidate_signal(&stats, config, &e.side)
        else {
            continue;
        };
        // The shared legacy factory rounds presentation fields. These independent
        // evidence carriers retain the actual sampled quantities for reconciliation.
        signal.total_volume_btc = stats.total_volume_btc;
        signal.total_volume = stats.total_volume_btc;
        signal.net_volume_btc = stats.net_volume_btc;
        signal.net_volume = stats.net_volume_btc;
        signal.total_notional_usd = stats.total_notional_usd;
        signal.dominance = stats.dominance;
        signal.passive_execution = Some(e.clone());
        // Compare only horizons eligible for the unchanged V2 source-quality
        // gate. A longer physically measured but low-quality horizon must not
        // hide an eligible shorter one. All measurements remain diagnostic input.
        if signal.data_quality < 80 || !e.supports_discovery(&signal) {
            continue;
        }
        signal = super::event_lifecycle::apply_contract_whale_event_lifecycle(
            vec![signal],
            super::event_lifecycle::ContractWhaleLifecycleClock::Live { now_ms: at },
        )
        .pop()
        .expect("one passive candidate");
        signal.id = format!("cwm-raw-passive:BTC:{}:{end}:{}", e.window_sec, e.side);
        signal.event_lifecycle.event_id = signal.id.clone();
        signal.sustained_flow = None;
        signal.discord_eligible = false;
        signal.discord_would_send = false;
        signal.discord_sent = false;
        signal.discord_sent_at = None;
        signal.discord_reason = "raw_passive_discovery_shadow_only".into();
        signal.read_only = true;
        signal.analysis_only = true;
        signal.execution_enabled = false;
        let threshold = signal.classification_v2.dynamic_thresholds.no_follow_pct;
        let qualified_price = threshold.is_finite()
            && threshold > 0.0
            && price_move.is_some_and(|p| p.abs() <= threshold.clamp(0.02, 0.5));
        let replace = selected.get(&e.side).is_none_or(|(qualified, old)| {
            (qualified_price && !qualified)
                || (qualified_price == *qualified && signal.window_sec > old.window_sec)
        });
        if replace {
            selected.insert(e.side.clone(), (qualified_price, signal));
        }
    }
    selected.into_values().map(|(_, signal)| signal).collect()
}
