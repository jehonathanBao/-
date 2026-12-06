//! In-flight-only TOF read coalescing. No completed-result cache or SQL here.
use crate::toxicity::tof_alert_outcome::{OutcomePage, OutcomeSummary};
use parking_lot::Mutex;
use serde::Serialize;
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Instant,
};
use tokio::sync::{oneshot, SemaphorePermit};

type Snapshot = (OutcomeSummary, OutcomePage);
type Reply = Option<Arc<Snapshot>>;
type Waiter = oneshot::Sender<Reply>;
const MAX_KEYS: usize = 4;
const MAX_JOINS: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TofReadKey {
    limit: usize,
    offset: usize,
}
impl TofReadKey {
    pub fn new(limit: usize, offset: usize) -> Self {
        Self {
            limit: limit.clamp(1, 100),
            offset: offset.min(1_000_000),
        }
    }
    pub fn values(self) -> (usize, usize) {
        (self.limit, self.offset)
    }
}
struct Entry {
    token: Arc<()>,
    deadline: Instant,
    waiters: Vec<Waiter>,
}
#[derive(Default)]
struct Counters {
    created: AtomicU64,
    joined: AtomicU64,
    permit_denied: AtomicU64,
    capacity_denied: AtomicU64,
    expired_join_denied: AtomicU64,
    waiter_timeouts: AtomicU64,
    operation_errors: AtomicU64,
    worker_panics: AtomicU64,
    canceled_before_start: AtomicU64,
    job_deadlines: AtomicU64,
    finished: AtomicU64,
}
#[derive(Default)]
struct Inner {
    entries: Mutex<BTreeMap<TofReadKey, Entry>>,
    counters: Counters,
    #[cfg(test)]
    last_abort: Mutex<Option<tokio::task::AbortHandle>>,
}
#[derive(Clone, Default)]
pub(crate) struct TofOutcomeReadRuntime {
    inner: Arc<Inner>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReadDiagnostics {
    created_reads: u64,
    joined_requests: u64,
    permit_denied: u64,
    capacity_denied: u64,
    expired_join_denied: u64,
    waiter_timeouts: u64,
    operation_errors: u64,
    worker_panics: u64,
    canceled_before_start: u64,
    job_deadlines: u64,
    finished_reads: u64,
    running_keys: usize,
}
impl TofOutcomeReadRuntime {
    #[cfg(test)]
    pub(crate) fn test_abort_latest(&self) {
        self.inner.last_abort.lock().take().unwrap().abort();
    }

    pub fn diagnostics(&self) -> ReadDiagnostics {
        let c = &self.inner.counters;
        let load = |v: &AtomicU64| v.load(Ordering::Relaxed);
        ReadDiagnostics {
            created_reads: load(&c.created),
            joined_requests: load(&c.joined),
            permit_denied: load(&c.permit_denied),
            capacity_denied: load(&c.capacity_denied),
            expired_join_denied: load(&c.expired_join_denied),
            waiter_timeouts: load(&c.waiter_timeouts),
            operation_errors: load(&c.operation_errors),
            worker_panics: load(&c.worker_panics),
            canceled_before_start: load(&c.canceled_before_start),
            job_deadlines: load(&c.job_deadlines),
            finished_reads: load(&c.finished),
            running_keys: self.inner.entries.lock().len(),
        }
    }

    pub async fn read(
        &self,
        key: TofReadKey,
        operation: impl FnOnce() -> anyhow::Result<Snapshot> + Send + 'static,
    ) -> Reply {
        let entered = Instant::now();
        let (sender, receiver) = oneshot::channel();
        let (deadline, pending) = {
            let mut entries = self.inner.entries.lock();
            if let Some(entry) = entries.get_mut(&key) {
                if Instant::now() >= entry.deadline {
                    self.inner
                        .counters
                        .expired_join_denied
                        .fetch_add(1, Ordering::Relaxed);
                    return None;
                }
                if entry.waiters.len() >= MAX_JOINS {
                    self.inner
                        .counters
                        .capacity_denied
                        .fetch_add(1, Ordering::Relaxed);
                    return None;
                }
                entry.waiters.push(sender);
                self.inner.counters.joined.fetch_add(1, Ordering::Relaxed);
                (entry.deadline, None)
            } else {
                if entries.len() >= MAX_KEYS {
                    self.inner
                        .counters
                        .capacity_denied
                        .fetch_add(1, Ordering::Relaxed);
                    return None;
                }
                let permit = match super::READ_SLOTS.try_acquire() {
                    Ok(permit) => permit,
                    Err(_) => {
                        self.inner
                            .counters
                            .permit_denied
                            .fetch_add(1, Ordering::Relaxed);
                        return None;
                    }
                };
                let deadline = entered + super::READ_TIMEOUT;
                let token = Arc::new(());
                entries.insert(
                    key,
                    Entry {
                        token: token.clone(),
                        deadline,
                        waiters: vec![sender],
                    },
                );
                self.inner.counters.created.fetch_add(1, Ordering::Relaxed);
                (deadline, Some((token, permit)))
            }
        };
        if let Some((token, permit)) = pending {
            // Construct outside the registry lock: unwind cleanup takes it too.
            // The guard is captured before enqueue, covering unstarted cancel.
            let mut job = Completion {
                inner: self.inner.clone(),
                key,
                token,
                permit: Some(permit),
                deadline,
                started: false,
                finished: false,
            };
            let _task = tokio::task::spawn_blocking(move || {
                job.started = true;
                if Instant::now() >= deadline {
                    job.finish(None);
                    return;
                }
                let result = operation();
                if result.is_err() {
                    job.inner
                        .counters
                        .operation_errors
                        .fetch_add(1, Ordering::Relaxed);
                }
                job.finish(result.ok().map(Arc::new));
            });
            #[cfg(test)]
            {
                *self.inner.last_abort.lock() = Some(_task.abort_handle());
            }
        }
        let result =
            tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), receiver).await;
        // A ready receiver can win timeout's first poll. The absolute clock is
        // the admission authority even when the runtime was briefly delayed.
        if Instant::now() >= deadline {
            self.inner
                .counters
                .waiter_timeouts
                .fetch_add(1, Ordering::Relaxed);
            return None;
        }
        result.ok()?.ok()?
    }
}

