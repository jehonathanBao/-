use super::*;

#[test]
fn r48_legacy_writer_snapshot_without_retention_metrics_still_deserializes() {
    let (_file,store)=store();
    let mut value=serde_json::to_value(store.writer_diagnostics()).unwrap();
    value.as_object_mut().unwrap().remove("walRetention");
    let old:WriterDiagnosticsSnapshot=serde_json::from_value(value).unwrap();
    assert_eq!(old.wal_retention.active,0);assert_eq!(old.wal_retention.opened,0);
}

#[test]
fn r46_profiled_writer_preserves_committed_prefix_and_original_error() {
    let (_file, store) = store();
    let result: anyhow::Result<()> = store.with_profiled_write_connection(
        WriterRole::BehaviorEvaluation, |conn, diagnostic| {
            diagnostic.run_stage(WriterStage::CandidateAudit, || {
                conn.execute_batch("CREATE TABLE r46_prefix(value INTEGER); INSERT INTO r46_prefix VALUES (71)")?;
                Ok(())
            })?;
            diagnostic.run_stage(WriterStage::HunterCases, || {
                Err(anyhow::anyhow!("r46_original_error"))
            })?;
            unreachable!("failed stage must stop the callback")
        });
    assert_eq!(result.unwrap_err().to_string(), "r46_original_error");
    let event = store.writer_diagnostics().last.unwrap();
    assert_eq!(event.result, WriterResult::Error);
    assert_eq!(event.drop_order, WriterDropOrder::CloseThenUnlock);
    let mut json = serde_json::to_value(&event).unwrap();
    assert_eq!(json["stages"][0]["stage"], "candidate_audit");
    assert_eq!(json["stages"][1]["result"], "error");
    assert_eq!(json["stages"].as_array().unwrap().len(), 2);
    assert!(!json.to_string().contains("r46_original_error"));
    json.as_object_mut().unwrap().remove("stages");
    let legacy: writer_diagnostics::WriterEvent = serde_json::from_value(json).unwrap();
    assert!(legacy.stages.is_empty());
    store.with_connection(|conn| {
        assert_eq!(conn.query_row("SELECT value FROM r46_prefix", [], |row| row.get::<_, i64>(0))?, 71);
        Ok(())
    }).unwrap();
}

