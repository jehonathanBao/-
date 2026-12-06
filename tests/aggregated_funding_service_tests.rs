use btc_toxic_flow_monitor_rs::aggregated_funding::{
    model::{aggregate, VenueSnapshot},
    store::FundingStore,
    FundingService, FundingWindow,
};
use std::{path::Path, sync::Arc};
const NOW: i64 = 1_789_728_030_000;
fn sample(
    at: i64,
    rate: f64,
) -> btc_toxic_flow_monitor_rs::aggregated_funding::model::FundingPoint {
    sample_with_source_times(at, at, at, rate)
}
fn sample_with_source_times(
    observed_at: i64,
    source_at: i64,
    received_at: i64,
    rate: f64,
) -> btc_toxic_flow_monitor_rs::aggregated_funding::model::FundingPoint {
    aggregate(
        &["binance", "okx", "bybit"].map(|e| VenueSnapshot {
            exchange: e.into(),
            rate,
            interval_hours: 8.0,
            oi_notional_usd: 100.0,
            source_time_ms: source_at,
            received_at_ms: received_at,
            oi_time_ms: source_at,
            next_funding_time_ms: observed_at + 28_800_000,
        }),
        observed_at,
    )
}
fn window(at: i64) -> FundingWindow {
    FundingWindow::new("BTCUSDT", "1h", 150, None, None, at).unwrap()
}
#[test]
fn query_rejects_unsupported_inputs_and_unbounded_ranges() {
    assert!(FundingWindow::new("DOGEUSDT", "1h", 150, None, None, NOW).is_err());
    assert!(FundingWindow::new("BTCUSDT", "1s", 150, None, None, NOW).is_err());
    assert!(FundingWindow::new("BTCUSDT", "1h", 0, None, None, NOW).is_err());
    assert!(FundingWindow::new("BTCUSDT", "1h", 1001, None, None, NOW).is_err());
    assert!(FundingWindow::new("BTCUSDT", "1m", 150, Some(0), None, NOW).is_err());
    assert!(FundingWindow::new("BTCUSDT", "1h", 150, Some(NOW + 1), None, NOW).is_err());
    assert_eq!(
        FundingWindow::new("BTCUSDT", "1h", 150, None, Some(i64::MAX), NOW)
            .unwrap()
            .to,
        NOW
    );
}
#[tokio::test]
async fn disabled_does_not_read_stored_values_or_start_collector() {
    let store = Arc::new(FundingStore::open(Path::new(":memory:")).unwrap());
    store.write("BTCUSDT", &sample(NOW, 0.0001)).unwrap();
    let service = FundingService::with_store(false, store);
    assert!(service.start().is_none());
    let response = service.read(window(NOW)).await.unwrap();
    assert_eq!(response.status, "disabled");
    assert!(response.points.is_empty());
    assert!(response.latest.is_none());
    assert!(response.read_only);
}
#[tokio::test]
async fn stale_latest_retains_observation_time_but_not_current_rate() {
    let store = Arc::new(FundingStore::open(Path::new(":memory:")).unwrap());
    store.write("BTCUSDT", &sample(NOW, 0.0001)).unwrap();
    let service = FundingService::with_store(true, store);
    let good = service.read(window(NOW + 1)).await.unwrap();
    assert_eq!(good.status, "healthy");
    let stale = service.read(window(NOW + 181_000)).await.unwrap();
    assert_eq!(stale.status, "unavailable");
    assert_eq!(stale.source_as_of_ms, Some(NOW));
    assert_eq!(stale.latest.unwrap().close, None);
}
#[tokio::test]
async fn source_time_does_not_advance_when_cached_sources_are_reobserved() {
    let store = Arc::new(FundingStore::open(Path::new(":memory:")).unwrap());
    for observed_at in [NOW, NOW + 60_000, NOW + 120_000, NOW + 240_000] {
        store
            .write(
                "BTCUSDT",
                &sample_with_source_times(observed_at, NOW, NOW, 0.0001),
            )
            .unwrap();
    }
    let service = FundingService::with_store(true, store);
    let response = service.read(window(NOW + 240_000)).await.unwrap();
    assert_eq!(response.status, "unavailable");
    assert_eq!(response.source_as_of_ms, Some(NOW));
    assert_eq!(response.latest.unwrap().observed_at_ms, NOW + 240_000);
}
#[tokio::test]
async fn query_never_reads_a_later_snapshot_and_does_not_backfill_history() {
    let store = Arc::new(FundingStore::open(Path::new(":memory:")).unwrap());
    store.write("BTCUSDT", &sample(NOW, 0.0001)).unwrap();
    let service = FundingService::with_store(true, store);
    let response = service.read(window(NOW - 1)).await.unwrap();
    assert!(response.latest.is_none());
    assert!(response.points.is_empty());
    assert_eq!(service.read(window(NOW)).await.unwrap().points.len(), 1);
}
#[tokio::test]
async fn hour_change_requires_continuous_same_coverage_and_uses_previous_weights() {
    let store = Arc::new(FundingStore::open(Path::new(":memory:")).unwrap());
    for minute in 0..=60 {
        store
            .write(
                "BTCUSDT",
                &sample(
                    NOW - 3_600_000 + minute * 60_000,
                    0.0001 + (minute as f64) * 0.000001,
                ),
            )
            .unwrap();
    }
    let service = FundingService::with_store(true, store.clone());
    let response = service.read(window(NOW)).await.unwrap();
    assert!((response.change1h.unwrap() - 0.00006).abs() < 1e-12);
    assert!((response.change1h_rate_only.unwrap() - 0.00006).abs() < 1e-12);
    let mut changed = sample(NOW - 1_800_000, 0.0001);
    changed.coverage_changed = true;
    store.write("BTCUSDT", &changed).unwrap();
    let response = service.read(window(NOW)).await.unwrap();
    assert_eq!(response.change1h, None);
    assert_eq!(response.change1h_reason, Some("coverage_changed"));
}
#[tokio::test]
async fn hour_change_revalidates_the_baseline_at_the_exact_target() {
    let store = Arc::new(FundingStore::open(Path::new(":memory:")).unwrap());
    let target = NOW - 3_600_000;
    let baseline_observed_at = target - 30_000;
    store
        .write(
            "BTCUSDT",
            &sample_with_source_times(
                baseline_observed_at,
                baseline_observed_at - 179_000,
                baseline_observed_at,
                0.0001,
            ),
        )
        .unwrap();
    for minute in 1..=60 {
        let observed_at = target + minute * 60_000;
        store
            .write(
                "BTCUSDT",
                &sample(observed_at, 0.0001 + minute as f64 * 0.000001),
            )
            .unwrap();
    }

    let response = FundingService::with_store(true, store)
        .read(window(NOW))
        .await
        .unwrap();
    assert_eq!(response.change1h, None);
    assert_eq!(response.change1h_rate_only, None);
    assert_eq!(response.change1h_reason, Some("history_insufficient"));
}

