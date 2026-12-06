use super::*;

struct Fixture(PathBuf, SqliteStore);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("r32-{}.sqlite",uuid::Uuid::new_v4()));
        let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
        store.with_write_connection(|c| {
            c.execute_batch("CREATE TABLE entries(n INTEGER UNIQUE); CREATE TABLE parent(id INTEGER PRIMARY KEY); CREATE TABLE child(id INTEGER REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED)")?;
            Ok(())
        }).unwrap();
        Self(path, store)
    }
    fn rows(&self) -> Vec<i64> {
        self.1.with_connection(|c| {
            let mut stmt=c.prepare("SELECT n FROM entries ORDER BY n")?;
            let rows=stmt.query_map([],|r|r.get(0))?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        }).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let _=fs::remove_file(format!("{}{suffix}",self.0.display()));
        }
    }
}

#[test]
fn r32_job_reuses_one_writer_but_releases_mutex_and_transaction_between_operations() {
    let f=Fixture::new(); let job=f.1.for_maintenance_grade_batch();
    let before=f.1.connection_open_count();
    job.with_transaction(|tx|{tx.execute("INSERT INTO entries VALUES(1)",[])?;Ok(())}).unwrap();
    let first=f.1.writer_diagnostics().last.unwrap();
    assert_eq!(first.drop_order,WriterDropOrder::RetainedBeyondUnlock);
    assert!(!first.close_attempted); assert!(first.connection_drop_ms.is_none());
    assert!(first.transaction_begin_ms.is_some() && first.transaction_commit_ms.is_some());
    assert!(first.lock_hold_ms.is_some());
    // This independent writer must be able to commit between job operations.
    assert!(f.1.write_lock.try_lock().is_ok());
    f.1.with_transaction(|tx|{tx.execute("INSERT INTO entries VALUES(2)",[])?;Ok(())}).unwrap();
    let cloned=job.clone();
    cloned.with_write_connection(|c| {
        assert_eq!(c.query_row("SELECT SUM(n) FROM entries",[],|r|r.get::<_,i64>(0))?,3);
        c.execute("INSERT INTO entries VALUES(3)",[])?; Ok(())
    }).unwrap();
    assert_eq!(f.1.connection_open_count()-before,2,"one job writer plus one independent writer");
    let weak=Arc::downgrade(job.maintenance_write_connection.as_ref().unwrap());
    drop(cloned); drop(job); assert!(weak.upgrade().is_none(),"job lease escaped");
    // A new job must not inherit the previous job's connection.
    let next=f.1.for_maintenance_grade_batch();
    next.with_transaction(|tx|{tx.execute("INSERT INTO entries VALUES(4)",[])?;Ok(())}).unwrap();
    assert_eq!(f.1.connection_open_count()-before,3);
    drop(next); assert_eq!(f.rows(),vec![1,2,3,4]);
}

#[test]
fn r32_errors_panics_and_commit_failures_discard_with_original_prefix_and_close_order() {
    for transaction in [false,true] {
        for failure in ["sql","panic","commit"] {
            if failure=="commit" && !transaction {continue;}
            let f=Fixture::new(); let job=f.1.for_maintenance_grade_batch();
            job.with_transaction(|tx|{tx.execute("INSERT INTO entries VALUES(1)",[])?;Ok(())}).unwrap();
            let before=f.1.connection_open_count();
            let observer=f.1.clone();
            f.1.writer_diagnostics.set_close_hook(move|| {
                assert!(matches!(observer.write_lock.try_lock(),Err(std::sync::TryLockError::WouldBlock)),"failed connection closed after unlock");
            });
            let outcome=std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let body=|c:&Connection| -> anyhow::Result<()> {
                    c.execute("INSERT INTO entries VALUES(2)",[])?;
                    match failure {
                        "panic" => panic!("expected maintenance unwind"),
                        "commit" => {c.execute("INSERT INTO child VALUES(999)",[])?;},
                        _ => {c.execute("INSERT INTO missing_table VALUES(3)",[])?;},
                    }
                    Ok(())
                };
                if transaction {job.with_transaction(|tx|body(tx))} else {job.with_write_connection(body)}
            }));
            if failure=="panic" {assert!(outcome.is_err());} else {assert!(outcome.unwrap().is_err());}
            let event=f.1.writer_diagnostics().last.unwrap();
            assert_eq!(event.drop_order,WriterDropOrder::CloseThenUnlock);
            assert!(event.close_attempted && event.connection_drop_ms.is_some());
            assert_eq!(event.result,if failure=="panic"{WriterResult::Panicked}else{WriterResult::Error});
            if failure=="commit" {assert_eq!(event.last_phase,WriterPhase::TransactionCommit);}
            job.with_transaction(|tx|{tx.execute("INSERT INTO entries VALUES(4)",[])?;Ok(())}).unwrap();
            assert_eq!(f.1.connection_open_count()-before,1,"failed lease was reused");
            assert_eq!(f.rows(),if transaction{vec![1,4]}else{vec![1,2,4]});
            drop(job);
        }
    }
}

