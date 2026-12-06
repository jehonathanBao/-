use btc_toxic_flow_monitor_rs::{
    contract_whale_monitor::behavior_evaluation::*,
    toxicity::tof_alert_outcome::{self as prices, PriceObservation},
};
use rusqlite::Connection;

const T0: i64 = 1_800_000_000_000;
fn database() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    prices::initialize(&conn).unwrap();
    initialize(&conn).unwrap();
    conn
}
fn anchor(phase: &str, direction: &str) -> BehaviorAnchor {
    BehaviorAnchor {
        process_id: "cwm-process:BTC:1800000000000".into(),
        source_event_id: "public-source-1".into(),
        behavior_version: "cwm_behavior_process_v2".into(),
        behavior: "persistent_buy_pressure".into(),
        direction: direction.into(),
        phase: phase.into(),
        observed_at_ms: T0,
        source_at_ms: T0 - 1000,
        suppression_reason: Some("awaiting_confirmation".into()),
        features: EvaluationFeatures {
            volume_btc: Some(300.0),
            net_participation: Some(0.20),
            preceding_move_bps: Some(10.0),
            lookback_sec: Some(60),
            as_of_ms: Some(T0 - 1000),
        },
    }
}
fn price(conn: &Connection, offset: i64, value: f64) {
    prices::observe_price(
        conn,
        &PriceObservation {
            reference_source: prices::COMPOSITE_REFERENCE_SOURCE.into(),
            price: value,
            source_ts_ms: T0 + offset,
            received_at_ms: T0 + offset,
        },
        T0 + offset,
    )
    .unwrap();
}
fn path(conn: &Connection, horizon: i64, f: impl Fn(i64) -> f64) {
    for offset in (0..=horizon).step_by(2500) {
        price(conn, offset, f(offset));
    }
}

#[test]
fn prices_first_observed_after_horizon_cannot_create_a_retrospective_target_hit() {
    let conn = database();
    price(&conn, -100, 80_000.0);
    record_anchor(&conn, &anchor("confirmed", "bullish"), T0).unwrap();
    for offset in (2500..=60_000).step_by(2500) {
        if offset != 55_000 {
            price(&conn, offset, 80_000.0);
        }
    }
    assert!(prices::observe_price(
        &conn,
        &PriceObservation {
            reference_source: prices::COMPOSITE_REFERENCE_SOURCE.into(),
            price: 81_000.0,
            source_ts_ms: T0 + 55_000,
            received_at_ms: T0 + 65_000,
        },
        T0 + 65_000
    )
    .unwrap());
    evaluate_pending(&conn, T0 + 65_000).unwrap();
    let rows = recent(&conn, 10).unwrap();
    let r = rows.iter().find(|r| r.horizon_sec == 60).unwrap();
    assert_eq!(r.status, "complete");
    assert_eq!(
        r.upward_excursion,
        Some(0.0),
        "source-time past alone cannot establish knowledge before the observation horizon"
    );
    assert_eq!(r.one_sided_500, Some(false));
}

#[test]
fn hunter_reliability_outcome_batch_rolls_back_if_one_update_fails() {
    let conn = database();
    price(&conn, -100, 80_000.0);
    record_anchor(&conn, &anchor("confirmed", "bullish"), T0).unwrap();
    path(&conn, 900_000, |_| 80_600.0);
    conn.execute_batch(
        "CREATE TRIGGER reject_mid_horizon BEFORE UPDATE ON contract_behavior_phase_outcomes
        WHEN NEW.horizon_sec=300 BEGIN SELECT RAISE(FAIL,'regression rejection'); END;",
    )
    .unwrap();
    assert!(evaluate_pending(&conn, T0 + 900_000).is_err());
    assert!(
        recent(&conn, 10)
            .unwrap()
            .iter()
            .all(|r| r.status == "pending"),
        "a failed batch must not leave partially committed mature outcomes"
    );
}

