use btc_toxic_flow_monitor_rs::aggregated_funding::model::{
    aggregate, VenueSnapshot, FRESHNESS_MS,
};

const NOW: i64 = 1_789_727_000_000;
fn sample(exchange: &str, rate: f64, hours: f64, oi: f64) -> VenueSnapshot {
    VenueSnapshot {
        exchange: exchange.into(),
        rate,
        interval_hours: hours,
        oi_notional_usd: oi,
        source_time_ms: NOW - 1000,
        received_at_ms: NOW - 500,
        oi_time_ms: NOW - 2000,
        next_funding_time_ms: NOW + 3_600_000,
    }
}

#[test]
fn weights_same_time_oi_after_interval_normalization() {
    let point = aggregate(
        &[
            sample("binance", 0.0001, 8.0, 60.0),
            sample("okx", 0.0001, 4.0, 30.0),
            sample("bybit", -0.0001, 8.0, 10.0),
        ],
        NOW,
    );
    assert!((point.close.unwrap() - 0.00011).abs() < 1e-12);
    assert_eq!(point.source_count, 3);
    assert!(
        (point
            .venues
            .iter()
            .map(|v| v.weight.unwrap_or_default())
            .sum::<f64>()
            - 1.0)
            .abs()
            < 1e-12
    );
}

#[test]
fn invalid_stale_future_or_missing_oi_never_becomes_zero_rate() {
    for kind in [
        "stale_rate",
        "stale_oi",
        "future_rate",
        "future_received",
        "future_oi",
        "zero_oi",
        "nan_rate",
        "zero_hours",
        "past_settlement",
    ] {
        let mut bad = sample("okx", 0.0001, 8.0, 30.0);
        match kind {
            "stale_rate" => bad.source_time_ms = NOW - FRESHNESS_MS - 1,
            "stale_oi" => bad.oi_time_ms = NOW - FRESHNESS_MS - 1,
            "future_rate" => bad.source_time_ms = NOW + 1,
            "future_received" => bad.received_at_ms = NOW + 1,
            "future_oi" => bad.oi_time_ms = NOW + 1,
            "zero_oi" => bad.oi_notional_usd = 0.0,
            "nan_rate" => bad.rate = f64::NAN,
            "zero_hours" => bad.interval_hours = 0.0,
            _ => bad.next_funding_time_ms = NOW - 1,
        }
        let point = aggregate(&[sample("binance", 0.0001, 8.0, 60.0), bad], NOW);
        assert_eq!(point.close, None, "{kind}");
        assert_eq!(point.source_count, 1, "{kind}");
        assert_eq!(point.venues.len(), 3);
    }
}

#[test]
fn two_sources_are_usable_and_zero_rate_is_a_real_value() {
    let point = aggregate(
        &[
            sample("binance", 0.0, 8.0, 60.0),
            sample("bybit", 0.0, 8.0, 40.0),
        ],
        NOW,
    );
    assert_eq!(point.close, Some(0.0));
    assert_eq!(point.source_count, 2);
    assert_eq!(point.coverage_key, "binance,bybit");
    assert_eq!(
        point
            .venues
            .iter()
            .find(|v| v.exchange == "okx")
            .unwrap()
            .rate,
        None
    );
}

#[test]
fn duplicate_venue_cannot_increase_source_count_or_weight() {
    let point = aggregate(
        &[
            sample("binance", 0.001, 8.0, 1.0),
            sample("binance", 0.001, 8.0, 1.0),
        ],
        NOW,
    );
    assert_eq!(point.source_count, 1);
    assert_eq!(point.close, None);
}
