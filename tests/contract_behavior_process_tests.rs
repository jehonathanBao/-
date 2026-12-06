#![recursion_limit = "512"]

use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    behavior_process::{build_behavior_processes, BehaviorProcessState, BehaviorProcessTracker},
    types::ContractWhaleSignal,
};

const END: i64 = 1_791_234_000_000;

fn signal(id: &str, end: i64, buy: bool) -> ContractWhaleSignal {
    serde_json::from_value(serde_json::json!({
        "id":id,"ts":end - 1,"symbol":"BTC","windowSec":60,
        "signalType":if buy {"aggressive_buy"} else {"aggressive_sell"},
        "direction":if buy {"buy"} else {"sell"},"severity":"high","score":90,
        "totalVolumeBtc":100.0,"netVolumeBtc":if buy {60.0} else {-60.0},
        "totalNotionalUsd":8_000_000.0,"dominance":0.8,
        "orderPriceUsd":80_000.0,"currentMarketPriceUsd":if buy {80_100.0} else {79_900.0},
        "priceMovePct":if buy {0.15} else {-0.15},
        "priceResponseType":if buy {"trend_follow_up"} else {"trend_follow_down"},
        "priceResponseTypeV2":if buy {"trend_follow_up"} else {"trend_follow_down"},
        "flowDirection":if buy {"buy_dominant"} else {"sell_dominant"},
        "mainExchange":"binance","activeContractSources":["binance"],"exchanges":[],
        "dataQuality":95,"discordEligible":false,"discordSent":false,
        "discordReason":"candidate","finalResult":"candidate",
        "readOnly":true,"analysisOnly":true,"executionEnabled":false,
        "spotConfirmation":{"status":"confirmed","confirmationType":"confirms_contract_direction",
            "score":80,"latestSignalAt":end - 1},
        "sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":60,
            "observedBins":6,"expectedBins":6,"baselineBins":120,"coverage":1.0,
            "alignedBinFraction":1.0,"netParticipation":0.6,"anomalyPercentile":99.0,
            "status":"candidate","attribution":if buy {"persistent_buy_pressure_unattributed"}
                else {"persistent_sell_pressure_unattributed"}}
    }))
    .unwrap()
}

fn optional_legacy_context_gaps(row: &mut ContractWhaleSignal) {
    let evidence = &mut row.classification_v2.evidence;
    evidence.evidence_degraded = true;
    evidence.evidence_reason = Some("dynamic_multiple_missing".into());
    evidence.degradation_reasons = [
        "dynamic_multiple_missing",
        "percentile_insufficient_samples",
        "single_consistent_oi_source",
    ]
    .map(str::to_string)
    .to_vec();
    row.classification_v2.oi_evidence_degraded = true;
    row.classification_v2.oi_evidence_reason = Some("single_consistent_oi_source".into());
}

