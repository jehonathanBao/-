//! Synthetic contract export only: no market collection, files, environment or delivery.
#![recursion_limit = "512"]
#[path = "support/trader_context_inputs.rs"]
mod inputs;

use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    behavior_process::BehaviorProcessState,
    execution_process::{build_execution_processes, evaluate_source_admission, ExecutionPricePoint},
    passive_execution::{PassiveExecutionEvidence, PassiveSideDiscovery, DISCOVERY_SEMANTICS, DISCOVERY_VERSION},
    trader_context::{
        explanation::{PriceState, Side, SourceState},
        snapshot::{build_snapshot, build_snapshot_with_source},
        types::*,
    },
    types::{ContractWhaleSignal, ContractWhaleSourceRole, ContractWhaleStructureInterpretation, ExchangeFlowContribution},
};
use serde_json::{json, Value};

// Inside the UTC 4h stratum: an earlier >=15m control can remain causal and
// in the same stratum under the unchanged research pair-selection contract.
const END: i64 = inputs::NOW - 30_000 + 1_800_000;
const CUTOFF: i64 = END + 7_000;

fn source(id: &str, end: i64, passive: bool) -> ContractWhaleSignal {
    let mut s = inputs::moderate(id, end, true);
    s.total_volume_btc = 700.0;
    s.net_volume_btc = 140.0;
    s.total_notional_usd = 70_000_000.0;
    s.order_price_usd = Some(100_000.0);
    s.exchanges = vec![ExchangeFlowContribution {
        exchange: "binance".into(), buy_volume_btc: 420.0, sell_volume_btc: 280.0,
        total_volume_btc: 700.0, buy_share: 0.6, sell_share: 0.4,
        buy_notional_usd: 42_000_000.0, sell_notional_usd: 28_000_000.0,
        total_notional_usd: 70_000_000.0, net_volume_btc: 140.0,
        dominance: 0.2, net_contribution_share: 1.0, trade_count: 120,
    }];
    if passive {
        s.sustained_flow = None;
        s.price_move_pct = Some(0.0);
        s.source_role = ContractWhaleSourceRole::Primary;
        s.classification_v2.structure_interpretation = ContractWhaleStructureInterpretation::DownsideAbsorption;
        // Explicit synthetic measurements. These pass the unchanged discovery gate;
        // this test does not claim to have replayed raw tracker events.
        s.passive_execution = Some(PassiveExecutionEvidence {
            version: DISCOVERY_VERSION.into(), status: "supported".into(), side: "buy".into(),
            window_sec: 60, assessed_at_ms: end - 1, coverage: 0.999,
            coverage_semantics: "activity_slot_coverage_not_feed_completeness".into(),
            independent_bins: 6, matched_notional_usd: 1_000_000.0,
            replenished_notional_usd: 250_000.0,
            reasons: vec!["visible_normal_quantity_transaction_clock".into(), DISCOVERY_SEMANTICS.into()],
            discovery: Some(PassiveSideDiscovery {
                semantics: DISCOVERY_SEMANTICS.into(), paired_side_normal_notional_usd: 2_000_000.0,
                paired_total_normal_notional_usd: 5_000_000.0, taker_side_share: 0.4,
                covered_duration_ms: 59_940, first_interval_start_ms: end - 60_000,
                last_interval_end_ms: end - 1,
            }),
        });
        assert!(s.passive_execution.as_ref().unwrap().supports_discovery(&s));
    }
    let gate = evaluate_source_admission(&s);
    assert!(gate.source_quality && gate.source_admitted && gate.price_accepted && gate.source_qualified,
        "synthetic source failed actual qualification: {:?}", gate.reasons);
    s
}

fn last_price_path() -> VenuePriceResponse {
    let endpoint = |at, price| VenuePriceEndpoint {
        price, transaction_at_ms: at, event_at_ms: at, received_at_ms: at + 1,
        observed_at_ms: at + 2, sample_commit_witness_at_ms: at + 3,
        activation_fence_ms: (at + 5_000) / 5_000 * 5_000, boundary_distance_ms: 0,
    };
    VenuePriceResponse {
        return_convention: Some("simple_bps".into()),
        price_eligibility: Some("validated_aggtrade_including_zero_normal_quantity".into()),
        venue: "binance".into(), market: "perp".into(), basis: "last_executed_trade_price".into(),
        window_start_at_ms: END - 60_000, window_end_at_ms: END,
        start: Some(endpoint(END - 60_000, 100_000.0)), end: Some(endpoint(END, 100_100.0)),
        native_slot_coverage: Some(1.0), observed_native_slots: 24, expected_native_slots: 24,
        max_native_gap_ms: Some(2_500),
        response_bps: Metric::observed(10.0, "bps", "binance_perp_last_price_basis_not_mid", END, END + 5_000, CUTOFF),
        sampling_semantics: "synthetic_endpoint_contract_not_raw_pair_replay".into(),
    }
}

