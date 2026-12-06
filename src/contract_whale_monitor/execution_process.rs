//! Independent SHADOW observations of anonymous public execution. No grade,
//! notification, account attribution or calibrated probability is produced here.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
    aggregator::{rolling_window_stats_with_config, RollingWindowStatsOptions},
    behavior_process::{build_behavior_processes, BehaviorProcessState, ContractBehaviorProcess},
    config::ContractWhaleRuntimeConfig,
    sustained_flow::{closed_window_end, SustainedFlowEvidence},
    types::{
        ContractFlowBucket, ContractLiquidationBucket, ContractWhaleActiveFlowDirection,
        ContractWhaleLiquidationContext, ContractWhaleMarketContext, ContractWhaleMarketType,
        ContractWhaleMicroVolatility, ContractWhalePriceResponseType, ContractWhaleSignal,
        ContractWhaleStructureInterpretation,
    },
};

pub const EXECUTION_PROCESS_VERSION: &str = "cwm_execution_process_v2";
const SLOT_MS: i64 = 15_000;
const PRICE_RETAIN_MS: i64 = 7_200_000;
const SOURCE_FRESH_MS: i64 = 180_000;

/// Caller must supply only the monitor's BTC composite public mid series. This
/// is an indicative aggregate, never an executable price or event VWAP.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionPricePoint {
    pub ts_ms: i64,
    pub price: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketValidation {
    pub status: String,
    pub current_direction: String,
    pub price_source: String,
    pub validated_at_ms: i64,
    pub latest_price_at_ms: Option<i64>,
    pub valid_until_ms: Option<i64>,
    pub coverage_semantics: String,
    pub path_coverage: f64,
    pub closed_samples: usize,
    pub prior_low_usd: Option<f64>,
    pub prior_high_usd: Option<f64>,
    pub boundary_frozen_at_ms: Option<i64>,
    pub follow_threshold_pct: Option<f64>,
    pub threshold_semantics: String,
    pub breakout_failure_observed: bool,
    #[serde(default)]
    pub source_direction_hypothesis: String,
    #[serde(default)]
    pub prior_range_input_digest: Option<String>,
    #[serde(default)]
    pub adverse_boundary_usd: Option<f64>,
    #[serde(default)]
    pub reentry_boundary_usd: Option<f64>,
    #[serde(default)]
    pub active_invalidation_boundary_usd: Option<f64>,
    #[serde(default)]
    pub breakout_observed: bool,
    pub supporting_evidence: Vec<String>,
    pub contradicting_evidence: Vec<String>,
    pub missing_evidence: Vec<String>,
    pub forecast_semantics: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionProcess {
    #[serde(flatten)]
    pub process: ContractBehaviorProcess,
    pub market_validation: MarketValidation,
}

/// Read-only explanation of the existing detector gates, never a new gate.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceAdmissionDiagnostic {
    pub source_quality: bool,
    pub source_admitted: bool,
    pub price_accepted: bool,
    pub source_qualified: bool,
    pub reasons: Vec<String>,
    pub causal_evidence_key: String,
}

fn passive_supported(row: &ContractWhaleSignal) -> bool {
    row.passive_execution.as_ref()
        .is_some_and(|p| p.supports(row) || p.supports_visible(row) || p.supports_discovery(row))
}

