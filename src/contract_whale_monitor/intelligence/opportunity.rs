use std::collections::BTreeMap;

use crate::contract_whale_monitor::types::{
    ContractWhaleLiquidityBehavior, ContractWhaleOpportunityZone, ContractWhaleRankedEvent,
    ContractWhaleRegimeSnapshot, ContractWhaleSignal,
};

use super::{
    estimated_signal_range, liquidity::behavior_for_signal, strength::score_signal_strength,
};

pub fn derive_opportunity_map(
    items: &[ContractWhaleSignal],
    regime: &ContractWhaleRegimeSnapshot,
    liquidity_behaviors: &[ContractWhaleLiquidityBehavior],
    ranked_events: &[ContractWhaleRankedEvent],
) -> Vec<ContractWhaleOpportunityZone> {
    let mut zones = BTreeMap::<String, ContractWhaleOpportunityZone>::new();

    for behavior in liquidity_behaviors {
        let zone_type = behavior_zone_type(&behavior.behavior);
        let description = match behavior.behavior.as_str() {
            "absorption" => "信号推断可能存在承接，需观察后续价格和订单簿是否确认。",
            "breakout_pressure" => "观察到主动买盘与同向价格响应，结构突破尚未确认。",
            "fake_breakout" => "观察到上行压制与价格跟随不足，尚未确认结构突破后回落。",
            "liquidity_sweep" => {
                "公开强平样本或待核实的清算背景，不能据此认定扫单或全市场清算规模。"
            }
            "distribution" => "观察到主动卖盘与同向价格走弱，不能据此判断派发意图。",
            _ => "公开成交方向尚不明确，只记录未归因流量；参考价格区间不代表订单块。",
        };
        let valid_behavior_range = behavior.low_price.is_finite()
            && behavior.high_price.is_finite()
            && behavior.low_price > 0.0
            && behavior.high_price >= behavior.low_price;
        let (low_price, high_price, range_label) = if valid_behavior_range {
            (
                behavior.low_price,
                behavior.high_price,
                format!(
                    "估算参考风险带 {:.0} - {:.0}（需确认）",
                    behavior.low_price, behavior.high_price
                ),
            )
        } else {
            (0.0, 0.0, "参考价不可用".to_string())
        };
        upsert_zone(
            &mut zones,
            ContractWhaleOpportunityZone {
                zone_type: zone_type.to_string(),
                label: behavior_label(zone_type).to_string(),
                low_price,
                high_price,
                range_label,
                strength_score: behavior.strength_score,
                description: description.to_string(),
            },
        );
    }

    for event in ranked_events {
        if let Some(signal) = items.iter().find(|item| item.id == event.signal_id) {
            let zone_type = behavior_zone_type(behavior_for_signal(signal));
            let (low_price, high_price, range_label) = estimated_signal_range(signal);
            upsert_zone(
                &mut zones,
                ContractWhaleOpportunityZone {
                    zone_type: zone_type.to_string(),
                    label: behavior_label(zone_type).to_string(),
                    low_price,
                    high_price,
                    range_label,
                    strength_score: score_signal_strength(signal),
                    description: format!(
                        "{} · {} · {}",
                        regime.regime, event.event_type, event.rationale
                    ),
                },
            );
        }
    }

    let mut values = zones.into_values().collect::<Vec<_>>();
    values.sort_by(|left, right| right.strength_score.cmp(&left.strength_score));
    values.truncate(4);
    values
}

fn upsert_zone(
    zones: &mut BTreeMap<String, ContractWhaleOpportunityZone>,
    candidate: ContractWhaleOpportunityZone,
) {
    match zones.get(&candidate.zone_type) {
        Some(existing) if existing.strength_score >= candidate.strength_score => {}
        _ => {
            zones.insert(candidate.zone_type.clone(), candidate);
        }
    }
}

fn behavior_zone_type(behavior: &str) -> &'static str {
    match behavior {
        "absorption" => "absorption_zone",
        "breakout_pressure" => "breakout_pressure_zone",
        "fake_breakout" => "fake_breakout_risk",
        "liquidity_sweep" => "liquidity_sweep_zone",
        "distribution" => "reversal_zone",
        _ => "order_block_zone",
    }
}

fn behavior_label(zone_type: &str) -> &'static str {
    // Preserve historical zone keys; their labels are observations, not proof
    // of the structural interpretations formerly implied by those keys.
    match zone_type {
        "absorption_zone" => "Possible Absorption",
        "breakout_pressure_zone" => "Observed Active Buy Pressure",
        "fake_breakout_risk" => "Observed Upside Suppression",
        "liquidity_sweep_zone" => "Liquidation Context",
        "reversal_zone" => "Observed Active Sell Pressure",
        _ => "Unattributed Public Flow",
    }
}
