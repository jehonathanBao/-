//! Causal, bounded public execution processes. Actor identity and future outcomes
//! are deliberately absent. This module cannot submit orders or send messages.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{
    behavior_assessment::{
        build_detection_behavior, ContractWhaleBehaviorHypothesis as Hypothesis,
    },
    types::{ContractWhaleMarketType, ContractWhalePriceResponseType, ContractWhaleSignal},
};

pub const BEHAVIOR_PROCESS_VERSION: &str = "cwm_behavior_process_v1";
pub const BEHAVIOR_PROCESS_SOURCE_SCOPE: &str = "public_perp_flow_with_binance_participation";
const RETAIN_MS: i64 = 14_400_000;
const FRESH_MS: i64 = 180_000;
const MAX_ROWS: usize = 4_096;
const MAX_PROCESS_MS: i64 = 14_400_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BehaviorProcessState {
    Observed,
    Waiting,
    Confirmed,
    Strengthened,
    Reversed,
    Invalidated,
    Expired,
}

impl BehaviorProcessState {
    /// A meaningful process change, not authorization to execute or proof of a
    /// future 500 USDT move. The caller must retain grade/delivery safety gates.
    pub fn is_actionable(self) -> bool {
        matches!(
            self,
            Self::Confirmed | Self::Strengthened | Self::Reversed | Self::Invalidated
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorProcessWindow {
    pub source_event_id: String,
    pub start_at_ms: i64,
    pub end_at_ms: i64,
    pub source_admitted: bool,
    pub qualified: bool,
    pub total_volume_btc: f64,
    pub net_volume_btc: f64,
    pub total_notional_usd: f64,
    pub event_vwap_usd: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractBehaviorProcess {
    pub process_id: String,
    pub symbol: String,
    pub behavior: String,
    pub direction_bias: String,
    pub state: BehaviorProcessState,
    pub observation_count: usize,
    pub independent_windows: usize,
    pub source_event_ids: Vec<String>,
    pub latest_source_event_id: String,
    pub latest_window_start_at_ms: i64,
    pub latest_window_qualified: bool,
    pub latest_closed_minute_bins: usize,
    pub windows: Vec<BehaviorProcessWindow>,
    pub total_volume_btc: f64,
    pub net_volume_btc: f64,
    pub total_notional_usd: f64,
    pub started_at_ms: i64,
    pub last_observed_at_ms: i64,
    pub expires_at_ms: i64,
    pub supporting_evidence: Vec<String>,
    pub contradicting_evidence: Vec<String>,
    pub missing_evidence: Vec<String>,
    pub confirmation_rule: String,
    pub invalidation_reference_price_usd: Option<f64>,
    pub invalidation_reference_semantics: String,
    pub invalidation_rule: String,
    pub behavior_version: String,
    pub source_scope: String,
    pub identity_semantics: String,
    pub read_only: bool,
    pub analysis_only: bool,
    pub execution_enabled: bool,
    pub forecast_shadow_only: bool,
    pub target_horizon_sec: u64,
    pub target_move_usd: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Buy,
    Sell,
    Absorption,
    Suppression,
    LongLiquidation,
    ShortSqueeze,
    Unknown,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::Buy => "persistent_buy_pressure",
            Self::Sell => "persistent_sell_pressure",
            Self::Absorption => "downside_absorption",
            Self::Suppression => "upside_suppression",
            Self::LongLiquidation => "long_liquidation_cascade",
            Self::ShortSqueeze => "short_squeeze",
            Self::Unknown => "unclear_public_flow",
        }
    }
    fn direction(self) -> &'static str {
        match self {
            Self::Buy | Self::Absorption | Self::ShortSqueeze => "bullish",
            Self::Sell | Self::Suppression | Self::LongLiquidation => "bearish",
            Self::Unknown => "unknown",
        }
    }
    fn passive(self) -> bool {
        matches!(self, Self::Absorption | Self::Suppression)
    }
    fn forced(self) -> bool {
        matches!(self, Self::LongLiquidation | Self::ShortSqueeze)
    }
}

fn kind(signal: &ContractWhaleSignal) -> Kind {
    // Detection-time assessment only: never apply_post_event_validation and never
    // consume markouts, forecasts, persisted confidence or outcome fields.
    match build_detection_behavior(signal, None, signal.ts).hypothesis {
        Hypothesis::DownsideAbsorption => Kind::Absorption,
        Hypothesis::UpsideSuppression => Kind::Suppression,
        Hypothesis::LongLiquidationCascade => Kind::LongLiquidation,
        Hypothesis::ShortSqueeze => Kind::ShortSqueeze,
        Hypothesis::InitiativeLongBuild
        | Hypothesis::ShortCovering
        | Hypothesis::ActiveBuyPressure => Kind::Buy,
        Hypothesis::InitiativeShortBuild
        | Hypothesis::LongUnwind
        | Hypothesis::ActiveSellPressure => Kind::Sell,
        Hypothesis::Unclear => Kind::Unknown,
    }
}

fn process_carrier(signal: &ContractWhaleSignal, family: Kind) -> bool {
    signal.sustained_flow.is_some() || (family.passive() && signal.passive_execution.is_some())
}

fn finite_positive(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v > 0.0)
}