#[test]
fn real_closed_flow_with_optional_context_gaps_is_admitted_without_claiming_confirmation() {
    // Minimized public market row exported read-only on 2026-10-18. Preserve its
    // actual event time, measured flow, legacy context flags and aligned spot.
    let row: ContractWhaleSignal = serde_json::from_value(serde_json::json!({
        "id":"cwm-process:BTC:1792178759999:1792178820000",
        "ts":1792178819999_i64,"symbol":"BTC","windowSec":300,
        "signalType":"aggressive_buy","direction":"buy","severity":"medium","score":46,
        "totalVolumeBtc":2188.22,"netVolumeBtc":1364.682,"totalNotionalUsd":178511216.0,
        "dominance":0.6236,"orderPriceUsd":81578.28,"priceMovePct":0.2897,
        "priceResponseType":"trend_follow_up","priceResponseTypeV2":"trend_follow_up",
        "flowDirection":"buy_dominant","structureInterpretation":"main_force_push_up",
        "mainExchange":"binance","activeContractSources":["binance"],"exchanges":[],"dataQuality":95,
        "discordEligible":false,"discordSent":false,"discordReason":"candidate","finalResult":"candidate",
        "oiAvailable":true,"oiEvidenceDegraded":true,"oiEvidenceReason":"single_consistent_oi_source",
        "spotConfirmation":{"status":"confirmed","confirmationType":"confirms_contract_direction",
            "direction":"buy","score":42,"latestSignalAt":1792178819971_i64},
        "sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":300,
            "observedBins":5,"expectedBins":5,"baselineBins":174,"coverage":1.0,
            "alignedBinFraction":0.8,"netParticipation":0.6236876919354114,
            "anomalyPercentile":97.12643678160919,"status":"candidate",
            "attribution":"persistent_buy_pressure_unattributed",
            "admissionReason":"concentrated_directional_flow",
            "baselineParticipationP95":0.6302404927216019,
            "processId":"cwm-process:BTC:1792178759999","processObservations":2},
        "evidence":{"dynamicMultiple":{"state":"missing"},
            "percentileLevel":{"state":"insufficient_samples"},
            "oi":{"state":"available","value":1.1352273398822617},
            "funding":{"state":"available","value":0.00009964},
            "multiExchangeConfirmation":{"state":"insufficient_samples"},
            "liquidationStatus":"unavailable","liquidationReason":"no_live_liquidation_samples",
            "evidenceDegraded":true,"evidenceReason":"dynamic_multiple_missing",
            "degradationReasons":["dynamic_multiple_missing","percentile_insufficient_samples",
                "single_consistent_oi_source"]},
        "readOnly":true,"analysisOnly":true,"executionEnabled":false
    })).unwrap();
    let result = build_behavior_processes(&[row.clone()], row.ts + 1);
    assert_eq!(result[0].behavior, "persistent_buy_pressure");
    assert_eq!(result[0].state, BehaviorProcessState::Waiting);
    assert_eq!(result[0].independent_windows, 1);
    assert!(result[0].latest_window_qualified);
    assert!(row.classification_v2.evidence.evidence_degraded);
    assert!(result[0]
        .missing_evidence
        .contains(&"oi_unavailable_position_attribution_unknown".into()));
}

#[test]
fn optional_grade_and_oi_context_does_not_veto_two_real_flow_confirmations() {
    let mut rows = [signal("a", END - 60_000, true), signal("b", END, true)];
    rows.iter_mut().for_each(optional_legacy_context_gaps);
    let result = build_behavior_processes(&rows, END);
    assert_eq!(result[0].state, BehaviorProcessState::Confirmed);
    assert_eq!(result[0].independent_windows, 2);
    assert!(result[0].contradicting_evidence.is_empty());
    assert!(result[0]
        .missing_evidence
        .contains(&"oi_unavailable_position_attribution_unknown".into()));
}

#[test]
fn optional_context_never_hides_unknown_or_actual_source_degradation() {
    for reason in [
        "micro_volatility_stale",
        "micro_volatility_insufficient_samples",
        "critical_absolute_fallback",
        "feed_sequence_gap",
        "unrecognized_degradation",
    ] {
        let mut rows = [signal("a", END - 60_000, true), signal("b", END, true)];
        for row in &mut rows {
            optional_legacy_context_gaps(row);
            row.classification_v2
                .evidence
                .degradation_reasons
                .push(reason.into());
        }
        assert!(
            !build_behavior_processes(&rows, END)[0]
                .state
                .is_actionable(),
            "{reason}"
        );
        // A primary reason must not be concealed by an optional-only list.
        for row in &mut rows {
            row.classification_v2.evidence.degradation_reasons.pop();
            row.classification_v2.evidence.evidence_reason = Some(reason.into());
        }
        assert!(
            !build_behavior_processes(&rows, END)[0]
                .state
                .is_actionable(),
            "primary {reason}"
        );
    }
}

