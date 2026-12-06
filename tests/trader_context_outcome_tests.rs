use btc_toxic_flow_monitor_rs::{
    contract_whale_monitor::trader_context::{
        outcome::{evaluate, EVALUATION_VERSION},
        types::*,
    },
    storage::trader_context_repo as repo,
};
use rusqlite::Connection;
const ACK: i64 = 1_800_000_000_000;
fn anchor(message: &str, stage: &str) -> ContextAnchor {
    ContextAnchor {
        case_identity_version: "cwm_behavior_process_v1".into(),
        grade_process_id: Some("grade-btc:1".into()),
        execution_process_id: None,
        association_status: "context_unavailable".into(),
        source_event_at_ms: ACK - 10000,
        send_started_at_ms: ACK - 100,
        delivery_rule_version: "btc_behavior_grade_v1".into(),
        direction_basis: "delivered_pressure_hypothesis".into(),
        context_at_delivery: None,
        message_embeds: vec![],
        platform: "discord".into(),
        message_id: message.into(),
        channel_id: "223456789012345678".into(),
        route_key: "route:323456789012345678".into(),
        case_id: "grade-btc:1".into(),
        source_event_id: "source:1".into(),
        stage: stage.into(),
        rule_version: VERSION.into(),
        delivery_ack_at_ms: ACK,
        context_as_of_ms: None,
        direction: Direction::Bullish,
        reference_price: Metric::observed(
            100000.0,
            "USD",
            "monitor_btc_composite_mid",
            ACK - 1000,
            ACK - 500,
            ACK,
        ),
    }
}
fn path(f: impl Fn(i64) -> f64) -> Vec<ClockedPrice> {
    (2500..=900000)
        .step_by(2500)
        .map(|delta| ClockedPrice {
            source: "monitor_btc_composite_mid".into(),
            source_at_ms: ACK + delta,
            received_at_ms: ACK + delta,
            price: 100000.0 + f(delta),
        })
        .collect()
}
#[test]
fn receipt_relative_directional_space_and_first_observed_order() {
    let a = anchor("123456789012345001", "waiting");
    let p = path(|t| {
        if t <= 60000 {
            600.0 * t as f64 / 60000.0
        } else if t <= 120000 {
            -700.0
        } else {
            100.0
        }
    });
    assert_eq!(evaluate(&a, &p, ACK + 899999, 900).status, "pending");
    let o = evaluate(&a, &p, ACK + 900000, 900);
    assert_eq!(o.rule_version, EVALUATION_VERSION);
    assert_eq!(o.status, "complete");
    assert_eq!(o.mfe_usd, Some(600.0));
    assert_eq!(o.mae_usd, Some(700.0));
    assert_eq!(o.end_change_usd, Some(100.0));
    assert_eq!(o.favorable_500, Some(true));
    assert_eq!(o.adverse_500, Some(true));
    assert_eq!(o.first_touch, "favorable");
    assert!(o.favorable_first_at_ms.unwrap() < o.adverse_first_at_ms.unwrap());
    assert!(o
        .reason_codes
        .contains(&"costs_and_executable_prices_unavailable_no_profit_claim".into()));
}
#[test]
fn total_range_and_unknown_direction_do_not_become_directional_success() {
    let mut a = anchor("123456789012345001", "confirmed");
    let p = path(|t| if t < 450000 { -550.0 } else { 100.0 });
    let o = evaluate(&a, &p, ACK + 900000, 900);
    assert_eq!(o.status, "complete");
    assert_eq!(o.favorable_500, Some(false));
    assert_eq!(o.first_touch, "adverse");
    a.direction = Direction::Unknown;
    let o = evaluate(&a, &p, ACK + 900000, 900);
    assert_eq!(o.status, "complete");
    assert_eq!(o.favorable_500, None);
    assert_eq!(o.mfe_usd, None);
    assert_eq!(o.first_touch, "direction_unknown");
}
#[test]
fn coverage_max_gap_late_data_and_conflicting_ties_fail_closed() {
    let a = anchor("123456789012345001", "confirmed");
    let p = path(|_| 100.0);
    let sparse = p.iter().skip(20).cloned().collect::<Vec<_>>();
    assert_eq!(evaluate(&a, &sparse, ACK + 900000, 900).status, "unknown");
    let gap = p
        .iter()
        .filter(|x| !(ACK + 100000..=ACK + 107500).contains(&x.source_at_ms))
        .cloned()
        .collect::<Vec<_>>();
    let o = evaluate(&a, &gap, ACK + 900000, 900);
    assert!(o.coverage >= 0.95);
    assert_eq!(o.status, "unknown");
    let mut late = p.clone();
    for v in &mut late[..30] {
        v.received_at_ms = ACK + 900001;
    }
    assert_eq!(evaluate(&a, &late, ACK + 1000000, 900).status, "unknown");
    let mut ties = p.clone();
    let mut conflicting = p[0].clone();
    conflicting.price = 100600.0;
    ties.push(conflicting);
    let o = evaluate(&a, &ties, ACK + 900000, 900);
    assert_eq!(o.status, "unknown");
    assert_eq!(o.first_touch, "ambiguous");
}
#[test]
fn receipt_reference_is_frozen_and_all_horizons_are_independent() {
    let mut a = anchor("123456789012345001", "waiting");
    let p = path(|_| 600.0);
    for h in [60, 300, 900] {
        assert_eq!(
            evaluate(&a, &p, ACK + h as i64 * 1000, h).status,
            "complete"
        );
    }
    a.reference_price = Metric::unavailable("USD", "not_known_at_ack");
    let o = evaluate(&a, &p, ACK + 900000, 900);
    assert_eq!(o.status, "unknown");
    assert_eq!(o.mfe_usd, None);
}
#[test]
fn real_message_identity_and_first_rule_never_reanchor_on_stage_or_edit() {
    let c = Connection::open_in_memory().unwrap();
    repo::initialize(&c).unwrap();
    let b = anchor("123456789012345001", "waiting");
    assert!(repo::record_anchor(&c, &b).unwrap());
    let mut changed = b.clone();
    changed.stage = "confirmed".into();
    changed.rule_version = "later_rule".into();
    changed.delivery_ack_at_ms += 60000;
    assert!(!repo::record_anchor(&c, &changed).unwrap());
    let stored = repo::load_anchor(&c, "discord", &b.message_id)
        .unwrap()
        .unwrap();
    assert_eq!(stored.delivery_ack_at_ms, ACK);
    assert_eq!(stored.rule_version, VERSION);
    assert_eq!(stored.stage, "waiting");
    let mut confirmed = anchor("123456789012345002", "confirmed");
    confirmed.delivery_ack_at_ms += 60000;
    confirmed.context_as_of_ms = None;
    confirmed.reference_price = Metric::observed(
        100100.0,
        "USD",
        "monitor_btc_composite_mid",
        ACK + 59000,
        ACK + 59500,
        ACK + 60000,
    );
    assert!(repo::record_anchor(&c, &confirmed).unwrap());
    let outcomes: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM contract_trader_context_outcomes",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(outcomes, 6);
}
#[test]
fn interrupted_batch_cannot_leave_half_an_anchor_or_horizon_set() {
    let c = Connection::open_in_memory().unwrap();
    repo::initialize(&c).unwrap();
    c.execute_batch("CREATE TRIGGER context_test_abort BEFORE INSERT ON contract_trader_context_outcomes WHEN NEW.horizon_sec=300 BEGIN SELECT RAISE(ABORT,'fixture_interrupt');END;").unwrap();
    assert!(repo::record_anchor(&c, &anchor("123456789012345001", "confirmed")).is_err());
    let anchors: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM contract_trader_context_anchors",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let outcomes: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM contract_trader_context_outcomes",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!((anchors, outcomes), (0, 0));
}