fn valid(signal: &ContractWhaleSignal, now_ms: i64) -> bool {
    matches!(signal.symbol.to_ascii_uppercase().as_str(), "BTC" | "ETH")
        && signal.market_type == ContractWhaleMarketType::Perp
        && !signal.id.is_empty()
        && signal.id.len() <= 512
        && signal.ts > 0
        && signal.ts < now_ms
        && signal.ts >= now_ms.saturating_sub(RETAIN_MS)
        && (1..=3_600).contains(&signal.window_sec)
        && signal.total_volume_btc.is_finite()
        && signal.total_volume_btc > 0.0
        && signal.net_volume_btc.is_finite()
        && signal.net_volume_btc.abs() <= signal.total_volume_btc
        && signal.total_notional_usd.is_finite()
        && signal.total_notional_usd > 0.0
        && !signal.execution_enabled
}

fn has_binance(signal: &ContractWhaleSignal) -> bool {
    signal
        .main_exchange
        .as_deref()
        .is_some_and(|v| v.eq_ignore_ascii_case("binance"))
        || signal
            .active_contract_sources
            .iter()
            .any(|v| v.eq_ignore_ascii_case("binance"))
}

fn has_required_source_degradation(signal: &ContractWhaleSignal) -> bool {
    let evidence = &signal.classification_v2.evidence;
    if !evidence.evidence_degraded {
        return false;
    }
    // Legacy size-grading context is independent of this process's own closed
    // flow baseline and event-aligned price/spot or matched passive evidence.
    // A single OI source remains unusable for position attribution/valid_oi.
    // Unknown, mixed, or unexplained degradation still rejects the source.
    let optional_context = |reason: &str| {
        matches!(
            reason,
            "dynamic_multiple_missing"
                | "percentile_insufficient_samples"
                | "single_consistent_oi_source"
        )
    };
    evidence.degradation_reasons.is_empty()
        || !evidence
            .degradation_reasons
            .iter()
            .all(|reason| optional_context(reason))
        || evidence
            .evidence_reason
            .as_deref()
            .is_some_and(|reason| !optional_context(reason))
}

fn source_admitted(signal: &ContractWhaleSignal, family: Kind) -> bool {
    if !has_binance(signal)
        || signal.data_quality < 80
        || signal.data_quality > 100
        || has_required_source_degradation(signal)
    {
        return false;
    }
    if family.passive() {
        return signal
            .passive_execution
            .as_ref()
            .is_some_and(|v| v.supports(signal));
    }
    let Some(flow) = signal.sustained_flow.as_ref() else {
        return false;
    };
    let expected_bins = if signal.window_sec == 60 {
        6
    } else {
        signal.window_sec as usize / 60
    };
    let positive = family.direction() == "bullish";
    let attribution = if positive {
        "persistent_buy_pressure_unattributed"
    } else {
        "persistent_sell_pressure_unattributed"
    };
    let standard = flow.net_participation >= 0.15 && flow.anomaly_percentile >= 95.0;
    let slow = signal.window_sec >= 900
        && flow.observed_bins >= 15
        && flow.admission_reason == "low_participation_persistent_excess"
        && flow.coverage >= 0.95
        && flow.aligned_bin_fraction >= 0.9
        && flow.anomaly_percentile >= 97.5
        && flow.net_participation >= 0.03
        && flow.net_participation >= flow.baseline_participation_p95 + 0.02;
    family != Kind::Unknown
        && matches!(signal.window_sec, 60 | 300 | 900 | 3_600)
        && (signal.ts + 1).rem_euclid(60_000) == 0
        && flow.window_sec == signal.window_sec
        && flow.version == super::sustained_flow::VERSION
        && flow.status == "candidate"
        && flow.attribution == attribution
        && flow.baseline_bins >= 60
        && flow.expected_bins == expected_bins
        && flow.observed_bins >= 3
        && flow.observed_bins <= flow.expected_bins
        && flow.observed_bins as f64 / flow.expected_bins.max(1) as f64 >= 0.9
        && [
            flow.coverage,
            flow.aligned_bin_fraction,
            flow.net_participation,
        ]
        .iter()
        .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
        && flow.anomaly_percentile.is_finite()
        && (0.0..=100.0).contains(&flow.anomaly_percentile)
        && flow.baseline_participation_p95.is_finite()
        && (0.0..=1.0).contains(&flow.baseline_participation_p95)
        && flow.coverage >= 0.9
        && flow.aligned_bin_fraction >= 0.8
        && if positive {
            signal.net_volume_btc > 0.0
        } else {
            signal.net_volume_btc < 0.0
        }
        && signal.net_volume_btc.abs() / signal.total_volume_btc >= if slow { 0.03 } else { 0.15 }
        && (standard || slow)
}

fn aligned_spot(signal: &ContractWhaleSignal, family: Kind) -> bool {
    let spot = &signal.spot_confirmation;
    let direction = if family.direction() == "bullish" {
        "buy"
    } else {
        "sell"
    };
    spot.status == "confirmed"
        && spot.confirmation_type == "confirms_contract_direction"
        && spot.score > 0
        && spot.score <= 100
        && (spot.direction == direction || (!family.passive() && spot.direction.is_empty()))
        && spot
            .latest_signal_at
            .is_some_and(|ts| ts <= signal.ts && signal.ts.saturating_sub(ts) <= 60_000)
}

fn valid_oi(signal: &ContractWhaleSignal) -> bool {
    signal.classification_v2.oi_available
        && !signal.classification_v2.oi_evidence_degraded
        && !signal.classification_v2.oi_source_coverage_changed
        && signal
            .classification_v2
            .oi_delta_pct
            .is_some_and(f64::is_finite)
}

