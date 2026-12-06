//! Real SQLite lock/close regressions. No collectors or external notifications.
use crate::{contract_whale_monitor::read_deadline::OwnedConnectionDeadline, storage::SqliteStore};
use std::{
    sync::{atomic::{AtomicBool, Ordering}, Arc},
    time::{Duration, Instant},
};

struct Gate {
    release: std::sync::mpsc::Sender<()>,
    released: Arc<AtomicBool>,
    holder: Option<std::thread::JoinHandle<rusqlite::Result<()>>>,
}
impl Drop for Gate {
    fn drop(&mut self) {
        let _ = self.release.send(());
        if let Some(holder) = self.holder.take() {
            let result = holder.join();
            if !std::thread::panicking() {
                result.expect("gate thread panicked").expect("gate SQL failed");
            }
        }
    }
}
struct ClosePayload {
    entered: Option<tokio::sync::oneshot::Sender<()>>,
    release: std::sync::mpsc::Receiver<()>,
    released: Arc<AtomicBool>,
}
unsafe extern "C" fn close_destructor(pointer: *mut std::ffi::c_void) {
    if pointer.is_null() { return; }
    // SQLite owns this allocation after registration and invokes xDestroy once.
    // No assertion or unwrap may unwind across this C boundary.
    let mut payload = unsafe { Box::from_raw(pointer.cast::<ClosePayload>()) };
    if let Some(entered) = payload.entered.take() { let _ = entered.send(()); }
    let _ = payload.release.recv_timeout(Duration::from_millis(900));
    payload.released.store(true, Ordering::Release);
}
unsafe extern "C" fn sql_null(
    context: *mut rusqlite::ffi::sqlite3_context,
    _: std::ffi::c_int,
    _: *mut *mut rusqlite::ffi::sqlite3_value,
) {
    unsafe { rusqlite::ffi::sqlite3_result_null(context); }
}

#[tokio::test(flavor = "current_thread")]
async fn r26_deadline_interrupt_does_not_block_runtime_on_real_close_mutex() {
    let connection = rusqlite::Connection::open_in_memory().unwrap();
    let (entered_tx, entered) = tokio::sync::oneshot::channel();
    let (release, release_rx) = std::sync::mpsc::channel();
    let released = Arc::new(AtomicBool::new(false));
    let payload = Box::new(ClosePayload { entered: Some(entered_tx), release: release_rx, released: released.clone() });
    let raw = Box::into_raw(payload);
    // Registration failure also transfers xDestroy ownership to SQLite.
    let code = unsafe {
        rusqlite::ffi::sqlite3_create_function_v2(
            connection.handle(), c"r26_close_gate".as_ptr(), 0,
            rusqlite::ffi::SQLITE_UTF8, raw.cast(), Some(sql_null), None, None,
            Some(close_destructor),
        )
    };
    assert_eq!(code, rusqlite::ffi::SQLITE_OK);
    let end = Instant::now() + Duration::from_millis(150);
    let deadline = OwnedConnectionDeadline::new(&connection, end);
    let holder = std::thread::spawn(move || connection.close().map_err(|(_, error)| error));
    let gate = Gate { release, released, holder: Some(holder) };
    tokio::time::timeout(Duration::from_millis(500), entered).await.unwrap().unwrap();
    assert!(Instant::now() < end, "close fixture did not enter before the deadline");
    tokio::time::sleep_until(tokio::time::Instant::from_std(end + Duration::from_millis(60))).await;
    assert!(!gate.released.load(Ordering::Acquire), "deadline interrupt blocked the Tokio timer until the close fallback released");
    assert!(deadline.check().is_err());
    drop(deadline);
    drop(gate);
    let other = rusqlite::Connection::open_in_memory().unwrap();
    assert_eq!(other.query_row("SELECT 7", [], |row| row.get::<_, i64>(0)).unwrap(), 7);
}

