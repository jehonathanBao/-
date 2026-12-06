#![allow(dead_code)]
use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    execution_process::{build_execution_processes, ExecutionPricePoint},
    trader_context::types::*,
    types::ContractWhaleSignal,
};
pub const NOW: i64 = 1_800_000_030_000;
pub fn moderate(id: &str, end: i64, buy: bool) -> ContractWhaleSignal {
    serde_json::from_value(serde_json::json!({
        "id":id,"ts":end-1,"symbol":"BTC","windowSec":60,
        "signalType":if buy {"aggressive_buy"} else {"aggressive_sell"},
        "direction":if buy {"buy"} else {"sell"},"severity":"medium","score":50,
        "totalVolumeBtc":100.0,"netVolumeBtc":if buy {20.0} else {-20.0},
        "totalNotionalUsd":10_000.0,"dominance":0.2,"orderPriceUsd":100.0,
        "priceMovePct":if buy {0.15} else {-0.15},
        "priceResponseType":"no_clear_response","flowDirection":"balanced",
        "dynamicThresholds":{"followPct":0.05,"noFollowPct":0.02},
        "mainExchange":"binance","activeContractSources":["binance"],"exchanges":[],
        "dataQuality":95,"discordEligible":false,"discordSent":false,
        "discordReason":"candidate","finalResult":"candidate",
        "readOnly":true,"analysisOnly":true,"executionEnabled":false,
        "spotConfirmation":{"status":"confirmed","confirmationType":"confirms_contract_direction",
          "direction":if buy {"buy"} else {"sell"},"score":80,"latestSignalAt":end-1},
        "sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":60,
          "observedBins":6,"expectedBins":6,"baselineBins":120,"coverage":1.0,
          "alignedBinFraction":1.0,"netParticipation":0.2,"anomalyPercentile":99.0,
          "admissionReason":"concentrated_directional_flow","status":"candidate",
          "attribution":if buy {"persistent_buy_pressure_unattributed"} else {"persistent_sell_pressure_unattributed"}}
    })).unwrap()
}

pub fn price(at: i64, p: f64) -> ClockedPrice {
    ClockedPrice {
        source: "monitor_btc_composite_mid".into(),
        source_at_ms: at,
        received_at_ms: at,
        price: p,
    }
}
pub fn input() -> ContextInputs {
    let end = NOW - 30000;
    let rows = vec![moderate("a", end - 60000, true), moderate("b", end, true)];
    let path = (end - 180000..=NOW)
        .step_by(1000)
        .map(|t| ExecutionPricePoint {
            ts_ms: t,
            price: if t < end - 120000 { 100.0 } else { 100.4 },
        })
        .collect::<Vec<_>>();
    let mut i = ContextInputs::observation(NOW, "b", end - 1).unwrap();
    i.execution = Some(build_execution_processes(&rows, &path, NOW).pop().unwrap());
    i.first_seen_at_ms = end;
    i.first_seen_price = Some(price(end, 100.0));
    i.prices = path.iter().map(|p| price(p.ts_ms, p.price)).collect();
    i
}
pub fn zone(kind: &str, p: f64, at: i64) -> StructuralZone {
    StructuralZone {
        sampling: None,
        kind: kind.into(),
        lower_usd: p,
        upper_usd: p,
        source: "monitor_btc_composite_mid".into(),
        source_at_ms: at,
        known_at_ms: at,
        frozen_at_ms: at,
        window_sec: 300,
    }
}