#[test]
fn optional_context_still_requires_family_flow_price_spot_and_feed_quality() {
    for missing in [
        "flow",
        "price",
        "spot",
        "quality",
        "oi_only_for_forced_flow",
    ] {
        let mut rows = [signal("a", END - 60_000, true), signal("b", END, true)];
        for row in &mut rows {
            optional_legacy_context_gaps(row);
            match missing {
                "flow" => row.sustained_flow.as_mut().unwrap().baseline_bins = 59,
                "price" => row.price_move_pct = Some(-0.15),
                "spot" => row.spot_confirmation.status = "unavailable".into(),
                "quality" => row.data_quality = 79,
                _ => {
                    row.liquidation_short_btc = 40.0;
                    row.spot_confirmation.status = "unavailable".into();
                    row.classification_v2.oi_available = true;
                    row.classification_v2.oi_delta_pct = Some(-0.2);
                }
            }
        }
        assert!(
            !build_behavior_processes(&rows, END)[0]
                .state
                .is_actionable(),
            "{missing}"
        );
    }
}

#[test]
fn a_large_trade_is_observed_not_confirmed_by_size() {
    let mut row = signal("one", END, true);
    row.sustained_flow = None;
    row.total_volume_btc = 5_000.0;
    let processes = build_behavior_processes(&[row], END);
    assert_eq!(processes.len(), 1);
    assert_eq!(processes[0].state, BehaviorProcessState::Observed);
    assert!(processes[0]
        .missing_evidence
        .iter()
        .any(|e| e == "closed_persistent_flow_or_matched_passive_execution"));
}

#[test]
fn independent_closed_pressure_with_price_and_spot_confirms() {
    let rows = [signal("a", END - 60_000, true), signal("b", END, true)];
    let processes = build_behavior_processes(&rows, END);
    assert_eq!(processes[0].state, BehaviorProcessState::Confirmed);
    assert_eq!(processes[0].independent_windows, 2);
    assert_eq!(processes[0].total_volume_btc, 200.0);
    assert_eq!(processes[0].direction_bias, "bullish");
    assert_eq!(processes[0].behavior, "persistent_buy_pressure");
    assert!(processes[0]
        .missing_evidence
        .contains(&"oi_unavailable_position_attribution_unknown".into()));
    assert!(
        processes[0].read_only && processes[0].analysis_only && !processes[0].execution_enabled
    );
    assert!(processes[0].forecast_shadow_only);
    assert_eq!(processes[0].target_horizon_sec, 900);
    assert_eq!(processes[0].target_move_usd, 500.0);
}

#[test]
fn duplicates_and_overlapping_windows_do_not_add_turnover_or_confirmation() {
    let a = signal("a", END, true);
    let mut overlap = signal("other-id", END, true);
    overlap.window_sec = 300;
    overlap.sustained_flow.as_mut().unwrap().window_sec = 300;
    overlap.sustained_flow.as_mut().unwrap().observed_bins = 5;
    overlap.sustained_flow.as_mut().unwrap().expected_bins = 5;
    overlap.total_volume_btc = 500.0;
    let result = build_behavior_processes(&[a.clone(), overlap, a], END);
    assert_eq!(result[0].independent_windows, 1);
    assert_eq!(result[0].total_volume_btc, 100.0);
    assert_eq!(result[0].state, BehaviorProcessState::Waiting);
}

#[test]
fn input_order_and_duplicate_delivery_do_not_change_process_identity() {
    let a = signal("a", END - 60_000, true);
    let b = signal("b", END, true);
    let left = build_behavior_processes(&[a.clone(), b.clone()], END);
    let right = build_behavior_processes(&[b.clone(), a, b], END);
    assert_eq!(
        serde_json::to_value(left).unwrap(),
        serde_json::to_value(right).unwrap()
    );
}

#[test]
fn conflicting_duplicate_ids_fail_closed_independently_of_transport_order() {
    let a = signal("a", END - 60_000, true);
    let b = signal("b", END, true);
    let mut conflict = a.clone();
    conflict.spot_confirmation.status = "unavailable".into();
    let left = build_behavior_processes(&[a.clone(), conflict.clone(), b.clone()], END);
    let right = build_behavior_processes(&[conflict, a, b], END);
    assert_eq!(
        serde_json::to_value(&left).unwrap(),
        serde_json::to_value(right).unwrap()
    );
    assert!(!left[0].state.is_actionable());
}

