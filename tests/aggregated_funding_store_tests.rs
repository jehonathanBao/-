use btc_toxic_flow_monitor_rs::aggregated_funding::{
    model::{aggregate, VenueSnapshot},
    store::FundingStore,
};
use std::path::Path;

fn point(at: i64, rate: f64) -> btc_toxic_flow_monitor_rs::aggregated_funding::model::FundingPoint {
    aggregate(
        &["binance", "okx", "bybit"].map(|v| VenueSnapshot {
            exchange: v.into(),
            rate,
            interval_hours: 8.0,
            oi_notional_usd: 100.0,
            source_time_ms: at - 1,
            received_at_ms: at,
            oi_time_ms: at - 1,
            next_funding_time_ms: at + 28_800_000,
        }),
        at,
    )
}

#[test]
fn minute_updates_keep_extremes_and_real_observation_time() {
    let store = FundingStore::open(Path::new(":memory:")).unwrap();
    store.write("BTCUSDT", &point(120_010, 0.0001)).unwrap();
    store.write("BTCUSDT", &point(150_000, 0.0003)).unwrap();
    store.write("BTCUSDT", &point(170_000, 0.0002)).unwrap();
    let rows = store.points("BTCUSDT", 120_000, 180_000, 60_000).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].time, 120_000);
    assert_eq!(rows[0].observed_at_ms, 170_000);
    assert!((rows[0].high.unwrap() - 0.0003).abs() < 1e-12);
    assert!((rows[0].low.unwrap() - 0.0001).abs() < 1e-12);
    assert!((rows[0].close.unwrap() - 0.0002).abs() < 1e-12);
    assert!(store
        .points("BTCUSDT", 120_000, 169_999, 60_000)
        .unwrap()
        .is_empty());
    assert!(store
        .points("ETHUSDT", 120_000, 180_000, 60_000)
        .unwrap()
        .is_empty());
}

#[test]
fn non_aligned_bounds_use_observation_time_without_lookahead() {
    let store = FundingStore::open(Path::new(":memory:")).unwrap();
    store.write("BTCUSDT", &point(60_020, 0.0001)).unwrap();
    store.write("BTCUSDT", &point(120_045, 0.0002)).unwrap();
    store.write("BTCUSDT", &point(180_060, 0.0003)).unwrap();

    let rows = store.points("BTCUSDT", 120_030, 180_050, 60_000).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].time, 120_000);
    assert_eq!(rows[0].observed_at_ms, 120_045);
}

#[test]
fn larger_buckets_mark_coverage_changes_without_inventing_gaps() {
    let store = FundingStore::open(Path::new(":memory:")).unwrap();
    store.write("BTCUSDT", &point(120_010, 0.0001)).unwrap();
    let mut partial = point(180_010, 0.0002);
    partial.coverage_key = "binance,okx".into();
    partial.source_count = 2;
    store.write("BTCUSDT", &partial).unwrap();
    let rows = store.points("BTCUSDT", 0, 300_000, 300_000).unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].coverage_changed);
    assert_eq!(rows[0].source_count, 2);
    assert_eq!(rows[0].observed_at_ms, 180_010);
    assert!(store
        .points("BTCUSDT", 300_000, 600_000, 60_000)
        .unwrap()
        .is_empty());
}

#[test]
fn persistence_survives_reopening_and_older_samples_cannot_rewind() {
    let path = std::env::temp_dir().join(format!("funding-test-{}.sqlite", uuid::Uuid::new_v4()));
    {
        let store = FundingStore::open(&path).unwrap();
        store.write("BTCUSDT", &point(170_000, 0.0002)).unwrap();
        store.write("BTCUSDT", &point(160_000, 0.0001)).unwrap();
    }
    {
        let store = FundingStore::open(&path).unwrap();
        let rows = store.points("BTCUSDT", 120_000, 180_000, 60_000).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].observed_at_ms, 170_000);
    }
    let _ = std::fs::remove_file(&path);
}