fn exported_case(passive: bool, confirmed: bool) -> Value {
    let prefix = if passive { "H2" } else { "H1" };
    let stage = if confirmed { "confirmed" } else { "waiting" };
    let id = format!("synthetic-p12-{prefix}-{stage}");
    let latest = source(&id, END, passive);
    let mut rows = vec![];
    if confirmed { rows.push(source(&format!("{id}-prior"), END - 60_000, passive)); }
    rows.push(latest.clone());
    // Both variants have complete composite slots. Only confirmed has two
    // adjacent qualified source windows; waiting is produced by the real gate.
    let process_start = END - if confirmed { 120_000 } else { 60_000 };
    let prices = (END - 180_000..=CUTOFF).step_by(1_000)
        .map(|at| ExecutionPricePoint { ts_ms: at, price:
            if at < process_start { 100_000.0 }
            else if at < END - 60_000 || at > END { 100_400.0 }
            else { 100_340.0 + 60.0 * (at - (END - 60_000)) as f64 / 60_000.0 }
        })
        .collect::<Vec<_>>();
    // Every composite reference uses the same actual synthetic sequence;
    // no independently declared endpoint or same-clock/different-price anchor.
    let clocked_at = |at| {
        let sample = prices.iter().find(|p| p.ts_ms == at).expect("reference sample in actual path");
        inputs::price(sample.ts_ms, sample.price)
    };
    let execution = build_execution_processes(&rows, &prices, CUTOFF).into_iter()
        .find(|p| p.process.latest_source_event_id == latest.id).expect("real process for latest source");
    assert_eq!(execution.process.state, if confirmed { BehaviorProcessState::Confirmed } else { BehaviorProcessState::Waiting });
    assert_eq!(execution.process.last_observed_at_ms, END);
    assert_eq!(execution.process.latest_window_start_at_ms, END - 60_000);
    assert!(execution.process.windows.iter().any(|w| w.source_event_id == latest.id && w.start_at_ms == END - 60_000 && w.end_at_ms == END));
    let mut input = ContextInputs::observation(CUTOFF, &latest.id, latest.ts).unwrap();
    input.source_known_at_ms = END + 5_000;
    input.first_seen_at_ms = END + 5_000;
    input.first_seen_price = Some(clocked_at(END + 5_000));
    input.prices = prices.iter().map(|p| inputs::price(p.ts_ms, p.price)).collect();
    input.execution = Some(execution);
    let grade_process_id = format!("synthetic-p12-grade-{prefix}-{stage}");
    input.grade = Some(GradeAssociation {
        source_event_id: latest.id.clone(), grade_process_id: grade_process_id.clone(),
        causal_cutoff_ms: latest.ts + 1, grade: "A".into(),
    });
    input.venue_price_paths.push(last_price_path());
    let flow = WindowFlow {
        source: "synthetic_binance_perp_public_q".into(), venue: "binance".into(), market: "perp".into(),
        start_ms: END - 60_000, end_ms: END, known_at_ms: END + 5_000,
        buy_btc: 420.0, sell_btc: 280.0, buy_usd: 42_000_000.0, sell_usd: 28_000_000.0,
        coverage: 1.0,
    };
    assert!(flow.valid_at(CUTOFF));
    input.flow = Some(flow.clone());
    input.venues.push(flow);
    input.window_start_price = Some(clocked_at(END - 60_000));
    input.window_end_price = Some(clocked_at(END));
    if confirmed {
        input.confirmed_at_ms = Some(END + 6_000);
        input.confirmed_price = Some(clocked_at(END + 6_000));
    }
    for reference in [input.first_seen_price.as_ref(), input.confirmed_price.as_ref(),
        input.window_start_price.as_ref(), input.window_end_price.as_ref()].into_iter().flatten() {
        let sample = input.prices.iter().find(|p| p.source_at_ms == reference.source_at_ms).unwrap();
        assert_eq!(serde_json::to_value(reference).unwrap(), serde_json::to_value(sample).unwrap());
    }
    let old = build_snapshot(&input).unwrap();
    let snapshot = build_snapshot_with_source(&input, Some(&latest)).unwrap();
    let context = &snapshot.cases[0];
    assert_eq!(context.behavior_stage, stage);
    assert_eq!(context.direction, if confirmed { Direction::Bullish } else { Direction::Unknown });
    assert_eq!(context.event_at_ms + 1, END);
    assert_eq!(context.grade_process_id.as_deref(), Some(grade_process_id.as_str()));
    assert_eq!(context.canonical_grade.as_deref(), Some("A"));
    assert_ne!(context.grade_process_id.as_deref(), Some(context.execution_process_id.as_str()));
    let confluence = context.confluence.as_ref().unwrap();
    assert_eq!(confluence.sources.len(), 1);
    let venue = &confluence.sources[0];
    assert_eq!(venue.venue, "binance");
    assert_eq!(venue.market, "perp");
    assert_eq!(venue.status, EvidenceStatus::Available);
    assert_eq!(venue.window_start_at_ms, END - 60_000);
    assert_eq!(venue.window_end_at_ms, END);
    assert_eq!(venue.price_response_bps.status, EvidenceStatus::Available);
    assert_eq!(context.pressure.as_ref().unwrap().aggressive_buy_btc.value, Some(420.0));
    assert_eq!(context.pressure.as_ref().unwrap().aggressive_sell_btc.value, Some(280.0));
    let composite_movement = context.pressure.as_ref().unwrap().price_move_bps.value.unwrap();
    assert!(composite_movement > 5.0 && composite_movement < 10.0);
    let explanation = context.behavior_explanation.as_ref().expect("real explanation");
    assert_eq!(explanation.evidence_cutoff_ms, CUTOFF);
    assert_eq!(explanation.window_start_ms, END - 60_000);
    assert_eq!(explanation.window_end_ms, END);
    assert!(explanation.source_admitted && explanation.source_qualified);
    assert_eq!(explanation.process_confirmed, confirmed);
    let h = &explanation.hypotheses[usize::from(passive)];
    assert_eq!(h.source_state, SourceState::Established);
    assert_eq!(h.price_state, PriceState::SameDirection);
    assert_eq!(h.quantity_basis, if passive { "nq" } else { "q" });
    assert_eq!(h.side, if passive { Side::PassiveBid } else { Side::ActiveBuy });
    if passive {
        let p = h.passive.as_ref().unwrap();
        assert_eq!(p.matched_normal_notional_usd, 1_000_000.0);
        assert_eq!(p.replenished_normal_notional_usd, 250_000.0);
        assert_eq!(p.paired_side_normal_notional_usd, Some(2_000_000.0));
        assert_eq!(p.covered_duration_ms, Some(59_940));
    } else { assert_eq!(h.persistence.as_ref().unwrap().observed_bins, 6); }
    let encoded = serde_json::to_value(context).unwrap();
    let decoded: TraderCaseContext = serde_json::from_value(encoded.clone()).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), encoded);
    let mut new_parent = serde_json::to_value(&snapshot).unwrap();
    new_parent["cases"][0].as_object_mut().unwrap().remove("behaviorExplanation");
    assert_eq!(new_parent, serde_json::to_value(&old).unwrap(), "explanation must not change legacy parent");
    json!({
        "id": format!("{prefix}_{stage}"), "synthetic": true,
        "construction": if passive { "synthetic_typed_discovery_measurements_pass_actual_supports_discovery_no_tracker_replay" } else { "synthetic_moderate_source_passes_actual_sustained_admission" },
        "clock": { "windowStartMs": END - 60_000, "windowEndMs": END,
            "eventAtMs": latest.ts, "sourceKnownAtMs": input.source_known_at_ms,
            "evidenceCutoffMs": CUTOFF, "observedAtMs": CUTOFF, "researchCollectionAnchorMs": CUTOFF },
        "source": latest, "sourceRows": rows,
        "gradeAnchor": { "synthetic": true, "sourceEventId": input.source_event_id,
            "gradeProcessId": grade_process_id, "causalCutoffMs": END, "canonicalGrade": "A",
            "provenance": "test_only_typed_GradeAssociation_validated_by_ContextInputs_and_projected_by_build_snapshot_with_source" },
        "context": context,
        "verification": { "typedSerdeRoundtrip": true, "legacyParentUnchanged": true,
            "actualSourceQualified": true, "sourceProcessWindowIdentityMatched": true },
    })
}