#[test]
fn stale_history_is_expired_not_a_live_confirmed_process() {
    let result = build_behavior_processes(
        &[signal("a", END - 60_000, true), signal("b", END, true)],
        END + 240_000,
    );
    assert_eq!(result[0].state, BehaviorProcessState::Expired);
}

#[test]
fn missing_spot_or_degraded_source_prevents_confirmation() {
    for degraded in [false, true] {
        let mut rows = [signal("a", END - 60_000, true), signal("b", END, true)];
        for row in &mut rows {
            if degraded {
                row.classification_v2.evidence.evidence_degraded = true;
            } else {
                row.spot_confirmation.status = "unavailable".into();
            }
        }
        let result = build_behavior_processes(&rows, END);
        assert!(!result[0].state.is_actionable());
    }
}

#[test]
fn future_unknown_symbol_spot_and_nonfinite_inputs_are_not_current_evidence() {
    let mut unknown = signal("unknown", END, true);
    unknown.symbol = "DOGE".into();
    let future = signal("future", END + 60_000, true);
    let mut bad = signal("nan", END, true);
    bad.net_volume_btc = f64::NAN;
    let mut spot = signal("spot", END, true);
    spot.market_type =
        btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleMarketType::Spot;
    assert!(build_behavior_processes(&[unknown, future, bad, spot], END).is_empty());
}

#[test]
fn opposed_pressure_needs_independent_support_before_reversal() {
    let mut first = signal("buy-a", END - 180_000, true);
    first.order_price_usd = None; // no price-level invalidation; test pressure reversal independently
    let mut second = signal("buy-b", END - 120_000, true);
    second.order_price_usd = None;
    let sell_a = signal("sell-a", END - 60_000, false);
    let sell_b = signal("sell-b", END, false);
    let one = build_behavior_processes(&[first.clone(), second.clone(), sell_a.clone()], END);
    assert!(!one
        .iter()
        .any(|p| p.state == BehaviorProcessState::Reversed));
    let two = build_behavior_processes(&[first, second, sell_a, sell_b], END);
    assert!(two
        .iter()
        .any(|p| p.direction_bias == "bullish" && p.state == BehaviorProcessState::Reversed));
}

#[test]
fn invalidation_reference_comes_from_actual_event_execution_price() {
    let mut a = signal("a", END - 120_000, true);
    a.order_price_usd = Some(80_023.0);
    let b = signal("b", END - 60_000, true);
    let mut c = signal("c", END, true);
    c.order_price_usd = Some(80_000.0);
    let result = build_behavior_processes(&[a, b, c], END);
    assert_eq!(result[0].invalidation_reference_price_usd, Some(80_023.0));
    assert_eq!(result[0].state, BehaviorProcessState::Invalidated);
    assert_eq!(
        result[0].invalidation_reference_semantics,
        "first_event_vwap_reference_not_support_resistance"
    );
}

#[test]
fn historical_initialization_and_out_of_order_inputs_never_notify() {
    let mut tracker = BehaviorProcessTracker::default();
    tracker.bootstrap(
        &[signal("a", END - 60_000, true), signal("b", END, true)],
        END,
    );
    assert!(tracker.observe(signal("b", END, true), END).is_none());
    assert!(tracker
        .observe(signal("old", END - 120_000, true), END)
        .is_none());
    assert!(tracker
        .observe(signal("new-a", END + 60_000, true), END + 60_000)
        .is_none());
    let transition = tracker
        .observe(signal("new-b", END + 120_000, true), END + 120_000)
        .unwrap();
    assert!(transition.process.state.is_actionable());
    assert!(transition.fresh_independent_windows >= 2);
    assert!(tracker
        .observe(signal("new-b", END + 120_000, true), END + 120_000)
        .is_none());
}

