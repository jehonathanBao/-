#![recursion_limit = "512"]

use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    behavior_process::BehaviorProcessState,
    execution_process::{build_execution_processes, ExecutionPricePoint},
    types::ContractWhaleSignal,
};

const END: i64 = 1_791_234_000_000;

fn source(id: &str, end: i64) -> ContractWhaleSignal {
    serde_json::from_value(serde_json::json!({
        "id":id,"ts":end-1,"symbol":"BTC","windowSec":60,
        "signalType":"aggressive_buy","direction":"buy","severity":"medium","score":50,
        "totalVolumeBtc":100.0,"netVolumeBtc":20.0,"totalNotionalUsd":10000.0,
        "dominance":0.2,"orderPriceUsd":100.0,"priceMovePct":0.15,
        "priceResponseType":"no_clear_response","flowDirection":"balanced",
        "dynamicThresholds":{"followPct":0.05,"noFollowPct":0.02},
        "mainExchange":"binance","activeContractSources":["binance"],"exchanges":[],
        "dataQuality":95,"discordEligible":false,"discordSent":false,
        "discordReason":"candidate","finalResult":"candidate",
        "readOnly":true,"analysisOnly":true,"executionEnabled":false,
        "spotConfirmation":{"status":"confirmed","confirmationType":"confirms_contract_direction",
          "direction":"buy","score":80,"latestSignalAt":end-1},
        "sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":60,
          "observedBins":6,"expectedBins":6,"baselineBins":120,"coverage":1.0,
          "alignedBinFraction":1.0,"netParticipation":0.2,"anomalyPercentile":99.0,
          "admissionReason":"concentrated_directional_flow","status":"candidate",
          "attribution":"persistent_buy_pressure_unattributed"}
    }))
    .unwrap()
}

fn prices(start: i64, now: i64) -> Vec<ExecutionPricePoint> {
    (start - 60_000..=now)
        .step_by(1_000)
        .map(|ts| ExecutionPricePoint {
            ts_ms: ts,
            price: if ts < start { 100.0 } else { 100.4 },
        })
        .collect()
}

#[test]
fn missing_minutes_between_qualified_windows_do_not_confirm_continuous_pressure() {
    let signals = vec![source("first", END - 180_000), source("last", END)];
    let output =
        build_execution_processes(&signals, &prices(END - 240_000, END + 30_000), END + 30_000);
    assert_eq!(output.len(), 1);
    assert_eq!(output[0].process.independent_windows, 2);
    assert_eq!(output[0].market_validation.status, "accepted");
    assert_eq!(output[0].process.state, BehaviorProcessState::Waiting);
    assert_eq!(output[0].process.direction_bias, "unknown");
    assert!(output[0]
        .process
        .missing_evidence
        .iter()
        .any(|r| r == "temporally_adjacent_qualified_source_windows_or_15_closed_minutes"));
}

#[test]
fn a_gap_before_latest_window_resets_a_previously_qualified_run() {
    let signals = vec![
        source("first", END - 180_000),
        source("second", END - 120_000),
        source("last", END),
    ];
    let output =
        build_execution_processes(&signals, &prices(END - 240_000, END + 30_000), END + 30_000);
    assert_eq!(output[0].process.state, BehaviorProcessState::Waiting);
}

#[test]
fn adjacent_disjoint_windows_still_confirm_and_strengthen() {
    for (count, expected) in [
        (2, BehaviorProcessState::Confirmed),
        (3, BehaviorProcessState::Strengthened),
    ] {
        let signals = (0..count)
            .map(|i| source(&format!("source-{i}"), END - (count - i - 1) * 60_000))
            .collect::<Vec<_>>();
        let output = build_execution_processes(
            &signals,
            &prices(END - count * 60_000, END + 30_000),
            END + 30_000,
        );
        assert_eq!(output[0].process.state, expected);
        assert_eq!(output[0].process.direction_bias, "bullish");
    }
}

#[test]
fn one_complete_long_window_retains_its_internal_closed_minute_confirmation() {
    let mut signal = source("long", END);
    signal.window_sec = 900;
    let flow = signal.sustained_flow.as_mut().unwrap();
    flow.window_sec = 900;
    flow.observed_bins = 15;
    flow.expected_bins = 15;
    let output = build_execution_processes(
        &[signal],
        &prices(END - 900_000, END + 30_000),
        END + 30_000,
    );
    assert_eq!(output[0].process.state, BehaviorProcessState::Confirmed);
}

#[test]
fn partial_or_directionally_mixed_long_aggregates_do_not_prove_recent_continuity() {
    for (window, observed, expected, coverage, aligned) in [
        (900, 14, 15, 14.0 / 15.0, 1.0),
        (900, 15, 15, 1.0, 14.0 / 15.0),
        (3600, 57, 60, 0.95, 1.0),
    ] {
        let mut signal = source("incomplete-long", END);
        signal.window_sec = window;
        let flow = signal.sustained_flow.as_mut().unwrap();
        flow.window_sec = window;
        flow.observed_bins = observed;
        flow.expected_bins = expected;
        flow.coverage = coverage;
        flow.aligned_bin_fraction = aligned;
        let output = build_execution_processes(
            &[signal],
            &prices(END - window as i64 * 1_000, END + 30_000),
            END + 30_000,
        );
        assert!(
            !matches!(
                output[0].process.state,
                BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened
            ),
            "window={window}, observed={observed}, aligned={aligned}"
        );
        assert!(!output[0]
            .process
            .supporting_evidence
            .iter()
            .any(|r| r == "long_window_closed_minutes_confirmed"));
    }
}

#[test]
fn old_adjacent_run_cannot_be_borrowed_by_a_later_overlapping_short_aggregate() {
    let mut latest = source("overlapping-latest", END);
    latest.window_sec = 300;
    let flow = latest.sustained_flow.as_mut().unwrap();
    flow.window_sec = 300;
    flow.expected_bins = 5;
    flow.observed_bins = 5;
    let signals = vec![
        source("first", END - 180_000),
        source("second", END - 120_000),
        latest,
    ];
    let output =
        build_execution_processes(&signals, &prices(END - 240_000, END + 30_000), END + 30_000);
    assert_eq!(output[0].process.state, BehaviorProcessState::Waiting);
}
