#![recursion_limit = "512"]
#[path = "support/trader_context_inputs.rs"]
mod inputs;
use btc_toxic_flow_monitor_rs::{
    contract_whale_monitor::{
        behavior_process::{
            behavior_phase_metadata, build_behavior_processes, decorate_behavior_transition,
            BehaviorProcessTransition,
        },
        trader_context::{lifecycle::*, snapshot::build_snapshot, types::*},
        types::ContractWhaleSignal,
    },
    storage::trader_context_repo as repo,
};
use serde_json::{json, Value};
#[test]
fn future_update_completion_cannot_reorder_an_earlier_case_summary() {
    let (s, signal, p) = fixture();
    let a = anchor(&s, &signal, &p);
    let mut b = a.clone();
    b.message_id = "123456789012345002".into();
    b.delivery_ack_at_ms += 100;
    let c = rusqlite::Connection::open_in_memory().unwrap();
    repo::initialize(&c).unwrap();
    repo::record_anchor(&c, &a).unwrap();
    repo::record_anchor(&c, &b).unwrap();
    repo::claim_update_intent(&c, &b, inputs::NOW + 900).unwrap();
    repo::claim_update_intent(&c, &a, inputs::NOW + 1000).unwrap();
    repo::finish_update(&c, &a, "applied", inputs::NOW + 1100).unwrap();
    let before = repo::message_update(&c, &a.case_id, inputs::NOW + 1200, true).unwrap();
    assert_eq!(before.status, "applied");
    repo::finish_update(&c, &b, "applied", inputs::NOW + 2000).unwrap();
    let after = repo::message_update(&c, &a.case_id, inputs::NOW + 1200, true).unwrap();
    assert_eq!(before.status, after.status);
    assert_eq!(before.observed_at_ms, after.observed_at_ms);
    assert_eq!(before.updated_at_ms, after.updated_at_ms);
}
fn fixture() -> (TraderContextSnapshot, ContractWhaleSignal, Value) {
    let mut i = inputs::input();
    let end = inputs::NOW - 30000;
    let rows = [
        inputs::moderate("a", end - 60000, true),
        inputs::moderate("b", end, true),
    ];
    let mut signal = rows[1].clone();
    let mut p = build_behavior_processes(&rows, inputs::NOW).pop().unwrap();
    p.state=btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_process::BehaviorProcessState::Confirmed;
    p.process_id = format!(
        "cwm-behavior:BTC:persistent_buy_pressure:{}",
        p.started_at_ms
    );
    p.behavior = "persistent_buy_pressure".into();
    p.direction_bias = "bullish".into(); /* Unit linkage fixture only; not evidence of market confirmation. */
    let t = BehaviorProcessTransition {
        process: p,
        transition_key: "local-envelope-fixture".into(),
        fresh_independent_windows: 2,
    };
    assert!(
        decorate_behavior_transition(&mut signal, &t, inputs::NOW),
        "fixture process: {:?}",
        t.process
    );
    let phase = behavior_phase_metadata(&signal).unwrap();
    signal.impact_level = Some("A".into());
    signal.impact_grade_state = Some("confirmed".into());
    signal.impact_grade_version = Some("btc_behavior_grade_v1".into());
    i.grade = Some(GradeAssociation {
        source_event_id: signal.id.clone(),
        grade_process_id: phase.process_id,
        causal_cutoff_ms: signal.ts + 1,
        grade: "A".into(),
    });
    let s = build_snapshot(&i).unwrap();
    let payload = json!({"content":"original unchanged","allowed_mentions":{"parse":[],"users":["123456789012345678"]},"embeds":[{"title":"原事件评级 A","description":"原有行为说明","fields":[]} ]});
    (s, signal, payload)
}
fn anchor(
    s: &TraderContextSnapshot,
    signal: &ContractWhaleSignal,
    payload: &Value,
) -> ContextAnchor {
    let c = s.cases[0].clone();
    ContextAnchor {
        case_identity_version: "cwm_execution_process_v2".into(),
        grade_process_id: c.grade_process_id.clone(),
        execution_process_id: Some(c.case_id.clone()),
        association_status: "context_attached_at_send".into(),
        source_event_at_ms: signal.ts,
        send_started_at_ms: inputs::NOW + 100,
        delivery_rule_version: "btc_behavior_grade_v1".into(),
        direction_basis: "delivered_pressure_hypothesis".into(),
        context_at_delivery: Some(c.clone()),
        message_embeds: payload["embeds"].as_array().unwrap().clone(),
        platform: "discord".into(),
        message_id: "123456789012345001".into(),
        channel_id: "223456789012345678".into(),
        route_key: "a".repeat(64),
        case_id: c.case_id,
        source_event_id: signal.id.clone(),
        stage: "confirmed".into(),
        rule_version: VERSION.into(),
        delivery_ack_at_ms: inputs::NOW + 200,
        context_as_of_ms: Some(inputs::NOW),
        direction: Direction::Bullish,
        reference_price: Metric::observed(
            100.4,
            "USD",
            "monitor_btc_composite_mid",
            inputs::NOW,
            inputs::NOW,
            inputs::NOW + 200,
        ),
    }
}
#[test]
fn reused_source_id_with_a_different_event_cutoff_cannot_attach_context() {
    let (s, mut signal, p) = fixture();
    signal.ts += 1;
    let e = enrich(&s, &signal, p.clone(), inputs::NOW + 100);
    assert!(e.used_context.is_none());
    assert_eq!(e.payload, p);
}
#[test]
fn explanation_uses_same_case_source_grade_version_and_clock_without_route_or_mention_changes() {
    let (s, signal, p) = fixture();
    let e = enrich(&s, &signal, p.clone(), inputs::NOW + 100);
    assert!(e.used_context.is_some());
    assert_eq!(e.as_of_ms, Some(inputs::NOW));
    assert_eq!(e.payload["content"], p["content"]);
    assert_eq!(e.payload["allowed_mentions"], p["allowed_mentions"]);
    let text = e.payload.to_string();
    assert!(text.contains(VERSION));
    assert!(text.contains(&s.cases[0].case_id));
    assert!(text.contains(CONTEXT_FIELD));
    assert_eq!(e.payload["embeds"][0]["title"], p["embeds"][0]["title"]);
}
#[test]
fn absent_expired_foreign_source_or_grade_never_suppresses_or_modifies_original_message() {
    let (s, signal, p) = fixture();
    for mode in 0..5 {
        let mut s = s.clone();
        match mode {
            0 => s.cases.clear(),
            1 => s.expires_at_ms = Some(inputs::NOW + 100),
            2 => s.cases[0].source_event_id = "another".into(),
            3 => s.cases[0].canonical_grade = Some("B".into()),
            _ => s.version = "foreign".into(),
        };
        let e = enrich(&s, &signal, p.clone(), inputs::NOW + 100);
        assert!(e.used_context.is_none());
        assert_eq!(e.payload, p);
    }
}
#[test]
fn extra_explanation_cannot_make_platform_reject_a_qualified_original() {
    let (s, signal, mut p) = fixture();
    p["embeds"][0]["fields"] = Value::Array(
        (0..25)
            .map(|i| json!({"name":format!("original {i}"),"value":"kept"}))
            .collect(),
    );
    let e = enrich(&s, &signal, p.clone(), inputs::NOW + 100);
    assert_eq!(e.payload, p);
    assert!(e.used_context.is_none());
}
#[test]
fn invalidation_edits_only_bound_original_and_cannot_reanchor_or_ping() {
    let (s, signal, p) = fixture();
    let a = anchor(&s, &signal, &p);
    let mut c = s.cases[0].clone();
    c.behavior_stage = "invalidated".into();
    c.current_price_validation = "invalidated".into();
    c.direction = Direction::Unknown;
    let update = invalidation_update(&a, &c, inputs::NOW + 1000, inputs::NOW + 1100)
        .expect("verified invalidation was not explained");
    assert_eq!(update["allowed_mentions"]["parse"], json!([]));
    assert!(update.get("content").is_none());
    assert_eq!(a.delivery_ack_at_ms, inputs::NOW + 200);
    c.case_id = "another".into();
    assert!(invalidation_update(&a, &c, inputs::NOW + 1000, inputs::NOW + 1100).is_none());
}
#[test]
fn persisted_intent_is_unique_and_prevents_blind_update_retry() {
    let (s, signal, p) = fixture();
    let a = anchor(&s, &signal, &p);
    let c = rusqlite::Connection::open_in_memory().unwrap();
    repo::initialize(&c).unwrap();
    repo::record_anchor(&c, &a).unwrap();
    assert!(repo::claim_update_intent(&c, &a, inputs::NOW + 1000).unwrap());
    assert!(!repo::claim_update_intent(&c, &a, inputs::NOW + 2000).unwrap());
    let n: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM contract_trader_context_anchors",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1);
    assert_eq!(
        repo::message_update(&c, &a.case_id, inputs::NOW + 1500, true)
            .unwrap()
            .status,
        "update_unknown"
    );
    repo::finish_update(&c, &a, "applied", inputs::NOW + 2000).unwrap();
    assert_eq!(
        repo::message_update(&c, &a.case_id, inputs::NOW + 1500, true)
            .unwrap()
            .status,
        "update_unknown"
    );
    assert_eq!(
        repo::message_update(&c, &a.case_id, inputs::NOW + 2500, true)
            .unwrap()
            .status,
        "applied"
    );
    assert!(repo::pending_update_anchors(&c, &a.case_id, inputs::NOW)
        .unwrap()
        .is_empty());
    assert_eq!(
        repo::load_anchor(&c, "discord", &a.message_id)
            .unwrap()
            .unwrap()
            .delivery_ack_at_ms,
        a.delivery_ack_at_ms
    );
}
#[test]
fn initial_send_explicitly_withdraws_already_invalidated_price_direction() {
    let (mut s, signal, p) = fixture();
    let c = &mut s.cases[0];
    c.direction = Direction::Unknown;
    c.current_price_validation = "invalidated".into();
    c.opportunity.as_mut().unwrap().state = OpportunityState::InsufficientEvidence;
    let e = enrich(&s, &signal, p.clone(), inputs::NOW + 100);
    assert!(e.used_context.is_some());
    let text = e.payload.to_string();
    assert!(text.contains("原价格方向已撤销"));
    assert!(text.contains("价格已否定原观察"));
    assert_eq!(e.payload["embeds"][0]["title"], p["embeds"][0]["title"]);
}
#[test]
fn public_receipt_details_exclude_routing_and_keep_horizon_counts_separate() {
    let (s, signal, p) = fixture();
    let a = anchor(&s, &signal, &p);
    let c = rusqlite::Connection::open_in_memory().unwrap();
    repo::initialize(&c).unwrap();
    repo::record_anchor(&c, &a).unwrap();
    let (rows, bad) = repo::receipt_outcomes(&c, &a.case_id, inputs::NOW + 1000).unwrap();
    assert!(!bad);
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|r| r.status == "pending"));
    let json = serde_json::to_string(&rows).unwrap();
    for private in [&a.message_id, &a.channel_id, &a.route_key] {
        assert!(!json.contains(private));
    }
    assert!(!json.contains("messageEmbeds"));
    let summary = repo::evaluation_summary(&c, &a.case_id, inputs::NOW + 1000)
        .unwrap()
        .unwrap();
    assert_eq!(summary.message_count, 1);
    assert_eq!(summary.pending, 3);
}