#[test]
fn third_independent_window_is_strengthened_once_not_on_overlapping_updates() {
    let mut tracker = BehaviorProcessTracker::default();
    tracker.bootstrap(&[], END - 120_000);
    assert!(tracker
        .observe(signal("a", END - 60_000, true), END - 60_000)
        .is_none());
    let confirmed = tracker.observe(signal("b", END, true), END).unwrap();
    assert_eq!(confirmed.process.state, BehaviorProcessState::Confirmed);
    let strengthened = tracker
        .observe(signal("c", END + 60_000, true), END + 60_000)
        .unwrap();
    assert_eq!(
        strengthened.process.state,
        BehaviorProcessState::Strengthened
    );
    assert!(tracker
        .observe(signal("same-window", END + 60_000, true), END + 60_000)
        .is_none());
    assert!(tracker
        .observe(signal("d", END + 120_000, true), END + 120_000)
        .is_none());
}

#[test]
fn nonclosed_and_mismatched_sustained_evidence_cannot_confirm() {
    for mismatched in [false, true] {
        let mut rows = [signal("a", END - 60_000, true), signal("b", END, true)];
        for row in &mut rows {
            if mismatched {
                row.sustained_flow.as_mut().unwrap().attribution =
                    "persistent_sell_pressure_unattributed".into();
            } else {
                row.ts -= 1;
            }
        }
        assert!(!build_behavior_processes(&rows, END)[0]
            .state
            .is_actionable());
    }
}

#[test]
fn mutable_current_market_price_cannot_rewrite_historical_process_decision() {
    let rows = [signal("a", END - 60_000, true), signal("b", END, true)];
    let original = build_behavior_processes(&rows, END);
    let mut changed = rows.clone();
    for row in &mut changed {
        row.current_market_price_usd = Some(1.0);
    }
    assert_eq!(
        serde_json::to_value(original).unwrap(),
        serde_json::to_value(build_behavior_processes(&changed, END)).unwrap()
    );
}

#[test]
fn missing_oi_never_claims_voluntary_position_build_and_future_outcomes_are_not_inputs() {
    let mut a = signal("a", END - 60_000, true);
    a.classification_v2.oi_context = btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleOiContextTag::NewLongBuild;
    let b = signal("b", END, true);
    let output = serde_json::to_string(&build_behavior_processes(&[a, b], END)).unwrap();
    assert!(!output.contains("initiative_long_build"));
    assert!(!output.contains("probability"));
    assert!(!output.contains("breakout_confirmed"));
}

#[test]
fn overflowing_aggregate_amounts_fail_closed_and_remain_serializable() {
    let mut rows = [signal("a", END - 60_000, true), signal("b", END, true)];
    for row in &mut rows {
        row.total_notional_usd = 1.0e308;
    }
    let result = build_behavior_processes(&rows, END);
    assert!(!result[0].state.is_actionable());
    assert!(serde_json::to_value(result).is_ok());
}

#[test]
fn absorption_requires_real_passive_execution_not_merely_large_sell_volume() {
    let mut rows = [signal("a", END - 60_000, false), signal("b", END, false)];
    for row in &mut rows {
        row.direction = btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleDirection::Absorption;
        row.classification_v2.structure_interpretation = btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleStructureInterpretation::DownsideAbsorption;
        row.price_move_pct = Some(0.01);
        row.spot_confirmation.direction = "buy".into();
    }
    assert!(!build_behavior_processes(&rows, END)[0]
        .state
        .is_actionable());
    for row in &mut rows {
        row.passive_execution = Some(
            serde_json::from_value(serde_json::json!({
                "version":"binance_passive_v1","status":"supported","side":"buy",
                "windowSec":60,"assessedAtMs":row.ts,"coverage":1.0,"independentBins":3,
                "matchedNotionalUsd":2_000_000.0,"replenishedNotionalUsd":1_000_000.0,"reasons":[]
            }))
            .unwrap(),
        );
    }
    let supported = build_behavior_processes(&rows, END);
    assert_eq!(supported[0].behavior, "downside_absorption");
    assert_eq!(supported[0].state, BehaviorProcessState::Confirmed);
    rows[1].passive_execution.as_mut().unwrap().assessed_at_ms -= 1;
    assert!(!build_behavior_processes(&rows, END)[0]
        .state
        .is_actionable());
}

