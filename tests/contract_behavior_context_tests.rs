use btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_evaluation::*;
use rusqlite::{params, Connection};
const AT: i64 = 1_800_000_000_000;
fn database(recorded: i64, source: i64) -> Connection {
    let c = Connection::open_in_memory().unwrap();
    initialize(&c).unwrap();
    c.execute_batch("CREATE TABLE IF NOT EXISTS contract_behavior_context_samples(observed_at_ms INTEGER PRIMARY KEY,source_at_ms INTEGER NOT NULL,features_json TEXT NOT NULL)").unwrap();
    let f = EvaluationFeatures {
        volume_btc: Some(800.),
        net_participation: Some(0.25),
        preceding_move_bps: Some(4.),
        lookback_sec: Some(60),
        as_of_ms: Some(source),
    };
    c.execute(
        "INSERT INTO contract_behavior_context_samples VALUES(?1,?2,?3)",
        params![recorded, source, serde_json::to_string(&f).unwrap()],
    )
    .unwrap();
    c
}
fn delivered() -> BehaviorAnchor {
    BehaviorAnchor {
        process_id: "real-v1-process".into(),
        source_event_id: "real-source".into(),
        behavior_version: "cwm_behavior_process_v1".into(),
        behavior: "persistent_buy_pressure".into(),
        direction: "bullish".into(),
        phase: "delivered".into(),
        observed_at_ms: AT,
        source_at_ms: AT - 1000,
        suppression_reason: None,
        features: EvaluationFeatures::default(),
    }
}
#[test]
fn real_delivery_freezes_previously_observed_60s_context() {
    let c = database(AT - 1000, AT - 1500);
    assert!(record_delivery(&c, &delivered(), "123456789012345678", AT).unwrap());
    let r = recent(&c, 10).unwrap();
    assert_eq!(r.len(), 3);
    assert_eq!(r[0].features.volume_btc, Some(800.));
    assert_eq!(r[0].features.as_of_ms, Some(AT - 1500));
    assert_eq!(r[0].behavior_version, "cwm_behavior_process_v1");
}
#[test]
fn late_observation_cannot_backfill_receipt_features() {
    let c = database(AT + 1, AT - 1000);
    record_delivery(&c, &delivered(), "123456789012345678", AT).unwrap();
    assert_eq!(recent(&c, 10).unwrap()[0].features.lookback_sec, None);
}
#[test]
fn stale_context_is_explicitly_unavailable() {
    let c = database(AT - 500, AT - 10001);
    record_delivery(&c, &delivered(), "123456789012345678", AT).unwrap();
    assert_eq!(recent(&c, 10).unwrap()[0].features.volume_btc, None);
}
#[test]
fn retry_never_replaces_original_missing_features() {
    let c = database(AT + 1, AT - 1000);
    record_delivery(&c, &delivered(), "123456789012345678", AT).unwrap();
    c.execute(
        "UPDATE contract_behavior_context_samples SET observed_at_ms=?1",
        [AT - 1],
    )
    .unwrap();
    assert!(!record_delivery(&c, &delivered(), "123456789012345678", AT + 1000).unwrap());
    assert_eq!(recent(&c, 10).unwrap()[0].features.volume_btc, None);
}
#[test]
fn context_writer_rejects_future_and_incomparable_features_and_keeps_first_value() {
    let c = Connection::open_in_memory().unwrap();
    initialize(&c).unwrap();
    let mut f = EvaluationFeatures {
        volume_btc: Some(900.),
        net_participation: Some(0.3),
        preceding_move_bps: Some(6.),
        lookback_sec: Some(60),
        as_of_ms: Some(AT + 1),
    };
    assert!(!record_context_sample(&c, &f, AT).unwrap());
    f.as_of_ms = Some(AT - 1000);
    f.lookback_sec = Some(300);
    assert!(!record_context_sample(&c, &f, AT).unwrap());
    f.lookback_sec = Some(60);
    assert!(record_context_sample(&c, &f, AT).unwrap());
    f.volume_btc = Some(9999.);
    assert!(!record_context_sample(&c, &f, AT).unwrap());
    let mut a = delivered();
    a.observed_at_ms = AT + 1000;
    record_delivery(&c, &a, "123456789012345678", AT + 1000).unwrap();
    assert_eq!(recent(&c, 10).unwrap()[0].features.volume_btc, Some(900.));
}