pub fn evaluate_source_admission(row: &ContractWhaleSignal) -> SourceAdmissionDiagnostic {
    use sha2::{Digest, Sha256};
    let mut reasons = Vec::new();
    let source_time_representable = row.ts.checked_add(1).is_some();
    let spot_interval_representable = row
        .spot_confirmation
        .latest_signal_at
        .is_none_or(|ts| row.ts.checked_sub(ts).is_some());
    macro_rules! require {
        ($condition:expr, $reason:literal) => {
            let satisfied = $condition;
            if !satisfied {
                reasons.push($reason.into());
            }
        };
    }
    require!(
        source_time_representable && spot_interval_representable,
        "source_or_spot_timestamp_outside_representable_interval"
    );
    require!(
        (80..=100).contains(&row.data_quality),
        "source_data_quality_outside_80_100"
    );
    require!(
        row.market_type == ContractWhaleMarketType::Perp,
        "source_market_type_not_perp"
    );
    require!(
        row.main_exchange
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("binance"))
            || row
                .active_contract_sources
                .iter()
                .any(|s| s.eq_ignore_ascii_case("binance")),
        "source_binance_participation_missing"
    );
    let evidence = &row.classification_v2.evidence;
    let optional = |r: &str| {
        matches!(
            r,
            "dynamic_multiple_missing"
                | "percentile_insufficient_samples"
                | "single_consistent_oi_source"
        )
    };
    if evidence.evidence_degraded {
        require!(
            !evidence.degradation_reasons.is_empty(),
            "source_degradation_unexplained"
        );
        require!(
            evidence.degradation_reasons.iter().all(|r| optional(r)),
            "source_degradation_required_evidence_failed"
        );
        require!(
            evidence.evidence_reason.as_deref().is_none_or(optional),
            "source_degradation_primary_reason_disallowed"
        );
    }
    require!(
        row.spot_confirmation.status != "divergent",
        "source_spot_contract_divergence"
    );
    require!(
        row.liquidation_long_btc + row.liquidation_short_btc < row.total_volume_btc * 0.25
            || forced(row),
        "forced_flow_share_requires_valid_aligned_direct_liquidations"
    );
    let passive = passive_supported(row);
    if !passive {
        if let Some(e) = &row.sustained_flow {
            let expected = if row.window_sec == 60 {
                6
            } else {
                row.window_sec as usize / 60
            };
            require!(
                matches!(row.window_sec, 60 | 300 | 900 | 3600),
                "sustained_window_not_supported"
            );
            require!(
                row.ts
                    .checked_add(1)
                    .is_some_and(|ts| ts.rem_euclid(60_000) == 0),
                "sustained_window_not_closed_minute"
            );
            require!(
                e.version == super::sustained_flow::VERSION,
                "sustained_version_mismatch"
            );
            require!(e.status == "candidate", "sustained_status_not_candidate");
            require!(e.window_sec == row.window_sec, "sustained_window_mismatch");
            require!(
                e.attribution
                    == if row.net_volume_btc > 0.0 {
                        "persistent_buy_pressure_unattributed"
                    } else {
                        "persistent_sell_pressure_unattributed"
                    },
                "sustained_attribution_not_aligned_with_source_net"
            );
            require!(
                expected > 0 && e.expected_bins == expected,
                "sustained_expected_bins_mismatch"
            );
            require!(
                e.observed_bins >= 3 && e.observed_bins <= expected,
                "sustained_observed_bins_outside_required_bounds"
            );
            require!(
                expected > 0 && e.observed_bins as f64 / expected as f64 >= 0.9,
                "sustained_observed_bin_fraction_below_0_90"
            );
            require!(
                e.coverage.is_finite() && (0.9..=1.0).contains(&e.coverage),
                "sustained_coverage_below_0_90_or_invalid"
            );
            require!(
                e.aligned_bin_fraction.is_finite() && (0.8..=1.0).contains(&e.aligned_bin_fraction),
                "sustained_aligned_bin_fraction_below_0_80_or_invalid"
            );
            require!(
                e.net_participation.is_finite() && (0.0..=1.0).contains(&e.net_participation),
                "sustained_net_participation_invalid"
            );
            require!(
                row.total_volume_btc > 0.0
                    && row.net_volume_btc.abs() <= row.total_volume_btc
                    && (row.net_volume_btc.abs() / row.total_volume_btc - e.net_participation)
                        .abs()
                        <= 0.005,
                "sustained_net_participation_not_reconciled_with_source"
            );
            if e.admission_reason == "direct_sampled_forced_flow" {
                require!(
                    e.baseline_bins == 0,
                    "direct_forced_carrier_baseline_must_be_zero"
                );
                require!(
                    forced(row),
                    "direct_forced_carrier_liquidation_evidence_invalid"
                );
            } else {
                require!(e.baseline_bins >= 60, "sustained_baseline_bins_below_60");
                require!(
                    e.anomaly_percentile.is_finite()
                        && (0.0..=100.0).contains(&e.anomaly_percentile),
                    "sustained_anomaly_percentile_invalid"
                );
                require!(
                    e.baseline_participation_p95.is_finite()
                        && (0.0..=1.0).contains(&e.baseline_participation_p95),
                    "sustained_baseline_participation_p95_invalid"
                );
                let standard = e.net_participation >= 0.15 && e.anomaly_percentile >= 95.0;
                let slow = row.window_sec >= 900
                    && e.observed_bins >= 15
                    && e.coverage >= 0.95
                    && e.aligned_bin_fraction >= 0.9
                    && e.admission_reason == "low_participation_persistent_excess"
                    && e.net_participation >= 0.03
                    && e.net_participation >= e.baseline_participation_p95 + 0.02
                    && e.anomaly_percentile >= 97.5;
                if !standard && !slow {
                    require!(
                        e.net_participation >= 0.15,
                        "sustained_participation_below_0_15_without_slow_exception"
                    );
                    require!(
                        e.anomaly_percentile >= 95.0,
                        "sustained_percentile_below_95_without_slow_exception"
                    );
                    if e.admission_reason == "low_participation_persistent_excess" {
                        require!(
                            row.window_sec >= 900 && e.observed_bins >= 15,
                            "slow_flow_requires_15_closed_minutes"
                        );
                        require!(
                            e.coverage >= 0.95 && e.aligned_bin_fraction >= 0.9,
                            "slow_flow_coverage_or_alignment_below_threshold"
                        );
                        require!(
                            e.net_participation >= 0.03
                                && e.net_participation >= e.baseline_participation_p95 + 0.02,
                            "slow_flow_participation_or_baseline_excess_below_threshold"
                        );
                        require!(
                            e.anomaly_percentile >= 97.5,
                            "slow_flow_percentile_below_97_5"
                        );
                    }
                }
            }
        } else {
            reasons.push("sustained_flow_missing".into());
        }
    }
    if let Some(movement) = row.price_move_pct.filter(|v| v.is_finite()) {
        if passive {
            let threshold = row.classification_v2.dynamic_thresholds.no_follow_pct;
            require!(
                threshold.is_finite() && threshold > 0.0,
                "passive_no_follow_threshold_missing_or_invalid"
            );
            require!(
                threshold.is_finite()
                    && threshold > 0.0
                    && movement.abs() <= threshold.clamp(0.02, 0.5),
                "passive_event_movement_exceeds_no_follow_threshold"
            );
        } else if let Some(threshold) = follow(row) {
            require!(
                movement * row.net_volume_btc.signum() >= threshold,
                "signed_event_price_below_follow_threshold"
            );
        } else {
            reasons.push("event_follow_threshold_missing_or_invalid".into());
        }
    } else {
        reasons.push("event_price_move_missing_or_nonfinite".into());
    }
    let direct_forced = forced(row)
        && row
            .sustained_flow
            .as_ref()
            .is_some_and(|e| e.admission_reason == "direct_sampled_forced_flow");
    if !passive && !direct_forced {
        let spot = &row.spot_confirmation;
        require!(spot.status == "confirmed", "spot_status_not_confirmed");
        require!(
            spot.confirmation_type == "confirms_contract_direction",
            "spot_confirmation_type_not_directional"
        );
        require!(
            (1..=100).contains(&spot.score),
            "spot_confirmation_score_outside_1_100"
        );
        require!(
            spot.direction
                == if row.net_volume_btc > 0.0 {
                    "buy"
                } else {
                    "sell"
                },
            "spot_direction_not_aligned_with_source_net"
        );
        require!(
            spot.latest_signal_at
                .is_some_and(|ts| ts <= row.ts && row.ts.saturating_sub(ts) <= 60_000),
            "spot_event_timestamp_missing_future_or_older_than_60s"
        );
    }
    SourceAdmissionDiagnostic {
        source_quality: source_quality(row),
        source_admitted: source_time_representable && admitted(row),
        price_accepted: accepted(row),
        source_qualified: source_time_representable
            && spot_interval_representable
            && qualifies(row),
        reasons,
        causal_evidence_key: format!("{:x}", Sha256::digest(causal_fingerprint(row).as_bytes())),
    }
}

fn follow(row: &ContractWhaleSignal) -> Option<f64> {
    let value = row.classification_v2.dynamic_thresholds.follow_pct;
    (value.is_finite() && value > 0.0).then(|| value.clamp(0.02, 0.50))
}

fn source_quality(row: &ContractWhaleSignal) -> bool {
    let e = &row.classification_v2.evidence;
    let optional = |r: &str| {
        matches!(
            r,
            "dynamic_multiple_missing"
                | "percentile_insufficient_samples"
                | "single_consistent_oi_source"
        )
    };
    (80..=100).contains(&row.data_quality)
        && row.market_type == ContractWhaleMarketType::Perp
        && (row
            .main_exchange
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("binance"))
            || row
                .active_contract_sources
                .iter()
                .any(|s| s.eq_ignore_ascii_case("binance")))
        && (!e.evidence_degraded
            || (!e.degradation_reasons.is_empty()
                && e.degradation_reasons.iter().all(|r| optional(r))
                && e.evidence_reason.as_deref().is_none_or(optional)))
        && row.spot_confirmation.status != "divergent"
}

