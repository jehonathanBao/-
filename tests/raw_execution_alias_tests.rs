use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    behavior_process::BehaviorProcessState,
    config::ContractWhaleRuntimeConfig,
    execution_process::{build_execution_processes, evaluate_source_admission, ExecutionPricePoint},
    sustained_flow::{candidates, sampled_sustained_candidates, SustainedProcessTracker},
    types::{ContractFlowBucket, ContractWhaleSignal, ContractWhaleSourceRole},
};

const END: i64 = 1_791_234_000_000;

fn raw_history() -> Vec<ContractFlowBucket> {
    (0..10_800)
        .map(|second| {
            // A stable ordinary 20% sell bias is the prior baseline. The final
            // two closed minutes have an anomalous 60% buy bias. The aggregate
            // five-minute participation stays below 15%, so both real producers
            // select 60s instead of moving to a longer horizon.
            let active = second >= 10_680;
            let price = if active {
                80_000.0 * (1.0 + (second - 10_680) as f64 / 120.0 * 0.004)
            } else {
                80_000.0
            };
            let buy = if active { 0.016 } else { 0.008 };
            let sell = if active { 0.004 } else { 0.012 };
            ContractFlowBucket {
                ts_bucket: END - (10_800 - second) * 1_000,
                exchange: "binance".into(),
                symbol: "BTC".into(),
                source_role: ContractWhaleSourceRole::Primary,
                buy_volume_btc: buy,
                sell_volume_btc: sell,
                buy_notional_usd: buy * price,
                sell_notional_usd: sell * price,
                trade_count: 40,
                max_single_trade_btc: 0.0005,
                vwap: Some(price),
                ..Default::default()
            }
        })
        .collect()
}

fn add_aligned_spot(row: &mut ContractWhaleSignal) {
    row.spot_confirmation.status = "confirmed".into();
    row.spot_confirmation.confirmation_type = "confirms_contract_direction".into();
    row.spot_confirmation.direction = "buy".into();
    row.spot_confirmation.score = 80;
    row.spot_confirmation.latest_signal_at = Some(row.ts);
}

fn price_path(now: i64) -> Vec<ExecutionPricePoint> {
    (END - 180_000..=now)
        .step_by(1_000)
        .map(|ts| ExecutionPricePoint {
            ts_ms: ts,
            price: if ts < END - 120_000 {
                80_000.0
            } else {
                80_000.0 * (1.0 + ((ts - (END - 120_000)) as f64 / 120_000.0).min(1.0) * 0.004)
            },
        })
        .collect()
}

#[test]
fn qualified_raw_closed_windows_are_not_hidden_by_formal_source_aliases() {
    let buckets = raw_history();
    let config = ContractWhaleRuntimeConfig::default();
    let mut formal_tracker = SustainedProcessTracker::default();
    let mut raw = Vec::new();
    let mut formal = Vec::new();
    for end in [END - 60_000, END] {
        let mut original = candidates(&buckets, "BTC", end, 0, &Default::default(), &config);
        let mut independent = sampled_sustained_candidates(
            &buckets, "BTC", end, 0, &Default::default(), &config,
        );
        assert_eq!(original.len(), 1);
        assert_eq!(independent.len(), 1);
        assert_eq!(original[0].window_sec, 60);
        assert_eq!(independent[0].window_sec, 60);
        assert_eq!(original[0].total_volume_btc, independent[0].total_volume_btc);
        assert_eq!(original[0].net_volume_btc, independent[0].net_volume_btc);
        add_aligned_spot(&mut original[0]);
        add_aligned_spot(&mut independent[0]);
        formal_tracker.attach(&mut original[0]);
        assert!(original[0].id.starts_with("cwm-process:BTC:"));
        assert!(!evaluate_source_admission(&original[0]).source_admitted);
        assert!(evaluate_source_admission(&independent[0]).source_qualified);
        raw.extend(independent);
        formal.extend(original);
    }
    let now = END + 30_000;
    let prices = price_path(now);
    let latest_raw_id = raw.last().unwrap().id.clone();
    let raw_only = build_execution_processes(&raw, &prices, now);
    assert_eq!(raw_only.len(), 1);
    assert_eq!(raw_only[0].process.state, BehaviorProcessState::Confirmed);
    assert_eq!(raw_only[0].process.independent_windows, 2);

    let mut mixed = formal;
    mixed.extend(raw);
    for reverse in [false, true] {
        if reverse {
            mixed.reverse();
        }
        let actual = build_execution_processes(&mixed, &prices, now);
        let process = actual.iter().find(|row| row.process.latest_source_event_id == latest_raw_id)
            .expect("raw latest observation must remain attributable");
        assert_eq!(process.process.state, BehaviorProcessState::Confirmed,
            "unqualified formal aliases must not consume qualified raw windows: {:?}",
            process.process.windows);
        assert_eq!(process.process.independent_windows, 2,
            "same-window aliases must neither hide nor double-count execution");
    }
}