#[test]
fn liquidation_suspected_without_direct_liquidation_evidence_is_only_pressure() {
    let mut rows = [signal("a", END - 60_000, false), signal("b", END, false)];
    for row in &mut rows {
        row.liquidation_suspected = true;
    }
    let output = build_behavior_processes(&rows, END);
    assert_eq!(output[0].behavior, "persistent_sell_pressure");
    for row in &mut rows {
        row.liquidation_long_btc = 40.0;
    }
    let forced = build_behavior_processes(&rows, END);
    assert_eq!(forced[0].behavior, "long_liquidation_cascade");
    assert_eq!(forced[0].state, BehaviorProcessState::Confirmed);
}

#[test]
fn direct_forced_flow_can_confirm_with_valid_oi_contraction_without_spot() {
    let mut rows = [signal("a", END - 60_000, false), signal("b", END, false)];
    for row in &mut rows {
        row.liquidation_long_btc = 40.0;
        row.spot_confirmation.status = "unavailable".into();
        row.classification_v2.oi_available = true;
        row.classification_v2.oi_delta_pct = Some(-0.2);
    }
    assert_eq!(
        build_behavior_processes(&rows, END)[0].state,
        BehaviorProcessState::Confirmed
    );
    rows[1].classification_v2.oi_evidence_degraded = true;
    assert!(!build_behavior_processes(&rows, END)[0]
        .state
        .is_actionable());
}

fn long_signal(id: &str, end: i64, window: u64) -> ContractWhaleSignal {
    let mut row = signal(id, end, true);
    row.window_sec = window;
    let flow = row.sustained_flow.as_mut().unwrap();
    flow.window_sec = window;
    flow.observed_bins = window as usize / 60;
    flow.expected_bins = window as usize / 60;
    row
}

#[test]
fn a_long_source_window_can_confirm_real_internal_minutes_without_splitting_turnover() {
    for window in [900, 3_600] {
        let row = long_signal("long", END, window);
        let result = build_behavior_processes(&[row], END);
        assert_eq!(result[0].state, BehaviorProcessState::Confirmed);
        assert_eq!(result[0].independent_windows, 1);
        assert_eq!(result[0].total_volume_btc, 100.0);
        assert!(result[0]
            .supporting_evidence
            .contains(&"long_window_closed_minutes_confirmed".into()));
    }
}

#[test]
fn long_source_confirmation_still_requires_full_post_boot_window_before_notification() {
    let mut tracker = BehaviorProcessTracker::default();
    tracker.bootstrap(&[], END - 300_000);
    assert!(tracker
        .observe(long_signal("history-overlap", END, 900), END)
        .is_none());
    let transition = tracker
        .observe(
            long_signal("full-new-window", END + 600_000, 900),
            END + 600_000,
        )
        .unwrap();
    assert_eq!(transition.process.state, BehaviorProcessState::Confirmed);
    assert_eq!(transition.fresh_independent_windows, 1);
}

#[test]
fn current_overlapping_evidence_deterioration_removes_confirmation_without_additive_volume() {
    let a = long_signal("a", END - 60_000, 900);
    let mut b = long_signal("b", END, 900);
    b.spot_confirmation.status = "unavailable".into();
    let result = build_behavior_processes(&[a, b], END);
    assert!(!result[0].state.is_actionable());
    assert_eq!(result[0].total_volume_btc, 100.0);
    assert_eq!(result[0].latest_source_event_id, "b");
}

