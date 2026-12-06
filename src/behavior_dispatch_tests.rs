//! Exercise the actual five-second application entry, including its flow flush.
use super::{
    tests::{temp_sqlite_path, test_config},
    AppState,
};
use crate::{
    contract_whale_monitor::{behavior_evaluation, types::ContractWhaleSignal},
    storage::contract_whale_repo::ContractWhaleRepo,
    types::market::{AggressorSide, NormalizedTrade, Venue},
};
use std::time::Duration;

fn initialize_projection_tables(store: &crate::storage::SqliteStore) {
    store
        .with_write_connection(|c| {
            behavior_evaluation::initialize(c)?;
            crate::contract_whale_monitor::behavior_diagnostics::initialize(c)?;
            crate::contract_whale_monitor::hunter_case_ledger::initialize(c)?;
            crate::storage::trader_context_repo::initialize(c)?;
            crate::toxicity::tof_alert_outcome::initialize(c)?;
            Ok(())
        })
        .unwrap();
}

async fn observe_tick_after(state: &AppState, after: i64, budget: Duration) -> bool {
    tokio::time::timeout(budget, async {
        loop {
            let at = crate::normalizers::trade::now_ms();
            if state.behavior_read_model_snapshot(at).is_some_and(|s| {
                s["dataState"] == "fresh" && s["asOfMs"].as_i64().is_some_and(|n| n > after)
            }) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .is_ok()
}

async fn observe_dispatch_attempt_after(state: &AppState, after: usize, budget: Duration) -> bool {
    tokio::time::timeout(budget, async {
        loop {
            let (current, attempted, count) = state.inner.behavior_observation_dispatch.lock().attempt_for_tests();
            if current == attempted && count > after { break; }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }).await.is_ok()
}

#[tokio::test]
async fn r34_research_timeout_does_not_admit_next_flow_flush() {
    let path = temp_sqlite_path("r34-research-timeout");
    let state = AppState::new(test_config(path.clone()));
    let store = state.contract_whale_store().unwrap();
    initialize_projection_tables(&store);
    let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    state
        .inner
        .behavior_evaluation_runtime
        .pause_after_compute_for_tests(Box::new(move |_| {
            entered_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(15)).unwrap();
            Duration::ZERO
        }));
    state.start_behavior_observation_loop();
    let entered = tokio::time::timeout(Duration::from_secs(3), entered_rx).await;
    // Exceed the real research timeout while its blocking worker stays parked.
    tokio::time::sleep(Duration::from_millis(3_200)).await;
    let now = crate::normalizers::trade::now_ms();
    state
        .flow_service_for_tests()
        .add_trade_for_tests(NormalizedTrade {
            venue: Venue::Binance,
            symbol: "BTC-PERP".into(),
            ts: now - 1_000,
            price: 80_000.0,
            size_btc: 0.42,
            size_usd: 33_600.0,
            aggressor_side: AggressorSide::Buy,
            trade_id: Some("r34-timeout-new-flow".into()),
        });
    // Observe the next real five-second timer tick, without releasing research.
    let next_tick = observe_tick_after(&state, now, Duration::from_millis(2_100)).await;
    let premature = store
        .list_contract_flow_buckets_between("BTC", now - 2_000, now + 1_000)
        .unwrap();
    let held = state
        .inner
        .behavior_evaluation_runtime
        .research_busy_for_tests();
    for task in state.stop_observation_loops() {
        let _ = task.await;
    }
    release_tx.send(()).unwrap();
    let drained = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let writes = store.writer_diagnostics();
            let view = state.behavior_read_model_metrics();
            let context = state
                .inner
                .behavior_evaluation_runtime
                .trader_context_metrics();
            if !state
                .inner
                .behavior_evaluation_runtime
                .research_busy_for_tests()
                && writes.opening == 0
                && writes.waiting == 0
                && writes.active.is_none()
                && view["busy"] != true
                && view["historyBusy"] != true
                && context["busy"] != true
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert!(drained.is_ok(), "accepted research must drain");
    state.start_behavior_observation_loop();
    let recovered = tokio::time::timeout(Duration::from_secs(2), async {
        while store
            .list_contract_flow_buckets_between("BTC", now - 2_000, now + 1_000)
            .unwrap()
            .is_empty()
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    for task in state.stop_observation_loops() {
        let _ = task.await;
    }
    let recovery_drained = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let w = store.writer_diagnostics();
            let v = state.behavior_read_model_metrics();
            let c = state
                .inner
                .behavior_evaluation_runtime
                .trader_context_metrics();
            if !state
                .inner
                .behavior_evaluation_runtime
                .research_busy_for_tests()
                && w.opening == 0
                && w.waiting == 0
                && w.active.is_none()
                && v["busy"] != true
                && v["historyBusy"] != true
                && c["busy"] != true
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert!(
        recovery_drained.is_ok(),
        "recovery must drain before cleanup"
    );
    drop(state);
    drop(store);
    std::fs::remove_file(path).unwrap();
    assert!(entered.is_ok(), "must exercise actual research compute");
    assert!(
        next_tick,
        "must witness the next real projection before testing absence"
    );
    assert!(
        recovered.is_ok(),
        "released research must allow new flow persistence"
    );
    assert!(held, "blocking research must remain active beyond timeout");
    assert!(
        premature.is_empty(),
        "timeout must not release ownership to another flow flush"
    );
}

#[tokio::test]
async fn r34_restart_does_not_queue_second_flush_behind_accepted_blocking_tail() {
    let path = temp_sqlite_path("r34-restart-tail");
    let state = AppState::new(test_config(path.clone()));
    let store = state.contract_whale_store().unwrap();
    initialize_projection_tables(&store);
    let now = crate::normalizers::trade::now_ms();
    state
        .flow_service_for_tests()
        .add_trade_for_tests(NormalizedTrade {
            venue: Venue::Binance,
            symbol: "BTC-PERP".into(),
            ts: now - 2_000,
            price: 80_000.0,
            size_btc: 0.42,
            size_usd: 33_600.0,
            aggressor_side: AggressorSide::Buy,
            trade_id: Some("r34-restart-flow".into()),
        });
    let held = store.clone();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        held.with_write_connection(|_| {
            entered_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(15)).unwrap();
            Ok(())
        })
    });
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    state.start_behavior_observation_loop();
    let first = tokio::time::timeout(Duration::from_secs(2), async {
        // The async chain owns one clone; another must have survived into its
        // accepted blocking tail, rather than an unrelated context writer.
        while store.writer_diagnostics().waiting == 0
            || state.inner.behavior_observation_dispatch.lock().tail_owners_for_tests() < 3
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    for task in state.stop_observation_loops() {
        let _ = task.await;
    }
    let accepted_before_restart = state
        .inner
        .behavior_observation_dispatch
        .lock()
        .accepted_for_tests();
    let held_tail_survived_stop = state.inner.behavior_observation_dispatch.lock().tail_owners_for_tests() > 1;
    let attempts_before_restart = state.inner.behavior_observation_dispatch.lock().attempt_for_tests().2;
    tokio::time::sleep(Duration::from_millis(2)).await;
    state.start_behavior_observation_loop();
    // Fresh projection completion is asynchronous and is tested separately.
    let restarted_tick = observe_dispatch_attempt_after(&state, attempts_before_restart, Duration::from_millis(700)).await;
    let accepted_after_restart = state
        .inner
        .behavior_observation_dispatch
        .lock()
        .accepted_for_tests();
    for task in state.stop_observation_loops() {
        let _ = task.await;
    }
    release_tx.send(()).unwrap();
    holder.join().unwrap().unwrap();
    let drained = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let writes = store.writer_diagnostics();
            let view = state.behavior_read_model_metrics();
            let context = state
                .inner
                .behavior_evaluation_runtime
                .trader_context_metrics();
            if writes.opening == 0
                && writes.waiting == 0
                && writes.active.is_none()
                && view["busy"] != true
                && view["historyBusy"] != true
                && context["busy"] != true
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert!(drained.is_ok(), "accepted tails must drain");
    drop(state);
    drop(store);
    std::fs::remove_file(path).unwrap();
    assert!(first.is_ok(), "first real flush must be waiting");
    assert!(held_tail_survived_stop, "accepted blocking tail must outlive cancellation");
    assert!(
        restarted_tick,
        "must witness restarted timer while old blocking tail is held"
    );
    assert!(
        accepted_before_restart == 1 && accepted_after_restart == accepted_before_restart,
        "restart must retain ownership of the accepted blocking flush"
    );
}

#[tokio::test]
async fn r34_actual_timer_refreshes_both_views_across_ticks_while_flow_writer_is_held() {
    let path = temp_sqlite_path("r34-dispatch-isolation");
    let state = AppState::new(test_config(path.clone()));
    let store = state.contract_whale_store().unwrap();
    let now = crate::normalizers::trade::now_ms();
    let mut sources = Vec::new();
    for (id, age) in [("r34-persisted-a", 90_001), ("r34-persisted-b", 30_001)] {
        let source: ContractWhaleSignal = serde_json::from_value(serde_json::json!({
            "id": id, "ts": now-age, "symbol":"BTC", "windowSec":60,
            "signalType":"aggressive_buy", "direction":"buy", "severity":"medium", "score":50,
            "totalVolumeBtc":100.0, "netVolumeBtc":20.0, "totalNotionalUsd":10000000.0,
            "dominance":0.2, "mainExchange":"binance", "exchanges":[], "dataQuality":95,
            "discordEligible":false, "discordSent":false, "discordReason":"candidate",
            "finalResult":"candidate", "readOnly":true, "analysisOnly":true, "executionEnabled":false
        })).unwrap();
        sources.push(source);
    }
    store.upsert_contract_whale_signals(&sources).unwrap();
    store
        .with_write_connection(|c| {
            behavior_evaluation::initialize(c)?;
            crate::contract_whale_monitor::behavior_diagnostics::initialize(c)?;
            crate::contract_whale_monitor::hunter_case_ledger::initialize(c)?;
            crate::storage::trader_context_repo::initialize(c)?;
            crate::toxicity::tof_alert_outcome::initialize(c)?;
            for at in (now - 180_000..=now).step_by(1_000) {
                crate::toxicity::tof_alert_outcome::observe_price(
                    c,
                    &crate::toxicity::tof_alert_outcome::PriceObservation {
                        reference_source:
                            crate::toxicity::tof_alert_outcome::COMPOSITE_REFERENCE_SOURCE.into(),
                        source_ts_ms: at,
                        received_at_ms: at,
                        price: 80_000.0,
                    },
                    at,
                )?;
            }
            Ok(())
        })
        .unwrap();
    // Force the real production prefix to have a nonempty BTC flush to await.
    state
        .flow_service_for_tests()
        .add_trade_for_tests(NormalizedTrade {
            venue: Venue::Binance,
            symbol: "BTC-PERP".into(),
            ts: now - 2_000,
            price: 80_000.0,
            size_btc: 0.42,
            size_usd: 33_600.0,
            aggressor_side: AggressorSide::Buy,
            trade_id: Some("r34-pending-flow".into()),
        });
    let held = store.clone();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        held.with_write_connection(|_| {
            entered_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(15)).unwrap();
            Ok(())
        })
    });
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    state.start_behavior_observation_loop();
    let mut cutoffs = Vec::new();
    let mut flush_was_waiting = false;
    let mut last_pair = serde_json::Value::Null;
    let observed = tokio::time::timeout(Duration::from_secs(7), async {
        loop {
            flush_was_waiting |= store.writer_diagnostics().waiting > 0;
            let at = crate::normalizers::trade::now_ms();
            if let Some(view) = state.behavior_read_model_snapshot(at) {
                let context = state.trader_context_snapshot(at);
                last_pair = serde_json::json!({
                    "observedAtMs": at, "viewState": view["dataState"],
                    "sourceObservationCount": view["sourceObservationCount"],
                    "viewAsOfMs": view["asOfMs"], "contextState": context.data_state,
                    "contextAsOfMs": context.as_of_ms,
                });
                if view["dataState"] == "fresh"
                    && view["sourceObservationCount"] == 2
                    && context.data_state
                        == crate::contract_whale_monitor::trader_context::types::DataState::Fresh
                    && context.as_of_ms == view["asOfMs"].as_i64()
                {
                    let cutoff = view["asOfMs"].as_i64().unwrap();
                    if cutoffs.last().is_none_or(|last| cutoff > *last) {
                        cutoffs.push(cutoff);
                    }
                    if cutoffs.len() >= 2 {
                        break;
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    let observed_view_metrics = state.behavior_read_model_metrics();
    let observed_context_metrics = state.inner.behavior_evaluation_runtime.trader_context_metrics();
    let observed_dispatch_attempt = state.inner.behavior_observation_dispatch.lock().attempt_for_tests();
    // Always release the accepted writer and drain its tail before assertions.
    let stopped = state.stop_observation_loops();
    for task in stopped {
        if let Err(error) = task.await {
            assert!(
                error.is_cancelled(),
                "owned observation task failed: {error}"
            );
        }
    }
    release_tx.send(()).unwrap();
    holder.join().unwrap().unwrap();
    let drained = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let writes = store.writer_diagnostics();
            let view = state.behavior_read_model_metrics();
            let context = state
                .inner
                .behavior_evaluation_runtime
                .trader_context_metrics();
            if writes.opening == 0
                && writes.waiting == 0
                && writes.active.is_none()
                && view["busy"] != true
                && view["historyBusy"] != true
                && context["busy"] != true
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert!(
        drained.is_ok(),
        "accepted work must drain before fixture removal"
    );
    drop(state);
    drop(store);
    std::fs::remove_file(path).unwrap();
    assert!(
        flush_was_waiting,
        "must exercise the actual blocked flow-flush prefix"
    );
    assert!(observed.is_ok(), "both real views must advance across two timer ticks before research writer release; cutoffs={cutoffs:?}; pair={last_pair}; view={observed_view_metrics}; context={observed_context_metrics}; dispatch={observed_dispatch_attempt:?}");
    assert!(
        cutoffs[1] - cutoffs[0] >= 4_000,
        "must observe distinct timer cycles"
    );
}
