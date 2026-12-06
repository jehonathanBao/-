use std::collections::BTreeMap;

use crate::contract_whale_monitor::types::{
    ContractWhaleLiquidityBehavior, ContractWhalePriceResponseType, ContractWhaleSignal,
    ContractWhaleSignalType,
};
use crate::semantic::contract::SemanticType;

use super::{estimated_signal_range, strength::score_signal_strength};

pub fn derive_liquidity_behaviors(
    items: &[ContractWhaleSignal],
) -> Vec<ContractWhaleLiquidityBehavior> {
    let mut by_behavior: BTreeMap<String, ContractWhaleLiquidityBehavior> = BTreeMap::new();

    for signal in items {
        let (behavior, label, reason) = classify_liquidity_behavior(signal);
        let strength_score = score_signal_strength(signal);
        let confidence = behavior_confidence(signal, strength_score);
        let (low_price, high_price, range_label) = estimated_signal_range(signal);
        let candidate = ContractWhaleLiquidityBehavior {
            semantic_type: SemanticType::Analysis,
            behavior: behavior.to_string(),
            label: label.to_string(),
            strength_score,
            confidence,
            reason: reason.to_string(),
            range_label,
            low_price,
            high_price,
        };

        match by_behavior.get(&candidate.behavior) {
            Some(existing) if existing.strength_score >= candidate.strength_score => {}
            _ => {
                by_behavior.insert(candidate.behavior.clone(), candidate);
            }
        }
    }

    let mut values = by_behavior.into_values().collect::<Vec<_>>();
    values.sort_by(|left, right| {
        right
            .strength_score
            .cmp(&left.strength_score)
            .then_with(|| right.confidence.cmp(&left.confidence))
    });
    values.truncate(4);
    values
}

pub fn behavior_for_signal(signal: &ContractWhaleSignal) -> &'static str {
    classify_liquidity_behavior(signal).0
}

fn classify_liquidity_behavior(
    signal: &ContractWhaleSignal,
) -> (&'static str, &'static str, &'static str) {
    // Wire keys remain compatible with conservative risk gates and historical
    // clients. They are categories, not proof of breakout, distribution,
    // hidden order blocks or a sweep; labels state only observed evidence.
    if signal.liquidation_suspected || signal.liquidation_ratio.unwrap_or_default() >= 0.10 {
        let observed = signal.classification_v2.evidence.liquidation_status == "live"
            && [
                signal.liquidation_long_btc,
                signal.liquidation_short_btc,
                signal.liquidation_notional_usd,
            ]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0)
            && signal.liquidation_long_btc + signal.liquidation_short_btc > 0.0
            && signal.liquidation_notional_usd > 0.0;
        if observed {
            return (
                "liquidity_sweep",
                "Observed Sampled Forced Flow",
                "仅观察到公开强平样本，不代表全市场清算规模或完整覆盖，也不能据此认定扫单。",
            );
        }
        return (
            "liquidity_sweep",
            "Liquidation Context Unconfirmed",
            "只有清算形态候选，缺少直接强平样本，不能确认清算流或扫单。",
        );
    }
    match (signal.signal_type, signal.price_response_type) {
        (ContractWhaleSignalType::DownsideAbsorption, _)
        | (_, ContractWhalePriceResponseType::DownsideAbsorption) => (
            "absorption",
            "Possible Downside Absorption",
            "按卖压与价格响应推断可能存在承接，仍需后续价格和订单簿确认。",
        ),
        (
            ContractWhaleSignalType::UpsideSuppression,
            ContractWhalePriceResponseType::NoClearResponse,
        )
        | (
            ContractWhaleSignalType::UpsideSuppression,
            ContractWhalePriceResponseType::UpsideResistance,
        ) => (
            "fake_breakout",
            "Observed Upside Suppression",
            "观察到上行压制与价格跟随不足；未观察到结构突破后回落，不能认定假突破。",
        ),
        (ContractWhaleSignalType::AggressiveBuy, ContractWhalePriceResponseType::TrendFollowUp) => {
            (
                "breakout_pressure",
                "Observed Active Buy Pressure",
                "观察到主动买盘与同向价格响应；不能据此确认结构突破或单一账户行为。",
            )
        }
        (
            ContractWhaleSignalType::AggressiveSell,
            ContractWhalePriceResponseType::TrendFollowDown,
        ) => (
            "distribution",
            "Observed Active Sell Pressure",
            "观察到主动卖盘与同向价格走弱，不能据此判断持仓意图或派发行为。",
        ),
        (ContractWhaleSignalType::AggressiveBuy, _)
        | (ContractWhaleSignalType::AggressiveSell, _) => (
            "order_block_behavior",
            "Unattributed Public Flow",
            "公开成交放大但价格响应尚不明确，只记录未归因流量；不能据此识别订单块。",
        ),
        _ => (
            "order_block_behavior",
            "Unattributed Public Flow",
            "当前公开成交方向尚不明确，只记录未归因流量；不识别单一账户或订单块。",
        ),
    }
}