#[test]
fn sustained_metadata_cannot_promote_zero_or_opposed_actual_net_flow() {
    let mut rows = [signal("a", END - 60_000, false), signal("b", END, false)];
    for row in &mut rows {
        row.net_volume_btc = 0.0;
    }
    assert!(!build_behavior_processes(&rows, END)[0]
        .state
        .is_actionable());
}

#[test]
fn preview_survives_grade_c_then_b_and_enqueue_failure_until_durable_ack() {
    let mut tracker = BehaviorProcessTracker::default();
    tracker.bootstrap(&[], END - 120_000);
    assert!(tracker
        .preview(signal("a", END - 60_000, true), END - 60_000)
        .is_none());
    let mut candidate = signal("b", END, true);
    candidate.impact_level = Some("C".into());
    let pending = tracker.preview(candidate.clone(), END).unwrap();
    // Rejected grade or failed enqueue does not acknowledge the behavior phase.
    assert_eq!(
        tracker
            .preview(candidate.clone(), END + 1)
            .unwrap()
            .transition_key,
        pending.transition_key
    );
    candidate.impact_level = Some("B".into());
    assert_eq!(
        tracker
            .preview(candidate.clone(), END + 2)
            .unwrap()
            .transition_key,
        pending.transition_key
    );
    tracker.acknowledge(&pending.transition_key, END + 2);
    assert!(tracker.preview(candidate, END + 3).is_none());
}

#[test]
fn stale_or_newly_contradicted_pending_phases_cannot_be_retried() {
    let mut tracker = BehaviorProcessTracker::default();
    tracker.bootstrap(&[], END - 120_000);
    tracker.preview(signal("a", END - 60_000, true), END - 60_000);
    tracker.preview(signal("b", END, true), END).unwrap();
    let mut c = signal("c", END + 60_000, true);
    c.spot_confirmation.status = "unavailable".into();
    assert!(tracker.preview(c.clone(), END + 60_000).is_none());
    assert!(tracker.pending_for_signal(&c, END + 60_000).is_none());
    assert!(tracker
        .pending_for_signal(&signal("b", END, true), END + 240_000)
        .is_none());
}

#[test]
fn ordinary_short_prints_neither_cancel_a_confirmed_process_nor_refresh_its_source_clock() {
    let a = signal("a", END - 60_000, true);
    let b = signal("b", END, true);
    let mut ordinary = signal("ordinary", END + 5_000, true);
    ordinary.sustained_flow = None;
    ordinary.window_sec = 5;
    let result = build_behavior_processes(&[a.clone(), b.clone(), ordinary.clone()], END + 5_000);
    assert_eq!(result[0].state, BehaviorProcessState::Confirmed);
    assert_eq!(result[0].last_observed_at_ms, END);
    assert_eq!(result[0].total_volume_btc, 200.0);
    let mut tracker = BehaviorProcessTracker::default();
    tracker.bootstrap(&[], END - 120_000);
    tracker.preview(a, END - 60_000);
    tracker.preview(ordinary, END + 5_000);
    assert!(tracker.preview(b, END + 5_000).is_some());
}

#[test]
fn same_id_causal_drift_invalidates_pending_but_grade_only_changes_do_not() {
    let mut tracker = BehaviorProcessTracker::default();
    tracker.bootstrap(&[], END - 120_000);
    tracker.preview(signal("a", END - 60_000, true), END - 60_000);
    let b = signal("b", END, true);
    tracker.preview(b.clone(), END).unwrap();
    let mut changed = b.clone();
    changed.spot_confirmation.status = "unavailable".into();
    assert!(tracker.preview(changed, END + 1).is_none());
    assert!(tracker.pending_for_signal(&b, END + 1).is_none());
    assert!(tracker.preview(b, END + 2).is_none());
}

#[test]
fn mixed_short_and_long_horizons_still_arm_later_independent_reference_invalidation() {
    let mut short = signal("short", END - 60_000, true);
    short.order_price_usd = Some(80_000.0);
    let long = long_signal("long", END, 900);
    let mut later = long_signal("later", END + 900_000, 900);
    later.order_price_usd = Some(79_900.0);
    let result = build_behavior_processes(&[short, long, later], END + 900_000);
    assert_eq!(result[0].state, BehaviorProcessState::Invalidated);
}