#[test]
fn same_amounts_do_not_erase_a_distinct_supported_passive_hypothesis() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
        passive_execution::PassiveExecutionEvidence,
        types::ContractWhaleStructureInterpretation,
    };
    let mut buckets = raw_history();
    for row in &mut buckets {
        row.buy_volume_btc *= 100.0;
        row.sell_volume_btc *= 100.0;
        row.buy_notional_usd *= 100.0;
        row.sell_notional_usd *= 100.0;
        row.max_single_trade_btc *= 100.0;
    }
    let mut sources = Vec::new();
    for end in [END - 60_000, END] {
        let mut raw = sampled_sustained_candidates(
            &buckets, "BTC", end, 0, &Default::default(), &Default::default()).remove(0);
        add_aligned_spot(&mut raw);
        let mut passive = raw.clone();
        passive.id = format!("cwm-process:BTC:passive:{end}");
        passive.classification_v2.structure_interpretation =
            ContractWhaleStructureInterpretation::UpsideSuppression;
        passive.price_move_pct = Some(0.0);
        passive.spot_confirmation.direction = "sell".into();
        passive.passive_execution = Some(PassiveExecutionEvidence {
            discovery: None,
            version: "binance_passive_visible_v2".into(),
            status: "supported".into(), side: "sell".into(),
            window_sec: 60, assessed_at_ms: passive.ts, coverage: 1.0,
            coverage_semantics: "activity_slot_coverage_not_feed_completeness".into(),
            independent_bins: 6, matched_notional_usd: 2_000_000.0,
            replenished_notional_usd: 1_000_000.0,
            reasons: vec!["visible_normal_quantity_transaction_clock".into()],
        });
        assert!(passive.passive_execution.as_ref().unwrap().supports_visible(&passive));
        sources.extend([raw, passive]);
    }
    let now = END + 30_000;
    let output = build_execution_processes(&sources, &price_path(now), now);
    assert!(output.iter().any(|p| p.process.behavior == "upside_suppression"),
        "equal aggregate amounts cannot erase distinct passive execution evidence");
    assert!(output.iter().any(|p| p.process.behavior == "persistent_buy_pressure"));
}

#[test]
fn inadmissible_raw_alias_cannot_remove_a_legal_formal_observation() {
    let buckets = raw_history();
    let mut raw = sampled_sustained_candidates(
        &buckets, "BTC", END, 0, &Default::default(), &Default::default()).remove(0);
    add_aligned_spot(&mut raw);
    assert!(evaluate_source_admission(&raw).source_qualified);
    let mut formal = candidates(
        &buckets, "BTC", END, 0, &Default::default(), &Default::default()).remove(0);
    let mut tracker = SustainedProcessTracker::default();
    tracker.attach(&mut formal);
    let formal_id = formal.id.clone();
    raw.execution_enabled = true;
    let now = END + 30_000;
    let output = build_execution_processes(&[formal, raw], &price_path(now), now);
    assert!(output.iter().any(|p| p.process.source_event_ids.contains(&formal_id)),
        "an execution-enabled raw row must not erase a legal formal observation");
}
