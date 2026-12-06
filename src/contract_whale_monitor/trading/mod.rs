pub mod bias;
pub mod classifier;
pub mod fine_tune;
pub mod noise_filter;
pub mod scoring;

pub const CONTRACT_WHALE_STRATEGY_STATUS: &str = "experimental";
pub const CONTRACT_WHALE_STRATEGY_PRODUCTION_READY: bool = false;
pub const CONTRACT_WHALE_STRATEGY_GATE_REASON: &str = "walk_forward_validation_pending";

/// Only event-owned V3 assessments that are explicitly confirmed may enter a
/// directional strategy projection.  Detector-time payloads intentionally do
/// not carry this state, so missing state fails closed as no-trade.
pub fn is_v3_strategy_eligible(signal: &ContractWhaleSignal) -> bool {
    signal
        .impact_grade_state
        .as_deref()
        .is_some_and(|state| state.eq_ignore_ascii_case("confirmed"))
        && signal
            .impact_grade_version
            .as_deref()
            .is_some_and(|version| !version.trim().is_empty())
}

use crate::contract_whale_monitor::types::{
    ContractWhaleMarketStructureLite, ContractWhaleNoTradeZone,
    ContractWhaleNoiseSuppressionSummary, ContractWhaleSignal,
    ContractWhaleTradingDecisionResponse, ContractWhaleTradingEntryZone,
    ContractWhaleTradingInvalidation, ContractWhaleTradingSetup,
};
use crate::semantic::{
    contract::{SemanticRiskState, SemanticType},
    decision_sanitizer::{direction_bias_from_trading_direction, sanitize_decision_copy},
    enforcement::risk_state_from_context,
};

use self::{
    bias::derive_market_bias,
    classifier::{classify_direction, setup_type_label, TradingDirection},
    fine_tune::{
        adjusted_trade_score, fine_tune_reject_reason, recalibrated_confidence,
        should_prune_similar_setup,
    },
    noise_filter::{evaluate_tradeability, to_no_trade_zone},
    scoring::{confidence_label, score_signal},
};
use crate::contract_whale_monitor::intelligence::{
    liquidity::derive_liquidity_behaviors, risk::build_risk_context,
};

