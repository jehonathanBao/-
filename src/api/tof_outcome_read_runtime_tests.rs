//! Actual route/SQLite lifecycle regressions. Fixtures never start venue feeds.
use super::{
    tests::{temp_sqlite_path, test_config},
    AppState,
};
use crate::api::monitor_usefulness_routes::{
    tof_outcomes_route,
    tof_read_runtime::{test_available_slots, TofOutcomeReadRuntime, TofReadKey},
    TofOutcomeQuery,
};
use axum::{
    extract::{Query, State},
    Json,
};
use serde_json::Value;
use std::{
    future::Future,
    pin::Pin,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    task::Poll,
    time::{Duration, Instant},
};

type Request = Pin<Box<dyn Future<Output = Json<Value>> + Send>>;

fn fixture(name: &str) -> AppState {
    let state = AppState::new(test_config(temp_sqlite_path(name)));
    state
        .contract_whale_store()
        .unwrap()
        .with_write_connection(|c| {
            crate::toxicity::tof_alert_outcome::initialize(c)?;
            Ok(())
        })
        .unwrap();
    state
}
async fn get(state: &AppState, limit: usize, offset: usize) -> Value {
    tof_outcomes_route(
        State(state.clone()),
        Query(TofOutcomeQuery {
            limit: Some(limit),
            offset: Some(offset),
        }),
    )
    .await
    .0
}
async fn pending(state: &AppState, limit: usize, offset: usize) -> Request {
    let mut request: Request = Box::pin(tof_outcomes_route(
        State(state.clone()),
        Query(TofOutcomeQuery {
            limit: Some(limit),
            offset: Some(offset),
        }),
    ));
    let result = std::future::poll_fn(|cx| Poll::Ready(request.as_mut().poll(cx))).await;
    assert!(
        matches!(result, Poll::Pending),
        "real read remains in progress while fixture gate is held"
    );
    request
}
async fn idle(state: &AppState) {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let metrics = serde_json::to_value(state.tof_outcome_reads().diagnostics()).unwrap();
            if metrics["runningKeys"] == 0 && test_available_slots() == 4 {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("all completed read resources reclaimed");
}
fn seed_suppression(state: &AppState, id: &str) {
    state
        .contract_whale_store()
        .unwrap()
        .with_write_connection(|c| {
            assert!(crate::toxicity::tof_alert_outcome::record_suppressed(
                c,
                &crate::toxicity::tof_alert_outcome::SuppressedCandidate {
                    signal_id: id.into(),
                    rule_version: "r21-fixture".into(),
                    observed_at_ms: 1000,
                    reason_code: "stale_source".into(),
                    trigger_features: None,
                }
            )?);
            Ok(())
        })
        .unwrap();
}

#[tokio::test]
async fn r21_completed_result_is_not_reused_after_fixture_data_changes() {
    let state = fixture("r21-reread");
    let first = get(&state, 1, 0).await;
    assert_eq!(first["summary"]["suppressed"], 0);
    seed_suppression(&state, "r21-new-data");
    let second = get(&state, 1, 0).await;
    assert_eq!(second["summary"]["suppressed"], 1);
    assert_eq!(state.tof_read_test_hooks().reads.load(Ordering::SeqCst), 2);
    assert_eq!(second["readDiagnostics"]["createdReads"], 2);
    idle(&state).await;
}

#[tokio::test]
async fn r21_different_page_keys_keep_independent_real_read_transactions() {
    let state = fixture("r21-page-isolation");
    let hooks = state.tof_read_test_hooks();
    let (gate, entered) = hooks.install();
    let first = pending(&state, 1, 0).await;
    entered.recv_timeout(Duration::from_secs(2)).unwrap();
    let second = pending(&state, 2, 0).await;
    entered.recv_timeout(Duration::from_secs(2)).unwrap();
    gate.release();
    let a = first.await.0;
    let b = second.await.0;
    assert_eq!(a["recent"]["limit"], 1);
    assert_eq!(b["recent"]["limit"], 2);
    assert_eq!(hooks.reads.load(Ordering::SeqCst), 2);
    assert_eq!(a["dataState"], "fresh");
    assert_eq!(b["dataState"], "fresh");
    idle(&state).await;
}

#[tokio::test]
async fn r21_different_app_states_never_share_same_key_or_database_result() {
    let a = fixture("r21-state-a");
    let b = fixture("r21-state-b");
    seed_suppression(&a, "r21-a");
    let (gate, entered) = a.tof_read_test_hooks().install();
    let first = pending(&a, 1, 0).await;
    entered.recv_timeout(Duration::from_secs(2)).unwrap();
    let second = get(&b, 1, 0).await;
    gate.release();
    let first = first.await.0;
    assert_eq!(first["summary"]["suppressed"], 1);
    assert_eq!(second["summary"]["suppressed"], 0);
    assert_eq!(a.tof_read_test_hooks().reads.load(Ordering::SeqCst), 1);
    assert_eq!(b.tof_read_test_hooks().reads.load(Ordering::SeqCst), 1);
    idle(&a).await;
}

#[tokio::test]
async fn r21_parameter_canonicalization_and_individual_http_clocks_are_preserved() {
    let state = fixture("r21-canonical");
    let hooks = state.tof_read_test_hooks();
    let (gate, entered) = hooks.install();
    let first = pending(&state, 0, usize::MAX).await;
    entered.recv_timeout(Duration::from_secs(2)).unwrap();
    tokio::time::sleep(Duration::from_millis(30)).await;
    let second = pending(&state, 1, 1_000_000).await;
    gate.release();
    let a = first.await.0;
    let b = second.await.0;
    assert_eq!(hooks.reads.load(Ordering::SeqCst), 1);
    assert_eq!(a["recent"]["limit"], 1);
    assert_eq!(b["recent"]["offset"], 1_000_000);
    assert!(b["serverTime"].as_i64().unwrap() > a["serverTime"].as_i64().unwrap());
    assert_eq!(a["summary"], b["summary"]);
    idle(&state).await;
}

#[tokio::test]
async fn r21_canceling_first_http_request_keeps_shared_read_and_permit_alive() {
    let state = fixture("r21-cancel-leader");
    let hooks = state.tof_read_test_hooks();
    let (gate, entered) = hooks.install();
    let first = pending(&state, 1, 0).await;
    entered.recv_timeout(Duration::from_secs(2)).unwrap();
    drop(first);
    assert_eq!(test_available_slots(), 3);
    let follower = pending(&state, 1, 0).await;
    gate.release();
    assert_eq!(follower.await.0["dataState"], "fresh");
    assert_eq!(hooks.reads.load(Ordering::SeqCst), 1);
    idle(&state).await;
}

#[tokio::test]
async fn r21_all_http_cancellations_do_not_detach_unbounded_database_work() {
    let state = fixture("r21-cancel-all");
    let hooks = state.tof_read_test_hooks();
    let (gate, entered) = hooks.install();
    let first = pending(&state, 1, 0).await;
    entered.recv_timeout(Duration::from_secs(2)).unwrap();
    let second = pending(&state, 1, 0).await;
    drop(first);
    drop(second);
    assert_eq!(test_available_slots(), 3);
    assert_eq!(hooks.reads.load(Ordering::SeqCst), 1);
    gate.release();
    idle(&state).await;
    assert_eq!(get(&state, 1, 0).await["dataState"], "fresh");
    assert_eq!(hooks.reads.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn r21_sql_error_is_sanitized_and_does_not_poison_following_reads() {
    let state = fixture("r21-sql-error");
    let store = state.contract_whale_store().unwrap();
    store
        .with_write_connection(|c| {
            c.execute_batch("DROP TABLE tof_alert_receipt_outcomes")?;
            Ok(())
        })
        .unwrap();
    let failed = get(&state, 1, 0).await;
    assert_eq!(failed["dataState"], "storage_unavailable");
    assert_eq!(failed["errorCode"], "storage_read_unavailable");
    assert_eq!(failed["readDiagnostics"]["operationErrors"], 1);
    assert!(!failed.to_string().contains("no such table"));
    idle(&state).await;
    store
        .with_write_connection(|c| {
            crate::toxicity::tof_alert_outcome::initialize(c)?;
            Ok(())
        })
        .unwrap();
    assert_eq!(get(&state, 1, 0).await["dataState"], "fresh");
    idle(&state).await;
}

#[tokio::test]
async fn r21_worker_panic_reclaims_entry_and_shared_permit() {
    let state = fixture("r21-worker-panic");
    let hooks = state.tof_read_test_hooks();
    hooks.panic_next.store(true, Ordering::SeqCst);
    let failed = get(&state, 1, 0).await;
    assert_eq!(failed["dataState"], "storage_unavailable");
    assert_eq!(failed["readDiagnostics"]["workerPanics"], 1);
    idle(&state).await;
    assert_eq!(get(&state, 1, 0).await["dataState"], "fresh");
    idle(&state).await;
}

#[tokio::test]
async fn r21_total_join_capacity_remains_bounded_even_after_waiters_cancel() {
    let state = fixture("r21-joins");
    let hooks = state.tof_read_test_hooks();
    let (gate, entered) = hooks.install();
    let first = pending(&state, 1, 0).await;
    entered.recv_timeout(Duration::from_secs(2)).unwrap();
    let mut waiting = Vec::new();
    for _ in 1..32 {
        waiting.push(pending(&state, 1, 0).await);
    }
    drop(waiting);
    let rejected = get(&state, 1, 0).await;
    assert_eq!(rejected["dataState"], "storage_unavailable");
    assert_eq!(rejected["readDiagnostics"]["capacityDenied"], 1);
    assert_eq!(hooks.reads.load(Ordering::SeqCst), 1);
    assert_eq!(test_available_slots(), 3);
    gate.release();
    assert_eq!(first.await.0["dataState"], "fresh");
    idle(&state).await;
}

#[tokio::test]
async fn r21_distinct_keys_obey_four_slots_but_existing_key_can_still_join() {
    let state = fixture("r21-keys");
    let hooks = state.tof_read_test_hooks();
    let (gate, entered) = hooks.install();
    let mut waiting = Vec::new();
    for key in 1..=4 {
        waiting.push(pending(&state, key, 0).await);
        entered.recv_timeout(Duration::from_secs(2)).unwrap();
    }
    assert_eq!(test_available_slots(), 0);
    let rejected = get(&state, 5, 0).await;
    assert_eq!(rejected["dataState"], "storage_unavailable");
    waiting.push(pending(&state, 1, 0).await);
    gate.release();
    for request in waiting {
        assert_eq!(request.await.0["dataState"], "fresh");
    }
    assert_eq!(hooks.reads.load(Ordering::SeqCst), 4);
    idle(&state).await;
}

#[tokio::test]
async fn r21_followers_cannot_extend_deadline_or_admit_late_fresh_results() {
    let state = fixture("r21-deadline");
    let hooks = state.tof_read_test_hooks();
    let (gate, entered) = hooks.install();
    let first = pending(&state, 1, 0).await;
    entered.recv_timeout(Duration::from_secs(2)).unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let second = pending(&state, 1, 0).await;
    assert_eq!(first.await.0["dataState"], "storage_unavailable");
    let second = tokio::time::timeout(Duration::from_secs(1), second)
        .await
        .expect("follower inherits original absolute deadline")
        .0;
    assert_eq!(second["dataState"], "storage_unavailable");
    assert_eq!(
        test_available_slots(),
        3,
        "expired HTTP does not release an active database read"
    );
    assert_eq!(get(&state, 1, 0).await["dataState"], "storage_unavailable");
    assert_eq!(hooks.reads.load(Ordering::SeqCst), 1);
    gate.release();
    idle(&state).await;
    let fresh = get(&state, 1, 0).await;
    assert_eq!(fresh["dataState"], "fresh");
    assert_eq!(hooks.reads.load(Ordering::SeqCst), 2);
    assert_eq!(fresh["readDiagnostics"]["jobDeadlines"], 1);
}

#[test]
fn r21_explicit_abort_reclaims_canceled_unstarted_read_guard() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (ended_tx, ended_rx) = std::sync::mpsc::channel();
    runtime.spawn_blocking(move || {
        entered_tx.send(()).unwrap();
        let _ = release_rx.recv_timeout(Duration::from_secs(5));
        let _ = ended_tx.send(());
    });
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let reads = TofOutcomeReadRuntime::default();
    let worker = reads.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let called = calls.clone();
    runtime.spawn(async move {
        worker
            .read(TofReadKey::new(1, 0), move || {
                called.fetch_add(1, Ordering::SeqCst);
                Err(anyhow::anyhow!("r21 unstarted fixture operation"))
            })
            .await;
    });
    runtime.block_on(async {
        tokio::task::yield_now().await;
    });
    assert_eq!(test_available_slots(), 3);
    // Runtime shutdown alone may run queued blocking work. Exercise actual
    // cancellation before the occupied worker is released, via a test-only
    // handle; production HTTP cancellation deliberately detaches the job.
    reads.test_abort_latest();
    runtime.shutdown_timeout(Duration::ZERO);
    drop(release_tx);
    ended_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while test_available_slots() != 4 && Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert_eq!(test_available_slots(), 4);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let metrics = serde_json::to_value(reads.diagnostics()).unwrap();
    assert_eq!(metrics["runningKeys"], 0);
    assert_eq!(metrics["canceledBeforeStart"], 1);
}
