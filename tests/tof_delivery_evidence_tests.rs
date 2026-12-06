use btc_toxic_flow_monitor_rs::{
    api::discord_notification_routes::{
        build_tof_anomaly_alert_request, build_tof_delivery_evidence,
    },
    runtime::tof_metrics::{ObservedTofSnapshot, ObservedTofSourceTimes},
    toxicity::tof_alert_outcome::ReferencePrice,
};
use std::collections::BTreeMap;

#[test]
fn actual_receipt_evidence_keeps_delivery_clock_separate_from_metric_source_clocks() {
    std::env::set_var("TOF_DISCORD_ALERT_ENABLED", "true");
    let now = 1_790_000_000_000;
    let snapshot = ObservedTofSnapshot {
        symbol: "BTC-PERP".into(),
        observed_at_ms: now - 1000,
        source_times: ObservedTofSourceTimes {
            flow_trade_at_ms: Some(now - 2000),
            book_at_ms: Some(now - 1000),
            vpin_completed_at_ms: Some(now - 3000),
            vpin_last_trade_at_ms: Some(now - 2000),
            vpin_window_started_at_ms: Some(now - 60000),
            liquidity_computed_at_ms: Some(now - 1000),
        },
        buy_volume: 300.0,
        sell_volume: 100.0,
        trade_count: 40,
        window_ms: 5000,
        vpin: Some(0.82),
        vpin_zscore: Some(2.4),
        vpin_percentile: Some(0.96),
        vpin_bucket_count: 20,
        vpin_window_volume: 2000.0,
        per_venue_vpin: BTreeMap::new(),
        bid_depth_withdrawal: Some(10.0),
        ask_depth_withdrawal: Some(65.0),
        spread_bps: Some(7.0),
        book_update_rate: Some(100.0),
        sweep_score: Some(80.0),
    };
    let request = build_tof_anomaly_alert_request(&snapshot, now).expect("verified alert");
    let ref_price = ReferencePrice {
        price: 80000.0,
        source_ts_ms: now - 1000,
        received_at_ms: now,
    };
    let receipt = build_tof_delivery_evidence(
        &request,
        "123456789",
        now,
        now + 10,
        now + 100,
        Some(ref_price.clone()),
    )
    .expect("real receipt observation");
    assert_eq!(receipt.ack_at_ms, now + 100);
    assert_eq!(receipt.direction, "bullish");
    assert_eq!(receipt.detected_at_ms, now);
    assert_eq!(
        receipt.source_timestamps.vpin_bucket_end_ms,
        Some(now - 3000)
    );
    assert_eq!(receipt.source_timestamps.trade_ms, Some(now - 2000));
    assert_eq!(
        receipt.source_timestamps.liquidity_computed_ms,
        Some(now - 1000)
    );
    assert_eq!(
        receipt.source_timestamps.vpin_window_started_ms,
        Some(now - 60000)
    );
    assert_eq!(
        receipt.trigger_features.as_ref().unwrap().trade_imbalance,
        Some(0.5)
    );
    // A delayed HTTP receipt cannot turn the already sent direction into stale/unknown.
    let delayed = build_tof_delivery_evidence(
        &request,
        "123456780",
        now,
        now + 10,
        now + 180000,
        Some(ref_price.clone()),
    )
    .unwrap();
    assert_eq!(delayed.direction, receipt.direction);
    assert_eq!(receipt.reference_source, "monitor_btc_composite_mid");
    let mut request = request;
    for key in ["tradeImbalance", "depth", "spread"] {
        request
            .tof_metrics
            .as_mut()
            .unwrap()
            .metric_lineage
            .remove(key);
    }
    let absent =
        build_tof_delivery_evidence(&request, "123456781", now, now + 10, now + 100, None).unwrap();
    let absent = absent.trigger_features.unwrap();
    assert!(absent.trade_imbalance.is_none());
    assert!(absent.bid_drop_pct.is_none());
    assert!(absent.ask_drop_pct.is_none());
    assert!(absent.spread_bps.is_none());
    // Existing values may remain in an internal metric object after a source
    // family becomes stale/inferred. Those placeholders must not enter replay.
    {
        use btc_toxic_flow_monitor_rs::runtime::metric_provenance::MetricLineage;
        let metrics = request.tof_metrics.as_mut().unwrap();
        metrics.metric_lineage.insert(
            "vpin".into(),
            MetricLineage::observed("stale-vpin", now - 120001, true),
        );
        metrics.metric_lineage.insert(
            "tradeImbalance".into(),
            MetricLineage::inferred("inferred-flow", now),
        );
        metrics.metric_lineage.insert(
            "spread".into(),
            MetricLineage::observed("future-book", now + 10000, true),
        );
        metrics.metric_lineage.insert(
            "hazard".into(),
            MetricLineage::unavailable("missing-inputs"),
        );
    }
    let rejected =
        build_tof_delivery_evidence(&request, "123456782", now, now + 10, now + 100, None).unwrap();
    let rejected = rejected.trigger_features.unwrap();
    assert!(rejected.raw_vpin.is_none());
    assert!(rejected.relative_vpin.is_none());
    assert!(rejected.bucket_count.is_none());
    assert!(rejected.tof_score.is_none());
    assert!(rejected.trade_imbalance.is_none());
    assert!(rejected.spread_bps.is_none());
    request.test = Some(true);
    assert!(build_tof_delivery_evidence(
        &request,
        "123456789",
        now,
        now + 10,
        now + 100,
        Some(ref_price.clone())
    )
    .is_none());
    request.test = None;
    request.symbol = Some("ETH-PERP".into());
    assert!(build_tof_delivery_evidence(
        &request,
        "123456789",
        now,
        now + 10,
        now + 100,
        Some(ref_price)
    )
    .is_none());
    std::env::remove_var("TOF_DISCORD_ALERT_ENABLED");
}