#[tokio::test]
async fn hour_change_includes_the_baseline_in_gap_checks() {
    let store = Arc::new(FundingStore::open(Path::new(":memory:")).unwrap());
    let target = NOW - 3_600_000;
    store
        .write("BTCUSDT", &sample(target - 150_000, 0.0001))
        .unwrap();
    for minute in 1..=60 {
        store
            .write("BTCUSDT", &sample(target + minute * 60_000, 0.0002))
            .unwrap();
    }
    let response = FundingService::with_store(true, store)
        .read(window(NOW))
        .await
        .unwrap();
    assert_eq!(response.change1h, None);
    assert_eq!(response.change1h_rate_only, None);
    assert_eq!(response.change1h_reason, Some("coverage_changed"));
}

#[tokio::test]
async fn hour_change_accepts_a_baseline_fresh_at_the_exact_target() {
    let store = Arc::new(FundingStore::open(Path::new(":memory:")).unwrap());
    let target = NOW - 3_600_000;
    let baseline_observed_at = target - 30_000;
    store
        .write(
            "BTCUSDT",
            &sample_with_source_times(
                baseline_observed_at,
                target - 180_000,
                baseline_observed_at,
                0.0001,
            ),
        )
        .unwrap();
    for minute in 1..=60 {
        let observed_at = target + minute * 60_000;
        store
            .write(
                "BTCUSDT",
                &sample(observed_at, 0.0001 + minute as f64 * 0.000001),
            )
            .unwrap();
    }

    let response = FundingService::with_store(true, store)
        .read(window(NOW))
        .await
        .unwrap();
    assert!((response.change1h.unwrap() - 0.00006).abs() < 1e-12);
    assert!((response.change1h_rate_only.unwrap() - 0.00006).abs() < 1e-12);
    assert_eq!(response.change1h_reason, None);
}
#[tokio::test]
async fn hour_change_checks_continuity_from_the_baseline_observation() {
    let store = Arc::new(FundingStore::open(Path::new(":memory:")).unwrap());
    let target = NOW - 3_600_000;
    let baseline_observed_at = target - 150_000;
    store
        .write(
            "BTCUSDT",
            &sample_with_source_times(
                baseline_observed_at,
                target - 180_000,
                baseline_observed_at,
                0.0001,
            ),
        )
        .unwrap();
    for minute in 1..=59 {
        let observed_at = target + 60_000 + minute * 60_000;
        store
            .write(
                "BTCUSDT",
                &sample(observed_at, 0.0001 + minute as f64 * 0.000001),
            )
            .unwrap();
    }

    let response = FundingService::with_store(true, store)
        .read(window(NOW))
        .await
        .unwrap();
    assert_eq!(response.change1h, None);
    assert_eq!(response.change1h_rate_only, None);
    assert_eq!(response.change1h_reason, Some("coverage_changed"));
}
#[tokio::test]
async fn api_is_read_only_and_returns_explicit_disabled_state() {
    let mut config = btc_toxic_flow_monitor_rs::config::AppConfig::from_env().unwrap();
    config.sqlite_enabled = false;
    let state = btc_toxic_flow_monitor_rs::app::AppState::new(config);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        axum::serve(
            listener,
            btc_toxic_flow_monitor_rs::api::server::router(state),
        )
        .await
        .unwrap();
    });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let url = format!("http://{addr}/api/market/aggregated-funding");
    let response = client.get(&url).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let json: serde_json::Value = response.json().await.unwrap();
    assert_eq!(json["status"], "disabled");
    assert_eq!(json["readOnly"], true);
    assert_eq!(
        client
            .get(format!("{url}?symbol=BAD"))
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    assert_eq!(client.post(&url).send().await.unwrap().status(), 405);
    task.abort();
}
