use super::*;
use std::{sync::mpsc,time::Duration};

fn gate()->(Box<dyn FnOnce()+Send>,mpsc::Receiver<()>,mpsc::SyncSender<()>) {
    let(entered_tx,entered_rx)=mpsc::sync_channel(1);
    let(resume_tx,resume_rx)=mpsc::sync_channel(1);
    (Box::new(move|| {
        entered_tx.send(()).unwrap();
        resume_rx.recv_timeout(Duration::from_secs(3)).expect("fixture must release its interrupt");
    }),entered_rx,resume_tx)
}

#[tokio::test]
async fn retired_phase_cannot_interrupt_next_actual_query() {
    let task=tokio::task::spawn_blocking(|| {
        let connection=Connection::open_in_memory().unwrap();
        let(hook,entered,resume)=gate();
        let deadline=OwnedConnectionDeadline::new_inner(&connection,Instant::now()+Duration::from_millis(10),InterruptHooks{before_barrier:Some(hook),..Default::default()});
        entered.recv_timeout(Duration::from_secs(2)).unwrap();
        deadline.retire_for_reuse().unwrap();
        let(started_tx,started_rx)=mpsc::sync_channel(1);
        let release=std::thread::spawn(move|| {
            started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
            resume.send(()).unwrap();
        });
        struct QueryStarted { once:AtomicBool,sender:mpsc::SyncSender<()> }
        unsafe extern "C" fn progress(raw:*mut std::ffi::c_void)->std::ffi::c_int {
            // Test owns this object until the same connection unregisters it.
            let state=unsafe{&*(raw as *const QueryStarted)};
            if !state.once.swap(true,Ordering::SeqCst){let _=state.sender.send(());}
            0
        }
        let mut state=QueryStarted{once:AtomicBool::new(false),sender:started_tx};
        unsafe {rusqlite::ffi::sqlite3_progress_handler(connection.handle(),100,Some(progress),(&mut state as *mut QueryStarted).cast());}
        let result=connection.query_row("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<1000000) SELECT SUM(i) FROM n",[],|r|r.get::<_,i64>(0));
        unsafe {rusqlite::ffi::sqlite3_progress_handler(connection.handle(),0,None,std::ptr::null_mut());}
        release.join().unwrap();
        assert_eq!(result.unwrap(),500000500000,"prior cancelled phase interrupted real subsequent SQL");
    });
    tokio::time::timeout(Duration::from_secs(5),task).await.unwrap().unwrap();
}

#[tokio::test]
async fn retirement_waits_for_in_flight_interrupt() {
    let task=tokio::task::spawn_blocking(|| {
        let connection=Connection::open_in_memory().unwrap();
        let(hook,entered,resume)=gate();
        let deadline=OwnedConnectionDeadline::new_inner(&connection,Instant::now()+Duration::from_millis(10),InterruptHooks{inside_barrier:Some(hook),..Default::default()});
        entered.recv_timeout(Duration::from_secs(2)).unwrap();
        let(started_tx,started_rx)=mpsc::sync_channel(1);
        let(done_tx,done_rx)=mpsc::sync_channel(1);
        let retirement=std::thread::spawn(move|| {
            started_tx.send(()).unwrap();
            deadline.retire_for_reuse().unwrap();
            done_tx.send(()).unwrap();
        });
        started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let waiting=done_rx.recv_timeout(Duration::from_millis(50));
        resume.send(()).unwrap();
        done_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        retirement.join().unwrap();
        assert!(matches!(waiting,Err(mpsc::RecvTimeoutError::Timeout)),"retirement returned before old interrupt completed");
        assert_eq!(connection.query_row("SELECT 42",[],|r|r.get::<_,i64>(0)).unwrap(),42);
    });
    tokio::time::timeout(Duration::from_secs(5),task).await.unwrap().unwrap();
}

#[tokio::test]
async fn poisoned_barrier_does_not_authorize_reuse() {
    let task=tokio::task::spawn_blocking(|| {
        let connection=Connection::open_in_memory().unwrap();
        let deadline=OwnedConnectionDeadline::new(&connection,Instant::now()+Duration::from_secs(60));
        let cancellation=deadline.cancellation.clone();
        assert!(std::thread::spawn(move|| {
            let _guard=cancellation.barrier.lock().unwrap();
            panic!("fixture poison");
        }).join().is_err());
        assert_eq!(deadline.retire_for_reuse().unwrap_err().to_string(),"context_deadline_cancellation_unverified");
    });
    tokio::time::timeout(Duration::from_secs(5),task).await.unwrap().unwrap();
}
