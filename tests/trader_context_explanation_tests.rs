#![recursion_limit="512"]
#[path="support/trader_context_inputs.rs"] mod inputs;
use btc_toxic_flow_monitor_rs::contract_whale_monitor::{trader_context::{
    snapshot::{build_snapshot,build_snapshot_with_source},types::*,explanation::*},types::ContractWhaleSignal};
fn source()->ContractWhaleSignal {inputs::moderate("b",inputs::NOW-30000,true)}
fn explanation(i:&ContextInputs,s:&ContractWhaleSignal)->BehaviorExplanation {
    build_snapshot_with_source(i,Some(s)).unwrap().cases.remove(0).behavior_explanation.unwrap()
}
fn path(i:&ContextInputs,bps:f64)->VenuePriceResponse {
    let end=i.source_at_ms+1;let start=end-60000;
    let endpoint=|t,price|VenuePriceEndpoint {price,transaction_at_ms:t,event_at_ms:t,received_at_ms:t+1,
        observed_at_ms:t+2,sample_commit_witness_at_ms:t+3,activation_fence_ms:(t+5000)/5000*5000,boundary_distance_ms:0};
    VenuePriceResponse {return_convention:Some("simple_bps".into()),price_eligibility:Some("validated_aggtrade_including_zero_normal_quantity".into()),
        venue:"binance".into(),market:"perp".into(),basis:"last_executed_trade_price".into(),window_start_at_ms:start,window_end_at_ms:end,
        start:Some(endpoint(start,100.0)),end:Some(endpoint(end,100.0*(1.0+bps/10000.0))),native_slot_coverage:Some(1.0),
        observed_native_slots:24,expected_native_slots:24,max_native_gap_ms:Some(2500),
        response_bps:Metric::observed(bps,"bps","binance_perp_last_price_basis_not_mid",end,end+5000,i.cutoff_ms),sampling_semantics:"fixture".into()}
}
#[test]
fn legacy_wrapper_and_old_json_do_not_gain_evidence_and_parent_is_identical() {
    let i=inputs::input();let source=source();
    let old=build_snapshot(&i).unwrap();assert!(old.cases[0].behavior_explanation.is_none());
    let old_json=serde_json::to_value(&old).unwrap();assert!(old_json["cases"][0].get("behaviorExplanation").is_none());
    let decoded:TraderContextSnapshot=serde_json::from_value(old_json.clone()).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(),old_json);
    let mut new=serde_json::to_value(build_snapshot_with_source(&i,Some(&source)).unwrap()).unwrap();
    new["cases"][0].as_object_mut().unwrap().remove("behaviorExplanation");assert_eq!(new,old_json);
}
#[test]
fn weak_large_flow_is_not_passive_pairing_and_composite_acceptance_is_not_last_acceptance() {
    let mut i=inputs::input();i.venue_price_paths.push(path(&i,0.0));
    let mut s=source();s.price_move_pct=Some(0.0);s.total_notional_usd=9_000_000.0;
    let e=explanation(&i,&s);
    assert!(e.source_admitted);assert!(!e.source_qualified);assert!(e.process_confirmed);
    assert_eq!(e.hypotheses[0].source_state,SourceState::Established);
    assert_eq!(e.hypotheses[0].price_state,PriceState::WeakOrOpposing);
    assert_eq!(e.hypotheses[0].price_basis,"binance_perp_last");
    assert_eq!(e.hypotheses[1].source_state,SourceState::Missing);
    assert!(e.hypotheses[1].passive.is_none());
    assert!(e.hypotheses[1].alternatives.contains(&"weak_response_without_passive_pairing".into()));
    assert!(e.hypotheses[0].missing.contains(&"same_venue_frozen_range_acceptance_unavailable".into()));
    assert_eq!(e.process_price_basis,"monitor_btc_composite_mid");assert!(!e.same_venue_acceptance_proven);
}
#[test]
fn exact_identity_window_and_nested_knowledge_are_required() {
    let i=inputs::input();let s=source();
    for kind in 0..7 {
        let mut bad=s.clone();match kind {
            0=>bad.id="neighbor".into(),1=>bad.symbol="ETH".into(),2=>bad.window_sec=300,
            3=>bad.ts+=1,4=>{bad.main_exchange=Some("okx".into());bad.active_contract_sources=vec!["okx".into()];},
            5=>bad.passive_execution=Some(btc_toxic_flow_monitor_rs::contract_whale_monitor::passive_execution::PassiveExecutionEvidence {
                assessed_at_ms:i.cutoff_ms+1,..Default::default()}),
            _=>bad.spot_confirmation.latest_signal_at=Some(i.cutoff_ms+1),
        }
        let rejected=build_snapshot_with_source(&i,Some(&bad)).unwrap();
        assert!(rejected.cases[0].behavior_explanation.is_none(),"kind {kind}");
        assert!(rejected.cases[0].missing_reasons.contains(&"behavior_source_rejected_identity_or_knowledge".into()));
        let mut v=serde_json::to_value(&rejected).unwrap();
        v["cases"][0]["missingReasons"].as_array_mut().unwrap().retain(|r|r!="behavior_source_rejected_identity_or_knowledge");
        assert_eq!(v,serde_json::to_value(build_snapshot(&i).unwrap()).unwrap());
    }
    let before=serde_json::to_vec(&explanation(&i,&s)).unwrap();
    assert_eq!(before,serde_json::to_vec(&explanation(&i,&s)).unwrap());
}
#[test]
fn only_valid_same_venue_same_window_simple_price_is_projected() {
    let mut i=inputs::input();let s=source();
    // Composite is accepted by the parent but no last-price evidence exists.
    assert_eq!(explanation(&i,&s).hypotheses[0].price_state,PriceState::Unknown);
    i.venue_price_paths.push(path(&i,10.0));
    assert_eq!(explanation(&i,&s).hypotheses[0].price_state,PriceState::SameDirection);
    for variant in 0..5 {
        let mut j=i.clone();let p=&mut j.venue_price_paths[0];match variant {
            0=>p.basis="composite_mid".into(),1=>p.return_convention=Some("log".into()),
            2=>p.window_start_at_ms+=1,3=>p.end.as_mut().unwrap().activation_fence_ms=i.cutoff_ms+5000,
            _=>p.max_native_gap_ms=Some(20000),
        }
        assert_eq!(explanation(&j,&s).hypotheses[0].price_state,PriceState::Unknown);
    }
    let mut multi=s.clone();multi.active_contract_sources.push("okx".into());
    let e=explanation(&i,&multi);assert_eq!(e.hypotheses[0].price_state,PriceState::Unknown);
    assert!(e.hypotheses[0].missing.contains(&"source_price_scope_mismatch".into()));
    assert_eq!(e.hypotheses[0].quantity_basis,"unknown");
    let mut empty=s.clone();empty.active_contract_sources.clear();empty.exchanges.clear();
    let e=explanation(&i,&empty);assert_eq!(e.hypotheses[0].price_state,PriceState::Unknown);
    assert_eq!(e.hypotheses[0].quantity_basis,"unknown");
    assert_eq!(e.window_start_ms,i.source_at_ms+1-60000);assert_eq!(e.window_end_ms,i.source_at_ms+1);
}
#[test]
fn timing_uses_known_composite_anchors_and_unsigned_change() {
    let mut i=inputs::input();let s=source();
    assert_eq!(explanation(&i,&s).timing.confirmation_delay_ms,None);
    i.confirmed_at_ms=Some(i.first_seen_at_ms+10000);i.confirmed_price=Some(inputs::price(i.first_seen_at_ms+10000,99.0));
    let e=explanation(&i,&s);assert_eq!(e.timing.confirmation_delay_ms,Some(10000));
    assert_eq!(e.timing.price_change_usd,Some(-1.0));assert!((e.timing.price_change_bps.unwrap()+100.0).abs()<1e-8);
    for variant in 0..4 {
        let mut j=i.clone();match variant {
            0=>j.confirmed_at_ms=Some(i.cutoff_ms+1),1=>j.confirmed_at_ms=Some(i.first_seen_at_ms-1),
            2=>j.confirmed_price.as_mut().unwrap().source="binance_perp_last".into(),
            _=>j.confirmed_price.as_mut().unwrap().received_at_ms=i.cutoff_ms+1,
        }
        let t=explanation(&j,&s).timing;assert_eq!(t.confirmation_delay_ms,None);assert_eq!(t.price_change_bps,None);
    }
}
#[test]
fn invalidation_expiry_gap_and_read_clock_withdraw_without_reversal_or_raw_codes() {
    let s=source();let i=inputs::input();
    for (state,status,expected) in [
        (btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_process::BehaviorProcessState::Invalidated,"invalidated",Availability::Invalidated),
        (btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_process::BehaviorProcessState::Expired,"source_expired",Availability::Expired)] {
        let mut j=i.clone();let p=j.execution.as_mut().unwrap();p.process.state=state;p.market_validation.status=status.into();
        let snapshot=build_snapshot_with_source(&j,Some(&s)).unwrap();assert_eq!(snapshot.cases[0].direction,Direction::Unknown);
        assert_eq!(snapshot.cases[0].behavior_explanation.as_ref().unwrap().availability,expected);
    }
    let mut gap=i.clone();gap.execution.as_mut().unwrap().market_validation.missing_evidence.push("continuous_price_partial_closed_slot_path".into());
    gap.execution.as_mut().unwrap().process.supporting_evidence.push("rawToken=/private/path".into());
    let e=explanation(&gap,&s);assert_eq!(e.availability,Availability::Gap);
    assert!(!serde_json::to_string(&e).unwrap().contains("rawToken"));
    let mut snapshot=build_snapshot_with_source(&i,Some(&s)).unwrap();snapshot.calculated_at_ms=Some(i.cutoff_ms+1);snapshot.published_at_ms=Some(i.cutoff_ms+1);
    let frozen=serde_json::to_vec(&snapshot).unwrap();let rt=btc_toxic_flow_monitor_rs::contract_whale_monitor::trader_context::TraderContextRuntime::default();
    assert!(rt.publish(snapshot,i.cutoff_ms+1));let stale=rt.snapshot(true,i.cutoff_ms+11000);
    assert_eq!(stale.cases[0].direction,Direction::Unknown);
    assert_eq!(stale.cases[0].behavior_explanation.as_ref().unwrap().availability,Availability::Stale);
    let fresh=rt.snapshot(true,i.cutoff_ms+2);assert_eq!(fresh.cases[0].behavior_explanation.as_ref().unwrap().availability,Availability::Available);
    assert!(frozen.len()<65536);
}