fn price_acceptance(signal: &ContractWhaleSignal, family: Kind) -> bool {
    let Some(movement) = signal.price_move_pct.filter(|v| v.is_finite()) else {
        return false;
    };
    if family.passive() {
        return movement.abs()
            <= signal
                .classification_v2
                .dynamic_thresholds
                .no_follow_pct
                .max(0.05)
            && signal
                .passive_execution
                .as_ref()
                .is_some_and(|v| v.supports(signal));
    }
    matches!(
        (family.direction(), signal.price_response_type),
        ("bullish", ContractWhalePriceResponseType::TrendFollowUp)
            | ("bearish", ContractWhalePriceResponseType::TrendFollowDown)
    ) && if family.direction() == "bullish" {
        movement > 0.0
    } else {
        movement < 0.0
    }
}

fn qualify(signal: &ContractWhaleSignal, family: Kind) -> bool {
    if !source_admitted(signal, family) || !price_acceptance(signal, family) {
        return false;
    }
    if family.passive() {
        return true;
    }
    aligned_spot(signal, family)
        || (family.forced()
            && valid_oi(signal)
            && signal
                .classification_v2
                .oi_delta_pct
                .is_some_and(|v| v < 0.0))
}

fn confirmed_internal_minutes(signal: &ContractWhaleSignal, family: Kind) -> usize {
    if !qualify(signal, family) || signal.window_sec < 900 {
        return 0;
    }
    signal
        .sustained_flow
        .as_ref()
        .filter(|flow| {
            flow.observed_bins >= 15 && flow.coverage >= 0.95 && flow.aligned_bin_fraction >= 0.9
        })
        .map(|flow| flow.observed_bins)
        .unwrap_or(0)
}

fn independent<'a>(rows: &[&'a ContractWhaleSignal]) -> Vec<&'a ContractWhaleSignal> {
    // Earliest finishing, shortest-first at an equal end. Repeated overlapping
    // horizons contribute neither a second confirmation nor additive turnover.
    let mut ordered = rows.to_vec();
    ordered.sort_by(|a, b| (a.ts, a.window_sec, &a.id).cmp(&(b.ts, b.window_sec, &b.id)));
    let mut end = i64::MIN;
    ordered
        .into_iter()
        .filter(|row| {
            let next_end = row.ts + 1;
            let start = next_end.saturating_sub(row.window_sec as i64 * 1_000);
            if start < end {
                false
            } else {
                end = next_end;
                true
            }
        })
        .collect()
}