pub fn build_trading_decision_response(
    symbol: &str,
    items: &[ContractWhaleSignal],
    market_structure_lite: &ContractWhaleMarketStructureLite,
    noise_suppression: ContractWhaleNoiseSuppressionSummary,
    timestamp: i64,
) -> ContractWhaleTradingDecisionResponse {
    let mut top_setups = Vec::new();
    let mut no_trade_zones = Vec::new();

    for signal in items {
        if !is_v3_strategy_eligible(signal) {
            if let Some(zone) = to_no_trade_zone(signal, "impact_grade_not_confirmed") {
                push_unique_no_trade_zone(&mut no_trade_zones, zone);
            }
            continue;
        }
        let base_score = score_signal(signal);
        let liquidity_behavior =
            crate::contract_whale_monitor::intelligence::liquidity::behavior_for_signal(signal);
        let regime_context = regime_context_label(market_structure_lite);
        let score = adjusted_trade_score(signal, base_score, &regime_context, liquidity_behavior);
        if let Some(reason) =
            fine_tune_reject_reason(signal, score, &regime_context, liquidity_behavior)
        {
            if let Some(zone) = to_no_trade_zone(signal, reason) {
                push_unique_no_trade_zone(&mut no_trade_zones, zone);
            }
            continue;
        }
        let filter_result = evaluate_tradeability(signal, score);
        if !filter_result.accepted {
            if let Some(zone) = to_no_trade_zone(signal, &filter_result.reason) {
                push_unique_no_trade_zone(&mut no_trade_zones, zone);
            }
            continue;
        }

        let direction = classify_direction(signal, score);
        if direction == TradingDirection::NoTrade {
            if let Some(zone) = to_no_trade_zone(signal, "price_response_missing") {
                push_unique_no_trade_zone(&mut no_trade_zones, zone);
            }
            continue;
        }

        let confidence = recalibrated_confidence(signal, score, liquidity_behavior);
        top_setups.push(ContractWhaleTradingSetup {
            semantic_type: SemanticType::DecisionSupport,
            risk_state: SemanticRiskState::Low,
            signal_id: signal.id.clone(),
            rank: 0,
            direction_bias: direction_bias_from_trading_direction(direction).to_string(),
            setup_type: setup_type_label(signal.signal_type).to_string(),
            score,
            confidence,
            confidence_label: confidence_label(confidence).to_string(),
            regime_context: regime_context_label(market_structure_lite),
            window_sec: signal.window_sec,
            pressure_zone: build_entry_zone(signal),
            risk_boundary: build_invalidation(signal, direction),
            reasons: build_reasons(signal),
        });
    }

    top_setups.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| right.confidence.cmp(&left.confidence))
            .then_with(|| right.window_sec.cmp(&left.window_sec))
    });
    let mut pruned_setups = Vec::new();
    for setup in top_setups {
        let candidate_signal = items.iter().find(|item| item.id == setup.signal_id);
        let should_prune = pruned_setups
            .iter()
            .any(|kept: &ContractWhaleTradingSetup| {
                let Some(kept_signal) = items.iter().find(|item| item.id == kept.signal_id) else {
                    return false;
                };
                let Some(candidate_signal) = candidate_signal else {
                    return false;
                };
                should_prune_similar_setup(
                    kept_signal,
                    &kept.direction_bias,
                    kept.score,
                    candidate_signal,
                    &setup.direction_bias,
                    setup.score,
                )
            });
        if should_prune {
            continue;
        }
        pruned_setups.push(setup);
        if pruned_setups.len() >= 3 {
            break;
        }
    }
    top_setups = pruned_setups;
    for (index, setup) in top_setups.iter_mut().enumerate() {
        setup.rank = index + 1;
    }

    let risk_context = build_risk_context(items, &derive_liquidity_behaviors(items));
    let risk_state = risk_state_from_context(&risk_context);
    for setup in &mut top_setups {
        setup.risk_state = risk_state;
    }
    if risk_state.suppresses_decision_support() {
        top_setups.clear();
    }
    let mut noise_suppression = noise_suppression;
    noise_suppression.tradeable_setups = top_setups.len();
    for zone in risk_context.no_trade_zones {
        push_unique_no_trade_zone(&mut no_trade_zones, zone);
    }

    let bias = derive_market_bias(&top_setups);
    ContractWhaleTradingDecisionResponse {
        semantic_type: SemanticType::DecisionSupport,
        risk_state,
        symbol: symbol.to_string(),
        timestamp,
        market_bias: bias.market_bias,
        bias_confidence: bias.confidence,
        bias_reason: bias.reason,
        noise_suppression,
        strategy_status: CONTRACT_WHALE_STRATEGY_STATUS.to_string(),
        strategy_production_ready: CONTRACT_WHALE_STRATEGY_PRODUCTION_READY,
        strategy_gate_reason: CONTRACT_WHALE_STRATEGY_GATE_REASON.to_string(),
        top_setups,
        no_trade_zones,
    }
}

fn build_entry_zone(signal: &ContractWhaleSignal) -> ContractWhaleTradingEntryZone {
    let Some(anchor) = reference_price_anchor(signal) else {
        return ContractWhaleTradingEntryZone::default();
    };
    let band_pct = (finite_price_move(signal).unwrap_or(0.18).abs() / 100.0).clamp(0.0010, 0.0035);
    let Some((low_price, high_price)) = estimated_reference_range(anchor, band_pct) else {
        return ContractWhaleTradingEntryZone::default();
    };
    ContractWhaleTradingEntryZone {
        low_price,
        high_price,
        label: format!(
            "估算参考风险带 {:.0} - {:.0}（需确认）",
            low_price, high_price
        ),
    }
}