#[test]
fn p11_review_visible_v2_does_not_promote_unvalidated_discovery_fields() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
        passive_execution::{PassiveExecutionEvidence,PassiveSideDiscovery},
        execution_process::{build_execution_processes,evaluate_source_admission},
        types::ContractWhaleStructureInterpretation,
    };
    let mut s=source();s.sustained_flow=None;s.price_move_pct=Some(0.0);
    s.classification_v2.structure_interpretation=ContractWhaleStructureInterpretation::DownsideAbsorption;
    s.passive_execution=Some(PassiveExecutionEvidence {discovery:None,version:"binance_passive_visible_v2".into(),
        status:"supported".into(),side:"buy".into(),window_sec:60,assessed_at_ms:s.ts,coverage:1.0,
        coverage_semantics:"activity_slot_coverage_not_feed_completeness".into(),independent_bins:3,
        matched_notional_usd:1_000_000.0,replenished_notional_usd:250_000.0,
        reasons:vec!["visible_normal_quantity_transaction_clock".into()]});
    let diagnostic=evaluate_source_admission(&s);assert!(diagnostic.source_admitted&&diagnostic.source_qualified);
    let p=build_execution_processes(&[s.clone()],&[],inputs::NOW).pop().unwrap();
    let mut i=ContextInputs::observation(inputs::NOW,&s.id,s.ts).unwrap();i.execution=Some(p);
    let original=build_snapshot(&i).unwrap();
    for huge in [false,true] {
        let mut injected=s.clone();injected.passive_execution.as_mut().unwrap().discovery=Some(PassiveSideDiscovery {
            semantics:"unknown_injected_semantics".into(),paired_side_normal_notional_usd:if huge{9e15}else{-1.0},
            paired_total_normal_notional_usd:if huge{9e16}else{-2.0},taker_side_share:0.5,
            covered_duration_ms:if huge{9_000_000}else{-1},first_interval_start_ms:s.ts-50000,last_interval_end_ms:s.ts,
        });
        let e=injected.passive_execution.as_ref().unwrap();assert!(e.supports_visible(&injected));assert!(!e.supports_discovery(&injected));
        let d=evaluate_source_admission(&injected);assert_eq!(d.source_admitted,diagnostic.source_admitted);assert_eq!(d.source_qualified,diagnostic.source_qualified);
        let snapshot=build_snapshot_with_source(&i,Some(&injected)).unwrap();let h=&snapshot.cases[0].behavior_explanation.as_ref().unwrap().hypotheses[1];
        assert_eq!(h.source_state,SourceState::Established);let passive=h.passive.as_ref().unwrap();
        assert_eq!(passive.matched_normal_notional_usd,1_000_000.0);assert_eq!(passive.replenished_normal_notional_usd,250_000.0);
        assert_eq!(passive.paired_side_normal_notional_usd,None);assert_eq!(passive.paired_total_normal_notional_usd,None);assert_eq!(passive.covered_duration_ms,None);
        let mut value=serde_json::to_value(snapshot).unwrap();value["cases"][0].as_object_mut().unwrap().remove("behaviorExplanation");assert_eq!(value,serde_json::to_value(&original).unwrap());
    }
}