fn describe(rows: &[&ContractWhaleSignal], family: Kind, now_ms: i64) -> ContractBehaviorProcess {
    let carriers = rows
        .iter()
        .copied()
        .filter(|row| process_carrier(row, family))
        .collect::<Vec<_>>();
    let rows = if carriers.is_empty() {
        rows
    } else {
        carriers.as_slice()
    };
    let first = rows[0];
    let last = rows.last().expect("nonempty process");
    let selected = independent(rows);
    let mut supporting = BTreeSet::new();
    let mut missing = BTreeSet::new();
    let mut contradicting = BTreeSet::new();
    let windows = selected
        .iter()
        .map(|row| BehaviorProcessWindow {
            source_event_id: row.id.clone(),
            start_at_ms: (row.ts + 1).saturating_sub(row.window_sec as i64 * 1_000),
            end_at_ms: row.ts + 1,
            source_admitted: source_admitted(row, family),
            qualified: qualify(row, family),
            total_volume_btc: row.total_volume_btc,
            net_volume_btc: row.net_volume_btc,
            total_notional_usd: row.total_notional_usd,
            event_vwap_usd: finite_positive(row.order_price_usd),
        })
        .collect::<Vec<_>>();
    let source_count = windows.iter().filter(|w| w.source_admitted).count();
    let mut consecutive = 0;
    let mut confirmed_at = None;
    for (window, source) in windows.iter().zip(&selected) {
        consecutive = if window.qualified { consecutive + 1 } else { 0 };
        if (consecutive >= 2 || confirmed_internal_minutes(source, family) >= 15)
            && confirmed_at.is_none()
        {
            confirmed_at = Some(window.end_at_ms);
        }
    }
    if let Some(long_confirmed_at) = rows
        .iter()
        .filter(|row| confirmed_internal_minutes(row, family) >= 15)
        .map(|row| row.ts + 1)
        .min()
    {
        confirmed_at = Some(confirmed_at.map_or(long_confirmed_at, |at| at.min(long_confirmed_at)));
    }
    let latest_closed_minute_bins = confirmed_internal_minutes(last, family);
    let mut state = if consecutive >= 3 {
        BehaviorProcessState::Strengthened
    } else if consecutive >= 2 || latest_closed_minute_bins >= 15 {
        BehaviorProcessState::Confirmed
    } else if source_count > 0 {
        BehaviorProcessState::Waiting
    } else {
        BehaviorProcessState::Observed
    };
    if state.is_actionable() && !qualify(last, family) {
        state = if source_admitted(last, family) {
            BehaviorProcessState::Waiting
        } else {
            BehaviorProcessState::Observed
        };
    }
    let anchor_missing = super::event_lifecycle::validated_process_id(first)
        .and_then(|id| id.rsplit(':').next()?.parse::<i64>().ok())
        .is_some_and(|start| start != first.ts);
    let reference = if anchor_missing {
        missing.insert("original_execution_anchor_not_loaded".to_string());
        None
    } else {
        finite_positive(first.order_price_usd)
    };
    let invalidated = confirmed_at
        .zip(reference)
        .is_some_and(|(confirmed, price)| {
            rows.iter().any(|window| {
                window.ts + 1 > confirmed
                    && (window.ts + 1).saturating_sub(window.window_sec as i64 * 1_000) >= confirmed
                    && source_admitted(window, family)
                    && finite_positive(window.order_price_usd).is_some_and(|v| {
                        if family.direction() == "bullish" {
                            v < price
                        } else if family.direction() == "bearish" {
                            v > price
                        } else {
                            false
                        }
                    })
            })
        });
    if invalidated {
        state = BehaviorProcessState::Invalidated;
        contradicting
            .insert("subsequent_event_vwap_crossed_original_execution_reference".to_string());
    }
    if now_ms.saturating_sub(last.ts + 1) > FRESH_MS {
        state = BehaviorProcessState::Expired;
        missing.insert("fresh_process_observation".to_string());
    }
    if source_count > 0 {
        supporting.insert("independent_closed_source_windows".to_string());
    } else {
        missing.insert("closed_persistent_flow_or_matched_passive_execution".to_string());
    }
    if latest_closed_minute_bins >= 15 {
        supporting.insert("long_window_closed_minutes_confirmed".to_string());
    }
    if source_count < 2 && latest_closed_minute_bins < 15 {
        missing.insert("two_nonoverlapping_supported_windows".to_string());
    }
    if price_acceptance(last, family) {
        supporting.insert("event_time_price_response".to_string());
    } else {
        missing.insert("price_acceptance_or_matched_absorption".to_string());
    }
    if aligned_spot(last, family) {
        supporting.insert("event_aligned_spot_confirmation".to_string());
    } else {
        missing.insert("event_aligned_spot_confirmation".to_string());
    }
    if valid_oi(last) {
        supporting.insert("oi_context_available_not_actor_identity".to_string());
    } else {
        missing.insert("oi_unavailable_position_attribution_unknown".to_string());
    }
    if family.passive() && source_count > 0 {
        supporting.insert("matched_passive_execution_and_replenishment".to_string());
    }
    if family.forced() {
        supporting
            .insert("direct_sampled_liquidation_flow_not_full_market_liquidations".to_string());
    }
    if has_required_source_degradation(last) || !(80..=100).contains(&last.data_quality) {
        contradicting.insert("source_evidence_degraded".to_string());
    }
    if last.spot_confirmation.status == "divergent" {
        contradicting.insert("spot_contract_divergence".to_string());
    }
    if reference.is_none() {
        missing.insert("event_owned_execution_reference".to_string());
    }
    missing.insert("prior_structure_break_and_reentry_not_observed".to_string());
    let mut totals = (0.0, 0.0, 0.0);
    for w in &windows {
        totals.0 += w.total_volume_btc;
        totals.1 += w.net_volume_btc;
        totals.2 += w.total_notional_usd;
    }
    if ![totals.0, totals.1, totals.2].iter().all(|v| v.is_finite()) {
        totals = (0.0, 0.0, 0.0);
        state = BehaviorProcessState::Observed;
        contradicting.insert("aggregate_amount_overflow".to_string());
    }
    let process_id = super::event_lifecycle::validated_process_id(first)
        .map(str::to_string)
        .unwrap_or_else(|| {
            format!(
                "cwm-behavior:{}:{}:{}",
                first.symbol.to_ascii_uppercase(),
                family.key(),
                first.ts + 1
            )
        });
    ContractBehaviorProcess {
        process_id,
        symbol: first.symbol.to_ascii_uppercase(),
        behavior: family.key().into(),
        direction_bias: family.direction().into(),
        state,
        observation_count: rows.len(),
        independent_windows: source_count,
        source_event_ids: rows.iter().map(|row| row.id.clone()).collect(),
        latest_source_event_id: last.id.clone(),
        latest_window_start_at_ms: (last.ts + 1).saturating_sub(last.window_sec as i64 * 1_000),
        latest_window_qualified: qualify(last, family),
        latest_closed_minute_bins,
        windows,
        total_volume_btc: totals.0,
        net_volume_btc: totals.1,
        total_notional_usd: totals.2,
        started_at_ms: (first.ts + 1).saturating_sub(first.window_sec as i64 * 1_000),
        last_observed_at_ms: last.ts + 1,
        expires_at_ms: (last.ts + 1).saturating_add(FRESH_MS),
        supporting_evidence: supporting.into_iter().collect(),
        contradicting_evidence: contradicting.into_iter().collect(),
        missing_evidence: missing.into_iter().collect(),
        confirmation_rule: if latest_closed_minute_bins >= 15 {
            "one_source_window_with_at_least_15_closed_minutes_95pct_coverage_90pct_alignment_and_family_confirmation"
        } else if family.passive() {
            "two_disjoint_matched_execution_replenishment_windows_with_limited_price_response"
        } else if family.forced() {
            "two_disjoint_direct_forced_flow_windows_with_price_and_spot_or_valid_oi_contraction"
        } else {
            "two_disjoint_directional_flow_windows_with_event_time_price_and_spot_confirmation"
        }
        .into(),
        invalidation_reference_price_usd: reference,
        invalidation_reference_semantics: "first_event_vwap_reference_not_support_resistance"
            .into(),
        invalidation_rule:
            "after_confirmation_a_later_independent_event_vwap_crosses_original_execution_reference"
                .into(),
        behavior_version: BEHAVIOR_PROCESS_VERSION.into(),
        source_scope: BEHAVIOR_PROCESS_SOURCE_SCOPE.into(),
        identity_semantics: "anonymous_public_flow_not_single_actor_identification".into(),
        read_only: true,
        analysis_only: true,
        execution_enabled: false,
        forecast_shadow_only: true,
        target_horizon_sec: 900,
        target_move_usd: 500.0,
    }
}

