//! Real consumer scheduling regressions; no network or external notifications.
use crate::storage::{
    spot_whale_repo::{SpotWhaleRepo, SpotWhaleSignalQuery},
    vpin_repo::VpinRepo,
};
use crate::{
    market_data::event_bus::{MarketDataBus, MarketDataEvent},
    normalizers::trade::now_ms,
    storage::SqliteStore,
    toxicity::{toxic_service::ToxicService, vpin_service::VpinService},
    types::market::{AggressorSide, NormalizedTrade, Venue},
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

struct Fixture {
    path: String,
    store: SqliteStore,
}
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir()
            .join(format!("r25-{}.sqlite", uuid::Uuid::new_v4()))
            .to_string_lossy()
            .into_owned();
        let store = SqliteStore::open(&path).unwrap();
        store.migrate().unwrap();
        Self { path, store }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            if let Err(error) = std::fs::remove_file(format!("{}{suffix}", self.path)) {
                if error.kind() != std::io::ErrorKind::NotFound && !std::thread::panicking() {
                    panic!("fixture cleanup failed: {error}");
                }
            }
        }
    }
}
struct Locked {
    waiting: Option<tokio::sync::oneshot::Receiver<bool>>,
    release: std::sync::mpsc::Sender<()>,
    released: Arc<AtomicBool>,
    holder: Option<std::thread::JoinHandle<anyhow::Result<()>>>,
}
impl Drop for Locked {
    fn drop(&mut self) {
        let _ = self.release.send(());
        if let Some(holder) = self.holder.take() {
            let _ = holder.join();
        }
    }
}
fn lock(store: &SqliteStore) -> Locked {
    let held = store.clone();
    let diag = store.clone();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (waiting_tx, waiting) = tokio::sync::oneshot::channel();
    let (release, release_rx) = std::sync::mpsc::channel();
    let released = Arc::new(AtomicBool::new(false));
    let flag = released.clone();
    let holder = std::thread::spawn(move || {
        held.with_write_connection(|_| {
            entered_tx.send(()).unwrap();
            let until = Instant::now() + Duration::from_secs(2);
            while diag.writer_diagnostics().waiting == 0 && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(1));
            }
            let _ = waiting_tx.send(diag.writer_diagnostics().waiting > 0);
            let _ = release_rx.recv_timeout(Duration::from_millis(500));
            flag.store(true, Ordering::Release);
            Ok(())
        })
    });
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    Locked {
        waiting: Some(waiting),
        release,
        released,
        holder: Some(holder),
    }
}
async fn heartbeat(mut l: Locked, store: &SqliteStore) -> (bool, bool, bool) {
    let witnessed = tokio::time::timeout(Duration::from_secs(4), l.waiting.take().unwrap())
        .await
        .unwrap()
        .unwrap();
    tokio::time::sleep(Duration::from_millis(10)).await;
    let responsive = !l.released.load(Ordering::Acquire);
    let one = store.writer_diagnostics().waiting == 1;
    let _ = l.release.send(());
    l.holder.take().unwrap().join().unwrap().unwrap();
    (witnessed, responsive, one)
}
fn idle(store: &SqliteStore) -> bool {
    let d = store.writer_diagnostics();
    d.waiting == 0 && d.opening == 0 && d.active.is_none()
}
struct StopVpin(VpinService);
impl Drop for StopVpin {
    fn drop(&mut self) {
        self.0.stop();
    }
}
struct StopToxic(ToxicService);
impl Drop for StopToxic {
    fn drop(&mut self) {
        self.0.stop();
    }
}
async fn wait_until(mut f: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(4), async {
        while !f() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}
fn trade(ts: i64, size: f64) -> NormalizedTrade {
    NormalizedTrade {
        venue: Venue::Binance,
        symbol: "BTC-PERP".into(),
        ts,
        price: 80_000.,
        size_btc: size,
        size_usd: size * 80_000.,
        aggressor_side: AggressorSide::Buy,
        trade_id: Some(ts.to_string()),
    }
}
#[tokio::test(flavor = "current_thread")]
async fn r25_vpin_actual_consumer_does_not_block_timer_on_writer_lock() {
    let f = Fixture::new();
    let config = super::tests::test_config(f.path.clone());
    let bus = MarketDataBus::new(128);
    let service = VpinService::new(bus.clone(), &config, Some(f.store.clone()));
    let _stop = StopVpin(service.clone());
    let l = lock(&f.store);
    service.start();
    bus.publish(MarketDataEvent::Trade(trade(now_ms(), 250.)));
    let observed = heartbeat(l, &f.store).await;
    wait_until(|| service.recent_buckets(10).unwrap().len() == 2 && idle(&f.store)).await;
    service.stop();
    assert!(observed.0, "must witness actual VPIN SQL wait");
    assert!(
        observed.1,
        "VPIN blocked runtime timer until writer release"
    );
    assert!(observed.2, "only one VPIN batch may wait");
    assert_eq!(service.recent_buckets(10).unwrap().len(), 2);
}
#[tokio::test(flavor = "current_thread")]
async fn r25_toxic_actual_periodic_consumer_does_not_block_timer_on_own_store() {
    let f = Fixture::new();
    let mut config = super::tests::test_config(f.path.clone());
    config.windows_ms = vec![60_000];
    config.toxic_compute_interval_ms = 60_000;
    let state = super::AppState::new(config.clone());
    let flow = state.flow_service_for_tests();
    let ts = now_ms();
    flow.add_trade_for_tests(trade(ts, 10_000.));
    flow.recompute_for_tests(ts);
    let manager = Arc::new(crate::regime_thresholds::RegimeThresholdManager::new(
        &crate::types::regime::RegimeThresholds {
            enabled: false,
            ..Default::default()
        },
    ));
    let service = ToxicService::new_with_regime(
        flow,
        state.inner.markout_service.clone(),
        state.sweep_service_for_tests(),
        state.vpin_service_for_tests(),
        state.liquidation_service_for_tests(),
        &config,
        manager,
    );
    let _stop = StopToxic(service.clone());
    let actual = service.store().unwrap();
    let l = lock(&actual);
    service.start();
    let observed = heartbeat(l, &actual).await;
    wait_until(|| {
        service
            .get_state()
            .latest_event
            .as_ref()
            .is_some_and(|event| {
                service
                    .list_recent_events(10)
                    .unwrap()
                    .first()
                    .is_some_and(|row| row.id == event.id)
            })
            && idle(&actual)
    })
    .await;
    service.stop();
    assert!(observed.0, "must witness Toxic's own store SQL wait");
    assert!(
        observed.1,
        "Toxic blocked runtime timer until writer release"
    );
    assert!(observed.2, "only one Toxic batch may wait");
    assert_eq!(service.list_recent_events(10).unwrap().len(), 1);
    assert!(
        service.get_state().latest_event.is_some(),
        "complete state tail must publish"
    );
}
fn spot_trade(ts: i64) -> crate::spot_whale_monitor::types::SpotTrade {
    use crate::spot_whale_monitor::types::*;
    SpotTrade {
        ts,
        exchange: SpotExchange::Binance,
        symbol: "BTC".into(),
        market: "spot".into(),
        price: 80_000.,
        qty_base: 1000.,
        notional_usd: 80_000_000.,
        side: SpotTradeSide::Buy,
        trade_id: Some(format!("r25-{ts}")),
    }
}
#[tokio::test(flavor = "current_thread")]
async fn r25_spot_actual_live_ingress_does_not_block_timer_on_writer_lock() {
    let f = Fixture::new();
    let ts = now_ms();
    let service = crate::spot_whale_monitor::service::SpotWhaleService::new(
        true,
        true,
        ts - 120_000,
        Some(f.store.clone()),
    );
    let write_target = f.store.writer_diagnostics().completed + 3; // holder + INSERT + notification UPDATE
    let l = lock(&f.store);
    let live = service.clone();
    let mut actor = tokio::spawn(async move {
        live.ingest_live_trade(spot_trade(ts)).await;
    });
    let observed = heartbeat(l, &f.store).await;
    finish(&mut actor).await;
    wait_until(|| spot_finished(&service, &f.store, write_target)).await;
    assert!(observed.0, "must witness accepted Spot signal SQL wait");
    assert!(
        observed.1,
        "Spot live ingress blocked runtime timer until writer release"
    );
    assert!(observed.2, "only one accepted Spot batch may wait");
    assert_eq!(spot_rows(&f.store).len(), 1);
}
async fn finish(actor: &mut tokio::task::JoinHandle<()>) {
    match tokio::time::timeout(Duration::from_secs(4), &mut *actor).await {
        Ok(result) => result.unwrap(),
        Err(_) => {
            actor.abort();
            let _ = actor.await;
            panic!("actor completion deadline");
        }
    }
}
fn spot_rows(store: &SqliteStore) -> Vec<crate::spot_whale_monitor::types::SpotWhaleSignal> {
    store
        .query_spot_whale_signals(&SpotWhaleSignalQuery {
            limit: 10,
            ..Default::default()
        })
        .unwrap()
}
fn spot_finished(
    service: &crate::spot_whale_monitor::service::SpotWhaleService,
    store: &SqliteStore,
    write_target: u64,
) -> bool {
    let rows = spot_rows(store);
    service.notification_admissions_for_tests() == 1
        && rows.len() == 1
        && store.writer_diagnostics().completed >= write_target
        && idle(store)
}
#[tokio::test(flavor = "current_thread")]
async fn r25_spot_cancelled_caller_preserves_sql_dedupe_and_notification_admission() {
    let f = Fixture::new();
    let ts = now_ms();
    let service = crate::spot_whale_monitor::service::SpotWhaleService::new(
        true,
        true,
        ts - 120_000,
        Some(f.store.clone()),
    );
    let write_target = f.store.writer_diagnostics().completed + 3;
    let mut l = lock(&f.store);
    let live = service.clone();
    let actor = tokio::spawn(async move {
        live.ingest_live_trade(spot_trade(ts)).await;
    });
    assert!(
        tokio::time::timeout(Duration::from_secs(4), l.waiting.take().unwrap())
            .await
            .unwrap()
            .unwrap()
    );
    assert!(!l.released.load(Ordering::Acquire));
    actor.abort();
    assert!(actor.await.unwrap_err().is_cancelled());
    let _ = l.release.send(());
    l.holder.take().unwrap().join().unwrap().unwrap();
    wait_until(|| spot_finished(&service, &f.store, write_target)).await;
    let row = spot_rows(&f.store).pop().unwrap();
    service.ingest_live_trade(spot_trade(ts)).await;
    assert_eq!(service.notification_admissions_for_tests(), 1);
    assert_eq!(spot_rows(&f.store).len(), 1);
    assert!(!row.discord_sent);
    assert!(row.discord_sent_at.is_none());
    assert!(row.read_only && row.analysis_only && !row.execution_enabled);
}
#[tokio::test(flavor = "current_thread")]
async fn r25_vpin_partial_sql_failure_keeps_independent_commits_and_exact_fields() {
    let f = Fixture::new();
    let config = super::tests::test_config(f.path.clone());
    f.store.with_write_connection(|c|{c.execute_batch("CREATE TRIGGER r25_fail_bucket BEFORE INSERT ON vpin_buckets WHEN NEW.id=2 BEGIN SELECT RAISE(FAIL,'r25 controlled bucket failure'); END;")?; Ok(())}).unwrap();
    let bus = MarketDataBus::new(128);
    let service = VpinService::new(bus.clone(), &config, Some(f.store.clone()));
    let _stop = StopVpin(service.clone());
    service.start();
    let ts = now_ms();
    let mut wrong = trade(ts, 100.);
    wrong.symbol = "ETH-PERP".into();
    bus.publish(MarketDataEvent::Trade(wrong));
    let mut sell = trade(ts + 1, 350.);
    sell.aggressor_side = AggressorSide::Sell;
    bus.publish(MarketDataEvent::Trade(sell));
    wait_until(|| {
        f.store
            .list_recent_buckets(10)
            .unwrap()
            .iter()
            .any(|b| b.id == 3)
            && idle(&f.store)
    })
    .await;
    let mut actual = f.store.list_recent_buckets(10).unwrap();
    actual.sort_by_key(|b| b.id);
    let mut expected = service.shared_engine_for_tests().read().recent_buckets(10);
    expected.retain(|b| b.id != 2);
    expected.sort_by_key(|b| b.id);
    assert_eq!(
        serde_json::to_value(&actual).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
    assert_eq!(actual.iter().map(|b| b.id).collect::<Vec<_>>(), vec![1, 3]);
    assert_eq!(service.get_state().metrics.active_bucket_progress_btc, 50.);
    bus.publish(MarketDataEvent::Trade(trade(ts + 2, 50.)));
    wait_until(|| {
        f.store
            .list_recent_buckets(10)
            .unwrap()
            .iter()
            .any(|b| b.id == 4)
            && idle(&f.store)
    })
    .await;
    service.stop();
    let all = f.store.list_recent_buckets(10).unwrap();
    assert_eq!(all.len(), 3);
    let mixed = all.iter().find(|b| b.id == 4).unwrap();
    assert_eq!((mixed.buy_btc, mixed.sell_btc), (50., 50.));
    assert_eq!((mixed.start_ts, mixed.end_ts), (ts + 1, ts + 2));
}
fn toxic_fixture(f: &Fixture, interval: u64) -> ToxicService {
    let mut config = super::tests::test_config(f.path.clone());
    config.windows_ms = vec![60_000];
    config.toxic_compute_interval_ms = interval;
    let state = super::AppState::new(config.clone());
    let flow = state.flow_service_for_tests();
    let ts = now_ms();
    flow.add_trade_for_tests(trade(ts, 10_000.));
    flow.recompute_for_tests(ts);
    ToxicService::new_with_regime(
        flow,
        state.inner.markout_service.clone(),
        state.sweep_service_for_tests(),
        state.vpin_service_for_tests(),
        state.liquidation_service_for_tests(),
        &config,
        Arc::new(crate::regime_thresholds::RegimeThresholdManager::new(
            &crate::types::regime::RegimeThresholds {
                enabled: false,
                ..Default::default()
            },
        )),
    )
}
#[tokio::test(flavor = "current_thread")]
async fn r25_toxic_sql_failure_remains_retryable_and_payload_matches_original_engine() {
    let f = Fixture::new();
    let service = toxic_fixture(&f, 50);
    let _stop = StopToxic(service.clone());
    let store = service.store().unwrap();
    store.with_write_connection(|c|{c.execute_batch("CREATE TRIGGER r25_fail_toxic BEFORE INSERT ON toxic_events BEGIN SELECT RAISE(FAIL,'r25 controlled event failure'); END;")?;Ok(())}).unwrap();
    let before = store.writer_diagnostics().completed;
    service.start();
    wait_until(|| {
        store.writer_diagnostics().completed > before
            && idle(&store)
            && !service.get_state().results.is_empty()
    })
    .await;
    assert!(service.list_recent_events(10).unwrap().is_empty());
    assert!(service.get_state().recent_events.is_empty());
    let result = service.get_state().results["60000"].clone();
    let expected =
        crate::toxicity::toxic_volume_engine::ToxicVolumeEngine::new(service.get_current_params())
            .build_event_if_triggered(&result)
            .unwrap();
    store
        .with_write_connection(|c| {
            c.execute_batch("DROP TRIGGER r25_fail_toxic")?;
            Ok(())
        })
        .unwrap();
    wait_until(|| service.get_state().latest_event.is_some() && idle(&store)).await;
    let event = service.list_recent_events(10).unwrap().pop().unwrap();
    let mut actual = serde_json::to_value(&event).unwrap();
    let mut original = serde_json::to_value(expected).unwrap();
    actual.as_object_mut().unwrap().remove("id");
    original.as_object_mut().unwrap().remove("id");
    assert_eq!(
        actual, original,
        "only UUID may vary across original engine executions"
    );
    let watermark = service.get_state().updated_at;
    wait_until(|| service.get_state().updated_at > watermark).await;
    service.stop();
    assert_eq!(
        service.list_recent_events(10).unwrap().len(),
        1,
        "same semantic event must remain deduplicated after recovery"
    );
}
#[tokio::test(flavor = "current_thread")]
async fn r25_spot_retention_and_notification_result_do_not_block_timers() {
    let f = Fixture::new();
    let ts = now_ms();
    let service = crate::spot_whale_monitor::service::SpotWhaleService::new(
        true,
        true,
        ts - 120_000,
        Some(f.store.clone()),
    );
    let row = service.ingest_trade(spot_trade(ts)).pop().unwrap();
    let l = lock(&f.store);
    let worker = service.clone();
    let id = row.id.clone();
    let mut actor = tokio::spawn(async move {
        worker
            .update_discord_outcome_async(id, false, None, "r25_local_no_delivery".into())
            .await;
    });
    let outcome = heartbeat(l, &f.store).await;
    finish(&mut actor).await;
    assert!(
        outcome.0 && outcome.1 && outcome.2,
        "actual notification SQL must leave timer runnable"
    );
    let saved = spot_rows(&f.store).pop().unwrap();
    assert_eq!(saved.discord_reason, "r25_local_no_delivery");
    assert!(!saved.discord_sent);
    let l = lock(&f.store);
    let worker = service.clone();
    let mut actor = tokio::spawn(async move {
        worker.run_retention_async(ts).await;
    });
    let retention = heartbeat(l, &f.store).await;
    finish(&mut actor).await;
    assert!(
        retention.0 && retention.1 && retention.2,
        "actual retention SQL must leave timer runnable"
    );
    assert_eq!(
        spot_rows(&f.store).len(),
        1,
        "protected real row must remain"
    );
}
#[tokio::test(flavor = "current_thread")]
async fn r25_ordinary_trades_do_not_enqueue_database_work() {
    let f = Fixture::new();
    let config = super::tests::test_config(f.path.clone());
    let bus = MarketDataBus::new(128);
    let vpin = VpinService::new(bus.clone(), &config, Some(f.store.clone()));
    let _stop = StopVpin(vpin.clone());
    let spot = crate::spot_whale_monitor::service::SpotWhaleService::new(
        true,
        true,
        now_ms() - 120_000,
        Some(f.store.clone()),
    );
    let before = f.store.writer_diagnostics().completed;
    vpin.start();
    bus.publish(MarketDataEvent::Trade(trade(now_ms(), 30.)));
    let mut small = spot_trade(now_ms());
    small.qty_base = 0.01;
    small.notional_usd = 800.;
    spot.ingest_live_trade(small).await;
    wait_until(|| vpin.get_state().metrics.active_bucket_progress_btc == 30.).await;
    vpin.stop();
    assert_eq!(f.store.writer_diagnostics().completed, before);
    assert_eq!(spot.notification_admissions_for_tests(), 0);
    assert!(f.store.list_recent_buckets(10).unwrap().is_empty());
    assert!(spot_rows(&f.store).is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn r25_spot_sql_failure_still_admits_original_notification_without_retry() {
    let f = Fixture::new();
    let ts = now_ms();
    let service = crate::spot_whale_monitor::service::SpotWhaleService::new(
        true,
        true,
        ts - 120_000,
        Some(f.store.clone()),
    );
    f.store.with_write_connection(|c| {
        c.execute_batch("CREATE TRIGGER r25_fail_spot BEFORE INSERT ON spot_whale_signals BEGIN SELECT RAISE(FAIL,'r25 controlled spot failure'); END;")?;
        Ok(())
    }).unwrap();
    let before = f.store.writer_diagnostics().completed;
    service.ingest_live_trade(spot_trade(ts)).await;
    // The failed INSERT and the original notification-result UPDATE both
    // actually ran. Admission is not an external delivery claim.
    wait_until(|| {
        service.notification_admissions_for_tests() == 1
            && f.store.writer_diagnostics().completed >= before + 2
            && idle(&f.store)
    })
    .await;
    assert!(spot_rows(&f.store).is_empty());
    service.ingest_live_trade(spot_trade(ts)).await;
    assert_eq!(service.notification_admissions_for_tests(), 1);
    assert_eq!(f.store.writer_diagnostics().completed, before + 2);
}

#[tokio::test(flavor = "current_thread")]
async fn r25_spot_async_payload_matches_original_sync_path_for_btc_and_eth() {
    for symbol in ["BTC", "ETH"] {
        let f = Fixture::new();
        let ts = now_ms();
        let legacy = crate::spot_whale_monitor::service::SpotWhaleService::new(
            true,
            true,
            ts - 120_000,
            None,
        );
        let live = crate::spot_whale_monitor::service::SpotWhaleService::new(
            true,
            true,
            ts - 120_000,
            Some(f.store.clone()),
        );
        let mut input = spot_trade(ts);
        input.symbol = symbol.into();
        if symbol == "ETH" {
            input.price = 3_000.;
            input.qty_base = 10_000.;
            input.notional_usd = 30_000_000.;
        }
        let mut expected = legacy
            .ingest_trade(input.clone())
            .pop()
            .expect("real detector fixture must qualify");
        let write_target = f.store.writer_diagnostics().completed + 2;
        live.ingest_live_trade(input).await;
        wait_until(|| spot_finished(&live, &f.store, write_target)).await;
        let actual = spot_rows(&f.store).pop().unwrap();
        assert!(!actual.discord_sent && actual.discord_sent_at.is_none());
        // Only the original notifier's local outcome replaces the initial gate
        // explanation. All event identity, direction, score and clocks match.
        let settings =
            crate::spot_whale_monitor::discord_notifier::SpotWhaleDiscordSettings::from_env(true);
        expected.discord_reason =
            crate::spot_whale_monitor::discord_notifier::notify_spot_whale_discord(
                &settings, &expected,
            )
            .await
            .reason;
        assert_eq!(
            serde_json::to_value(actual).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
}

#[test]
fn toxic_flow_quality_does_not_refresh_an_old_upstream_window() {
    let fixture = Fixture::new();
    let service = toxic_fixture(&fixture, 250);
    let fresh = service.compute_once_for_tests(now_ms());
    assert!(fresh.quality.has_flow, "fixture must contain a fresh flow window");

    // No upstream recomputation occurs between these calls. Advancing only the
    // downstream calculation clock must not renew the source observation.
    let stale = service.compute_once_for_tests(fresh.updated_at + 60_000);
    assert!(
        !stale.quality.has_flow,
        "an old flow window must not appear usable because the toxic service ran again"
    );
}