struct DatabaseFixture { path: String }
impl DatabaseFixture {
    fn new() -> Self {
        Self { path: std::env::temp_dir().join(format!("r26-{}.sqlite", uuid::Uuid::new_v4())).to_string_lossy().into_owned() }
    }
}
impl Drop for DatabaseFixture {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            if let Err(error) = std::fs::remove_file(format!("{}{suffix}", self.path)) {
                if error.kind() != std::io::ErrorKind::NotFound && !std::thread::panicking() { panic!("fixture cleanup failed: {error}"); }
            }
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn r26_real_auto_push_reader_keeps_runtime_responsive_under_file_lock() {
    let fixture = DatabaseFixture::new();
    let mut config = super::tests::test_config(fixture.path.clone());
    config.contract_whale_monitor.enabled = true;
    config.contract_whale_monitor.dry_run = true;
    let state = super::AppState::new(config);
    let store: SqliteStore = state.contract_whale_store().expect("fixture store");
    let before = store.read_connection_open_count();
    let (entered_tx, entered) = tokio::sync::oneshot::channel();
    let (release, release_rx) = std::sync::mpsc::channel();
    let released = Arc::new(AtomicBool::new(false));
    let flag = released.clone();
    let observed_store = store.clone();
    let path = fixture.path.clone();
    let holder = std::thread::spawn(move || -> rusqlite::Result<()> {
        let connection = rusqlite::Connection::open(path)?;
        // Only this fixture uses rollback mode to make the real read wait.
        connection.execute_batch("PRAGMA journal_mode=DELETE; BEGIN EXCLUSIVE")?;
        let _ = entered_tx.send(());
        let setup_end = Instant::now() + Duration::from_secs(2);
        while observed_store.read_connection_open_count() == before && Instant::now() < setup_end {
            std::thread::sleep(Duration::from_millis(1));
        }
        let _ = release_rx.recv_timeout(Duration::from_millis(900));
        connection.execute_batch("COMMIT")?;
        flag.store(true, Ordering::Release);
        Ok(())
    });
    let gate = Gate { release, released, holder: Some(holder) };
    tokio::time::timeout(Duration::from_millis(500), entered).await.unwrap().unwrap();
    let worker_state = state.clone();
    let worker = tokio::spawn(async move { worker_state.evaluate_discord_auto_push_once().await; });
    let started = Instant::now();
    while store.read_connection_open_count() == before && started.elapsed() < Duration::from_secs(2) {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert!(store.read_connection_open_count() > before, "real reader did not enter SQLite");
    tokio::time::sleep(Duration::from_millis(40)).await;
    assert!(!gate.released.load(Ordering::Acquire), "real automatic reader blocked the Tokio timer until the lock fallback released");
    drop(gate);
    tokio::time::timeout(Duration::from_secs(4), worker).await.unwrap().unwrap();
    drop(state);
    drop(store);
}

unsafe extern "C" fn sql_pause(
    context: *mut rusqlite::ffi::sqlite3_context,
    _: std::ffi::c_int,
    _: *mut *mut rusqlite::ffi::sqlite3_value,
) {
    // This registered, operation-owned payload is accessed only by this SQL
    // worker. The function occurs once in the recursive query's seed row.
    let raw = unsafe { rusqlite::ffi::sqlite3_user_data(context) };
    if raw.is_null() { unsafe { rusqlite::ffi::sqlite3_result_null(context); } return; }
    let payload = unsafe { &mut *raw.cast::<ClosePayload>() };
    if let Some(entered) = payload.entered.take() { let _ = entered.send(()); }
    let _ = payload.release.recv_timeout(Duration::from_secs(3));
    payload.released.store(true, Ordering::Release);
    unsafe { rusqlite::ffi::sqlite3_result_int64(context, 1); }
}
unsafe extern "C" fn free_sql_payload(pointer: *mut std::ffi::c_void) {
    if !pointer.is_null() { drop(unsafe { Box::from_raw(pointer.cast::<ClosePayload>()) }); }
}

#[tokio::test(flavor = "current_thread")]
async fn r26_early_drop_preserves_running_sql_while_live_deadline_interrupts_it() {
    for cancel in [false, true] {
        let connection = rusqlite::Connection::open_in_memory().unwrap();
        let (entered_tx, entered) = tokio::sync::oneshot::channel();
        let (release, release_rx) = std::sync::mpsc::channel();
        let released = Arc::new(AtomicBool::new(false));
        let payload = Box::into_raw(Box::new(ClosePayload { entered: Some(entered_tx), release: release_rx, released: released.clone() }));
        let code = unsafe { rusqlite::ffi::sqlite3_create_function_v2(
            connection.handle(), c"r26_sql_gate".as_ptr(), 0, rusqlite::ffi::SQLITE_UTF8,
            payload.cast(), Some(sql_pause), None, None, Some(free_sql_payload),
        ) };
        assert_eq!(code, rusqlite::ffi::SQLITE_OK);
        let end = Instant::now() + Duration::from_millis(150);
        let mut deadline = Some(OwnedConnectionDeadline::new(&connection, end));
        let (done_tx, done) = tokio::sync::oneshot::channel();
        let holder = std::thread::spawn(move || {
            let result = connection.query_row("WITH RECURSIVE n(i) AS (SELECT r26_sql_gate() UNION ALL SELECT i+1 FROM n WHERE i<1000) SELECT SUM(i) FROM n", [], |row| row.get::<_, i64>(0));
            let _ = done_tx.send(result);
            Ok(())
        });
        let gate = Gate { release, released, holder: Some(holder) };
        tokio::time::timeout(Duration::from_millis(500), entered).await.unwrap().unwrap();
        assert!(Instant::now() < end, "SQL fixture missed the original deadline");
        if cancel { drop(deadline.take()); }
        if cancel {
            tokio::time::sleep_until(tokio::time::Instant::from_std(end + Duration::from_millis(60))).await;
        } else {
            // Witness the actual interrupt task, rather than assume its blocking
            // worker was scheduled during a fixed delay after the deadline.
            assert!(deadline.as_mut().unwrap().wait_for_interrupt_task(Duration::from_secs(2)).await,
                "operation-owned interrupt task did not complete while SQL was held");
        }
        assert!(!gate.released.load(Ordering::Acquire), "SQL must still be executing across the deadline");
        drop(gate);
        let result = done.await.unwrap();
        if cancel {
            assert_eq!(result.unwrap(), 500_500);
        } else {
            assert!(matches!(&result, Err(rusqlite::Error::SqliteFailure(error, _)) if error.code == rusqlite::ErrorCode::OperationInterrupted), "live deadline must actually interrupt this same gated SQL: {result:?}");
        }
        drop(deadline);
    }
}

fn signal(symbol: &str, at: i64) -> crate::contract_whale_monitor::types::ContractWhaleSignal {
    serde_json::from_value(serde_json::json!({
        "id":format!("r26-{symbol}"),"ts":at,"symbol":symbol,"marketType":"perp","windowSec":60,
        "signalType":"aggressive_buy","direction":"buy","severity":"medium","score":50,
        "totalVolumeBtc":100.0,"netVolumeBtc":20.0,"totalNotionalUsd":10_000.0,"dominance":0.2,
        "priceMovePct":0.15,"mainExchange":"binance","exchanges":[],"dataQuality":95,
        "discordEligible":false,"discordSent":false,"discordReason":"candidate","finalResult":"candidate",
        "readOnly":true,"analysisOnly":true,"executionEnabled":false
    })).unwrap()
}

#[tokio::test(flavor = "current_thread")]
async fn r26_async_auto_reader_preserves_btc_eth_payload_and_disabled_policy() {
    use crate::{api::toxic_signal_inbox_routes::latest_cwm_signal_for_state,
        contract_whale_monitor::config::contract_whale_runtime_config,
        storage::contract_whale_repo::ContractWhaleRepo};
    for enabled in [true, false] {
        let fixture = DatabaseFixture::new();
        let mut config = super::tests::test_config(fixture.path.clone());
        config.contract_whale_monitor.enabled = enabled;
        config.contract_whale_monitor.dry_run = true;
        let state = super::AppState::new(config);
        let store = state.contract_whale_store().unwrap();
        let at = crate::normalizers::trade::now_ms();
        store.upsert_contract_whale_signals(&[signal("BTC", at), signal("ETH", at)]).unwrap();
        for base in ["BTC", "ETH"] {
            let symbol = format!("{base}-PERP");
            let expected = latest_cwm_signal_for_state(&state, &symbol);
            assert_eq!(expected.is_some(), enabled && contract_whale_runtime_config().symbol_enabled(base));
            let actual = state.read_discord_auto_push_cwm(&symbol).await;
            assert_eq!(serde_json::to_value(&actual).unwrap(), serde_json::to_value(&expected).unwrap());
            if let Some(value) = actual { assert_eq!(value.symbol, base); assert_eq!(value.id, format!("r26-{base}")); }
        }
        drop(state);
        drop(store);
    }
}

#[tokio::test(flavor = "current_thread")]
async fn r26_async_auto_reader_preserves_empty_and_sql_error_memory_fallback() {
    use crate::api::toxic_signal_inbox_routes::latest_cwm_signal_for_state;
    let fixture = DatabaseFixture::new();
    let mut config = super::tests::test_config(fixture.path.clone());
    config.contract_whale_monitor.enabled = true;
    config.contract_whale_monitor.dry_run = true;
    let state = super::AppState::new(config);
    let store = state.contract_whale_store().unwrap();
    for missing_table in [false, true] {
        if missing_table {
            store.with_write_connection(|connection| {
                connection.execute_batch("DROP VIEW contract_whale_signals_history")?;
                Ok(())
            }).unwrap();
        }
        for symbol in ["BTC-PERP", "ETH-PERP"] {
            let expected = latest_cwm_signal_for_state(&state, symbol);
            assert!(expected.is_none(), "fixture has no in-memory candidate");
            assert!(state.read_discord_auto_push_cwm(symbol).await.is_none());
        }
    }
    drop(state);
    drop(store);
}

fn r30_regime_service(enabled: bool) -> crate::market_regime_engine::MarketRegimeService {
    let config = crate::types::regime::RegimeThresholds {
        enabled,
        ..Default::default()
    };
    crate::market_regime_engine::MarketRegimeService::new(
        Arc::new(crate::regime_thresholds::RegimeThresholdManager::new(&config)),
        1_000,
    )
}

struct R30ProviderLifetime(Option<tokio::sync::oneshot::Sender<()>>);
impl Drop for R30ProviderLifetime {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() { let _ = sender.send(()); }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn r30_regime_production_features_do_not_block_timer_under_real_sql_lock() {
    let fixture = DatabaseFixture::new();
    let state = super::AppState::new(super::tests::test_config(fixture.path.clone()));
    let store = state.contract_whale_store().unwrap();
    let before = store.read_connection_open_count();
    let (entered_tx, entered) = tokio::sync::oneshot::channel();
    let (release, release_rx) = std::sync::mpsc::channel();
    let released = Arc::new(AtomicBool::new(false));
    let flag = released.clone();
    let path = fixture.path.clone();
    let holder = std::thread::spawn(move || -> rusqlite::Result<()> {
        let connection = rusqlite::Connection::open(path)?;
        connection.execute_batch("PRAGMA journal_mode=DELETE; BEGIN EXCLUSIVE")?;
        let _ = entered_tx.send(());
        let _ = release_rx.recv_timeout(Duration::from_millis(900));
        connection.execute_batch("COMMIT")?;
        flag.store(true, Ordering::Release);
        Ok(())
    });
    let gate = Gate { release, released, holder: Some(holder) };
    tokio::time::timeout(Duration::from_millis(500), entered).await.unwrap().unwrap();
    let service = r30_regime_service(true);
    let read_state = state.clone();
    let (dropped_tx, dropped) = tokio::sync::oneshot::channel();
    let provider_lifetime = R30ProviderLifetime(Some(dropped_tx));
    service.start_with_provider(move || {
        let _keep_provider_alive = &provider_lifetime;
        crate::api::market_regime_routes::build_latest_market_features(&read_state, Some("BTC"))
    });
    let end = Instant::now() + Duration::from_secs(2);
    while store.read_connection_open_count() == before && Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    let entered_sql = store.read_connection_open_count() > before;
    tokio::time::sleep(Duration::from_millis(40)).await;
    let responsive = !gate.released.load(Ordering::Acquire);
    drop(gate);
    let end = Instant::now() + Duration::from_secs(3);
    while service.latest_output().is_none() && Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    service.stop();
    // Burst may already have submitted another round. Stop aborts the actor,
    // while a submitted worker retains the provider until its real SQL closes.
    tokio::time::timeout(Duration::from_secs(3), dropped).await.unwrap().unwrap();
    assert!(entered_sql, "production regime reader never entered SQLite");
    assert!(service.latest_output().is_some(), "real features never reached the existing regime update");
    assert!(responsive, "production regime provider blocked the Tokio timer until the real SQL lock fallback released");
}

#[tokio::test(flavor = "current_thread")]
async fn r30_regime_keeps_one_mutable_provider_and_original_inflight_update_tail() {
    let service = r30_regime_service(true);
    let (entered_tx, entered) = tokio::sync::oneshot::channel();
    let (release_tx, release) = std::sync::mpsc::channel();
    let finished = Arc::new(AtomicBool::new(false));
    let finish_flag = finished.clone();
    let mut entered_tx = Some(entered_tx);
    let mut calls = 0;
    service.start_with_provider(move || {
        calls += 1;
        assert!(calls <= 2, "stopped actor scheduled an extra provider");
        if calls == 2 {
            if let Some(tx) = entered_tx.take() { let _ = tx.send(()); }
            let _ = release.recv_timeout(Duration::from_millis(900));
            finish_flag.store(true, Ordering::Release);
        }
        crate::market_regime_engine::MarketFeatureSet {
            symbol: if calls == 1 { "BTC-PERP" } else { "ETH-PERP" }.into(),
            ..Default::default()
        }
    });
    tokio::time::timeout(Duration::from_secs(3), entered).await.unwrap().unwrap();
    let pending_at_stop = !finished.load(Ordering::Acquire);
    service.stop();
    let _ = release_tx.send(());
    let end = Instant::now() + Duration::from_secs(2);
    while !finished.load(Ordering::Acquire) && Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    // Observe the second update, not the first round's already-published value.
    while service.latest_output().is_none_or(|o| o.regime.symbol != "ETH") && Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert!(pending_at_stop, "provider fixture did not remain gated until stop");
    assert!(finished.load(Ordering::Acquire));
    assert_eq!(service.latest_output().unwrap().regime.symbol, "ETH");
}

#[tokio::test(flavor = "current_thread")]
async fn r30_disabled_regime_never_calls_provider() {
    let service = r30_regime_service(false);
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = calls.clone();
    service.start_with_provider(move || {
        observed.fetch_add(1, Ordering::SeqCst);
        crate::market_regime_engine::MarketFeatureSet::default()
    });
    tokio::time::sleep(Duration::from_millis(40)).await;
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(service.latest_output().is_none());
    service.stop();
}
