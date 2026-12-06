//! Cancellation belongs to one operation-owned connection. Never attach it to
//! a connection reused by another operation or interrupt any other writer.
use rusqlite::Connection;
use std::{sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}},time::Instant};

#[derive(Default)]
struct InterruptCancellation {
    cancelled: AtomicBool,
    barrier: Mutex<()>,
}

#[derive(Default)]
struct InterruptHooks {
    #[cfg(test)]
    before_barrier: Option<Box<dyn FnOnce()+Send>>,
    #[cfg(test)]
    inside_barrier: Option<Box<dyn FnOnce()+Send>>,
}

pub(crate) struct OwnedConnectionDeadline {
    end: Instant,
    interrupt: tokio::task::JoinHandle<()>,
    cancellation: Arc<InterruptCancellation>,
}
impl OwnedConnectionDeadline {
    pub(crate) fn new(connection: &Connection, end: Instant) -> Self {
        Self::new_inner(connection,end,InterruptHooks::default())
    }
    fn new_inner(connection:&Connection,end:Instant,#[allow(unused_mut)] mut hooks:InterruptHooks)->Self {
        let handle = connection.get_interrupt_handle();
        let cancellation=Arc::new(InterruptCancellation::default());
        let job_cancellation=cancellation.clone();
        // The Connection owns this callback. Retirement makes it inert.
        // SQL checks its absolute deadline without waiting for the blocking pool.
        let progress_cancellation=cancellation.clone();
        connection.progress_handler(1000,Some(move|| {
            !progress_cancellation.cancelled.load(Ordering::Acquire) && Instant::now()>=end
        }));
        let interrupt = tokio::spawn(async move {
            tokio::time::sleep_until(tokio::time::Instant::from_std(end)).await;
            // rusqlite takes the same synchronous mutex held across connection
            // close. A timer racing a slow close must not park a Tokio worker.
            // The handle still belongs only to this operation's connection.
            let _ = tokio::task::spawn_blocking(move || {
                #[cfg(not(test))]
                let _=hooks;
                #[cfg(test)]
                if let Some(hook)=hooks.before_barrier.take(){hook();}
                let Ok(_guard)=job_cancellation.barrier.lock() else {return};
                if !job_cancellation.cancelled.load(Ordering::Acquire) {
                    #[cfg(test)]
                    if let Some(hook)=hooks.inside_barrier.take(){hook();}
                    handle.interrupt();
                }
            }).await;
        });
        Self { end, interrupt, cancellation }
    }
    /// Call only in the operation's blocking producer before another phase
    /// reuses this exact connection. Drop alone does not wait for an in-flight
    /// blocking interrupt. This barrier creates no new time budget; the caller
    /// must still check its original absolute operation deadline afterwards.
    pub(crate) fn retire_for_reuse(self)->anyhow::Result<()> {
        self.cancellation.cancelled.store(true,Ordering::Release);
        self.interrupt.abort();
        let _guard=self.cancellation.barrier.lock()
            .map_err(|_|anyhow::anyhow!("context_deadline_cancellation_unverified"))?;
        Ok(())
    }
    pub(crate) fn check(&self) -> anyhow::Result<()> {
        anyhow::ensure!(Instant::now() < self.end, "display_budget_exceeded");
        Ok(())
    }
    pub(crate) fn end(&self) -> Instant {
        self.end
    }
    #[cfg(test)]
    pub(crate) async fn wait_for_interrupt_task(&mut self, timeout: std::time::Duration) -> bool {
        matches!(tokio::time::timeout(timeout, &mut self.interrupt).await, Ok(Ok(())))
    }
}
impl Drop for OwnedConnectionDeadline {
    fn drop(&mut self) {
        self.cancellation.cancelled.store(true,Ordering::Release);
        self.interrupt.abort();
    }
}

pub(crate) type ReadDeadline = OwnedConnectionDeadline;

#[cfg(test)]
#[path="read_deadline_tests.rs"]
mod cancellation_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[tokio::test]
    async fn expensive_read_is_interrupted_without_touching_another_connection() {
        let result = tokio::task::spawn_blocking(|| {
            let connection = Connection::open_in_memory().unwrap();
            let deadline =
                ReadDeadline::new(&connection, Instant::now() + Duration::from_millis(25));
            let result=connection.query_row("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<20000000) SELECT SUM(i) FROM n",[],|r|r.get::<_,i64>(0));
            assert!(
                result.is_err(),
                "long SQLite work must be interrupted, not merely hidden after completion"
            );
            assert!(deadline.check().is_err());
            let other = Connection::open_in_memory().unwrap();
            assert_eq!(
                other
                    .query_row("SELECT 1", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                1
            );
        });
        tokio::time::timeout(Duration::from_secs(2), result)
            .await
            .unwrap()
            .unwrap();
    }
}