struct TestFile(PathBuf);
impl Drop for TestFile {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = fs::remove_file(format!("{}{suffix}", self.0.display()));
        }
    }
}
fn store() -> (TestFile, SqliteStore) {
    let file = TestFile(
        std::env::temp_dir().join(format!(
            "r20-writer-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        )),
    );
    let store = SqliteStore::open(file.0.to_str().unwrap()).unwrap();
    (file, store)
}

#[test]
fn r20_successful_real_writer_records_owned_lifecycle_without_callback_data() {
    let (_file, store) = store();
    let before = store.writer_diagnostics().completed;
    let result=store.with_write_connection(|c| {
        c.execute_batch("CREATE TABLE entries(value TEXT); INSERT INTO entries VALUES ('private-path-token-sentinel')")?;
        Ok(71)
    }).unwrap();
    assert_eq!(result, 71);
    let snapshot = store.writer_diagnostics();
    assert_eq!(
        snapshot.completed,
        before + 1,
        "actual writer lifecycle is currently invisible"
    );
    let last = snapshot.last.as_ref().unwrap();
    assert_eq!(last.result, WriterResult::Success);
    assert_eq!(last.drop_order, WriterDropOrder::CloseThenUnlock);
    assert!(last.connection_drop_ms.is_some() && last.lock_hold_ms.is_some());
    let serialized = serde_json::to_string(&snapshot).unwrap();
    assert!(!serialized.contains("private-path-token-sentinel"));
    assert!(!serialized.contains(store.path().to_str().unwrap()));
}

#[test]
fn r20_callback_success_does_not_hide_failed_transaction_commit() {
    let (_file, store) = store();
    store.with_write_connection(|c| {
        c.execute_batch("CREATE TABLE parent(id INTEGER PRIMARY KEY); CREATE TABLE child(parent_id INTEGER REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED)")?;
        Ok(())
    }).unwrap();
    let before = store.writer_diagnostics().completed;
    let mut callback_succeeded = false;
    let result = store.with_transaction(|tx| {
        tx.execute("INSERT INTO child VALUES (900)", [])?;
        callback_succeeded = true;
        Ok(())
    });
    assert!(callback_succeeded && result.is_err());
    let rows: i64 = store
        .with_connection(|c| Ok(c.query_row("SELECT COUNT(*) FROM child", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(rows, 0);
    let snapshot = store.writer_diagnostics();
    assert_eq!(
        snapshot.completed,
        before + 1,
        "failed commit currently has no diagnostic"
    );
    assert_eq!(snapshot.last.as_ref().unwrap().result, WriterResult::Error);
    assert_eq!(
        snapshot.last.as_ref().unwrap().last_phase,
        WriterPhase::TransactionCommit
    );
}

#[test]
fn r20_all_writer_entries_preserve_drop_order_errors_prefix_and_panic_poison() {
    for mode in 0..3 {
        for outcome in 0..3 {
            let (_file, store) = store();
            store
                .with_write_connection(|c| {
                    c.execute_batch("CREATE TABLE entries(value INTEGER)")?;
                    Ok(())
                })
                .unwrap();
            let inspect = store.clone();
            store.writer_diagnostics.set_close_hook(move || {
                let available = match inspect.write_lock.try_lock() {
                    Ok(_) => true,
                    Err(std::sync::TryLockError::Poisoned(_)) => true,
                    Err(std::sync::TryLockError::WouldBlock) => false,
                };
                assert_eq!(
                    available,
                    mode == 2,
                    "original entrypoint close/unlock order changed"
                );
            });
            let call = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let body = |c: &Connection| -> anyhow::Result<()> {
                    c.execute("INSERT INTO entries VALUES (1)", [])?;
                    if outcome == 2 {
                        panic!("private-panic-sentinel");
                    }
                    anyhow::ensure!(outcome != 1, "private-error-sentinel");
                    Ok(())
                };
                match mode {
                    0 => store.with_write_connection(body),
                    1 => store.with_transaction(|tx| body(tx)),
                    _ => store
                        .try_with_write_connection(body)
                        .map(|v| assert!(v.is_some())),
                }
            }));
            match outcome {
                0 => assert!(call.unwrap().is_ok()),
                1 => assert!(call.unwrap().is_err()),
                _ => assert!(call.is_err()),
            }
            let snapshot = store.writer_diagnostics();
            let event = snapshot.last.as_ref().unwrap();
            assert_eq!(
                event.result,
                match outcome {
                    0 => WriterResult::Success,
                    1 => WriterResult::Error,
                    _ => WriterResult::Panicked,
                }
            );
            assert_eq!(
                event.drop_order,
                if mode == 2 {
                    WriterDropOrder::UnlockThenClose
                } else {
                    WriterDropOrder::CloseThenUnlock
                }
            );
            assert!(
                event.close_attempted
                    && event.connection_drop_ms.is_some()
                    && event.callback_ms.is_some()
            );
            assert_eq!(store.write_lock.is_poisoned(), outcome == 2);
            let count: i64 = store
                .with_connection(|c| {
                    Ok(c.query_row("SELECT COUNT(*) FROM entries", [], |r| r.get(0))?)
                })
                .unwrap();
            assert_eq!(count, if mode == 1 && outcome != 0 { 0 } else { 1 });
            assert!(!serde_json::to_string(&snapshot)
                .unwrap()
                .contains("private-"));
            store.with_write_connection(|_| Ok(())).unwrap();
            assert!(store.writer_diagnostics().active.is_none());
        }
    }
}

#[test]
fn r20_snapshot_and_try_skip_do_not_wait_on_or_clear_another_writer() {
    let (_file, store) = store();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (resume_tx, resume_rx) = std::sync::mpsc::channel();
    let other = store.clone();
    let worker = std::thread::spawn(move || {
        other.with_write_connection_tagged(WriterRole::Retention, |_| {
            entered_tx.send(()).unwrap();
            resume_rx.recv_timeout(Duration::from_secs(3)).unwrap();
            Ok(())
        })
    });
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(
        store.writer_diagnostics().active.unwrap().role,
        WriterRole::Retention
    );
    let skipped = store
        .try_with_write_connection(|_| -> anyhow::Result<()> {
            panic!("busy callback must not run")
        })
        .unwrap();
    assert!(skipped.is_none());
    let snapshot = store.writer_diagnostics();
    assert_eq!(snapshot.active.unwrap().role, WriterRole::Retention);
    let last = snapshot.last.unwrap();
    assert_eq!(last.result, WriterResult::Skipped);
    assert_eq!(last.drop_order, WriterDropOrder::NotAcquired);
    assert!(last.callback_ms.is_none() && last.mutex_wait_ms.is_none());
    resume_tx.send(()).unwrap();
    worker.join().unwrap().unwrap();
    assert!(store.writer_diagnostics().active.is_none());
}

#[test]
fn r20_connection_initialization_is_visible_without_reserving_the_writer() {
    let (_file, store) = store();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (resume_tx, resume_rx) = std::sync::mpsc::channel();
    *store.connection_init_pause.lock().unwrap() = Some((entered_tx, resume_rx));
    let other = store.clone();
    let worker = std::thread::spawn(move || other.with_write_connection(|_| Ok(())));
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let snapshot = store.writer_diagnostics();
    assert_eq!(snapshot.opening, 1);
    assert_eq!(snapshot.waiting, 0);
    assert!(snapshot.active.is_none());
    assert!(store
        .try_with_write_connection(|_| Ok(()))
        .unwrap()
        .is_some());
    resume_tx.send(()).unwrap();
    worker.join().unwrap().unwrap();
    let snapshot = store.writer_diagnostics();
    assert_eq!(snapshot.opening, 0);
    assert_eq!(snapshot.waiting, 0);
    assert!(snapshot.active.is_none());
}

#[test]
fn r20_old_try_connection_closing_cannot_overwrite_the_next_active_holder() {
    let (_file, store) = store();
    let (closing_tx, closing_rx) = std::sync::mpsc::channel();
    let (close_tx, close_rx) = std::sync::mpsc::channel();
    store.writer_diagnostics.set_close_hook(move || {
        closing_tx.send(()).unwrap();
        close_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    });
    let first = store.clone();
    let a = std::thread::spawn(move || first.try_with_write_connection(|_| Ok(())));
    closing_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let next = store.clone();
    let b = std::thread::spawn(move || {
        next.with_write_connection_tagged(WriterRole::Retention, |_| {
            held_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
            Ok(())
        })
    });
    held_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    close_tx.send(()).unwrap();
    a.join().unwrap().unwrap();
    let snapshot = store.writer_diagnostics();
    let active = snapshot.active.unwrap();
    assert_eq!(active.role, WriterRole::Retention);
    assert_eq!(active.phase, WriterPhase::Callback);
    assert_eq!(
        snapshot.last.unwrap().drop_order,
        WriterDropOrder::UnlockThenClose
    );
    release_tx.send(()).unwrap();
    b.join().unwrap().unwrap();
    assert!(store.writer_diagnostics().active.is_none());
}

#[test]
fn r20_clones_share_metrics_but_independent_store_instances_do_not() {
    let (_file, store) = store();
    let cloned = store.clone();
    store
        .with_write_connection_tagged(WriterRole::BehaviorSource, |_| Ok(()))
        .unwrap();
    assert_eq!(cloned.writer_diagnostics().completed, 1);
    assert_eq!(
        cloned.writer_diagnostics().last.unwrap().role,
        WriterRole::BehaviorSource
    );
    let independent = SqliteStore::open(store.path().to_str().unwrap()).unwrap();
    assert_eq!(independent.writer_diagnostics().completed, 0);
    independent.with_transaction(|_| Ok(())).unwrap();
    assert_eq!(store.writer_diagnostics().completed, 1);
}

#[test]
fn r20_old_context_metrics_without_storage_diagnostics_remain_compatible() {
    let runtime = crate::contract_whale_monitor::trader_context::TraderContextRuntime::default();
    let mut old = serde_json::to_value(runtime.diagnostics()).unwrap();
    old.as_object_mut()
        .unwrap()
        .remove("storageWriteDiagnostics");
    let metrics: crate::contract_whale_monitor::trader_context::types::ContextRuntimeMetrics =
        serde_json::from_value(old).unwrap();
    assert!(metrics.storage_write_diagnostics.is_none());
    assert_eq!(metrics.budget_ms, 1000);
}