fn forced(row: &ContractWhaleSignal) -> bool {
    let long = row.liquidation_long_btc;
    let short = row.liquidation_short_btc;
    let total = long + short;
    row.classification_v2.evidence.liquidation_status == "live"
        && [long, short, total, row.liquidation_notional_usd]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0)
        && row.liquidation_notional_usd > 0.0
        && total > 0.0
        && row.total_volume_btc > 0.0
        && (0.25..=1.0).contains(&(total / row.total_volume_btc))
        && long.max(short) / total >= 0.8
        && if short > long {
            row.net_volume_btc > 0.0
        } else {
            row.net_volume_btc < 0.0
        }
}

fn admitted(row: &ContractWhaleSignal) -> bool {
    if !source_quality(row) {
        return false;
    }
    if row.liquidation_long_btc + row.liquidation_short_btc >= row.total_volume_btc * 0.25
        && !forced(row)
    {
        return false;
    }
    if passive_supported(row) {
        return true;
    }
    let Some(e) = &row.sustained_flow else {
        return false;
    };
    let expected = if row.window_sec == 60 {
        6
    } else {
        row.window_sec as usize / 60
    };
    let attribution = if row.net_volume_btc > 0.0 {
        "persistent_buy_pressure_unattributed"
    } else {
        "persistent_sell_pressure_unattributed"
    };
    let base = matches!(row.window_sec, 60 | 300 | 900 | 3600)
        && (row.ts + 1).rem_euclid(60_000) == 0
        && e.version == super::sustained_flow::VERSION
        && e.status == "candidate"
        && e.window_sec == row.window_sec
        && e.attribution == attribution
        && e.expected_bins == expected
        && e.observed_bins >= 3
        && e.observed_bins <= expected
        && expected > 0
        && e.observed_bins as f64 / expected as f64 >= 0.9
        && [e.coverage, e.aligned_bin_fraction, e.net_participation]
            .iter()
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
        && e.coverage >= 0.9
        && e.aligned_bin_fraction >= 0.8
        && row.total_volume_btc > 0.0
        && row.net_volume_btc.abs() <= row.total_volume_btc
        && (row.net_volume_btc.abs() / row.total_volume_btc - e.net_participation).abs() <= 0.005;
    if !base {
        return false;
    }
    if e.admission_reason == "direct_sampled_forced_flow" {
        // This carrier intentionally has no historical anomaly baseline. V1
        // requires baseline_bins >=60 and therefore cannot promote it.
        return e.baseline_bins == 0
            && forced(row)
            && row.classification_v2.evidence.liquidation_status == "live";
    }
    let standard = e.net_participation >= 0.15 && e.anomaly_percentile >= 95.0;
    let slow = row.window_sec >= 900
        && e.observed_bins >= 15
        && e.coverage >= 0.95
        && e.aligned_bin_fraction >= 0.9
        && e.admission_reason == "low_participation_persistent_excess"
        && e.net_participation >= 0.03
        && e.net_participation >= e.baseline_participation_p95 + 0.02
        && e.anomaly_percentile >= 97.5;
    e.baseline_bins >= 60
        && e.anomaly_percentile.is_finite()
        && (0.0..=100.0).contains(&e.anomaly_percentile)
        && e.baseline_participation_p95.is_finite()
        && (0.0..=1.0).contains(&e.baseline_participation_p95)
        && (standard || slow)
}

fn accepted(row: &ContractWhaleSignal) -> bool {
    let Some(movement) = row.price_move_pct.filter(|v| v.is_finite()) else {
        return false;
    };
    if passive_supported(row) {
        let limit = row.classification_v2.dynamic_thresholds.no_follow_pct;
        return limit.is_finite() && limit > 0.0 && movement.abs() <= limit.clamp(0.02, 0.5);
    }
    follow(row).is_some_and(|t| movement * row.net_volume_btc.signum() >= t)
}