#[test]
fn due_evaluation_is_independent_of_behavior_sources_and_isolates_corrupt_anchors() {
    use btc_toxic_flow_monitor_rs::toxicity::tof_alert_outcome as original;
    let c = Connection::open_in_memory().unwrap();
    repo::initialize(&c).unwrap();
    original::initialize(&c).unwrap();
    let a = anchor("123456789012345001", "waiting");
    let b = anchor("123456789012345002", "confirmed");
    repo::record_anchor(&c, &a).unwrap();
    repo::record_anchor(&c, &b).unwrap();
    for p in path(|_| 600.0) {
        original::observe_price(
            &c,
            &original::PriceObservation {
                reference_source: p.source,
                price: p.price,
                source_ts_ms: p.source_at_ms,
                received_at_ms: p.received_at_ms,
            },
            p.received_at_ms,
        )
        .unwrap();
    }
    c.execute(
        "UPDATE contract_trader_context_anchors SET payload_json='{bad' WHERE message_id=?1",
        [a.message_id],
    )
    .unwrap();
    assert_eq!(
        repo::evaluate_due(
            &c,
            ACK + 910000,
            std::time::Instant::now() + std::time::Duration::from_secs(1)
        )
        .unwrap(),
        6
    );
    let statuses=c.prepare("SELECT status,COUNT(*) FROM contract_trader_context_outcomes GROUP BY status ORDER BY status").unwrap().query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
    assert_eq!(
        statuses,
        vec![("complete".into(), 3), ("unknown".into(), 3)]
    );
    let old: i64 = c
        .query_row("SELECT COUNT(*) FROM tof_alert_receipt_outcomes", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(old, 0);
}
#[test]
fn research_budget_stops_intake_without_losing_pending_denominator() {
    let c = Connection::open_in_memory().unwrap();
    repo::initialize(&c).unwrap();
    repo::record_anchor(&c, &anchor("123456789012345001", "waiting")).unwrap();
    let before = repo::bytes(&c).unwrap();
    assert_eq!(
        repo::record_anchor_with_budget(&c, &anchor("123456789012345002", "confirmed"), before - 1)
            .unwrap(),
        repo::AnchorWriteStatus::IntakeOverflow
    );
    assert_eq!(
        c.query_row(
            "SELECT COUNT(*) FROM contract_trader_context_anchors",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(
        c.query_row(
            "SELECT COUNT(*) FROM contract_trader_context_outcomes WHERE status='pending'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        3
    );
    assert_eq!(
        c.query_row(
            "SELECT value FROM contract_trader_context_meta WHERE key='intake_overflow'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
}
#[test]
fn retention_protects_pending_price_paths_and_receipt_denominators() {
    let c = Connection::open_in_memory().unwrap();
    repo::initialize(&c).unwrap();
    repo::record_anchor(&c, &anchor("123456789012345001", "waiting")).unwrap();
    repo::observe_prices(
        &c,
        &path(|_| 100.0),
        ACK + 900000,
        std::time::Instant::now() + std::time::Duration::from_secs(1),
    )
    .unwrap();
    repo::prune_observations(&c, ACK + 91 * 86400000).unwrap();
    let remaining: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM contract_trader_context_prices",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(remaining, 360);
    assert_eq!(
        c.query_row(
            "SELECT COUNT(*) FROM contract_trader_context_anchors",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
}

#[test]
fn malformed_price_is_local_to_its_windows_and_does_not_starve_later_receipts() {
    use btc_toxic_flow_monitor_rs::toxicity::tof_alert_outcome as original;
    let c = Connection::open_in_memory().unwrap();
    repo::initialize(&c).unwrap();
    original::initialize(&c).unwrap();
    let a = anchor("123456789012345001", "waiting");
    let mut b = anchor("123456789012345002", "confirmed");
    b.delivery_ack_at_ms += 1000000;
    b.send_started_at_ms += 1000000;
    b.reference_price = Metric::observed(
        100000.0,
        "USD",
        "monitor_btc_composite_mid",
        b.delivery_ack_at_ms - 1000,
        b.delivery_ack_at_ms - 500,
        b.delivery_ack_at_ms,
    );
    repo::record_anchor(&c, &a).unwrap();
    repo::record_anchor(&c, &b).unwrap();
    for shift in [0, 1000000] {
        for p in path(|_| 600.0) {
            original::observe_price(
                &c,
                &original::PriceObservation {
                    reference_source: p.source,
                    price: p.price,
                    source_ts_ms: p.source_at_ms + shift,
                    received_at_ms: p.received_at_ms + shift,
                },
                p.received_at_ms + shift,
            )
            .unwrap();
        }
    }
    c.execute(
        "UPDATE tof_alert_price_observations SET price='bad' WHERE source_ts_ms=?1",
        [ACK + 2500],
    )
    .unwrap();
    assert_eq!(
        repo::evaluate_due(
            &c,
            ACK + 2000000,
            std::time::Instant::now() + std::time::Duration::from_secs(1)
        )
        .unwrap(),
        6
    );
    let n:i64=c.query_row("SELECT COUNT(*) FROM contract_trader_context_outcomes WHERE message_id=?1 AND status='complete'",[&b.message_id],|r|r.get(0)).unwrap();
    assert_eq!(n, 3);
}