#[cfg(test)]
#[test]
fn r52_sqlite_deadline_cancels_work_when_blocking_pool_is_saturated() {
    let runtime=tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1).max_blocking_threads(1).enable_all().build().unwrap();
    let (interrupted,elapsed)=runtime.block_on(async {
        tokio::task::spawn_blocking(|| {
            let connection=Connection::open_in_memory().unwrap();
            let began=Instant::now();
            let deadline=OwnedConnectionDeadline::new(&connection,began+std::time::Duration::from_millis(25));
            let result=connection.query_row("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<2000000) SELECT SUM(i) FROM n",[],|r|r.get::<_,i64>(0));
            let interrupted=matches!(result,Err(rusqlite::Error::SqliteFailure(ref e,_))if e.code==rusqlite::ErrorCode::OperationInterrupted);
            let elapsed=began.elapsed();drop(deadline);
            (interrupted,elapsed)
        }).await.unwrap()
    });
    assert!(interrupted,"deadline cancellation queued behind the SQL it must interrupt; elapsed={elapsed:?}");
    assert!(elapsed<std::time::Duration::from_secs(1),"interrupt exceeded bounded engineering timeout: {elapsed:?}");
}


#[cfg(test)]
#[test]
fn r53_expired_before_first_sql_is_rejected_without_free_blocking_worker() {
    let runtime=tokio::runtime::Builder::new_multi_thread().worker_threads(1).max_blocking_threads(1).enable_all().build().unwrap();
    let interrupted=runtime.block_on(async {tokio::task::spawn_blocking(|| {
        let connection=Connection::open_in_memory().unwrap();
        let deadline=OwnedConnectionDeadline::new(&connection,Instant::now()+std::time::Duration::from_millis(15));
        std::thread::sleep(std::time::Duration::from_millis(40));
        let result=connection.query_row("WITH RECURSIVE n(i) AS(SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<1000000)SELECT SUM(i)FROM n",[],|r|r.get::<_,i64>(0));
        drop(deadline);
        matches!(result,Err(rusqlite::Error::SqliteFailure(ref e,_))if e.code==rusqlite::ErrorCode::OperationInterrupted)
    }).await.unwrap()});
    assert!(interrupted,"a timer firing before SQL cannot leave later VM work uncancelled");
}
#[cfg(test)]
#[test]
fn r53_cancelled_progress_callback_is_inert_for_subsequent_sql() {
    let runtime=tokio::runtime::Builder::new_multi_thread().worker_threads(1).max_blocking_threads(1).enable_all().build().unwrap();
    runtime.block_on(async {tokio::task::spawn_blocking(|| {
        let connection=Connection::open_in_memory().unwrap();
        let deadline=OwnedConnectionDeadline::new(&connection,Instant::now()+std::time::Duration::from_millis(10));
        drop(deadline);std::thread::sleep(std::time::Duration::from_millis(20));
        assert_eq!(connection.query_row("WITH RECURSIVE n(i)AS(SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<100000)SELECT SUM(i)FROM n",[],|r|r.get::<_,i64>(0)).unwrap(),5000050000);
    }).await.unwrap()});
}


#[cfg(test)]
#[test]
fn r53_retired_handler_replacement_keeps_the_new_phase_deadline() {
    let runtime=tokio::runtime::Builder::new_multi_thread().worker_threads(1).max_blocking_threads(1).enable_all().build().unwrap();
    let interrupted=runtime.block_on(async {tokio::task::spawn_blocking(|| {
        let connection=Connection::open_in_memory().unwrap();
        let old=OwnedConnectionDeadline::new(&connection,Instant::now()+std::time::Duration::from_secs(60));
        old.retire_for_reuse().unwrap();
        let current=OwnedConnectionDeadline::new(&connection,Instant::now()+std::time::Duration::from_millis(25));
        let result=connection.query_row("WITH RECURSIVE n(i) AS(SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<2000000) SELECT SUM(i) FROM n",[],|r|r.get::<_,i64>(0));
        current.retire_for_reuse().unwrap();
        assert_eq!(connection.query_row("SELECT 42",[],|r|r.get::<_,i64>(0)).unwrap(),42);
        matches!(result,Err(rusqlite::Error::SqliteFailure(ref e,_))if e.code==rusqlite::ErrorCode::OperationInterrupted)
    }).await.unwrap()});
    assert!(interrupted,"replacing a cancelled handler disabled the new phase deadline");
}