fn qualifies(row: &ContractWhaleSignal) -> bool {
    if !admitted(row) || !accepted(row) {
        return false;
    }
    if passive_supported(row) {
        return true;
    }
    if forced(row)
        && row
            .sustained_flow
            .as_ref()
            .is_some_and(|e| e.admission_reason == "direct_sampled_forced_flow")
    {
        return true;
    }
    let spot = &row.spot_confirmation;
    spot.status == "confirmed"
        && spot.confirmation_type == "confirms_contract_direction"
        && (1..=100).contains(&spot.score)
        && spot.direction
            == if row.net_volume_btc > 0.0 {
                "buy"
            } else {
                "sell"
            }
        && spot
            .latest_signal_at
            .is_some_and(|ts| ts <= row.ts && row.ts - ts <= 60_000)
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

pub(crate) fn causal_fingerprint(row: &ContractWhaleSignal) -> String {
    // Match the legacy immutable evidence boundary, plus V2's directly used
    // liquidation notional. Current prices, grades, delivery, forecasts and
    // evaluated outcomes are mutable decorations and cannot change identity.
    format!(
        "{:?}",
        (
            (
                row.ts,
                row.window_sec,
                row.total_volume_btc,
                row.net_volume_btc,
                row.total_notional_usd,
                row.order_price_usd,
                row.price_move_pct,
                row.price_response_type,
                row.data_quality,
                row.market_type,
                row.execution_enabled
            ),
            (
                &row.sustained_flow,
                &row.passive_execution,
                &row.classification_v2,
                &row.spot_confirmation,
                &row.main_exchange,
                &row.active_contract_sources
            ),
            (
                row.signal_type,
                row.direction,
                row.liquidation_long_btc,
                row.liquidation_short_btc,
                row.liquidation_notional_usd
            )
        )
    )
}

/// Identity of the actual frozen-range price operands, not a new validation rule.
pub(crate) fn prior_price_input_digest(points:impl IntoIterator<Item=(i64,f64)>)->String {
 use sha2::{Digest,Sha256};let mut hash=Sha256::new();
 for (at,price) in points {hash.update(at.to_le_bytes());hash.update(price.to_bits().to_le_bytes());}
 format!("{:x}",hash.finalize())
}

fn market_validation(
    p: &ContractBehaviorProcess,
    prices: &[ExecutionPricePoint],
    threshold: Option<f64>,
    now: i64,
) -> MarketValidation {
    let mut v = MarketValidation {
        status: "unknown".into(),
        current_direction: "unknown".into(),
        price_source: "monitor_btc_composite_mid".into(),
        validated_at_ms: now,
        latest_price_at_ms: prices.last().map(|p| p.ts_ms),
        valid_until_ms: prices.last().map(|p| p.ts_ms.saturating_add(30_000)),
        coverage_semantics: "activity_slot_coverage_not_feed_completeness".into(),
        path_coverage: 0.0,
        closed_samples: 0,
        prior_low_usd: None,
        prior_high_usd: None,
        boundary_frozen_at_ms: None,
        follow_threshold_pct: threshold,
        threshold_semantics:
            "declared_dynamic_follow_pct_clamped_0_02_to_0_50_heuristic_not_probability".into(),
        breakout_failure_observed: false,
        source_direction_hypothesis:p.direction_bias.clone(),prior_range_input_digest:None,
        adverse_boundary_usd:None,reentry_boundary_usd:None,active_invalidation_boundary_usd:None,breakout_observed:false,
        supporting_evidence: vec![],
        contradicting_evidence: vec![],
        missing_evidence: vec![],
        forecast_semantics: "shadow_unvalidated_no_calibrated_probability".into(),
    };
    if p.missing_evidence
        .iter()
        .any(|e| e == "original_execution_anchor_not_loaded")
    {
        v.missing_evidence
            .push("original_execution_anchor_not_loaded".into());
        return v;
    }
    if p.symbol != "BTC" {
        v.missing_evidence
            .push("btc_composite_cannot_validate_other_symbols".into());
        return v;
    }
    let start = p.started_at_ms;
    let end = now.div_euclid(SLOT_MS) * SLOT_MS;
    let prior = start.saturating_sub(60_000);
    if prices.is_empty()
        || prices
            .iter()
            .any(|x| x.ts_ms <= 0 || x.ts_ms > now || !x.price.is_finite() || x.price <= 0.0)
        || prices.windows(2).any(|w| w[0].ts_ms >= w[1].ts_ms)
    {
        v.missing_evidence
            .push("continuous_price_missing_invalid_future_unsorted_or_duplicate".into());
        return v;
    }
    if prior < now.saturating_sub(PRICE_RETAIN_MS)
        || prices.last().is_none_or(|x| now - x.ts_ms > 30_000)
        || end <= start
    {
        v.missing_evidence
            .push("continuous_price_stale_or_anchor_outside_two_hour_retention".into());
        return v;
    }
    let relevant = prices
        .iter()
        .filter(|x| x.ts_ms >= prior && x.ts_ms < end)
        .collect::<Vec<_>>();
    let mut slots = BTreeMap::<i64, Vec<f64>>::new();
    for x in &relevant {
        slots
            .entry(x.ts_ms.div_euclid(SLOT_MS) * SLOT_MS)
            .or_default()
            .push(x.price);
    }
    let expected = ((end - prior) / SLOT_MS).max(1) as usize;
    v.closed_samples = slots.values().filter(|x| x.len() >= 2).count();
    v.path_coverage = v.closed_samples as f64 / expected as f64;
    if relevant.first().is_none_or(|x| x.ts_ms > prior + 5_000)
        || relevant.last().is_none_or(|x| x.ts_ms < end - 5_000)
        || relevant
            .windows(2)
            .any(|w| w[1].ts_ms - w[0].ts_ms > SLOT_MS)
        || v.closed_samples != expected
    {
        v.missing_evidence
            .push("continuous_price_partial_closed_slot_path".into());
        return v;
    }
    let medians = slots
        .iter_mut()
        .map(|(ts, values)| (*ts, median(values)))
        .collect::<Vec<_>>();
    let history = medians
        .iter()
        .filter(|(ts, _)| *ts < start)
        .map(|(_, price)| *price)
        .collect::<Vec<_>>();
    if history.len() != 4 {
        v.missing_evidence
            .push("frozen_prior_price_range_unavailable".into());
        return v;
    }
    let low = history.iter().copied().fold(f64::INFINITY, f64::min);
    let high = history.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    v.prior_low_usd = Some(low);
    v.prior_high_usd = Some(high);
    v.boundary_frozen_at_ms = Some(start);
    v.prior_range_input_digest=Some(prior_price_input_digest(relevant.iter().filter(|x|x.ts_ms<start).map(|x|(x.ts_ms,x.price))));
    let Some(threshold) = threshold else {
        v.missing_evidence
            .push("positive_declared_dynamic_follow_threshold".into());
        return v;
    };
    let bullish = p.direction_bias == "bullish";
    if !bullish && p.direction_bias != "bearish" {
        v.missing_evidence
            .push("directional_source_hypothesis".into());
        return v;
    }
    let buffer = threshold / 100.0;
    // Expose the very same operands used below; these fields do not decide state.
    v.adverse_boundary_usd=Some(if bullish {low*(1.0-buffer)}else{high*(1.0+buffer)});
    v.reentry_boundary_usd=Some(if bullish {high*(1.0-buffer)}else{low*(1.0+buffer)});
    let mut broken = false;
    let mut wrong = 0;
    let mut reentry = 0;
    let mut invalidated = false;
    for (_, price) in medians.iter().filter(|(ts, _)| *ts >= start) {
        let breakout = if bullish {
            *price > high * (1.0 + buffer)
        } else {
            *price < low * (1.0 - buffer)
        };
        let inside = if bullish {
            *price < high * (1.0 - buffer)
        } else {
            *price > low * (1.0 + buffer)
        };
        let adverse = if bullish {
            *price < low * (1.0 - buffer)
        } else {
            *price > high * (1.0 + buffer)
        };
        if broken && inside {
            reentry += 1;
        } else {
            reentry = 0;
        }
        if reentry >= 2 {
            v.breakout_failure_observed = true;
        }
        if breakout {
            broken = true;
        }
        wrong = if adverse { wrong + 1 } else { 0 };
        if wrong >= 2 {
            invalidated = true;
        }
    }
    v.breakout_observed=broken;
    v.active_invalidation_boundary_usd=if broken {v.reentry_boundary_usd}else{v.adverse_boundary_usd};
    v.supporting_evidence
        .push("continuous_closed_15s_medians_two_sample_minimum".into());
    v.supporting_evidence
        .push("prior_60s_range_frozen_before_execution".into());
    if invalidated || v.breakout_failure_observed {
        v.status = "invalidated".into();
        v.contradicting_evidence.push(
            if v.breakout_failure_observed {
                "observed_boundary_break_then_two_closed_reentry_samples"
            } else {
                "two_closed_samples_crossed_frozen_adverse_boundary"
            }
            .into(),
        );
    } else {
        let current = medians.last().expect("closed slots").1;
        let reference = if bullish { high } else { low };
        let signed = (current / reference - 1.0) * 100.0 * if bullish { 1.0 } else { -1.0 };
        if signed >= threshold {
            v.status = "accepted".into();
            v.current_direction = p.direction_bias.clone();
            v.supporting_evidence
                .push("current_closed_price_accepts_observed_direction".into());
        } else {
            v.status = "observe".into();
            v.missing_evidence
                .push("current_closed_price_directional_acceptance".into());
        }
    }
    v
}

/// Legacy grouping/deduplication is reused on immutable copies. Only measured
/// signed event movement can derive the V2 moderate-flow classification; no
/// volume, spot, OI, baseline, actor identity or outcome evidence is invented.
pub fn build_execution_processes(
    signals: &[ContractWhaleSignal],
    prices: &[ExecutionPricePoint],
    now_ms: i64,
) -> Vec<ExecutionProcess> {
    build_execution_processes_inner(signals,prices,now_ms,None).unwrap_or_default()
}

pub(crate) fn build_execution_processes_before(signals:&[ContractWhaleSignal],prices:&[ExecutionPricePoint],now_ms:i64,deadline:std::time::Instant)->Option<Vec<ExecutionProcess>> {
    build_execution_processes_inner(signals,prices,now_ms,Some(deadline))
}

/// `rows` retains the original conflict map's (ASCII-uppercase symbol, exact ID)
/// order after filtering. Reuse that order without allocating another index.
fn original_source_from_sorted<'a>(rows:&[&'a ContractWhaleSignal],symbol:&str,id:&str)->Option<&'a ContractWhaleSignal> {
    let at=rows.partition_point(|row| {
        row.symbol.bytes().map(|b|b.to_ascii_uppercase())
            .cmp(symbol.bytes().map(|b|b.to_ascii_uppercase()))
            .then_with(||row.id.as_str().cmp(id)).is_lt()
    });
    // partition_point returns the first equal key, matching the old find().
    rows.get(at).copied().filter(|row|row.id==id&&row.symbol.eq_ignore_ascii_case(symbol))
}