fn build_invalidation(
    signal: &ContractWhaleSignal,
    direction: TradingDirection,
) -> ContractWhaleTradingInvalidation {
    let Some(anchor) = reference_price_anchor(signal) else {
        return ContractWhaleTradingInvalidation::default();
    };
    let distance_pct =
        ((finite_price_move(signal).unwrap_or(0.20).abs() / 100.0) * 1.35).clamp(0.0025, 0.0080);
    let price_level = match direction {
        TradingDirection::Long => round2(anchor * (1.0 - distance_pct)),
        TradingDirection::Short => round2(anchor * (1.0 + distance_pct)),
        TradingDirection::NoTrade => round2(anchor),
    };
    if !price_level.is_finite() || price_level <= 0.0 {
        return ContractWhaleTradingInvalidation::default();
    }
    let reason = match direction {
        TradingDirection::Long => {
            "下侧估算参考风险边界：按锚定价格及百分比距离估算，需确认，不代表已测量的吸收位。"
        }
        TradingDirection::Short => {
            "上侧估算参考风险边界：按锚定价格及百分比距离估算，需确认，不代表已测量的压制位。"
        }
        TradingDirection::NoTrade => "估算参考价位仅供观察，需确认，不构成结构风险边界。",
    };
    ContractWhaleTradingInvalidation {
        price_level,
        reason: sanitize_decision_copy(reason),
    }
}

fn build_reasons(signal: &ContractWhaleSignal) -> Vec<String> {
    let mut reasons = Vec::new();
    if !signal.merged_from.is_empty() {
        reasons.push("多窗口主力信号对齐".to_string());
    }
    if signal.multi_exchange_confirmed {
        reasons.push("双交易所确认".to_string());
    }
    if signal.dominance >= 0.55 {
        reasons.push(format!("方向占比 {:.1}%", signal.dominance * 100.0));
    }
    if let Some(price_move_pct) = finite_price_move(signal) {
        if price_move_pct.abs() >= 0.10 {
            reasons.push(format!("价格顺势 {:.2}%", price_move_pct));
        }
    }
    if reasons.is_empty() {
        reasons.push("结构分数满足决策辅助观察阈值".to_string());
    }
    reasons
        .into_iter()
        .map(|reason| sanitize_decision_copy(&reason))
        .collect()
}

fn regime_context_label(market_structure_lite: &ContractWhaleMarketStructureLite) -> String {
    if !market_structure_lite.regime_type.trim().is_empty() {
        market_structure_lite.regime_type.clone()
    } else if !market_structure_lite.status.trim().is_empty() {
        market_structure_lite.status.clone()
    } else {
        "unclear".to_string()
    }
}

fn push_unique_no_trade_zone(
    zones: &mut Vec<ContractWhaleNoTradeZone>,
    candidate: ContractWhaleNoTradeZone,
) {
    if zones.iter().any(|zone| {
        zone.reason == candidate.reason
            && (zone.low_price - candidate.low_price).abs() < 0.01
            && (zone.high_price - candidate.high_price).abs() < 0.01
    }) {
        return;
    }
    zones.push(candidate);
    zones.truncate(3);
}

pub(super) fn round2(value: f64) -> f64 {
    if value.abs() > f64::MAX / 100.0 {
        value
    } else {
        (value * 100.0).round() / 100.0
    }
}

pub(super) fn reference_price_anchor(signal: &ContractWhaleSignal) -> Option<f64> {
    signal
        .order_price_usd
        .filter(|price| price.is_finite() && *price > 0.0)
        .or_else(|| {
            signal
                .current_market_price_usd
                .filter(|price| price.is_finite() && *price > 0.0)
        })
}

pub(super) fn finite_price_move(signal: &ContractWhaleSignal) -> Option<f64> {
    signal.price_move_pct.filter(|value| value.is_finite())
}