use repo::with_snapshot_read_view as read_receipt_view;
#[test]
fn r64_receipt_view_is_coherent_across_concurrent_delivery_commit(){
 let path=std::env::temp_dir().join(format!("r64-view-{}.sqlite",uuid::Uuid::new_v4()));
 let mut reader=rusqlite::Connection::open(&path).unwrap();reader.execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=100;").unwrap();repo::initialize(&reader).unwrap();
 let (s,signal,p)=fixture();let a=anchor(&s,&signal,&p);repo::record_anchor(&reader,&a).unwrap();
 let cutoff=inputs::NOW+1200;let case=a.case_id.clone();
 let view=|c:&rusqlite::Connection|->anyhow::Result<Value>{Ok(json!({"summary":repo::evaluation_summary(c,&case,cutoff)?,"outcomes":repo::receipt_outcomes(c,&case,cutoff)?,"update":repo::message_update(c,&case,cutoff,false)?}))};
 let before=view(&reader).unwrap();let writer=rusqlite::Connection::open(&path).unwrap();writer.busy_timeout(std::time::Duration::from_millis(100)).unwrap();reader.execute_batch("PRAGMA query_only=ON").unwrap();
 let got=read_receipt_view(&mut reader,|c|{
  let summary=repo::evaluation_summary(c,&case,cutoff)?;
  let mut b=a.clone();b.message_id="123456789012345002".into();b.delivery_ack_at_ms+=100;
  repo::record_anchor(&writer,&b)?;repo::claim_update_intent(&writer,&b,inputs::NOW+900)?;repo::finish_update(&writer,&b,"applied",inputs::NOW+1100)?;
  Ok(json!({"summary":summary,"outcomes":repo::receipt_outcomes(c,&case,cutoff)?,"update":repo::message_update(c,&case,cutoff,false)?}))
 }).unwrap();assert_eq!(got,before,"one display cannot mix receipt versions");assert!(reader.is_autocommit());let after=read_receipt_view(&mut reader,view).unwrap();assert_ne!(after,before);assert_eq!(after["summary"]["messageCount"],2);assert_eq!(after["update"]["status"],"applied");drop(writer);drop(reader);std::fs::remove_file(path).unwrap();
}
#[test]
fn r64_receipt_read_view_releases_snapshot_after_error_and_panic(){
 let mut c=rusqlite::Connection::open_in_memory().unwrap();c.execute_batch("CREATE TABLE witness(v);INSERT INTO witness VALUES(1);PRAGMA query_only=ON").unwrap();
 let error=read_receipt_view(&mut c,|r|->anyhow::Result<()>{let _:i64=r.query_row("SELECT v FROM witness",[],|r|r.get(0))?;anyhow::bail!("fixture_abort")});assert!(error.is_err());assert!(c.is_autocommit());
 let panic=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||{let _:anyhow::Result<()>=read_receipt_view(&mut c,|r|{let _:i64=r.query_row("SELECT v FROM witness",[],|r|r.get(0))?;panic!("fixture_panic")});}));assert!(panic.is_err());assert!(c.is_autocommit());assert_eq!(c.query_row("SELECT v FROM witness",[],|r|r.get::<_,i64>(0)).unwrap(),1);
}