fn build_execution_processes_inner(signals:&[ContractWhaleSignal],prices:&[ExecutionPricePoint],now_ms:i64,deadline:Option<std::time::Instant>)->Option<Vec<ExecutionProcess>> {
    let expired=||deadline.is_some_and(|end|std::time::Instant::now()>=end);
    if expired() {return None}
    // Remove conflicting original snapshots before adaptation can erase their
    // differing classifications. Exact duplicates remain idempotent.
    let mut unique = BTreeMap::<(String, String), (String, Option<&ContractWhaleSignal>)>::new();
    for row in signals {
        if expired() {return None}
        let fingerprint = causal_fingerprint(row);
        unique
            .entry((row.symbol.to_ascii_uppercase(), row.id.clone()))
            .and_modify(|(old, value)| {
                if *old != fingerprint {
                    *value = None;
                }
            })
            .or_insert((fingerprint, Some(row)));
    }
    let originals = unique
        .into_values()
        .filter_map(|(_, row)| row)
        .collect::<Vec<_>>();
    // The same raw minute can also be carried by the old formal producer.
    // Prefer a qualified raw source only for an exact same-venue amount/window
    // alias. Conflicting IDs were removed above, and other flows are retained.
    let alias_key = |row: &ContractWhaleSignal| {
        (matches!(row.symbol.to_ascii_uppercase().as_str(), "BTC" | "ETH")
            && row.market_type == ContractWhaleMarketType::Perp
            && !row.execution_enabled && !row.id.is_empty() && row.id.len() <= 512
            && row.ts > 0 && row.ts < now_ms && row.ts >= now_ms.saturating_sub(14_400_000)
            && (1..=3_600).contains(&row.window_sec)
            && !passive_supported(row) && !forced(row)
            && row.sustained_flow.as_ref()
                .is_some_and(|e| e.admission_reason != "direct_sampled_forced_flow")
            && row.main_exchange.as_deref().is_some_and(|v| v.eq_ignore_ascii_case("binance"))
            && row.active_contract_sources.len() == 1
            && row.active_contract_sources[0].eq_ignore_ascii_case("binance")
            && row.exchanges.iter().all(|v| v.exchange.eq_ignore_ascii_case("binance"))
            && [row.total_volume_btc, row.net_volume_btc, row.total_notional_usd]
                .iter().all(|v| v.is_finite())
            && row.total_volume_btc > 0.0 && row.net_volume_btc != 0.0
            && row.net_volume_btc.abs() <= row.total_volume_btc
            && row.total_notional_usd > 0.0)
            .then(|| (row.symbol.to_ascii_uppercase(), row.ts, row.window_sec,
                row.total_volume_btc.to_bits(), row.net_volume_btc.to_bits(),
                row.total_notional_usd.to_bits()))
    };
    let raw_aliases = originals.iter()
        .filter(|row| !expired() && row.id.starts_with("cwm-raw-sustained:") && qualifies(row))
        .filter_map(|row| alias_key(row)).collect::<std::collections::BTreeSet<_>>();
    let originals = originals.into_iter().filter(|row| {
        !(row.id.starts_with("cwm-process:") && row.sustained_flow.is_some()
            && alias_key(row).is_some_and(|key| raw_aliases.contains(&key)))
    }).collect::<Vec<_>>();
    if expired() {return None}
    let copies = originals
        .iter()
        .map(|row| {
            if expired() {return None}
            let mut copy = (*row).clone();
            let passive = passive_supported(&copy);
            if admitted(&copy) && accepted(&copy) && !passive {
                let buy = copy.net_volume_btc > 0.0;
                copy.classification_v2.flow_direction = if buy {
                    ContractWhaleActiveFlowDirection::BuyDominant
                } else {
                    ContractWhaleActiveFlowDirection::SellDominant
                };
                copy.classification_v2.structure_interpretation = if buy {
                    ContractWhaleStructureInterpretation::ActiveBuyPressure
                } else {
                    ContractWhaleStructureInterpretation::ActiveSellPressure
                };
                copy.price_response_type = if buy {
                    ContractWhalePriceResponseType::TrendFollowUp
                } else {
                    ContractWhalePriceResponseType::TrendFollowDown
                };
            }
            Some(copy)
        })
        .collect::<Option<Vec<_>>>()?;
    let grouped=build_behavior_processes(&copies,now_ms);
    if expired() {return None}
    grouped.into_iter().map(|mut p|{
        if expired() {return None}
        let original=|id:&str|original_source_from_sorted(&originals,&p.symbol,id);
        let latest=original(&p.latest_source_event_id);
        let mut consecutive=0;
        let mut source_count=0;
        let mut previous_qualified_end: Option<i64> = None;
        for w in &mut p.windows {
            let source=original(&w.source_event_id);
            w.source_admitted=source.is_some_and(admitted);
            w.qualified=source.is_some_and(qualifies);
            if w.source_admitted {source_count+=1;}
            // Candidate-list adjacency is not temporal continuity. Missing or
            // ordinary minutes are absent from this list and cannot bridge a run.
            let adjacent = previous_qualified_end.is_some_and(|end| {
                w.start_at_ms >= end && w.start_at_ms.saturating_sub(end) <= 1_000
            });
            consecutive = if w.qualified {
                if adjacent { consecutive + 1 } else { 1 }
            } else { 0 };
            previous_qualified_end = w.qualified.then_some(w.end_at_ms);
        }
        // Greedy non-overlap selection can omit a later overlapping aggregate.
        // A historical run must end at the current source, not lend it support.
        if previous_qualified_end.is_none_or(|end| {
            p.last_observed_at_ms < end || p.last_observed_at_ms.saturating_sub(end) > 1_000
        }) { consecutive = 0; }
        let internal=latest.filter(|r| qualifies(r) && r.window_sec>=900)
            .and_then(|r|r.sustained_flow.as_ref())
            // Aggregate fractions cannot locate a missing/opposed minute. Only
            // complete, uniformly aligned closed bins prove this fallback run.
            .filter(|e|e.observed_bins>=15&&e.observed_bins==e.expected_bins
                &&e.coverage==1.0&&e.aligned_bin_fraction==1.0)
            .map_or(0,|e|e.observed_bins);
        p.independent_windows=source_count;
        p.latest_window_qualified=latest.is_some_and(qualifies);
        p.latest_closed_minute_bins=internal;
        p.state=if !p.latest_window_qualified {if source_count>0 {BehaviorProcessState::Waiting}else{BehaviorProcessState::Observed}}
            else if consecutive>=3 {BehaviorProcessState::Strengthened}
            else if consecutive>=2||internal>=15 {BehaviorProcessState::Confirmed}
            else {BehaviorProcessState::Waiting};
        let threshold=latest.and_then(follow);
        // Erase legacy VWAP invalidation and its sparse-event reference claims.
        p.supporting_evidence.retain(|e|!e.contains("event_time_price_response")&&!e.contains("direct_sampled_liquidation")&&e!="long_window_closed_minutes_confirmed");
        p.contradicting_evidence.retain(|e|!e.contains("event_vwap"));
        p.missing_evidence.retain(|e|!matches!(e.as_str(),"event_owned_execution_reference"|"prior_structure_break_and_reentry_not_observed"|"price_acceptance_or_matched_absorption"|"two_nonoverlapping_supported_windows"));
        if source_count>0 {
            p.missing_evidence.retain(|e| e!="closed_persistent_flow_or_matched_passive_execution");
            if !p.supporting_evidence.iter().any(|e| e=="independent_closed_source_windows") {
                p.supporting_evidence.push("independent_closed_source_windows".into());
            }
        }
        if internal>=15 {p.supporting_evidence.push("long_window_closed_minutes_confirmed".into());}
        if latest.is_some_and(passive_supported) {
            p.supporting_evidence.push("matched_passive_execution_and_replenishment".into());
        }
        if latest.is_some_and(accepted) {p.supporting_evidence.push(
            if latest.is_some_and(passive_supported) {"matched_execution_with_limited_event_price_response"}
            else {"measured_signed_event_price_passes_declared_dynamic_threshold"}.into());}
        else {p.missing_evidence.push("measured_signed_event_price_acceptance".into());}
        if latest.is_some_and(forced) {p.supporting_evidence.push("direct_sampled_forced_flow_not_full_market_liquidations".into());}
        if !p.latest_window_qualified {p.missing_evidence.push("latest_source_price_and_confirmation_criteria".into());}
        if source_count<2&&internal<15 {p.missing_evidence.push("two_nonoverlapping_supported_windows_or_15_closed_minutes".into());}
        if consecutive<2&&internal<15 {p.missing_evidence.push("temporally_adjacent_qualified_source_windows_or_15_closed_minutes".into());}
        let mut validation=market_validation(&p,prices,threshold,now_ms);
        p.invalidation_reference_price_usd=if p.direction_bias=="bullish" {validation.prior_low_usd}else{validation.prior_high_usd};
        p.invalidation_reference_semantics="frozen_prior_60s_public_mid_extrema".into();
        p.invalidation_rule="two_closed_15s_medians_cross_frozen_boundary_with_dynamic_buffer_or_observed_break_and_reentry".into();
        p.confirmation_rule="temporally_adjacent_qualified_source_windows_or_complete_uniform_closed_minutes_with_continuous_public_mid_acceptance_heuristic_not_probability".into();
        match validation.status.as_str() {
            "accepted"=>{},
            "invalidated"=>{p.state=BehaviorProcessState::Invalidated;p.direction_bias="unknown".into();},
            _=>{if matches!(p.state,BehaviorProcessState::Confirmed|BehaviorProcessState::Strengthened) {p.state=BehaviorProcessState::Waiting;}p.direction_bias="unknown".into();},
        }
        if !p.latest_window_qualified {
            p.direction_bias="unknown".into();
            validation.current_direction="unknown".into();
            if validation.status=="accepted" {validation.status="source_unconfirmed".into();}
            validation.missing_evidence.push("latest_qualified_source_confirmation".into());
        }
        if now_ms.saturating_sub(p.last_observed_at_ms)>SOURCE_FRESH_MS {
            p.state=BehaviorProcessState::Expired;p.direction_bias="unknown".into();
            validation.current_direction="unknown".into();validation.status="source_expired".into();
            validation.missing_evidence.push("fresh_process_observation".into());
        }
        if !matches!(p.state,BehaviorProcessState::Confirmed|BehaviorProcessState::Strengthened) {
            p.direction_bias="unknown".into();
            validation.current_direction="unknown".into();
        }
        p.supporting_evidence.extend(validation.supporting_evidence.iter().cloned());
        p.contradicting_evidence.extend(validation.contradicting_evidence.iter().cloned());
        p.missing_evidence.extend(validation.missing_evidence.iter().cloned());
        p.process_id=format!("cwm-execution-v2:{}",p.process_id);
        p.behavior_version=EXECUTION_PROCESS_VERSION.into();
        p.identity_semantics="anonymous_public_flow_not_single_actor_identification".into();
        if expired() {return None}
        Some(ExecutionProcess{process:p,market_validation:validation})
    }).collect::<Option<Vec<_>>>()
}