fn causal_fingerprint(signal: &ContractWhaleSignal) -> String {
    format!(
        "{:?}",
        (
            (
                signal.ts,
                signal.window_sec,
                signal.total_volume_btc,
                signal.net_volume_btc,
                signal.total_notional_usd,
                signal.order_price_usd,
                signal.price_move_pct,
                signal.price_response_type,
                signal.data_quality
            ),
            (
                &signal.sustained_flow,
                &signal.passive_execution,
                &signal.classification_v2,
                &signal.spot_confirmation,
                &signal.main_exchange,
                &signal.active_contract_sources
            ),
            (
                signal.signal_type,
                signal.direction,
                signal.liquidation_long_btc,
                signal.liquidation_short_btc
            ),
        )
    )
}

/// Rebuild the current read model from bounded source snapshots, regardless of
/// transport order. No notification is produced by this function.
pub fn build_behavior_processes(
    signals: &[ContractWhaleSignal],
    now_ms: i64,
) -> Vec<ContractBehaviorProcess> {
    let mut unique = BTreeMap::new();
    for signal in signals.iter().filter(|s| valid(s, now_ms)) {
        let key = (signal.symbol.to_ascii_uppercase(), signal.id.clone());
        // Conflicting causal evidence under one immutable id is unusable. Ignore
        // mutable current-price decorations and all post-event outcome fields.
        let fingerprint = causal_fingerprint(signal);
        unique
            .entry(key)
            .and_modify(|old: &mut (String, Option<&ContractWhaleSignal>)| {
                if old.0 != fingerprint {
                    old.1 = None;
                }
            })
            .or_insert((fingerprint, Some(signal)));
    }
    let mut ordered = unique
        .into_values()
        .filter_map(|(_, row)| row)
        .collect::<Vec<_>>();
    ordered.sort_by(|a, b| (a.ts, a.window_sec, &a.id).cmp(&(b.ts, b.window_sec, &b.id)));
    if ordered.len() > MAX_ROWS {
        ordered.drain(..ordered.len() - MAX_ROWS);
    }
    let mut groups: Vec<(Kind, Vec<&ContractWhaleSignal>)> = Vec::new();
    for row in ordered {
        let family = kind(row);
        let compatible = groups.iter_mut().rev().find(|(k, rows)| {
            let first = rows[0];
            let last = rows.last().expect("nonempty");
            *k == family
                && first.symbol.eq_ignore_ascii_case(&row.symbol)
                && row.ts.saturating_sub(last.ts) <= FRESH_MS.max(row.window_sec as i64 * 1_000)
                && row.ts.saturating_sub(first.ts) < MAX_PROCESS_MS
        });
        if let Some((_, rows)) = compatible {
            rows.push(row);
        } else {
            groups.push((family, vec![row]));
        }
    }
    let mut processes = groups
        .iter()
        .map(|(family, rows)| describe(rows, *family, now_ms))
        .collect::<Vec<_>>();
    // Opposed ordinary prints do not mean a reversal. An independently confirmed
    // current opposite process is required, and does not identify the same actor.
    let confirmed_opponents = processes
        .iter()
        .filter(|p| {
            matches!(
                p.state,
                BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened
            )
        })
        .map(|p| {
            (
                p.symbol.clone(),
                p.direction_bias.clone(),
                p.started_at_ms,
                p.last_observed_at_ms,
            )
        })
        .collect::<Vec<_>>();
    for p in &mut processes {
        if matches!(
            p.state,
            BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened
        ) && confirmed_opponents
            .iter()
            .any(|(symbol, bias, start, end)| {
                symbol == &p.symbol
                    && bias != &p.direction_bias
                    && bias != "unknown"
                    && *end > p.last_observed_at_ms
                    && *start >= p.last_observed_at_ms
                    && start.saturating_sub(p.last_observed_at_ms) <= FRESH_MS
            })
        {
            p.state = BehaviorProcessState::Reversed;
            p.contradicting_evidence
                .push("new_independent_opposing_public_pressure_confirmed".into());
        }
    }
    processes.sort_by(|a, b| {
        b.last_observed_at_ms
            .cmp(&a.last_observed_at_ms)
            .then_with(|| a.process_id.cmp(&b.process_id))
    });
    processes
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorProcessTransition {
    pub process: ContractBehaviorProcess,
    pub transition_key: String,
    pub fresh_independent_windows: usize,
}

#[derive(Debug, Clone)]
pub struct BehaviorPhaseMetadata {
    pub alias: String,
    pub process_id: String,
    pub state: BehaviorProcessState,
    pub expires_at_ms: i64,
}

/// A lifecycle may keep its peak representative after a new phase. Select the
/// actual latest persisted source id and its own grade, preserving only the
/// projection's alias/turnover context. No synthetic source identity is created.
pub fn behavior_phase_source(
    projected: &ContractWhaleSignal,
    transition: &BehaviorProcessTransition,
    latest: &ContractWhaleSignal,
) -> Option<ContractWhaleSignal> {
    let expected = &transition.process.latest_source_event_id;
    if latest.id != *expected
        || latest.symbol != "BTC"
        || projected.symbol != "BTC"
        || !transition.process.source_event_ids.contains(&latest.id)
        || (projected.id != *expected && !projected.merged_from.contains(expected))
    {
        return None;
    }
    let mut source = latest.clone();
    let mut aliases = projected
        .merged_from
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    aliases.insert(projected.id.clone());
    aliases.extend(source.merged_from.iter().cloned());
    aliases.remove(&source.id);
    source.merged_from = aliases.into_iter().collect();
    source.event_lifecycle = projected.event_lifecycle.clone();
    Some(source)
}

fn phase_name(state: BehaviorProcessState) -> Option<&'static str> {
    match state {
        BehaviorProcessState::Waiting => Some("waiting"),
        BehaviorProcessState::Confirmed => Some("confirmed"),
        BehaviorProcessState::Strengthened => Some("strengthened"),
        BehaviorProcessState::Reversed => Some("reversed"),
        BehaviorProcessState::Invalidated => Some("invalidated"),
        _ => None,
    }
}