#[test]
fn p11_review_max_cases_near_case_payload_limit_archive_without_losing_parents() {
    use btc_toxic_flow_monitor_rs::storage::trader_context_repo as repo;
    let conn=rusqlite::Connection::open_in_memory().unwrap();repo::initialize(&conn).unwrap();
    let mut snapshot=TraderContextSnapshot::empty(DataState::Fresh,"");let mut total=0;
    for index in 0..MAX_CASES {
        let mut i=inputs::input();i.execution.as_mut().unwrap().process.process_id=format!("capacity-case:{index}");
        i.missing_reasons.push(String::new());
        let len=serde_json::to_vec(&build_snapshot(&i).unwrap().cases[0]).unwrap().len();
        i.missing_reasons[0]="x".repeat(65536-len);
        let old=build_snapshot(&i).unwrap();let parent_json=serde_json::to_vec(&old.cases[0]).unwrap();assert_eq!(parent_json.len(),65536);
        // Exact old cap is still admissible, including its real clocks/identity.
        assert!(repo::remember_context(&conn,&old.cases[0],i.cutoff_ms,i.cutoff_ms+1).unwrap());
        let s=build_snapshot_with_source(&i,Some(&source())).unwrap();
        let encoded=serde_json::to_vec(&s.cases[0]).unwrap();assert!(encoded.len()<=65536,"optional explanation exceeded unchanged per-case archive cap: {}",encoded.len());
        assert_eq!(encoded,parent_json,"only the new optional evidence may be omitted");
        assert!(s.cases[0].behavior_explanation.is_none());
        assert!(s.missing_reasons.contains(&"behavior_explanation_omitted_payload_limit".into()));
        assert!(!repo::remember_context(&conn,&s.cases[0],i.cutoff_ms,i.cutoff_ms+2).unwrap());
        snapshot.cases.extend(s.cases);total+=encoded.len();
    }
    assert_eq!(snapshot.cases.len(),MAX_CASES);
    let count:i64=conn.query_row("SELECT COUNT(*) FROM contract_trader_context_current",[],|r|r.get(0)).unwrap();assert_eq!(count,MAX_CASES as i64);
    let bad:i64=conn.query_row("SELECT COUNT(*) FROM contract_trader_context_current WHERE length(CAST(payload_json AS BLOB))>65536",[],|r|r.get(0)).unwrap();assert_eq!(bad,0);
    let body=serde_json::to_vec(&snapshot).unwrap();assert!(body.len()>65536);let decoded:TraderContextSnapshot=serde_json::from_slice(&body).unwrap();assert_eq!(decoded.cases.len(),MAX_CASES);
    println!("P11_REVIEW_CAPACITY max_cases={} parent_bytes={} encoded_snapshot_bytes={} per_case_cap=65536",MAX_CASES,total,body.len());
    // A normal case still retains the new explanation and archives unchanged.
    let normal=build_snapshot_with_source(&inputs::input(),Some(&source())).unwrap();assert!(normal.cases[0].behavior_explanation.is_some());
    assert!(repo::remember_context(&conn,&normal.cases[0],inputs::NOW,inputs::NOW+1).unwrap());
    let mut oversized=inputs::input();oversized.missing_reasons=vec!["x".repeat(65536)];
    let old=build_snapshot(&oversized).unwrap();let new=build_snapshot_with_source(&oversized,Some(&source())).unwrap();
    let old_error=repo::remember_context(&conn,&old.cases[0],inputs::NOW,inputs::NOW+3).unwrap_err().to_string();
    let new_error=repo::remember_context(&conn,&new.cases[0],inputs::NOW,inputs::NOW+3).unwrap_err().to_string();
    assert_eq!(old_error,"context_snapshot_payload_limit");assert_eq!(new_error,old_error);
}