#[test]
fn r32_unfinished_bare_transaction_keeps_original_ok_and_rolls_back_before_unlock() {
    let f=Fixture::new(); let job=f.1.for_maintenance_grade_batch();
    job.with_write_connection(|c|{c.execute("INSERT INTO entries VALUES(1)",[])?;Ok(())}).unwrap();
    let before=f.1.connection_open_count();
    let observer=f.1.clone();
    f.1.writer_diagnostics.set_close_hook(move||assert!(observer.write_lock.try_lock().is_err()));
    let value=job.with_write_connection(|c|{c.execute_batch("BEGIN; INSERT INTO entries VALUES(2)")?;Ok(17)}).unwrap();
    assert_eq!(value,17);
    let event=f.1.writer_diagnostics().last.unwrap();
    assert_eq!(event.result,WriterResult::Success);
    assert!(event.close_attempted); assert_eq!(event.drop_order,WriterDropOrder::CloseThenUnlock);
    job.with_write_connection(|c|{c.execute("INSERT INTO entries VALUES(3)",[])?;Ok(())}).unwrap();
    assert_eq!(f.1.connection_open_count()-before,1);
    assert_eq!(f.rows(),vec![1,3]); drop(job);
}

#[test]
fn r32_busy_slot_falls_back_and_read_only_and_ordinary_connections_stay_isolated() {
    let f=Fixture::new(); let job=f.1.for_maintenance_grade_batch();
    let before=f.1.connection_open_count();
    let occupied=job.maintenance_write_connection.as_ref().unwrap().lock().unwrap();
    job.with_transaction(|tx|{tx.execute("INSERT INTO entries VALUES(1)",[])?;Ok(())}).unwrap();
    assert_eq!(f.1.writer_diagnostics().last.unwrap().drop_order,WriterDropOrder::CloseThenUnlock);
    drop(occupied);
    for n in [2,3] {job.with_write_connection(|c|{c.execute("INSERT INTO entries VALUES(?1)",[n])?;Ok(())}).unwrap();}
    assert_eq!(f.1.connection_open_count()-before,2);
    job.with_connection(|c| {
        assert!(c.execute("INSERT INTO entries VALUES(4)",[]).is_err());
        assert!(c.query_row("PRAGMA query_only",[],|r|r.get::<_,bool>(0))?); Ok(())
    }).unwrap();
    let ordinary=f.1.clone(); let read_only_batch=f.1.for_maintenance_read_batch();
    assert!(ordinary.maintenance_write_connection.is_none());
    assert!(read_only_batch.maintenance_write_connection.is_none());
    let before=f.1.connection_open_count();
    for store in [&ordinary,&read_only_batch,&ordinary] {
        store.with_write_connection(|_|Ok(())).unwrap();
        let event=f.1.writer_diagnostics().last.unwrap();
        assert_eq!(event.drop_order,WriterDropOrder::CloseThenUnlock);
        assert!(event.close_attempted);
    }
    assert_eq!(f.1.connection_open_count()-before,3); drop(job);
}

#[test]
fn r32_research_and_preflight_never_inherit_a_maintenance_connection() {
    let f=Fixture::new();let job=f.1.for_maintenance_grade_batch();
    job.with_write_connection(|c|{c.execute_batch("CREATE TEMP TABLE lease_marker(n); INSERT INTO lease_marker VALUES(1)")?;Ok(())}).unwrap();
    let check=|c:&Connection| -> anyhow::Result<()> {
        assert_eq!(c.query_row("SELECT COUNT(*) FROM sqlite_temp_master WHERE name='lease_marker'",[],|r|r.get::<_,i64>(0))?,0);Ok(())
    };
    assert!(job.try_with_write_connection(check).unwrap().is_some());
    assert!(job.with_research_preflight(|c,gate| {
        gate.prepare(||check(c))?;
        gate.try_write(||check(c))
    }).unwrap().is_some());
    job.with_connection(check).unwrap();
    f.1.with_write_connection(check).unwrap();
    job.with_write_connection(|c| {
        assert_eq!(c.query_row("SELECT COUNT(*) FROM lease_marker",[],|r|r.get::<_,i64>(0))?,1);
        assert_eq!(c.query_row("PRAGMA foreign_keys",[],|r|r.get::<_,i64>(0))?,1);
        assert_eq!(c.query_row("PRAGMA busy_timeout",[],|r|r.get::<_,i64>(0))?,30_000);
        Ok(())
    }).unwrap();drop(job);
}

#[tokio::test]
async fn r32_started_blocking_job_finishes_and_closes_lease_when_outer_wait_is_cancelled() {
    let f=Fixture::new();let store=f.1.clone();
    let (entered_tx,entered_rx)=std::sync::mpsc::channel();
    let (resume_tx,resume_rx)=std::sync::mpsc::channel();
    let (done_tx,done_rx)=std::sync::mpsc::channel();
    let handle=tokio::task::spawn_blocking(move|| {
        let job=store.for_maintenance_grade_batch();
        let weak=Arc::downgrade(job.maintenance_write_connection.as_ref().unwrap());
        job.with_transaction(|tx|{tx.execute("INSERT INTO entries VALUES(1)",[])?;Ok(())}).unwrap();
        entered_tx.send(()).unwrap();
        resume_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        job.with_transaction(|tx|{tx.execute("INSERT INTO entries VALUES(2)",[])?;Ok(())}).unwrap();
        drop(job);assert!(weak.upgrade().is_none());done_tx.send(()).unwrap();
    });
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    handle.abort();resume_tx.send(()).unwrap();
    done_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(f.rows(),vec![1,2]);
}