fn valid_process_token(value: &str, source_ts: i64) -> bool {
    let parts = value.split(':').collect::<Vec<_>>();
    let at = match parts.as_slice() {
        ["cwm-process", "BTC", at] => *at,
        ["cwm-behavior", "BTC", family, at]
            if matches!(
                *family,
                "persistent_buy_pressure"
                    | "persistent_sell_pressure"
                    | "downside_absorption"
                    | "upside_suppression"
                    | "long_liquidation_cascade"
                    | "short_squeeze"
            ) =>
        {
            *at
        }
        _ => return false,
    };
    at.parse::<i64>().is_ok_and(|start| {
        start > 0
            && start.to_string() == at
            && start <= source_ts.saturating_add(1)
            && source_ts.saturating_sub(start) <= RETAIN_MS
    })
}

fn phase_digest(process: &str, state: &str) -> String {
    use sha2::{Digest, Sha256};
    format!(
        "{:x}",
        Sha256::digest(format!("{BEHAVIOR_PROCESS_VERSION}:{process}:{state}").as_bytes())
    )
}

/// Internal marker is written only to an outbound clone. Shape/hash bind the
/// phase to a bounded causal process; the marker is not an authentication token.
pub fn behavior_phase_metadata(signal: &ContractWhaleSignal) -> Option<BehaviorPhaseMetadata> {
    if signal.symbol != "BTC"
        || !signal.read_only
        || !signal.analysis_only
        || signal.execution_enabled
        || !signal.final_result.starts_with("[行为过程]")
    {
        return None;
    }
    let marker = signal.final_result.lines().last()?;
    if marker.len() > 768 {
        return None;
    }
    let fields = marker
        .strip_prefix("[behavior-phase|")?
        .strip_suffix(']')?
        .split('|')
        .collect::<Vec<_>>();
    let [version, state, expires, process, digest] = fields.as_slice() else {
        return None;
    };
    if *version != BEHAVIOR_PROCESS_VERSION || !valid_process_token(process, signal.ts) {
        return None;
    }
    let state_value = match *state {
        "waiting" => BehaviorProcessState::Waiting,
        "confirmed" => BehaviorProcessState::Confirmed,
        "strengthened" => BehaviorProcessState::Strengthened,
        "reversed" => BehaviorProcessState::Reversed,
        "invalidated" => BehaviorProcessState::Invalidated,
        _ => return None,
    };
    let expires = expires.parse::<i64>().ok()?;
    if expires <= signal.ts
        || expires.saturating_sub(signal.ts) > RETAIN_MS
        || digest.len() != 64
        || *digest != phase_digest(process, state)
    {
        return None;
    }
    Some(BehaviorPhaseMetadata {
        alias: format!("behavior-phase:{version}:{digest}"),
        process_id: process.to_string(),
        state: state_value,
        expires_at_ms: expires,
    })
}