#[test]
fn terminal_phase_message_explicitly_withdraws_the_original_direction() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_process::{
        decorate_behavior_transition, BehaviorProcessTransition,
    };
    for state in [
        BehaviorProcessState::Reversed,
        BehaviorProcessState::Invalidated,
    ] {
        let a = signal("a", END - 60_000, true);
        let mut b = signal("b", END, true);
        let mut process = build_behavior_processes(&[a, b.clone()], END).remove(0);
        process.state = state;
        let transition = BehaviorProcessTransition {
            process,
            transition_key: "test".into(),
            fresh_independent_windows: 2,
        };
        assert!(decorate_behavior_transition(&mut b, &transition, END));
        assert!(b
            .final_result
            .lines()
            .next()
            .unwrap()
            .contains("历史方向：偏多（当前已撤销）"));
    }
}

fn attach_valid_process(row: &mut ContractWhaleSignal, started_at: i64) {
    let id = format!("cwm-process:BTC:{started_at}");
    row.sustained_flow.as_mut().unwrap().process_id = Some(id.clone());
    row.id = format!("{id}:{}", row.ts + 1);
}

#[test]
fn truncated_persisted_process_never_substitutes_a_later_vwap_for_the_original_anchor() {
    let mut rows = [signal("a", END - 60_000, true), signal("b", END, true)];
    for row in &mut rows {
        attach_valid_process(row, END - 300_001);
    }
    let result = build_behavior_processes(&rows, END);
    assert_eq!(result.len(), 1);
    assert!(result[0].invalidation_reference_price_usd.is_none());
    assert!(result[0]
        .missing_evidence
        .contains(&"original_execution_anchor_not_loaded".into()));
}

#[test]
fn one_validated_four_hour_process_is_not_split_into_duplicate_dto_identities() {
    let start = END - 12_600_001;
    let rows = [
        END - 12_600_000,
        END - 9_000_000,
        END - 5_400_000,
        END - 1_800_000,
        END,
    ]
    .into_iter()
    .map(|end| {
        let mut row = long_signal("window", end, 3_600);
        attach_valid_process(&mut row, start);
        row
    })
    .collect::<Vec<_>>();
    let result = build_behavior_processes(&rows, END);
    assert_eq!(result.len(), 1);
}

#[test]
fn equal_source_timestamps_of_distinct_horizons_keep_the_real_long_window_evidence() {
    let mut tracker = BehaviorProcessTracker::default();
    tracker.bootstrap(&[], END - 900_000);
    assert!(tracker.preview(signal("short", END, true), END).is_none());
    assert!(tracker
        .preview(long_signal("long", END, 900), END)
        .is_some());
}

#[test]
fn a_peak_projection_uses_the_real_latest_source_and_never_borrows_its_old_b_grade() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_process::{
        behavior_phase_source, BehaviorProcessTransition,
    };
    let a = signal("old-peak", END - 60_000, true);
    let mut latest = signal("new-source", END, true);
    latest.impact_level = Some("C".into());
    let mut projected = a.clone();
    projected.impact_level = Some("B".into());
    projected.merged_from.push(latest.id.clone());
    let process = build_behavior_processes(&[a, latest.clone()], END).remove(0);
    let transition = BehaviorProcessTransition {
        process,
        transition_key: "test".into(),
        fresh_independent_windows: 2,
    };
    let selected = behavior_phase_source(&projected, &transition, &latest).unwrap();
    assert_eq!(selected.id, "new-source");
    assert_eq!(selected.impact_level.as_deref(), Some("C"));
    assert!(selected.merged_from.contains(&"old-peak".into()));
    let wrong = signal("not-a-real-process-source", END, true);
    assert!(behavior_phase_source(&projected, &transition, &wrong).is_none());
}