/// Real sampled liquidation buckets enter through a separate display-only
/// carrier. Activity slot coverage is not exchange feed completeness.
pub fn sampled_forced_candidates(
    buckets: &[ContractFlowBucket],
    liquidations: &[ContractLiquidationBucket],
    symbol: &str,
    at: i64,
    booted: i64,
    context: &ContractWhaleMarketContext,
    config: &ContractWhaleRuntimeConfig,
) -> Vec<ContractWhaleSignal> {
    let end = closed_window_end(at);
    let start = end - 60_000;
    if start < booted || !symbol.eq_ignore_ascii_case("BTC") {
        return vec![];
    }
    let mut flow = BTreeMap::<(i64, String), Option<&ContractFlowBucket>>::new();
    for row in buckets.iter().filter(|r| {
        r.symbol.eq_ignore_ascii_case(symbol)
            && r.ts_bucket >= start
            && r.ts_bucket < end
            && config.exchange_enabled(&r.exchange)
            && r.market_type == ContractWhaleMarketType::Perp
    }) {
        let valid = row.trade_count > 0
            && [
                row.buy_volume_btc,
                row.sell_volume_btc,
                row.buy_notional_usd,
                row.sell_notional_usd,
            ]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0);
        if !valid {
            return vec![];
        }
        flow.entry((row.ts_bucket, row.exchange.to_ascii_lowercase()))
            .and_modify(|old| {
                if old.is_some_and(|old| format!("{old:?}") != format!("{row:?}")) {
                    *old = None;
                }
            })
            .or_insert(Some(row));
    }
    if flow.values().any(Option::is_none) {
        return vec![];
    }
    let selected = flow
        .values()
        .filter_map(|r| *r)
        .cloned()
        .collect::<Vec<_>>();
    let mut seconds = std::collections::BTreeSet::new();
    let mut bins = BTreeMap::<i64, (usize, f64)>::new();
    for r in &selected {
        let bin = bins.entry(r.ts_bucket.div_euclid(10_000)).or_default();
        if seconds.insert(r.ts_bucket) {
            bin.0 += 1;
        }
        bin.1 += r.buy_volume_btc - r.sell_volume_btc;
    }
    let observed = bins.values().filter(|b| b.0 >= 8).count();
    if observed < 6 {
        return vec![];
    }
    let mut liqs = BTreeMap::<(i64, String), Option<&ContractLiquidationBucket>>::new();
    for r in liquidations.iter().filter(|r| {
        r.symbol.eq_ignore_ascii_case(symbol)
            && r.ts_bucket >= start
            && r.ts_bucket < end
            && config.exchange_enabled(&r.exchange)
    }) {
        if !flow.contains_key(&(r.ts_bucket, r.exchange.to_ascii_lowercase())) {
            continue;
        }
        if r.order_count == 0
            || ![r.long_liq_btc, r.short_liq_btc, r.liq_notional_usd]
                .iter()
                .all(|v| v.is_finite() && *v >= 0.0)
        {
            return vec![];
        }
        liqs.entry((r.ts_bucket, r.exchange.to_ascii_lowercase()))
            .and_modify(|old| {
                if old.is_some_and(|old| format!("{old:?}") != format!("{r:?}")) {
                    *old = None;
                }
            })
            .or_insert(Some(r));
    }
    if liqs.values().any(Option::is_none) {
        return vec![];
    }
    let mut liquidation = ContractWhaleLiquidationContext::default();
    for r in liqs.values().filter_map(|r| *r) {
        liquidation.long_liq_btc += r.long_liq_btc;
        liquidation.short_liq_btc += r.short_liq_btc;
        liquidation.liq_notional_usd += r.liq_notional_usd;
    }
    liquidation.total_liq_btc = liquidation.long_liq_btc + liquidation.short_liq_btc;
    let volume = selected
        .iter()
        .map(|r| r.buy_volume_btc + r.sell_volume_btc)
        .sum::<f64>();
    let net = selected
        .iter()
        .map(|r| r.buy_volume_btc - r.sell_volume_btc)
        .sum::<f64>();
    liquidation.liq_to_volume_ratio = Some(liquidation.total_liq_btc / volume);
    if !volume.is_finite()
        || volume <= 0.0
        || !net.is_finite()
        || net == 0.0
        || !(0.25..=1.0).contains(&liquidation.liq_to_volume_ratio.unwrap())
        || liquidation.long_liq_btc.max(liquidation.short_liq_btc) / liquidation.total_liq_btc < 0.8
        || (net > 0.0) != (liquidation.short_liq_btc > liquidation.long_liq_btc)
    {
        return vec![];
    }
    let aligned = bins
        .values()
        .filter(|b| b.0 >= 8 && b.1 * net > 0.0)
        .count() as f64
        / observed as f64;
    if aligned < 0.8 {
        return vec![];
    }
    // Event response uses one venue throughout. Continuous validation later
    // uses the explicitly separate monitor composite public mid source.
    let mut venues = BTreeMap::<&str, f64>::new();
    for r in &selected {
        *venues.entry(&r.exchange).or_default() += r.buy_volume_btc + r.sell_volume_btc;
    }
    let venue = venues
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(v, _)| v);
    let prices = selected
        .iter()
        .filter(|r| Some(r.exchange.as_str()) == venue)
        .filter_map(|r| {
            r.vwap
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| (r.ts_bucket, v))
        })
        .collect::<Vec<_>>();
    let movement = prices
        .first()
        .zip(prices.last())
        .filter(|(a, b)| a.0 <= start + 5_000 && b.0 >= end - 5_000 && a.0 < b.0)
        .map(|(a, b)| (b.1 / a.1 - 1.0) * 100.0);
    let Some(mut stats) = rolling_window_stats_with_config(
        &selected,
        symbol,
        60,
        end - 1,
        RollingWindowStatsOptions {
            price_move_pct: movement,
            dynamic_multiple: None,
            dynamic_baseline_btc: None,
            dynamic_threshold_level: "direct_sampled_forced_flow".into(),
            data_quality: 95,
            config,
        },
    ) else {
        return vec![];
    };
    // Sixty 1s prices provide only 59 returns. Use the actually retained prior
    // minute as well, keeping the configured minimum and a single venue.
    let mut volatility_prices = BTreeMap::<i64, Option<f64>>::new();
    for row in buckets.iter().filter(|r| {
        r.symbol.eq_ignore_ascii_case(symbol)
            && Some(r.exchange.as_str()) == venue
            && r.market_type == ContractWhaleMarketType::Perp
            && r.ts_bucket >= start - 60_000
            && r.ts_bucket < end
    }) {
        let value = row.vwap.filter(|v| v.is_finite() && *v > 0.0);
        volatility_prices
            .entry(row.ts_bucket)
            .and_modify(|old| {
                if *old != value {
                    *old = None;
                }
            })
            .or_insert(value);
    }
    let complete_volatility = volatility_prices.values().all(Option::is_some);
    let volatility_prices = volatility_prices
        .into_iter()
        .filter_map(|(ts, price)| price.map(|price| (ts, price)))
        .collect::<Vec<_>>();
    let returns = volatility_prices
        .windows(2)
        .map(|w| (w[1].1 / w[0].1 - 1.0) * 100.0)
        .collect::<Vec<_>>();
    if complete_volatility
        && returns.len() >= config.classification.micro_volatility_min_samples
        && volatility_prices
            .windows(2)
            .all(|w| w[1].0 - w[0].0 <= 5_000)
    {
        let mean = returns.iter().sum::<f64>() / returns.len() as f64;
        let volatility =
            (returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / returns.len() as f64).sqrt();
        stats.micro_volatility = ContractWhaleMicroVolatility {
            value_pct: Some(volatility),
            sample_count: returns.len(),
            source: "sampled_primary_venue_vwap_return_dispersion".into(),
            stale: false,
        };
    }
    stats.liquidation_context = liquidation;
    stats.market_context = context.clone();
    stats.startup_age_ms = Some(end - booted);
    let Some(mut signal) = super::detector::sustained_candidate_signal(&stats, config) else {
        return vec![];
    };
    signal.sustained_flow = Some(SustainedFlowEvidence {
        version: super::sustained_flow::VERSION.into(),
        window_sec: 60,
        observed_bins: observed,
        expected_bins: 6,
        baseline_bins: 0,
        coverage: observed as f64 / 6.0,
        aligned_bin_fraction: aligned,
        net_participation: net.abs() / volume,
        anomaly_percentile: 0.0,
        status: "candidate".into(),
        attribution: if net > 0.0 {
            "persistent_buy_pressure_unattributed"
        } else {
            "persistent_sell_pressure_unattributed"
        }
        .into(),
        admission_reason: "direct_sampled_forced_flow".into(),
        baseline_participation_p95: 0.0,
        process_id: None,
        process_observations: 0,
    });
    signal.id = format!(
        "cwm-sampled-forced:{}:{}:{}",
        symbol.to_ascii_uppercase(),
        if net > 0.0 { "buy" } else { "sell" },
        end
    );
    signal.event_lifecycle.event_id = signal.id.clone();
    signal.discord_eligible = false;
    signal.discord_would_send = false;
    signal.discord_sent = false;
    signal.discord_reason = "execution_v2_sampled_forced_flow_shadow_only".into();
    vec![signal]
}