pub fn behavior_public_text(signal: &ContractWhaleSignal) -> String {
    signal
        .final_result
        .lines()
        .filter(|line| !line.starts_with("[behavior-phase|"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn decorate_behavior_transition(
    signal: &mut ContractWhaleSignal,
    transition: &BehaviorProcessTransition,
    now_ms: i64,
) -> bool {
    let process = &transition.process;
    let Some(state) = phase_name(process.state) else {
        return false;
    };
    if signal.symbol != "BTC"
        || process.symbol != "BTC"
        || process.expires_at_ms < now_ms
        || (process.state == BehaviorProcessState::Waiting
            && (!process.latest_window_qualified
                || transition.fresh_independent_windows == 0
                || !process.contradicting_evidence.is_empty()))
        || !valid_process_token(&process.process_id, signal.ts)
        || !process
            .source_event_ids
            .iter()
            .any(|id| id == &signal.id || signal.merged_from.contains(id))
    {
        return false;
    }
    let family = match process.behavior.as_str() {
        "persistent_buy_pressure" => "持续主动买压",
        "persistent_sell_pressure" => "持续主动卖压",
        "downside_absorption" => "下方承接",
        "upside_suppression" => "上方压制",
        "long_liquidation_cascade" => "采样多头强平卖压",
        "short_squeeze" => "采样空头强平挤压",
        _ => "匿名成交流",
    };
    let original_direction = if process.direction_bias == "bullish" {
        "偏多"
    } else if process.direction_bias == "bearish" {
        "偏空"
    } else {
        "方向未确认"
    };
    let direction = if matches!(
        process.state,
        BehaviorProcessState::Reversed | BehaviorProcessState::Invalidated
    ) {
        format!("历史方向：{original_direction}（当前已撤销）")
    } else {
        original_direction.to_string()
    };
    let phase = match process.state {
        BehaviorProcessState::Waiting => "候选预警（尚未确认）",
        BehaviorProcessState::Confirmed => "已确认",
        BehaviorProcessState::Strengthened => "增强",
        BehaviorProcessState::Reversed => "原方向已反转",
        BehaviorProcessState::Invalidated => "原判断已失效",
        _ => return false,
    };
    let expiry = chrono::DateTime::from_timestamp_millis(process.expires_at_ms)
        .map(|time| {
            time.with_timezone(&chrono::FixedOffset::east_opt(8 * 3_600).expect("UTC+8"))
                .format("%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "未知".into());
    let reference = process
        .invalidation_reference_price_usd
        .map(|price| format!("${price:.1}（首次事件成交均价参考，不代表支撑阻力）"))
        .unwrap_or_else(|| "缺少事件成交均价参考".into());
    let label = |code: &str| match code {
        "independent_closed_source_windows" => "独立闭合成交窗口",
        "event_time_price_response" => "事件时点价格响应",
        "event_aligned_spot_confirmation" => "同期现货方向确认",
        "matched_passive_execution_and_replenishment" => "真实被动承接与补量",
        "long_window_closed_minutes_confirmed" => "长窗分钟持续性达标",
        "oi_context_available_not_actor_identity" => "OI 背景可用",
        "oi_unavailable_position_attribution_unknown" => "缺少 OI，不能归因建仓",
        "original_execution_anchor_not_loaded" => "首次窗口未加载，原始失效参考价未知",
        "prior_structure_break_and_reentry_not_observed" => "尚未验证结构突破或回区间",
        "subsequent_event_vwap_crossed_original_execution_reference" => {
            "后续成交均价穿越原始参考价"
        }
        "new_independent_opposing_public_pressure_confirmed" => "新的独立反向压力已经确认",
        "source_evidence_degraded" => "来源证据降级",
        "spot_contract_divergence" => "现货与合约分歧",
        "direct_sampled_liquidation_flow_not_full_market_liquidations" => "真实采样强平流",
        _ => "其他来源证据仍待核对",
    };
    let evidence = process
        .supporting_evidence
        .iter()
        .take(5)
        .map(|code| label(code))
        .collect::<Vec<_>>()
        .join("、");
    let contradictions = if process.contradicting_evidence.is_empty() {
        "暂无明确反证".into()
    } else {
        process
            .contradicting_evidence
            .iter()
            .take(3)
            .map(|code| label(code))
            .collect::<Vec<_>>()
            .join("、")
    };
    let missing = process
        .missing_evidence
        .iter()
        .take(3)
        .map(|code| label(code))
        .collect::<Vec<_>>()
        .join("、");
    signal.final_result = format!("[行为过程] {direction} · {family} · {phase}\n依据：{evidence}；{} 个非重叠来源窗口。\n失效参考：{reference}\n反证：{contradictions}。缺失：{missing}。有效至 {expiry} UTC+8。\n公开匿名成交流不识别账户，不确认同一主体建仓；该行为的 15 分钟单边 500 美元目标尚未验证。\n[behavior-phase|{BEHAVIOR_PROCESS_VERSION}|{state}|{}|{}|{}]",
        process.independent_windows,
        process.expires_at_ms, process.process_id, phase_digest(&process.process_id, state));
    behavior_phase_metadata(signal).is_some()
}

/// Session-local notification change guard. A caller must bootstrap on restart;
/// absent bootstrap, the first observation only initializes the guard. Persistent
/// delivery/outbox dedupe remains the caller's responsibility.
#[derive(Default)]
pub struct BehaviorProcessTracker {
    initialized_at_ms: Option<i64>,
    rows: BTreeMap<(String, String), ContractWhaleSignal>,
    last_source_at: BTreeMap<String, i64>,
    emitted: BTreeMap<String, i64>,
    pending: BTreeMap<String, BehaviorProcessTransition>,
    conflicts: BTreeMap<(String, String), i64>,
}

impl BehaviorProcessTracker {
    pub fn bootstrap(&mut self, history: &[ContractWhaleSignal], now_ms: i64) {
        self.initialized_at_ms = Some(now_ms);
        self.rows.clear();
        self.last_source_at.clear();
        self.emitted.clear();
        self.pending.clear();
        self.conflicts.clear();
        for row in history.iter().filter(|s| valid(s, now_ms)) {
            let symbol = row.symbol.to_ascii_uppercase();
            self.last_source_at
                .entry(symbol.clone())
                .and_modify(|v| *v = (*v).max(row.ts))
                .or_insert(row.ts);
            self.rows
                .entry((symbol, row.id.clone()))
                .or_insert_with(|| row.clone());
        }
        self.prune(now_ms);
    }

    fn prune(&mut self, now_ms: i64) {
        self.rows
            .retain(|_, row| row.ts >= now_ms.saturating_sub(RETAIN_MS));
        self.emitted
            .retain(|_, at| *at >= now_ms.saturating_sub(RETAIN_MS));
        self.pending
            .retain(|_, value| value.process.expires_at_ms >= now_ms);
        self.conflicts
            .retain(|_, at| *at >= now_ms.saturating_sub(RETAIN_MS));
        if self.rows.len() > MAX_ROWS {
            let mut oldest = self
                .rows
                .iter()
                .map(|(key, row)| (row.ts, key.clone()))
                .collect::<Vec<_>>();
            oldest.sort();
            for (_, key) in oldest.into_iter().take(self.rows.len() - MAX_ROWS) {
                self.rows.remove(&key);
            }
        }
    }

    pub fn initialize_session(&mut self, booted_at_ms: i64) {
        if self.initialized_at_ms.is_none() {
            self.bootstrap(&[], booted_at_ms);
        }
    }

    pub fn acknowledge(&mut self, transition_key: &str, now_ms: i64) {
        if self.pending.remove(transition_key).is_some() {
            self.emitted.insert(transition_key.to_string(), now_ms);
        }
    }

    pub fn has_pending(&self, now_ms: i64) -> bool {
        self.pending
            .values()
            .any(|value| value.process.expires_at_ms >= now_ms)
    }

    pub fn pending_for_signal(
        &self,
        signal: &ContractWhaleSignal,
        now_ms: i64,
    ) -> Option<BehaviorProcessTransition> {
        self.pending
            .values()
            .filter(|value| {
                value.process.symbol.eq_ignore_ascii_case(&signal.symbol)
                    && value.process.expires_at_ms >= now_ms
                    && value
                        .process
                        .source_event_ids
                        .iter()
                        .any(|id| id == &signal.id || signal.merged_from.contains(id))
            })
            .max_by_key(|value| value.process.last_observed_at_ms)
            .cloned()
    }

    /// Advance causal observations without consuming a notification phase. A
    /// phase is acknowledged only after the caller proves a durable outbox row.
    pub fn preview(
        &mut self,
        signal: ContractWhaleSignal,
        now_ms: i64,
    ) -> Option<BehaviorProcessTransition> {
        self.preview_policy(signal, now_ms, false)
    }

    /// Production may opt in to one qualified, unconfirmed candidate per
    /// process. This does not make Waiting actionable or promote its grade.
    pub fn preview_with_candidates(
        &mut self,
        signal: ContractWhaleSignal,
        now_ms: i64,
    ) -> Option<BehaviorProcessTransition> {
        self.preview_policy(signal, now_ms, true)
    }

    fn preview_policy(
        &mut self,
        signal: ContractWhaleSignal,
        now_ms: i64,
        include_candidates: bool,
    ) -> Option<BehaviorProcessTransition> {
        let Some(initialized_at) = self.initialized_at_ms else {
            self.bootstrap(&[signal], now_ms);
            return None;
        };
        let symbol = signal.symbol.to_ascii_uppercase();
        let key = (symbol.clone(), signal.id.clone());
        if !valid(&signal, now_ms) {
            if self.rows.remove(&key).is_some() {
                self.conflicts.insert(key, now_ms);
                self.pending
                    .retain(|_, value| !value.process.source_event_ids.contains(&signal.id));
            }
            return None;
        }
        if self
            .rows
            .get(&key)
            .is_some_and(|old| causal_fingerprint(old) != causal_fingerprint(&signal))
        {
            self.rows.remove(&key);
            self.conflicts.insert(key.clone(), now_ms);
            self.pending
                .retain(|_, value| !value.process.source_event_ids.contains(&signal.id));
        }
        if self.conflicts.contains_key(&key) {
            return None;
        }
        if !process_carrier(&signal, kind(&signal)) {
            self.prune(now_ms);
            return self.pending_for_signal(&signal, now_ms);
        }
        let source = signal.clone();
        if !self.rows.contains_key(&key)
            && !self
                .last_source_at
                .get(&symbol)
                .is_some_and(|ts| signal.ts < *ts)
        {
            self.last_source_at.insert(symbol.clone(), signal.ts);
            self.rows.insert(key, signal);
        }
        self.prune(now_ms);
        let rows = self.rows.values().cloned().collect::<Vec<_>>();
        let processes = build_behavior_processes(&rows, now_ms);
        let eligible_phase = |p: &ContractBehaviorProcess| {
            p.state.is_actionable()
                || (include_candidates
                    && p.symbol == "BTC"
                    && p.state == BehaviorProcessState::Waiting
                    && p.latest_window_qualified
                    && p.behavior != "unclear_public_flow"
                    && p.contradicting_evidence.is_empty())
        };
        self.pending.retain(|_, value| {
            processes.iter().any(|process| {
                process.process_id == value.process.process_id
                    && process.state == value.process.state
                    && eligible_phase(process)
            })
        });
        for process in processes
            .into_iter()
            .filter(|p| p.symbol == symbol && eligible_phase(p))
        {
            let fresh = process
                .windows
                .iter()
                .filter(|w| w.qualified && w.start_at_ms >= initialized_at)
                .count();
            let fresh_long = process.latest_window_qualified
                && process.latest_closed_minute_bins >= 15
                && process.latest_window_start_at_ms >= initialized_at;
            let candidate = process.state == BehaviorProcessState::Waiting;
            // A candidate cannot appear for the first time after this session
            // already delivered a confirmation for the same process.
            if candidate && ["confirmed", "strengthened"].iter().any(|state| {
                self.emitted.contains_key(&format!(
                    "{}:{}:{state}", BEHAVIOR_PROCESS_VERSION, process.process_id
                ))
            }) {
                continue;
            }
            if (candidate && fresh == 0) || (!candidate && fresh < 2 && !fresh_long) {
                continue;
            }
            let state = serde_json::to_value(process.state)
                .ok()?
                .as_str()?
                .to_string();
            let transition_key = format!(
                "{}:{}:{state}",
                BEHAVIOR_PROCESS_VERSION, process.process_id
            );
            if self.emitted.contains_key(&transition_key) {
                continue;
            }
            self.pending
                .retain(|_, value| value.process.process_id != process.process_id);
            let transition = BehaviorProcessTransition {
                process,
                transition_key: transition_key.clone(),
                fresh_independent_windows: if fresh_long { fresh.max(1) } else { fresh },
            };
            self.pending.insert(transition_key, transition);
        }
        self.pending_for_signal(&source, now_ms)
    }

    /// Compatibility helper for callers whose observation itself is the final
    /// accepted operation. Production delivery must use preview + acknowledge.
    pub fn observe(
        &mut self,
        signal: ContractWhaleSignal,
        now_ms: i64,
    ) -> Option<BehaviorProcessTransition> {
        let transition = self.preview(signal, now_ms)?;
        self.acknowledge(&transition.transition_key, now_ms);
        Some(transition)
    }
}