struct Completion {
    inner: Arc<Inner>,
    key: TofReadKey,
    token: Arc<()>,
    permit: Option<SemaphorePermit<'static>>,
    deadline: Instant,
    started: bool,
    finished: bool,
}
impl Completion {
    fn finish(&mut self, mut reply: Reply) {
        if Instant::now() >= self.deadline {
            self.inner
                .counters
                .job_deadlines
                .fetch_add(1, Ordering::Relaxed);
            reply = None;
        }
        self.close(reply);
    }
    fn close(&mut self, reply: Reply) {
        let waiters = {
            let mut entries = self.inner.entries.lock();
            let entry = if entries
                .get(&self.key)
                .is_some_and(|e| Arc::ptr_eq(&e.token, &self.token))
            {
                entries.remove(&self.key)
            } else {
                None
            };
            // The operation and its connection have already ended. Return the
            // original shared slot before a new admission can take this key.
            drop(self.permit.take());
            entry.map_or_else(Vec::new, |e| e.waiters)
        };
        self.finished = true;
        self.inner.counters.finished.fetch_add(1, Ordering::Relaxed);
        for waiter in waiters {
            let _ = waiter.send(reply.clone());
        }
    }
}
impl Drop for Completion {
    fn drop(&mut self) {
        if !self.finished {
            if std::thread::panicking() {
                self.inner
                    .counters
                    .worker_panics
                    .fetch_add(1, Ordering::Relaxed);
            } else if !self.started {
                self.inner
                    .counters
                    .canceled_before_start
                    .fetch_add(1, Ordering::Relaxed);
            }
            self.close(None);
        }
    }
}

#[cfg(test)]
pub(crate) struct TestReadHooks {
    pub reads: std::sync::atomic::AtomicUsize,
    pub panic_next: std::sync::atomic::AtomicBool,
    gate: parking_lot::Mutex<Option<std::sync::Arc<TestReadGate>>>,
}
#[cfg(test)]
impl Default for TestReadHooks {
    fn default() -> Self {
        Self {
            reads: std::sync::atomic::AtomicUsize::new(0),
            panic_next: std::sync::atomic::AtomicBool::new(false),
            gate: Default::default(),
        }
    }
}
#[cfg(test)]
pub(crate) struct TestReadGate {
    released: std::sync::Mutex<bool>,
    wake: std::sync::Condvar,
    entered: std::sync::mpsc::Sender<()>,
}
#[cfg(test)]
impl TestReadGate {
    pub fn release(&self) {
        *self.released.lock().unwrap() = true;
        self.wake.notify_all();
    }
}
#[cfg(test)]
impl TestReadHooks {
    pub fn install(&self) -> (std::sync::Arc<TestReadGate>, std::sync::mpsc::Receiver<()>) {
        let (entered, receiver) = std::sync::mpsc::channel();
        let gate = std::sync::Arc::new(TestReadGate {
            released: std::sync::Mutex::new(false),
            wake: std::sync::Condvar::new(),
            entered,
        });
        *self.gate.lock() = Some(gate.clone());
        (gate, receiver)
    }
    pub fn after_summary(&self) {
        self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if self
            .panic_next
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            panic!("r21 isolated test worker panic");
        }
        let gate = self.gate.lock().clone();
        if let Some(gate) = gate {
            let _ = gate.entered.send(());
            let released = gate.released.lock().unwrap();
            let _ = gate
                .wake
                .wait_timeout_while(released, std::time::Duration::from_secs(5), |v| !*v)
                .unwrap();
        }
    }
}

#[cfg(test)]
pub(crate) fn test_available_slots() -> usize {
    super::READ_SLOTS.available_permits()
}
