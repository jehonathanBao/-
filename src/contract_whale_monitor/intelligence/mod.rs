use crate::contract_whale_monitor::types::{
    ContractWhaleIntelligenceResponse, ContractWhaleMarketStructureLite,
    ContractWhaleNoiseSuppressionSummary, ContractWhaleSignal,
};

pub mod liquidity;
pub mod opportunity;
pub mod ranking;
pub mod regime;
pub mod risk;
pub mod signal_compression;
pub mod strength;

use self::{
    liquidity::derive_liquidity_behaviors,
    opportunity::derive_opportunity_map,
    ranking::rank_market_events,
    regime::derive_market_regime,
    risk::build_risk_context,
    signal_compression::{build_signal_compression_summary, build_trade_ideas},
};
use crate::contract_whale_monitor::trading::{
    estimated_reference_range, finite_price_move, reference_price_anchor,
    CONTRACT_WHALE_STRATEGY_GATE_REASON, CONTRACT_WHALE_STRATEGY_PRODUCTION_READY,
    CONTRACT_WHALE_STRATEGY_STATUS,
};
use crate::semantic::{
    enforcement::risk_state_from_context, risk_override::suppress_decision_support_when_risk_high,
};

fn estimated_signal_range(signal: &ContractWhaleSignal) -> (f64, f64, String) {
    let range = reference_price_anchor(signal).and_then(|anchor| {
        let band_pct =
            (finite_price_move(signal).unwrap_or(0.12).abs() / 100.0).clamp(0.0008, 0.0020);
        estimated_reference_range(anchor, band_pct)
    });
    match range {
        Some((low, high)) => (
            low,
            high,
            format!("估算参考风险带 {:.0} - {:.0}（需确认）", low, high),
        ),
        None => (0.0, 0.0, "参考价不可用".to_string()),
    }
}

pub fn build_intelligence_response(
    symbol: &str,
    items: &[ContractWhaleSignal],
    market_structure_lite: &ContractWhaleMarketStructureLite,
    noise_suppression: ContractWhaleNoiseSuppressionSummary,
    timestamp: i64,
) -> ContractWhaleIntelligenceResponse {
    let market_regime = derive_market_regime(items, market_structure_lite);
    let liquidity_behaviors = derive_liquidity_behaviors(items);
    let ranked_events = rank_market_events(items, &market_regime, &liquidity_behaviors);
    let opportunity_map =
        derive_opportunity_map(items, &market_regime, &liquidity_behaviors, &ranked_events);
    let risk_context = build_risk_context(items, &liquidity_behaviors);
    let risk_state = risk_state_from_context(&risk_context);
    let mut trade_ideas = build_trade_ideas(items, &ranked_events, market_structure_lite);
    for idea in &mut trade_ideas {
        idea.risk_state = risk_state;
    }
    suppress_decision_support_when_risk_high(&mut trade_ideas, &risk_context);
    let signal_compression = build_signal_compression_summary(ranked_events.len(), &trade_ideas);

    ContractWhaleIntelligenceResponse {
        symbol: symbol.to_string(),
        timestamp,
        market_regime,
        liquidity_behaviors,
        ranked_events,
        opportunity_map,
        noise_suppression,
        signal_compression,
        trade_ideas,
        risk_context,
        strategy_status: CONTRACT_WHALE_STRATEGY_STATUS.to_string(),
        strategy_production_ready: CONTRACT_WHALE_STRATEGY_PRODUCTION_READY,
        strategy_gate_reason: CONTRACT_WHALE_STRATEGY_GATE_REASON.to_string(),
    }
}

#[cfg(test)]
mod reference_tests {
    use super::*;
    use crate::contract_whale_monitor::types::{
        ContractWhaleRankedEvent, ContractWhaleRegimeSnapshot,
    };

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
    fn liquidity_and_opportunity_ranges_are_finite_estimates_or_unavailable() {
        let mut signal = signal();
        signal.order_price_usd = Some(f64::NAN);
        signal.price_move_pct = Some(f64::INFINITY);
        let events = vec![ContractWhaleRankedEvent {
            signal_id: signal.id.clone(),
            strength_score: 90,
            ..Default::default()
        }];
        for bad_anchor in [None, Some(f64::INFINITY), Some(f64::MAX)] {
            signal.current_market_price_usd = bad_anchor;
            let behaviors = liquidity::derive_liquidity_behaviors(&[signal.clone()]);
            assert_eq!(behaviors.len(), 1);
            let zones = opportunity::derive_opportunity_map(
                &[signal.clone()],
                &ContractWhaleRegimeSnapshot::default(),
                &behaviors,
                &events,
            );
            assert!(!zones.is_empty());
            for (low, high, label) in behaviors
                .iter()
                .map(|b| (b.low_price, b.high_price, &b.range_label))
                .chain(
                    zones
                        .iter()
                        .map(|z| (z.low_price, z.high_price, &z.range_label)),
                )
            {
                assert!(low.is_finite() && high.is_finite());
                if bad_anchor == Some(f64::MAX)
                    || bad_anchor.is_none()
                    || bad_anchor == Some(f64::INFINITY)
                {
                    assert_eq!((low, high), (0.0, 0.0));
                    assert!(label.contains("不可用"));
                }
            }
        }
        signal.current_market_price_usd = Some(200.0);
        let behaviors = liquidity::derive_liquidity_behaviors(&[signal.clone()]);
        assert_eq!(
            (behaviors[0].low_price, behaviors[0].high_price),
            (199.76, 200.24)
        );
        assert!(
            behaviors[0].range_label.contains("估算")
                && behaviors[0].range_label.contains("需确认")
        );
        let zones = opportunity::derive_opportunity_map(
            &[signal],
            &ContractWhaleRegimeSnapshot::default(),
            &behaviors,
            &events,
        );
        assert!(zones
            .iter()
            .all(|zone| zone.range_label.contains("估算") && zone.range_label.contains("需确认")));
    }
}