#[test]
fn hunter_reliability_summary_distinguishes_wrong_side_space_from_directional_success() {
    let conn = database();
    price(&conn, -100, 80_000.0);
    record_anchor(&conn, &anchor("confirmed", "bullish"), T0).unwrap();
    path(&conn, 60_000, |_| 79_400.0);
    evaluate_pending(&conn, T0 + 60_000).unwrap();
    let result = serde_json::to_value(summary(&conn).unwrap()).unwrap();
    let group = result["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["horizonSec"] == 60)
        .unwrap();
    assert_eq!(group["observed500"], 1);
    assert_eq!(
        group["directional500"], 0,
        "opposite-side500 is not directional success"
    );
    assert_eq!(group["adverse500"], 1);
}

#[test]
fn hunter_reliability_directional_summary_requires_a_direction_but_counts_real_favorable_space() {
    for (direction, expected) in [("bullish", 1), ("unknown", 0)] {
        let conn = database();
        price(&conn, -100, 80_000.0);
        record_anchor(&conn, &anchor("confirmed", direction), T0).unwrap();
        path(&conn, 60_000, |_| 80_600.0);
        evaluate_pending(&conn, T0 + 60_000).unwrap();
        let result = serde_json::to_value(summary(&conn).unwrap()).unwrap();
        let group = result["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["horizonSec"] == 60)
            .unwrap();
        assert_eq!(group["observed500"], 1);
        assert_eq!(group["directional500"], expected);
        assert_eq!(group["adverse500"], 0);
    }
}

#[test]
fn first_actual_observation_freezes_price_and_phase_time() {
    let conn = database();
    price(&conn, -100, 80_000.0);
    assert!(record_anchor(&conn, &anchor("detected", "bullish"), T0).unwrap());
    let mut revised = anchor("detected", "bullish");
    revised.observed_at_ms += 30_000;
    price(&conn, 30_000, 90_000.0);
    assert!(!record_anchor(&conn, &revised, T0 + 30_000).unwrap());
    let rows = recent(&conn, 10).unwrap();
    assert_eq!(rows[0].anchor_at_ms, T0);
    assert_eq!(rows[0].reference_price, Some(80_000.0));
}

#[test]
fn confirmation_has_its_own_anchor_and_no_retroactive_window_profit() {
    let conn = database();
    price(&conn, -100, 80_000.0);
    record_anchor(&conn, &anchor("detected", "bullish"), T0).unwrap();
    let mut confirmed = anchor("confirmed", "bullish");
    confirmed.observed_at_ms += 60_000;
    confirmed.source_at_ms += 60_000;
    price(&conn, 60_000, 80_500.0);
    record_anchor(&conn, &confirmed, T0 + 60_000).unwrap();
    for offset in (62_500..=120_000).step_by(2500) {
        price(&conn, offset, 80_500.0);
    }
    evaluate_pending(&conn, T0 + 120_000).unwrap();
    let rows = recent(&conn, 10).unwrap();
    let value = rows
        .iter()
        .find(|row| row.phase == "confirmed" && row.horizon_sec == 60)
        .unwrap();
    assert_eq!(value.status, "complete");
    assert_eq!(value.endpoint_change, Some(0.0));
    assert_eq!(value.one_sided_500, Some(false));
}

#[test]
fn unknown_direction_keeps_unsigned_path_and_never_invents_signed_result() {
    let conn = database();
    price(&conn, -100, 80_000.0);
    record_anchor(&conn, &anchor("detected", "unknown"), T0).unwrap();
    path(&conn, 60_000, |at| {
        if at >= 30_000 {
            80_550.0
        } else {
            80_000.0
        }
    });
    evaluate_pending(&conn, T0 + 60_000).unwrap();
    let row = recent(&conn, 10)
        .unwrap()
        .into_iter()
        .find(|row| row.horizon_sec == 60)
        .unwrap();
    assert_eq!(row.status, "complete");
    assert_eq!(row.one_sided_500, Some(true));
    assert_eq!(row.upward_excursion, Some(550.0));
    assert_eq!(row.directional_mfe, None);
    assert!(!row.directional_applicable);
}

#[test]
fn missing_anchor_or_broken_path_stays_unknown_and_does_not_get_current_price_filled_in() {
    let conn = database();
    record_anchor(&conn, &anchor("detected", "bullish"), T0).unwrap();
    path(&conn, 60_000, |_| 81_000.0);
    evaluate_pending(&conn, T0 + 60_000).unwrap();
    let row = recent(&conn, 10)
        .unwrap()
        .into_iter()
        .find(|row| row.horizon_sec == 60)
        .unwrap();
    assert_eq!(row.status, "unknown");
    assert_eq!(row.reference_price, None);
    assert_eq!(row.one_sided_500, None);
}

#[test]
fn observed_target_does_not_mature_future_horizons_and_duplicate_evaluation_is_idempotent() {
    let conn = database();
    price(&conn, -100, 80_000.0);
    record_anchor(&conn, &anchor("detected", "bullish"), T0).unwrap();
    path(&conn, 60_000, |_| 80_600.0);
    assert_eq!(evaluate_pending(&conn, T0 + 60_000).unwrap(), 1);
    assert_eq!(evaluate_pending(&conn, T0 + 60_000).unwrap(), 0);
    let rows = recent(&conn, 10).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.iter().filter(|r| r.status == "pending").count(), 2);
    let summary = summary(&conn).unwrap();
    assert_eq!(summary.anchors, 1);
    assert_eq!(summary.calibration_status, "unvalidated");
}

#[test]
fn delivery_cannot_be_manufactured_by_an_observation_or_invalid_receipt() {
    let conn = database();
    price(&conn, -100, 80_000.0);
    let delivered = anchor("delivered", "bullish");
    assert!(!record_anchor(&conn, &delivered, T0).unwrap());
    assert!(!record_delivery(&conn, &delivered, "bad", T0).unwrap());
    assert!(record_delivery(&conn, &delivered, "123456789012345678", T0).unwrap());
    assert!(!record_delivery(&conn, &delivered, "123456789012345678", T0).unwrap());
}

#[test]
fn summary_never_combines_observations_from_different_behavior_versions() {
    let conn = database();
    let first = anchor("detected", "bullish");
    let mut second = first.clone();
    second.behavior_version = "legacy_v1".into();
    record_anchor(&conn, &first, T0).unwrap();
    record_anchor(&conn, &second, T0).unwrap();
    let summary = summary(&conn).unwrap();
    assert_eq!(summary.groups.len(), 6);
    assert!(summary.groups.iter().all(|g| g.total == 1));
}

#[test]
fn overflow_in_derived_returns_is_unknown_instead_of_complete_with_null_metrics() {
    let conn = database();
    price(&conn, -100, 1e-300);
    record_anchor(&conn, &anchor("detected", "bullish"), T0).unwrap();
    path(&conn, 60_000, |_| 1e300);
    evaluate_pending(&conn, T0 + 60_000).unwrap();
    let row = recent(&conn, 10)
        .unwrap()
        .into_iter()
        .find(|r| r.horizon_sec == 60)
        .unwrap();
    assert_eq!(row.status, "unknown");
    assert_eq!(row.reason.as_deref(), Some("numeric_range_invalid"));
    assert_eq!(row.signed_return_bps, None);
}

#[test]
fn first_observed_invalidation_time_is_immutable_and_belongs_to_its_own_version() {
    let conn = database();
    let value = anchor("confirmed", "bullish");
    price(&conn, -100, 80_000.0);
    record_anchor(&conn, &value, T0).unwrap();
    record_invalidation(&conn, &value.process_id, "other_version", T0 + 1000).unwrap();
    record_invalidation(
        &conn,
        &value.process_id,
        &value.behavior_version,
        T0 + 30000,
    )
    .unwrap();
    record_invalidation(
        &conn,
        &value.process_id,
        &value.behavior_version,
        T0 + 40000,
    )
    .unwrap();
    path(&conn, 60000, |_| 79_900.0);
    evaluate_pending(&conn, T0 + 60000).unwrap();
    let row = recent(&conn, 10)
        .unwrap()
        .into_iter()
        .find(|r| r.horizon_sec == 60)
        .unwrap();
    assert_eq!(row.invalidated_at_ms, Some(T0 + 30000));
}