#[cfg(test)]
mod deadline_tests {
    use super::*;
    #[test]
    fn sorted_source_lookup_matches_linear_first_match() {
        let base:ContractWhaleSignal=serde_json::from_value(serde_json::json!({
            "id":"same-id","symbol":"BTC","ts":100000,"windowSec":60,
            "signalType":"aggressive_buy","direction":"buy","severity":"high","score":90,
            "totalVolumeBtc":500.0,"netVolumeBtc":200.0,"totalNotionalUsd":40000000.0,
            "dominance":0.7,"priceMovePct":0.1,"mainExchange":"binance","exchanges":[],"dataQuality":95,
            "discordEligible":false,"discordSent":false,"discordReason":"test","finalResult":"test",
            "readOnly":true,"analysisOnly":true,"executionEnabled":false,"flowDirection":"buy_dominant"
        })).unwrap();
        let mut rows=vec![base.clone()];
        for (symbol,id) in [("btc","same-id"),("ETH","same-id"),("BTC","SAME-ID"),("bTc","another"),("ß","same-id")] {
            let mut row=base.clone();row.symbol=symbol.into();row.id=id.into();rows.push(row);
        }
        let mut references=rows.iter().collect::<Vec<_>>();
        // The production cohort retains this ordering from its original
        // conflict-resolution BTreeMap, including after alias filtering.
        references.sort_by(|a,b|a.symbol.to_ascii_uppercase().cmp(&b.symbol.to_ascii_uppercase()).then(a.id.cmp(&b.id)));
        for symbol in ["BTC","btc","bTc","ETH","eth","SOL","ß","SS"] {
            for id in ["same-id","SAME-ID","another","missing",""] {
                let linear=references.iter().find(|row|row.id==id&&row.symbol.eq_ignore_ascii_case(symbol)).copied();
                let indexed=original_source_from_sorted(&references,symbol,id);
                assert_eq!(linear.map(std::ptr::from_ref),indexed.map(std::ptr::from_ref),"{symbol}/{id}");
            }
        }
    }
    #[test]
    fn optional_display_deadline_keeps_original_execution_results() {
        let row:ContractWhaleSignal=serde_json::from_value(serde_json::json!({
            "id":"deadline-owned-source","symbol":"BTC","ts":100000,"windowSec":60,
            "signalType":"aggressive_buy","direction":"buy","severity":"high","score":90,
            "totalVolumeBtc":500.0,"netVolumeBtc":200.0,"totalNotionalUsd":40000000.0,
            "dominance":0.7,"priceMovePct":0.1,"mainExchange":"binance","exchanges":[],"dataQuality":95,
            "discordEligible":false,"discordSent":false,"discordReason":"test","finalResult":"test",
            "readOnly":true,"analysisOnly":true,"executionEnabled":false,"flowDirection":"buy_dominant"
        })).unwrap();
        let source=vec![row];
        let expected=build_execution_processes(&source,&[],100100);
        assert!(!expected.is_empty());
        let measured=build_execution_processes_before(&source,&[],100100,std::time::Instant::now()+std::time::Duration::from_secs(1)).unwrap();
        assert_eq!(serde_json::to_value(expected).unwrap(),serde_json::to_value(measured).unwrap());
        assert!(build_execution_processes_before(&source,&[],100100,std::time::Instant::now()-std::time::Duration::from_millis(1)).is_none());
    }
}