pub(super) fn estimated_reference_range(anchor: f64, band_pct: f64) -> Option<(f64, f64)> {
    let low = round2(anchor * (1.0 - band_pct));
    let high = round2(anchor * (1.0 + band_pct));
    (low.is_finite() && high.is_finite() && low > 0.0 && high > 0.0).then_some((low, high))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signal() -> ContractWhaleSignal {
        serde_json::from_value(serde_json::json!({
            "id": "reference-band-test", "ts": 1, "symbol": "BTC", "windowSec": 15,
            "signalType": "aggressive_buy", "direction": "buy", "severity": "high",
            "score": 80, "totalVolumeBtc": 1000.0, "netVolumeBtc": 700.0,
            "totalNotionalUsd": 100000000.0, "dominance": 0.7,
            "exchanges": [], "dataQuality": 90, "discordEligible": false,
            "discordSent": false, "discordReason": "read-only-test", "finalResult": "observe",
            "readOnly": true, "analysisOnly": true, "executionEnabled": false,
            "orderPriceUsd": 100.0, "currentMarketPriceUsd": 200.0, "priceMovePct": 0.2
        }))
        .expect("valid read-only reference-band fixture")
    }

    #[test]
    fn reference_bands_are_estimates_requiring_confirmation() {
        let signal = signal();
        let zone = build_entry_zone(&signal);
        assert_eq!((zone.low_price, zone.high_price), (99.8, 100.2));
        assert!(zone.label.contains("估算参考风险带"));
        assert!(zone.label.contains("需确认"));
        for direction in [TradingDirection::Long, TradingDirection::Short] {
            let boundary = build_invalidation(&signal, direction);
            assert!(boundary.reason.contains("估算"));
            assert!(boundary.reason.contains("需确认"));
            assert!(!boundary.reason.contains("吸收参考位"));
            assert!(!boundary.reason.contains("压制结构"));
        }
        assert_eq!(
            build_invalidation(&signal, TradingDirection::Long).price_level,
            99.73
        );
        assert_eq!(
            build_invalidation(&signal, TradingDirection::Short).price_level,
            100.27
        );
    }

    #[test]
    fn invalid_order_anchors_fall_back_to_finite_positive_market_price() {
        for anchor in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -100.0] {
            let mut signal = signal();
            signal.order_price_usd = Some(anchor);
            let zone = build_entry_zone(&signal);
            assert_eq!(
                (zone.low_price, zone.high_price),
                (199.6, 200.4),
                "anchor {anchor}"
            );
            assert_eq!(
                build_invalidation(&signal, TradingDirection::Long).price_level,
                199.46
            );
        }
    }

    #[test]
    fn unavailable_anchors_emit_default_finite_values() {
        for anchor in [
            None,
            Some(f64::NAN),
            Some(f64::INFINITY),
            Some(0.0),
            Some(-1.0),
        ] {
            let mut signal = signal();
            signal.order_price_usd = anchor;
            signal.current_market_price_usd = anchor;
            let zone = build_entry_zone(&signal);
            let boundary = build_invalidation(&signal, TradingDirection::Long);
            assert_eq!((zone.low_price, zone.high_price), (0.0, 0.0));
            assert_eq!(boundary.price_level, 0.0);
        }
    }

    #[test]
    fn nonfinite_price_moves_use_default_estimates_and_never_claim_follow_through() {
        for price_move in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut signal = signal();
            signal.price_move_pct = Some(price_move);
            let zone = build_entry_zone(&signal);
            assert_eq!((zone.low_price, zone.high_price), (99.82, 100.18));
            assert_eq!(
                build_invalidation(&signal, TradingDirection::Long).price_level,
                99.73
            );
            assert!(!build_reasons(&signal)
                .iter()
                .any(|reason| reason.contains("价格顺势")));
        }
    }

    #[test]
    fn overflowed_estimates_are_unavailable_instead_of_nonfinite() {
        let mut signal = signal();
        signal.order_price_usd = Some(f64::MAX);
        let zone = build_entry_zone(&signal);
        assert_eq!((zone.low_price, zone.high_price), (0.0, 0.0));
        assert!(zone.label.is_empty());
        let boundary = build_invalidation(&signal, TradingDirection::Short);
        assert_eq!(boundary.price_level, 0.0);
        assert!(boundary.reason.is_empty());
    }

    #[test]
    fn no_trade_reference_bands_filter_invalid_prices_and_label_estimates() {
        let mut signal = signal();
        signal.order_price_usd = Some(f64::NAN);
        signal.price_move_pct = Some(f64::INFINITY);
        let zone = to_no_trade_zone(&signal, "price_response_missing").expect("finite fallback");
        assert_eq!((zone.low_price, zone.high_price), (199.76, 200.24));
        assert!(zone.range_label.contains("估算参考风险带"));
        assert!(zone.range_label.contains("需确认"));
        signal.current_market_price_usd = Some(-1.0);
        assert!(to_no_trade_zone(&signal, "price_response_missing").is_none());
    }
}
