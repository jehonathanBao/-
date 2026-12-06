use btc_toxic_flow_monitor_rs::toxicity::tof_alert_outcome::*;
use rusqlite::Connection;

const T0: i64 = 1_800_000_000_000;
fn db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    initialize(&conn).unwrap();
    initialize(&conn).unwrap();
    conn
}
fn receipt() -> DeliveryReceipt {
    DeliveryReceipt {
        signal_id: "tof-anomaly:BTC-PERP:123".into(),
        rule_version: "tof-observed-v2".into(),
        direction: "bullish".into(),
        source_timestamps: SourceTimestamps {
            vpin_bucket_end_ms: Some(T0 - 2_000),
            trade_ms: Some(T0 - 200),
            book_ms: Some(T0 - 100),
            computed_ms: Some(T0 - 50),
            ..Default::default()
        },
        detected_at_ms: T0 - 1_000,
        send_started_at_ms: T0 - 500,
        ack_at_ms: T0,
        message_id: "123456789012345678".into(),
        reference_source: REFERENCE_SOURCE.into(),
        trigger_features: None,
        reference_price: Some(ReferencePrice {
            price: 80_000.0,
            source_ts_ms: T0 - 200,
            received_at_ms: T0 - 100,
        }),
    }
}
fn observation(offset: i64, price: f64) -> PriceObservation {
    PriceObservation {
        reference_source: REFERENCE_SOURCE.into(),
        price,
        source_ts_ms: T0 + offset,
        received_at_ms: T0 + offset + 1,
    }
}
fn path(conn: &Connection, f: impl Fn(i64) -> f64) {
    for offset in (5_000..=HORIZON_MS).step_by(5_000) {
        assert!(observe_price(conn, &observation(offset, f(offset)), T0 + offset + 2).unwrap());
    }
}
fn only(conn: &Connection) -> Outcome {
    recent(conn, 10, 0).unwrap().items.remove(0)
}