#[test]
fn export_full_rust_generated_synthetic_contract() {
    assert_eq!(END.rem_euclid(60_000), 0, "UTC closed minute");
    assert_eq!(END.rem_euclid(4 * 60 * 60 * 1_000), 30 * 60 * 1_000);
    assert_eq!(CUTOFF.div_euclid(14_400_000), (CUTOFF - 900_000).div_euclid(14_400_000));
    assert!(5_000 <= CUTOFF - END && CUTOFF - END < 10_000);
    let fixture = json!({
        "schemaVersion": "behavior_explanation_full_synthetic_v1", "synthetic": true,
        "generator": "tests/behavior_explanation_export_tests.rs::export_full_rust_generated_synthetic_contract",
        "constructor": "build_execution_processes -> build_snapshot_with_source -> serde_json",
        "sampleSemantics": "synthetic_engineering_contract_not_natural_market_or_prediction_validation",
        "clock": { "windowEndMs": END, "evidenceCutoffMs": CUTOFF,
            "researchCollectionAnchorMs": CUTOFF, "sourceClosureDelayMs": 5_000, "featureRetentionMs": 10_000 },
        "cases": [exported_case(false, true), exported_case(false, false), exported_case(true, true), exported_case(true, false)],
    });
    println!("P12_SYNTHETIC_FULL_DTO={}", serde_json::to_string(&fixture).unwrap());
}