#[test]
fn p11_review_rejected_source_reason_cannot_overflow_a_valid_parent() {
    use btc_toxic_flow_monitor_rs::storage::trader_context_repo as repo;
    let conn=rusqlite::Connection::open_in_memory().unwrap();repo::initialize(&conn).unwrap();
    let mut i=inputs::input();i.missing_reasons.push(String::new());
    let len=serde_json::to_vec(&build_snapshot(&i).unwrap().cases[0]).unwrap().len();
    i.missing_reasons[0]="x".repeat(65536-len);
    let parent=build_snapshot(&i).unwrap();let original=serde_json::to_vec(&parent.cases[0]).unwrap();assert_eq!(original.len(),65536);
    let mut bad=source();bad.id="wrong-source".into();
    let rejected=build_snapshot_with_source(&i,Some(&bad)).unwrap();assert!(rejected.cases[0].behavior_explanation.is_none());
    let encoded=serde_json::to_vec(&rejected.cases[0]).unwrap();assert_eq!(encoded.len(),65536);assert_eq!(encoded,original);
    assert!(rejected.missing_reasons.contains(&"behavior_source_rejected_identity_or_knowledge".into()));
    assert!(repo::remember_context(&conn,&rejected.cases[0],i.cutoff_ms,i.cutoff_ms+1).unwrap());
}