#[test]
fn real_receipt_freezes_anchor_and_duplicate_ack_does_not_reset_window() {
    let conn = db();
    let mut r = receipt();
    assert!(record_delivery(&conn, &r).unwrap());
    r.ack_at_ms += 30_000;
    r.reference_price.as_mut().unwrap().price = 90_000.0;
    assert!(!record_delivery(&conn, &r).unwrap());
    let row = only(&conn);
    assert_eq!(row.ack_at_ms, T0);
    assert_eq!(row.p0, Some(80_000.0));
    assert_eq!(row.message_id, "123456789012345678");
    assert_eq!(row.source_timestamps.vpin_bucket_end_ms, Some(T0 - 2_000));
}
#[test]
fn never_matures_before_fifteen_minutes_even_if_target_is_observed() {
    let conn = db();
    record_delivery(&conn, &receipt()).unwrap();
    observe_price(&conn, &observation(5_000, 80_600.0), T0 + 5_002).unwrap();
    assert_eq!(evaluate_pending(&conn, T0 + HORIZON_MS - 1).unwrap(), 0);
    assert_eq!(only(&conn).status, "pending");
}
#[test]
fn separates_single_sided_target_from_two_sided_six_hundred_range() {
    let conn = db();
    record_delivery(&conn, &receipt()).unwrap();
    path(&conn, |t| if t < 450_000 { 80_300.0 } else { 79_700.0 });
    evaluate_pending(&conn, T0 + HORIZON_MS + 2).unwrap();
    let row = only(&conn);
    assert_eq!(row.status, "not_observed");
    assert_eq!(row.one_sided_500, Some(false));
    assert_eq!(row.range_500, Some(true));
    assert_eq!(row.path_range, Some(600.0));
    assert_eq!(row.first_touch, None);
}
#[test]
fn records_first_touch_mfe_mae_and_endpoint_without_erasing_round_trip() {
    let conn = db();
    record_delivery(&conn, &receipt()).unwrap();
    path(&conn, |t| match t {
        100_000 => 79_400.0,
        200_000 => 80_700.0,
        _ => 80_000.0,
    });
    evaluate_pending(&conn, T0 + HORIZON_MS + 2).unwrap();
    let row = only(&conn);
    assert_eq!(row.status, "hit");
    assert_eq!(row.first_touch.as_deref(), Some("down"));
    assert_eq!(row.first_touch_after_ms, Some(100_000));
    assert_eq!(row.observed_up_touch_at_ms, Some(T0 + 200_000));
    assert_eq!(row.directional_mfe, Some(700.0));
    assert_eq!(row.directional_mae, Some(600.0));
    assert_eq!(row.endpoint_change, Some(0.0));
}
#[test]
fn path_gaps_are_unknown_not_a_miss_even_with_a_partial_observed_touch() {
    let conn = db();
    record_delivery(&conn, &receipt()).unwrap();
    observe_price(&conn, &observation(5_000, 80_500.0), T0 + 5_002).unwrap();
    observe_price(
        &conn,
        &observation(HORIZON_MS, 80_000.0),
        T0 + HORIZON_MS + 2,
    )
    .unwrap();
    evaluate_pending(&conn, T0 + HORIZON_MS + 3).unwrap();
    let row = only(&conn);
    assert_eq!(row.status, "unknown");
    assert_eq!(row.one_sided_500, None);
    assert_eq!(row.reason_code.as_deref(), Some("incomplete_price_path"));
    assert_eq!(row.observed_up_touch_at_ms, Some(T0 + 5_000));
}
#[test]
fn cannot_count_pre_ack_or_after_window_prices() {
    let conn = db();
    record_delivery(&conn, &receipt()).unwrap();
    observe_price(&conn, &observation(-1_000, 81_000.0), T0).unwrap();
    observe_price(&conn, &observation(0, 81_000.0), T0 + 2).unwrap();
    path(&conn, |_| 80_000.0);
    observe_price(
        &conn,
        &observation(HORIZON_MS + 1, 81_000.0),
        T0 + HORIZON_MS + 3,
    )
    .unwrap();
    evaluate_pending(&conn, T0 + HORIZON_MS + 4).unwrap();
    assert_eq!(only(&conn).one_sided_500, Some(false));
}
#[test]
fn stale_future_missing_and_nonfinite_reference_prices_remain_unknown() {
    for p0 in [
        None,
        Some(ReferencePrice {
            price: 80_000.0,
            source_ts_ms: T0 - P0_MAX_AGE_MS - 1,
            received_at_ms: T0 - 100,
        }),
        Some(ReferencePrice {
            price: 80_000.0,
            source_ts_ms: T0 + 1,
            received_at_ms: T0 + 1,
        }),
        Some(ReferencePrice {
            price: f64::NAN,
            source_ts_ms: T0 - 100,
            received_at_ms: T0 - 50,
        }),
    ] {
        let conn = db();
        let mut r = receipt();
        r.reference_price = p0;
        assert!(record_delivery(&conn, &r).unwrap());
        path(&conn, |_| 81_000.0);
        evaluate_pending(&conn, T0 + HORIZON_MS + 2).unwrap();
        let row = only(&conn);
        assert_eq!(row.status, "unknown");
        assert_eq!(row.p0, None);
        assert_eq!(row.one_sided_500, None);
    }
}
#[test]
fn rejects_wrong_market_future_and_re_read_old_prices() {
    let conn = db();
    let mut p = observation(5_000, 80_000.0);
    p.reference_source = "ethusdt".into();
    assert!(!observe_price(&conn, &p, T0 + 5_002).unwrap());
    p = observation(5_000, 80_000.0);
    assert!(!observe_price(&conn, &p, T0).unwrap());
    assert!(!observe_price(&conn, &p, T0 + 50_000).unwrap());
    assert!(observe_price(&conn, &p, T0 + 5_002).unwrap());
    p.price = 81_000.0;
    assert!(!observe_price(&conn, &p, T0 + 5_003).unwrap());
}
#[test]
fn suppressed_candidates_are_separate_idempotent_and_cannot_become_delivered_rows() {
    let conn = db();
    let c = SuppressedCandidate {
        signal_id: receipt().signal_id,
        rule_version: receipt().rule_version,
        observed_at_ms: T0,
        reason_code: "cooldown".into(),
        trigger_features: None,
    };
    assert!(record_suppressed(&conn, &c).unwrap());
    assert!(!record_suppressed(&conn, &c).unwrap());
    let stats = summary(&conn).unwrap();
    assert_eq!(stats.delivered, 0);
    assert_eq!(stats.suppressed, 1);
    assert!(!stats.prediction_validated);
    assert!(stats.read_only);
    assert_eq!(recent(&conn, 1, 0).unwrap().items.len(), 0);
}
#[test]
fn no_webhook_raw_payload_or_arbitrary_secret_reason_is_persisted() {
    let conn = db();
    let mut r = receipt();
    r.message_id = "https://discord.com/api/webhooks/secret".into();
    assert!(!record_delivery(&conn, &r).unwrap());
    let candidate = SuppressedCandidate {
        signal_id: "safe-id".into(),
        rule_version: "v1".into(),
        observed_at_ms: T0,
        reason_code: "webhook=https://secret".into(),
        trigger_features: None,
    };
    assert!(!record_suppressed(&conn, &candidate).unwrap());
    let tables: String = conn
        .query_row(
            "SELECT group_concat(sql) FROM sqlite_master WHERE type='table'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!tables.contains("payload"));
    assert!(!tables.contains("webhook"));
}
#[test]
fn summary_and_pagination_have_bounded_counts_without_tiny_sample_probability() {
    let conn = db();
    record_delivery(&conn, &receipt()).unwrap();
    path(&conn, |_| 80_500.0);
    evaluate_pending(&conn, T0 + HORIZON_MS + 2).unwrap();
    let stats = summary(&conn).unwrap();
    assert_eq!(stats.delivered, 1);
    assert_eq!(stats.matured_evaluable, 1);
    assert_eq!(stats.observed_target_hits, 1);
    let json = serde_json::to_value(stats).unwrap();
    assert!(json.get("winRate").is_none());
    assert!(json.get("probability").is_none());
    let page = recent(&conn, usize::MAX, 0).unwrap();
    assert_eq!(page.limit, 100);
    assert_eq!(page.total, 1);
    assert_eq!(recent(&conn, 10, 1).unwrap().items.len(), 0);
}
#[test]
fn cleanup_preserves_receipt_results_and_expires_price_observations_only_after_horizon() {
    let conn = db();
    record_delivery(&conn, &receipt()).unwrap();
    path(&conn, |_| 80_500.0);
    evaluate_pending(&conn, T0 + HORIZON_MS + 2).unwrap();
    assert!(cleanup(&conn, T0 + PRICE_RETENTION_MS + HORIZON_MS + 10).unwrap() >= 180);
    let row = only(&conn);
    assert_eq!(row.status, "hit");
    assert_eq!(row.one_sided_500, Some(true));
}
#[test]
fn bearish_mfe_mae_use_direction_and_unconfirmed_has_no_directional_score() {
    for (direction, mfe, mae) in [
        ("bearish", Some(600.0), Some(200.0)),
        ("unconfirmed", None, None),
    ] {
        let conn = db();
        let mut r = receipt();
        r.direction = direction.into();
        record_delivery(&conn, &r).unwrap();
        path(&conn, |t| if t < 450_000 { 79_400.0 } else { 80_200.0 });
        evaluate_pending(&conn, T0 + HORIZON_MS + 2).unwrap();
        let row = only(&conn);
        assert_eq!(row.directional_mfe, mfe);
        assert_eq!(row.directional_mae, mae);
    }
}
#[test]
fn missing_last_window_observations_remain_unknown_and_are_never_filled_by_current_price() {
    let conn = db();
    record_delivery(&conn, &receipt()).unwrap();
    for t in (5_000..=850_000).step_by(5_000) {
        observe_price(&conn, &observation(t, 80_000.0), T0 + t + 2).unwrap();
    }
    observe_price(&conn, &observation(950_000, 80_800.0), T0 + 950_002).unwrap();
    evaluate_pending(&conn, T0 + 950_003).unwrap();
    let row = only(&conn);
    assert_eq!(row.status, "unknown");
    assert_eq!(row.endpoint_source_ts_ms, Some(T0 + 850_000));
    assert_eq!(row.one_sided_500, None);
}
#[test]
fn two_distinct_real_messages_remain_two_receipts_but_have_no_independence_claim() {
    let conn = db();
    let mut r = receipt();
    record_delivery(&conn, &r).unwrap();
    r.message_id = "223456789012345678".into();
    r.ack_at_ms += 100;
    assert!(record_delivery(&conn, &r).unwrap());
    assert_eq!(summary(&conn).unwrap().delivered, 2);
    assert_eq!(recent(&conn, 10, 0).unwrap().items.len(), 2);
}
#[test]
fn old_receipt_without_p0_is_never_reanchored_from_a_later_observation() {
    let conn = db();
    let mut r = receipt();
    r.reference_price = None;
    record_delivery(&conn, &r).unwrap();
    observe_price(&conn, &observation(5_000, 81_000.0), T0 + 5_002).unwrap();
    r.reference_price = Some(ReferencePrice {
        price: 81_000.0,
        source_ts_ms: T0 - 1,
        received_at_ms: T0 - 1,
    });
    assert!(!record_delivery(&conn, &r).unwrap());
    assert_eq!(only(&conn).p0, None);
}
#[test]
fn no_post_delivery_prices_are_unknown_and_do_not_fabricate_zero_excursions() {
    let conn = db();
    record_delivery(&conn, &receipt()).unwrap();
    evaluate_pending(&conn, T0 + HORIZON_MS).unwrap();
    let row = only(&conn);
    assert_eq!(row.status, "unknown");
    assert_eq!(row.upward_excursion, None);
    assert_eq!(row.directional_mfe, None);
    assert_eq!(row.endpoint_change, None);
}
#[test]
fn mature_result_is_frozen_and_read_queries_cannot_advance_or_rewrite_it() {
    let conn = db();
    record_delivery(&conn, &receipt()).unwrap();
    path(&conn, |_| 80_000.0);
    evaluate_pending(&conn, T0 + HORIZON_MS + 2).unwrap();
    let original = serde_json::to_value(only(&conn)).unwrap();
    observe_price(&conn, &observation(12_000, 81_000.0), T0 + 12_002).unwrap();
    assert_eq!(
        evaluate_pending(&conn, T0 + HORIZON_MS + 50_000).unwrap(),
        0
    );
    summary(&conn).unwrap();
    recent(&conn, 10, 0).unwrap();
    assert_eq!(serde_json::to_value(only(&conn)).unwrap(), original);
}
#[test]
fn composite_reference_is_explicit_and_never_relabelled_as_usd_or_usdt_perpetual() {
    let conn = db();
    let mut r = receipt();
    r.reference_source = COMPOSITE_REFERENCE_SOURCE.into();
    assert!(record_delivery(&conn, &r).unwrap());
    let row = only(&conn);
    assert_eq!(row.quote_currency, "mixed_usd_usdt");
    assert_eq!(row.reference_source, "monitor_btc_composite_mid");
}
#[test]
fn source_timestamp_contract_preserves_vpin_window_and_liquidity_clocks() {
    let conn = db();
    let mut r = receipt();
    r.source_timestamps = serde_json::from_value(serde_json::json!({
        "vpinBucketEndMs":T0-2_000,"vpinLastTradeMs":T0-100,
        "vpinWindowStartedMs":T0-200_000,"liquidityComputedMs":T0-50,
        "tradeMs":T0-100,"bookMs":T0-100,"computedMs":T0-20
    }))
    .unwrap();
    record_delivery(&conn, &r).unwrap();
    let sources = serde_json::to_value(only(&conn).source_timestamps).unwrap();
    assert_eq!(sources["vpinLastTradeMs"], T0 - 100);
    assert_eq!(sources["vpinWindowStartedMs"], T0 - 200_000);
    assert_eq!(sources["liquidityComputedMs"], T0 - 50);
    let old: SourceTimestamps =
        serde_json::from_value(serde_json::json!({"tradeMs":T0-1})).unwrap();
    assert_eq!(old.trade_ms, Some(T0 - 1));
}
#[test]
fn public_trigger_features_survive_receipt_replay_without_unknown_keys() {
    let conn = db();
    let mut value = serde_json::to_value(receipt()).unwrap();
    value["triggerFeatures"] = serde_json::json!({"rawVpin":38.3,"relativeVpin":97.7,"tofScore":54.8,"tradeImbalance":0.859,"bidDropPct":65.7,"askDropPct":48.4,"spreadBps":1.2,"bucketCount":500,"completeness":0.833,"unknownSecret":"not-for-storage"});
    let input: DeliveryReceipt = serde_json::from_value(value).unwrap();
    record_delivery(&conn, &input).unwrap();
    let output = serde_json::to_value(only(&conn)).unwrap();
    assert_eq!(output["triggerFeatures"]["rawVpin"], 38.3);
    assert_eq!(output["triggerFeatures"]["bucketCount"], 500);
    assert!(!output.to_string().contains("not-for-storage"));
}
#[test]
fn out_of_range_trigger_features_are_missing_without_discarding_the_real_receipt() {
    let conn = db();
    let mut value = serde_json::to_value(receipt()).unwrap();
    value["triggerFeatures"] = serde_json::json!({"rawVpin":-1.0,"relativeVpin":101.0,"tofScore":50.0,"tradeImbalance":1.1,"bidDropPct":-2.0,"askDropPct":101.0,"spreadBps":-1.0,"bucketCount":1000001,"completeness":83.0});
    let input: DeliveryReceipt = serde_json::from_value(value).unwrap();
    assert!(record_delivery(&conn, &input).unwrap());
    let features = serde_json::to_value(only(&conn)).unwrap()["triggerFeatures"].clone();
    assert_eq!(features["tofScore"], 50.0);
    for key in [
        "rawVpin",
        "relativeVpin",
        "tradeImbalance",
        "bidDropPct",
        "askDropPct",
        "spreadBps",
        "bucketCount",
        "completeness",
    ] {
        assert_eq!(features[key], serde_json::Value::Null);
    }
}
#[test]
fn suppression_features_are_bounded_and_old_schema_is_migrated_idempotently() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE tof_alert_suppressed_candidates(signal_id TEXT NOT NULL,rule_version TEXT NOT NULL,observed_at_ms INTEGER NOT NULL,reason_code TEXT NOT NULL,PRIMARY KEY(signal_id,rule_version,reason_code));").unwrap();
    initialize(&conn).unwrap();
    initialize(&conn).unwrap();
    let input:SuppressedCandidate=serde_json::from_value(serde_json::json!({"signalId":"signal-v1","ruleVersion":"v1","observedAtMs":T0,"reasonCode":"cooldown","triggerFeatures":{"rawVpin":37.0,"completeness":0.5}})).unwrap();
    record_suppressed(&conn, &input).unwrap();
    let saved: String = conn
        .query_row(
            "SELECT features_json FROM tof_alert_suppressed_candidates",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&saved).unwrap()["rawVpin"],
        37.0
    );
}
#[test]
fn nonfinite_trigger_inputs_are_removed_before_persistence_and_old_rows_still_read() {
    let conn = db();
    let mut r = receipt();
    r.trigger_features = Some(TriggerFeatures {
        raw_vpin: Some(f64::NAN),
        relative_vpin: Some(f64::INFINITY),
        tof_score: Some(51.0),
        completeness: Some(f64::NEG_INFINITY),
        ..Default::default()
    });
    record_delivery(&conn, &r).unwrap();
    let features = only(&conn).trigger_features.unwrap();
    assert_eq!(features.raw_vpin, None);
    assert_eq!(features.relative_vpin, None);
    assert_eq!(features.completeness, None);
    assert_eq!(features.tof_score, Some(51.0));
    let mut old = serde_json::to_value(only(&conn)).unwrap();
    old.as_object_mut().unwrap().remove("triggerFeatures");
    conn.execute(
        "UPDATE tof_alert_receipt_outcomes SET result_json=?1",
        [old.to_string()],
    )
    .unwrap();
    assert!(only(&conn).trigger_features.is_none());
}
#[test]
fn explicit_evaluator_version_and_quote_targets_are_separate_from_detector_rule() {
    let conn = db();
    record_delivery(&conn, &receipt()).unwrap();
    let page = serde_json::to_value(recent(&conn, 10, 0).unwrap()).unwrap();
    let stats = serde_json::to_value(summary(&conn).unwrap()).unwrap();
    for item in [&page, &stats, &page["items"][0]] {
        assert_eq!(item["evaluationVersion"], "tof_receipt_15m_500_sampled_v1");
        assert_eq!(item["targetHorizonMs"], 900000);
        assert_eq!(item["targetQuote"], 500.0);
    }
    assert_eq!(page["items"][0]["ruleVersion"], "tof-observed-v2");
    let mut legacy = page["items"][0].clone();
    for key in ["evaluationVersion", "targetHorizonMs", "targetQuote"] {
        legacy.as_object_mut().unwrap().remove(key);
    }
    let legacy: Outcome = serde_json::from_value(legacy).unwrap();
    let legacy = serde_json::to_value(legacy).unwrap();
    assert_eq!(legacy["evaluationVersion"], "unspecified_legacy");
    assert!(legacy["targetHorizonMs"].is_null());
}
