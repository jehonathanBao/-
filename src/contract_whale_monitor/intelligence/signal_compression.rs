use std::collections::BTreeSet;

use crate::contract_whale_monitor::{
    intelligence::liquidity::behavior_for_signal,
    trading::{
        classifier::{classify_direction, setup_type_label, TradingDirection},
        estimated_reference_range,
        fine_tune::{
            adjusted_trade_score, fine_tune_reject_reason, recalibrated_confidence,
            should_prune_similar_setup,
        },
        finite_price_move,
        noise_filter::evaluate_tradeability,
        reference_price_anchor, round2,
        scoring::{confidence_label, score_signal},
    },
    types::{
        ContractWhaleMarketStructureLite, ContractWhaleRankedEvent, ContractWhaleSignal,
        ContractWhaleSignalCompressionSummary, ContractWhaleTradeIdea,
        ContractWhaleTradingEntryZone, ContractWhaleTradingInvalidation,
    },
};
use crate::semantic::{
    contract::{SemanticRiskState, SemanticType},
    decision_sanitizer::{direction_bias_from_trading_direction, sanitize_decision_copy},
};

pub fn build_trade_ideas(
    items: &[ContractWhaleSignal],
    ranked_events: &[ContractWhaleRankedEvent],
    market_structure_lite: &ContractWhaleMarketStructureLite,
) -> Vec<ContractWhaleTradeIdea> {
    let mut ideas = Vec::new();
    let mut seen = BTreeSet::new();
    let regime_context = regime_context_label(market_structure_lite);

    for ranked_event in ranked_events {
        let Some(signal) = items.iter().find(|item| item.id == ranked_event.signal_id) else {
            continue;
        };
        if !crate::contract_whale_monitor::trading::is_v3_strategy_eligible(signal) {
            continue;
        }
        let liquidity_behavior = behavior_for_signal(signal);
        let score = adjusted_trade_score(
            signal,
            score_signal(signal),
            &regime_context,
            liquidity_behavior,
        );
        if fine_tune_reject_reason(signal, score, &regime_context, liquidity_behavior).is_some() {
            continue;
        }
        let filter_result = evaluate_tradeability(signal, score);
        if !filter_result.accepted {
            continue;
        }
        let direction = classify_direction(signal, score);
        let direction_bias = direction_bias_from_trading_direction(direction);
        if direction == TradingDirection::NoTrade {
            continue;
        }
        let setup_family = setup_type_label(signal.signal_type);
        let dedup_key = format!("{setup_family}:{direction_bias}");
        if !seen.insert(dedup_key) {
            continue;
        }
        let confidence = recalibrated_confidence(signal, score, liquidity_behavior);
        let candidate = ContractWhaleTradeIdea {
            semantic_type: SemanticType::DecisionSupport,
            risk_state: SemanticRiskState::Low,
            signal_id: signal.id.clone(),
            rank: 0,
            setup_type: setup_family.to_string(),
            direction_bias: direction_bias.to_string(),
            score,
            confidence,
            confidence_label: confidence_label(confidence).to_string(),
            pressure_zone: build_entry_zone(signal),
            risk_boundary: build_invalidation(signal, direction),
            structure_context: sanitize_decision_copy(&ranked_event.rationale),
            regime_context: regime_context.clone(),
            window_sec: signal.window_sec,
        };
        let should_prune = ideas.iter().any(|kept: &ContractWhaleTradeIdea| {
            let Some(kept_signal) = items.iter().find(|item| item.id == kept.signal_id) else {
                return false;
            };
            should_prune_similar_setup(
                kept_signal,
                &kept.direction_bias,
                kept.score,
                signal,
                &candidate.direction_bias,
                candidate.score,
            )
        });
        if should_prune {
            continue;
        }
        ideas.push(candidate);
        if ideas.len() >= 3 {
            break;
        }
    }

    for (index, idea) in ideas.iter_mut().enumerate() {
        idea.rank = index + 1;
    }
    ideas
}

pub fn build_signal_compression_summary(
    candidate_count: usize,
    trade_ideas: &[ContractWhaleTradeIdea],
) -> ContractWhaleSignalCompressionSummary {
    let quality_score = if trade_ideas.is_empty() {
        0
    } else {
        (trade_ideas
            .iter()
            .map(|item| item.confidence as u32)
            .sum::<u32>() as f64
            / trade_ideas.len() as f64)
            .round()
            .clamp(0.0, 100.0) as u8
    };

    ContractWhaleSignalCompressionSummary {
        quality_score,
        top_signal_count: trade_ideas.len(),
        discarded_count: candidate_count.saturating_sub(trade_ideas.len()),
        compression_reason: "cross-window dedup + quality gating + no-trade suppression"
            .to_string(),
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

fn regime_context_label(market_structure_lite: &ContractWhaleMarketStructureLite) -> String {
    if !market_structure_lite.regime_type.trim().is_empty() {
        market_structure_lite.regime_type.clone()
    } else if !market_structure_lite.status.trim().is_empty() {
        market_structure_lite.status.clone()
    } else {
        "unclear".to_string()
    }
}

#[cfg(test)]
mod reference_tests {
    use super::*;

    fn signal() -> ContractWhaleSignal {
        serde_json::from_value(serde_json::json!({
            "id": "intelligence-reference", "ts": 1, "symbol": "BTC", "windowSec": 15,
            "signalType": "aggressive_buy", "direction": "buy", "severity": "high",
            "score": 80, "totalVolumeBtc": 1000.0, "netVolumeBtc": 700.0,
            "totalNotionalUsd": 100000000.0, "dominance": 0.7,
            "exchanges": [], "dataQuality": 90, "discordEligible": false,
            "discordSent": false, "discordReason": "read-only-test", "finalResult": "observe",
            "readOnly": true, "analysisOnly": true, "executionEnabled": false,
            "orderPriceUsd": 100.0, "currentMarketPriceUsd": 200.0, "priceMovePct": 0.2
        }))
        .expect("read-only fixture")
    }

    #[test]
    fn intelligence_estimates_use_finite_fallback_and_honest_labels() {
        let mut signal = signal();
        signal.order_price_usd = Some(f64::NAN);
        signal.price_move_pct = Some(f64::INFINITY);
        let zone = build_entry_zone(&signal);
        assert_eq!((zone.low_price, zone.high_price), (199.64, 200.36));
        assert!(zone.label.contains("估算参考风险带"));
        assert!(zone.label.contains("需确认"));
        let boundary = build_invalidation(&signal, TradingDirection::Long);
        assert!(boundary.price_level.is_finite() && boundary.price_level > 0.0);
        assert!(boundary.reason.contains("估算") && boundary.reason.contains("需确认"));
        signal.current_market_price_usd = Some(f64::INFINITY);
        assert!(build_entry_zone(&signal).label.is_empty());
        assert!(build_invalidation(&signal, TradingDirection::Long)
            .reason
            .is_empty());
        signal.order_price_usd = Some(f64::MAX);
        assert!(build_entry_zone(&signal).label.is_empty());
    }
}