fn behavior_confidence(signal: &ContractWhaleSignal, strength_score: u8) -> u8 {
    (f64::from(strength_score) * 0.55
        + signal.event_quality.quality_score * 25.0
        + if signal.multi_exchange_confirmed {
            10.0
        } else {
            0.0
        })
    .round()
    .clamp(0.0, 100.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    fn signal() -> ContractWhaleSignal {
        serde_json::from_value(serde_json::json!({
            "id":"liquidity-evidence","ts":1_791_234_000_000_i64,"symbol":"BTC","windowSec":60,
            "signalType":"aggressive_buy","direction":"buy","severity":"high","score":90,
            "totalVolumeBtc":100.0,"netVolumeBtc":20.0,"totalNotionalUsd":6_000_000.0,"dominance":0.2,
            "priceMovePct":0.2,"priceResponseType":"trend_follow_up","exchanges":[],"dataQuality":95,
            "discordEligible":false,"discordSent":false,"discordReason":"test","finalResult":"test",
            "readOnly":true,"analysisOnly":true,"executionEnabled":false
        })).unwrap()
    }
    #[test]
    fn passive_execution_liquidity_labels_observe_pressure_without_claiming_structure_or_actor() {
        let mut row = signal();
        assert_eq!(
            classify_liquidity_behavior(&row).1,
            "Observed Active Buy Pressure"
        );
        row.signal_type = ContractWhaleSignalType::AggressiveSell;
        row.price_response_type = ContractWhalePriceResponseType::TrendFollowDown;
        assert_eq!(classify_liquidity_behavior(&row).0, "distribution");
        assert_eq!(
            classify_liquidity_behavior(&row).1,
            "Observed Active Sell Pressure"
        );
        row.signal_type = ContractWhaleSignalType::UpsideSuppression;
        row.price_response_type = ContractWhalePriceResponseType::NoClearResponse;
        assert_eq!(classify_liquidity_behavior(&row).0, "fake_breakout");
        assert_eq!(
            classify_liquidity_behavior(&row).1,
            "Observed Upside Suppression"
        );
        row.signal_type = ContractWhaleSignalType::AggressiveBuy;
        assert_eq!(
            classify_liquidity_behavior(&row).1,
            "Unattributed Public Flow"
        );
    }
    #[test]
    fn passive_execution_liquidation_shape_is_not_reported_as_an_observed_sweep() {
        let mut row = signal();
        row.liquidation_suspected = true;
        let (_, label, reason) = classify_liquidity_behavior(&row);
        assert_eq!(label, "Liquidation Context Unconfirmed");
        assert!(reason.contains("不能确认"));
        row.liquidation_short_btc = 10.0;
        row.liquidation_notional_usd = 600_000.0;
        row.liquidation_ratio = Some(0.1);
        row.classification_v2.evidence.liquidation_status = "live".into();
        assert_eq!(
            classify_liquidity_behavior(&row).1,
            "Observed Sampled Forced Flow"
        );
        assert!(classify_liquidity_behavior(&row).2.contains("不代表全市场"));
    }
}
