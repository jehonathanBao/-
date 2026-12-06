//! Bounded in-memory diagnostics. Never stores SQL, paths, payloads or errors.
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::VecDeque,
    ops::{Deref, DerefMut},
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};

#[cfg(test)]
mod substep_tests {
    use super::*;

    #[test]
    fn r46_substeps_preserve_success_error_prefix_and_reset_per_operation() {
        let diagnostics = WriterDiagnostics::default();
        {
            let op = diagnostics.operation(WriterRole::BehaviorEvaluation);
            op.run_stage(WriterStage::CandidateAudit, || Ok::<_, anyhow::Error>(7)).unwrap();
            assert!(op.run_stage(WriterStage::HunterCases, || Err::<(), _>(anyhow::anyhow!("private failure"))).is_err());
        }
        let event = diagnostics.snapshot().last.unwrap();
        assert_eq!(event.stages.len(), 2);
        assert_eq!(event.stages[0].stage, WriterStage::CandidateAudit);
        assert_eq!(event.stages[0].result, WriterResult::Success);
        assert_eq!(event.stages[1].result, WriterResult::Error);
        assert!(!serde_json::to_string(&event).unwrap().contains("private failure"));
        drop(diagnostics.operation(WriterRole::PriceSampler));
        assert!(diagnostics.snapshot().last.unwrap().stages.is_empty());
    }

    #[test]
    fn r46_substeps_record_panics_and_bound_repeated_stages() {
        let diagnostics = WriterDiagnostics::default();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let op = diagnostics.operation(WriterRole::BehaviorEvaluation);
            let _ = op.run_stage(WriterStage::PendingOutcomes, || -> anyhow::Result<()> { panic!("fixture") });
        }));
        assert!(result.is_err());
        let event = diagnostics.snapshot().last.unwrap();
        assert_eq!(event.stages[0].result, WriterResult::Panicked);
        {
            let op = diagnostics.operation(WriterRole::BehaviorEvaluation);
            for _ in 0..20 {
                op.run_stage(WriterStage::ProcessAnchors, || Ok::<_, anyhow::Error>(())).unwrap();
            }
        }
        assert_eq!(diagnostics.snapshot().last.unwrap().stages.len(), 5);
    }
}

const SLOW_MS: u64 = 100;
const SLOW_EVENTS: usize = 16;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WriterRole {
    Other,
    Transaction,
    Research,
    BehaviorSource,
    BehaviorEvaluation,
    Retention,
    PriceSampler,
    ContractFlow,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WriterPhase {
    Open,
    ReadPreflight,
    MutexWait,
    TransactionBegin,
    Callback,
    TransactionCommit,
    ConnectionDrop,
    Finished,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WriterResult {
    Success,
    Error,
    Panicked,
    Skipped,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WalRetentionEnd { Age, WalSize, InvalidPathOrIo, Shutdown }

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WalRetentionDiagnostics {
    pub opened: u64,
    pub unavailable: u64,
    pub released: u64,
    pub active: u64,
    pub peak_observed_wal_bytes: u64,
    pub last_end_reason: Option<WalRetentionEnd>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WriterStage {
    CandidateAudit,
    HunterCases,
    ProcessAnchors,
    ControlAnchors,
    PendingOutcomes,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WriterStageEvent {
    stage: WriterStage,
    elapsed_ms: u64,
    result: WriterResult,
    #[serde(default)]
    details: Vec<super::behavior_write_profile::BehaviorWriteCost>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WriterDropOrder {
    CloseThenUnlock,
    UnlockThenClose,
    RetainedBeyondUnlock,
    NotAcquired,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WriterEvent {
    pub role: WriterRole,
    pub started_at_ms: Option<i64>,
    pub finished_at_ms: Option<i64>,
    pub result: WriterResult,
    pub last_phase: WriterPhase,
    pub open_init_ms: u64,
    pub read_preflight_ms: Option<u64>,
    pub mutex_wait_ms: Option<u64>,
    pub callback_ms: Option<u64>,
    pub transaction_begin_ms: Option<u64>,
    pub transaction_commit_ms: Option<u64>,
    /// Ordinary rusqlite Drop does not expose a close result.
    pub close_attempted: bool,
    pub connection_drop_ms: Option<u64>,
    pub lock_hold_ms: Option<u64>,
    pub total_ms: u64,
    pub drop_order: WriterDropOrder,
    #[serde(default)]
    pub stages: Vec<WriterStageEvent>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ActiveWriter {
    pub role: WriterRole,
    pub phase: WriterPhase,
    pub started_at_ms: Option<i64>,
    pub held_for_ms: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WriterDiagnosticsSnapshot {
    pub version: String,
    pub observed_at_ms: Option<i64>,
    pub coverage_started_at_ms: Option<i64>,
    pub completed: u64,
    pub slow_completed: u64,
    pub slow_events_dropped: u64,
    pub opening: u64,
    pub waiting: u64,
    pub active: Option<ActiveWriter>,
    pub last: Option<WriterEvent>,
    pub recent_slow: Vec<WriterEvent>,
    #[serde(default)]
    pub wal_retention: WalRetentionDiagnostics,
}

pub(super) fn wall_ms() -> Option<i64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|v| i64::try_from(v.as_millis()).ok())
}

pub(super) struct WriterDiagnostics {
    started_at: Option<i64>,
    state: Mutex<DiagnosticState>,
    #[cfg(test)]
    close_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}
impl std::fmt::Debug for WriterDiagnostics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WriterDiagnostics").finish_non_exhaustive()
    }
}
#[derive(Debug, Default)]
struct DiagnosticState {
    wal_retention: WalRetentionDiagnostics,
    completed: u64,
    slow_completed: u64,
    slow_events_dropped: u64,
    opening: u64,
    waiting: u64,
    active: Option<ActiveState>,
    last: Option<WriterEvent>,
    recent_slow: VecDeque<WriterEvent>,
}
#[derive(Debug)]
struct ActiveState {
    owner: Arc<()>,
    role: WriterRole,
    phase: WriterPhase,
    started_at_ms: Option<i64>,
    acquired: Instant,
}
impl Default for WriterDiagnostics {
    fn default() -> Self {
        Self {
            started_at: wall_ms(),
            state: Mutex::new(DiagnosticState::default()),
            #[cfg(test)]
            close_hook: Mutex::new(None),
        }
    }
}
impl WriterDiagnostics {
    pub(super) fn snapshot(&self) -> WriterDiagnosticsSnapshot {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        WriterDiagnosticsSnapshot {
            version: "sqlite_writer_diagnostics_v1".into(),
            observed_at_ms: wall_ms(),
            coverage_started_at_ms: self.started_at,
            completed: state.completed,
            slow_completed: state.slow_completed,
            slow_events_dropped: state.slow_events_dropped,
            opening: state.opening,
            waiting: state.waiting,
            active: state.active.as_ref().map(|a| ActiveWriter {
                role: a.role,
                phase: a.phase,
                started_at_ms: a.started_at_ms,
                held_for_ms: ms(a.acquired.elapsed()),
            }),
            last: state.last.clone(),
            recent_slow: state.recent_slow.iter().cloned().collect(),
            wal_retention: state.wal_retention.clone(),
        }
    }
    pub(super) fn retention_opened(&self, bytes: u64) {
        let mut s=self.state.lock().unwrap_or_else(|e|e.into_inner());
        s.wal_retention.opened=s.wal_retention.opened.saturating_add(1);
        s.wal_retention.active=s.wal_retention.active.saturating_add(1);
        s.wal_retention.peak_observed_wal_bytes=s.wal_retention.peak_observed_wal_bytes.max(bytes);
    }
    pub(super) fn retention_unavailable(&self) {
        let mut s=self.state.lock().unwrap_or_else(|e|e.into_inner());
        s.wal_retention.unavailable=s.wal_retention.unavailable.saturating_add(1);
    }
    pub(super) fn retention_observed(&self, bytes: u64) {
        let mut s=self.state.lock().unwrap_or_else(|e|e.into_inner());
        s.wal_retention.peak_observed_wal_bytes=s.wal_retention.peak_observed_wal_bytes.max(bytes);
    }
    pub(super) fn retention_released(&self, reason: WalRetentionEnd) {
        let mut s=self.state.lock().unwrap_or_else(|e|e.into_inner());
        s.wal_retention.released=s.wal_retention.released.saturating_add(1);
        s.wal_retention.active=s.wal_retention.active.saturating_sub(1);
        s.wal_retention.last_end_reason=Some(reason);
    }
    pub(super) fn operation(&self, role: WriterRole) -> DiagnosticOperation<'_> {
        let now = Instant::now();
        let wall = wall_ms();
        {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            s.opening = s.opening.saturating_add(1);
        }
        DiagnosticOperation {
            shared: self,
            began: now,
            started_at_ms: wall,
            role,
            timing: RefCell::new(Timing::default()),
        }
    }
    fn completed(&self, event: WriterEvent, opening: bool, waiting: bool) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if opening {
            s.opening = s.opening.saturating_sub(1);
        }
        if waiting {
            s.waiting = s.waiting.saturating_sub(1);
        }
        s.completed = s.completed.saturating_add(1);
        if event.total_ms >= SLOW_MS {
            s.slow_completed = s.slow_completed.saturating_add(1);
            if s.recent_slow.len() == SLOW_EVENTS {
                s.recent_slow.pop_front();
                s.slow_events_dropped = s.slow_events_dropped.saturating_add(1);
            }
            s.recent_slow.push_back(event.clone());
        }
        s.last = Some(event);
    }
    #[cfg(test)]
    pub(super) fn set_close_hook(&self, hook: impl FnOnce() + Send + 'static) {
        *self.close_hook.lock().unwrap() = Some(Box::new(hook));
    }
}

fn ms(d: std::time::Duration) -> u64 {
    d.as_millis().min(u64::MAX as u128) as u64
}
struct Timing {
    stages: Vec<WriterStageEvent>,
    opened: Option<Instant>,
    wait_began: Option<Instant>,
    acquired: Option<Instant>,
    unlock_began: Option<Instant>,
    owner: Option<Arc<()>>,
    waiting: bool,
    phase: WriterPhase,
    result: WriterResult,
    callback_ms: Option<u64>,
    read_preflight_ms: Option<u64>,
    begin_ms: Option<u64>,
    commit_ms: Option<u64>,
    close_attempted: bool,
    close_ms: Option<u64>,
    close_before_unlock: bool,
    retained_beyond_unlock: bool,
}
impl Default for Timing {
    fn default() -> Self {
        Self {
            stages: Vec::new(),
            opened: None,
            wait_began: None,
            acquired: None,
            unlock_began: None,
            owner: None,
            waiting: false,
            phase: WriterPhase::Open,
            result: WriterResult::Error,
            callback_ms: None,
            read_preflight_ms: None,
            begin_ms: None,
            commit_ms: None,
            close_attempted: false,
            close_ms: None,
            close_before_unlock: false,
            retained_beyond_unlock: false,
        }
    }
}
pub(crate) struct DiagnosticOperation<'a> {
    shared: &'a WriterDiagnostics,
    began: Instant,
    started_at_ms: Option<i64>,
    role: WriterRole,
    timing: RefCell<Timing>,
}
impl DiagnosticOperation<'_> {
    /// Observe existing work without taking ownership of its transaction or clock.
    pub(crate) fn run_stage<T>(&self, stage: WriterStage,
        op: impl FnOnce() -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        self.run_profiled_stage(stage,|_|op())
    }
    pub(crate) fn run_profiled_stage<T>(&self,stage:WriterStage,
        op:impl FnOnce(&super::BehaviorWriteProfile)->anyhow::Result<T>,
    )->anyhow::Result<T>{
        let mut span = StageSpan { operation: self, stage, began: Instant::now(), result: WriterResult::Error, profile:super::BehaviorWriteProfile::default() };
        let result = op(&span.profile);
        if result.is_ok() { span.result = WriterResult::Success; }
        result
    }
    pub(super) fn opened(&self) {
        {
            let mut t = self.timing.borrow_mut();
            t.opened = Some(Instant::now());
            t.wait_began = t.opened;
            t.waiting = true;
            t.phase = WriterPhase::MutexWait;
        }
        let mut s = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        s.opening = s.opening.saturating_sub(1);
        s.waiting = s.waiting.saturating_add(1);
    }
    pub(super) fn opened_for_preflight(&self) {
        let mut t=self.timing.borrow_mut();
        t.opened=Some(Instant::now());t.phase=WriterPhase::ReadPreflight;
        let mut s=self.shared.state.lock().unwrap_or_else(|e|e.into_inner());
        s.opening=s.opening.saturating_sub(1);
    }
    /// A real existing connection: no opening elapsed time is invented.
    pub(super) fn borrowed_for_preflight(&self) {
        let mut t=self.timing.borrow_mut();
        t.opened=Some(self.began);t.phase=WriterPhase::ReadPreflight;
        let mut s=self.shared.state.lock().unwrap_or_else(|e|e.into_inner());
        s.opening=s.opening.saturating_sub(1);
    }
    pub(super) fn waiting_for_write(&self) {
        let mut t=self.timing.borrow_mut();
        t.wait_began=Some(Instant::now());t.waiting=true;t.phase=WriterPhase::MutexWait;
        let mut s=self.shared.state.lock().unwrap_or_else(|e|e.into_inner());
        s.waiting=s.waiting.saturating_add(1);
    }
    fn acquired(&self) {
        let now = Instant::now();
        let owner = Arc::new(());
        {
            let mut t = self.timing.borrow_mut();
            t.acquired = Some(now);
            t.owner = Some(owner.clone());
            t.waiting = false;
            t.phase = WriterPhase::Callback;
        }
        let mut s = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        s.waiting = s.waiting.saturating_sub(1);
        s.active = Some(ActiveState {
            owner,
            role: self.role,
            phase: WriterPhase::Callback,
            started_at_ms: self.started_at_ms,
            acquired: now,
        });
    }
    fn active_phase(&self, phase: WriterPhase) {
        let owner = self.timing.borrow().owner.clone();
        let mut s = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if let (Some(owner), Some(active)) = (owner, s.active.as_mut()) {
            if Arc::ptr_eq(&owner, &active.owner) {
                active.phase = phase;
            }
        }
    }
    pub(super) fn span(&self, phase: WriterPhase) -> DiagnosticSpan<'_, '_> {
        self.timing.borrow_mut().phase = phase;
        self.active_phase(phase);
        DiagnosticSpan {
            operation: self,
            phase,
            began: Instant::now(),
        }
    }
    pub(super) fn success(&self) {
        self.timing.borrow_mut().result = WriterResult::Success;
    }
    pub(super) fn retained_connection(&self) {
        self.timing.borrow_mut().retained_beyond_unlock=true;
    }
    pub(super) fn skipped(&self) {
        self.timing.borrow_mut().result = WriterResult::Skipped;
    }
    fn before_close(&self) {
        {
            let mut t = self.timing.borrow_mut();
            t.close_attempted = true;
            t.close_before_unlock = t.acquired.is_some() && t.unlock_began.is_none();
        }
        self.active_phase(WriterPhase::ConnectionDrop);
        #[cfg(test)]
        {
            let hook = self.shared.close_hook.lock().unwrap().take();
            if let Some(hook) = hook {
                hook();
            }
        }
    }
    fn released(&self, at: Instant) {
        let owner = {
            let mut t = self.timing.borrow_mut();
            t.unlock_began = Some(at);
            t.owner.clone()
        };
        let mut s = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if owner
            .as_ref()
            .zip(s.active.as_ref())
            .is_some_and(|(owner, active)| Arc::ptr_eq(owner, &active.owner))
        {
            s.active = None;
        }
    }
}
impl Drop for DiagnosticOperation<'_> {
    fn drop(&mut self) {
        let t = self.timing.borrow();
        let now = Instant::now();
        let result = if std::thread::panicking() {
            WriterResult::Panicked
        } else {
            t.result
        };
        self.shared.completed(
            WriterEvent {
                role: self.role,
                started_at_ms: self.started_at_ms,
                finished_at_ms: wall_ms(),
                result,
                last_phase: t.phase,
                open_init_ms: ms(t
                    .opened
                    .unwrap_or(now)
                    .saturating_duration_since(self.began)),
                read_preflight_ms: t.read_preflight_ms,
                mutex_wait_ms: t
                    .acquired
                    .zip(t.wait_began)
                    .map(|(a, o)| ms(a.saturating_duration_since(o))),
                callback_ms: t.callback_ms,
                transaction_begin_ms: t.begin_ms,
                transaction_commit_ms: t.commit_ms,
                close_attempted: t.close_attempted,
                connection_drop_ms: t.close_ms,
                // Through the start of the original unlock attempt; its scheduling
                // tail after unlock is not falsely counted as exclusive ownership.
                lock_hold_ms: t
                    .acquired
                    .zip(t.unlock_began)
                    .map(|(a, u)| ms(u.saturating_duration_since(a))),
                total_ms: ms(now.saturating_duration_since(self.began)),
                drop_order: if t.acquired.is_none() {
                    WriterDropOrder::NotAcquired
                } else if t.retained_beyond_unlock {
                    WriterDropOrder::RetainedBeyondUnlock
                } else if t.close_before_unlock {
                    WriterDropOrder::CloseThenUnlock
                } else {
                    WriterDropOrder::UnlockThenClose
                },
                stages: t.stages.clone(),
            },
            t.opened.is_none(),
            t.waiting,
        );
    }
}
struct StageSpan<'a, 'b> {
    operation: &'a DiagnosticOperation<'b>,
    stage: WriterStage,
    began: Instant,
    result: WriterResult,
    profile:super::BehaviorWriteProfile,
}
impl Drop for StageSpan<'_, '_> {
    fn drop(&mut self) {
        let mut timing = self.operation.timing.borrow_mut();
        if timing.stages.len() < 5 {
            timing.stages.push(WriterStageEvent {
                stage: self.stage,
                elapsed_ms: ms(self.began.elapsed()),
                details: self.profile.snapshot(),
                result: if std::thread::panicking() { WriterResult::Panicked } else { self.result },
            });
        }
    }
}
pub(super) struct DiagnosticSpan<'a, 'b> {
    operation: &'a DiagnosticOperation<'b>,
    phase: WriterPhase,
    began: Instant,
}
impl Drop for DiagnosticSpan<'_, '_> {
    fn drop(&mut self) {
        let mut t = self.operation.timing.borrow_mut();
        let value = Some(ms(self.began.elapsed()));
        match self.phase {
            WriterPhase::TransactionBegin => t.begin_ms = value,
            WriterPhase::TransactionCommit => t.commit_ms = value,
            WriterPhase::Callback => t.callback_ms = value,
            WriterPhase::ReadPreflight => t.read_preflight_ms = value,
            _ => {}
        }
    }
}

/// Declaration order in each original entrypoint determines which Drop runs
/// first. These two guards deliberately do not combine connection/lock owners.
pub(super) struct TimedConnection<'a, 'b> {
    conn: Option<Connection>,
    operation: &'a DiagnosticOperation<'b>,
}
impl<'a, 'b> TimedConnection<'a, 'b> {
    pub(super) fn new(conn: Connection, operation: &'a DiagnosticOperation<'b>) -> Self {
        Self {
            conn: Some(conn),
            operation,
        }
    }
    pub(super) fn into_retained(mut self) -> Connection {
        self.operation.timing.borrow_mut().retained_beyond_unlock = true;
        self.conn.take().expect("owned connection retained once")
    }
}
impl Deref for TimedConnection<'_, '_> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.conn
            .as_ref()
            .expect("owned connection exists until Drop")
    }
}
impl DerefMut for TimedConnection<'_, '_> {
    fn deref_mut(&mut self) -> &mut Connection {
        self.conn
            .as_mut()
            .expect("owned connection exists until Drop")
    }
}
impl Drop for TimedConnection<'_, '_> {
    fn drop(&mut self) {
        if self.conn.is_none() { return; }
        self.operation.before_close();
        let began = Instant::now();
        drop(self.conn.take());
        self.operation.timing.borrow_mut().close_ms = Some(ms(began.elapsed()));
    }
}
pub(super) struct TimedWriterGuard<'a, 'b, 'c> {
    guard: Option<MutexGuard<'a, ()>>,
    operation: &'b DiagnosticOperation<'c>,
}
impl<'a, 'b, 'c> TimedWriterGuard<'a, 'b, 'c> {
    pub(super) fn new(guard: MutexGuard<'a, ()>, operation: &'b DiagnosticOperation<'c>) -> Self {
        operation.acquired();
        Self {
            guard: Some(guard),
            operation,
        }
    }
}
impl Drop for TimedWriterGuard<'_, '_, '_> {
    fn drop(&mut self) {
        let at = Instant::now();
        drop(self.guard.take());
        self.operation.released(at);
    }
}

#[cfg(test)]
mod r20_writer_ring_tests {
    use super::*;
    #[test]
    fn r20_slow_ring_is_bounded_and_covered_counts_remain_explicit() {
        let d = WriterDiagnostics::default();
        for i in 0..21 {
            d.completed(
                WriterEvent {
                    role: WriterRole::Other,
                    started_at_ms: Some(i),
                    finished_at_ms: Some(i + 1),
                    result: WriterResult::Error,
                    last_phase: WriterPhase::Open,
                    open_init_ms: 100,
                    read_preflight_ms: None,
                    mutex_wait_ms: None,
                    callback_ms: None,
                    transaction_begin_ms: None,
                    transaction_commit_ms: None,
                    close_attempted: false,
                    connection_drop_ms: None,
                    lock_hold_ms: None,
                    total_ms: 100,
                    drop_order: WriterDropOrder::NotAcquired,
                    stages: Vec::new(),
                },
                false,
                false,
            );
        }
        let s = d.snapshot();
        assert_eq!(s.completed, 21);
        assert_eq!(s.slow_completed, 21);
        assert_eq!(s.slow_events_dropped, 5);
        assert_eq!(s.recent_slow.len(), 16);
        assert_eq!(s.recent_slow[0].started_at_ms, Some(5));
        assert_eq!(s.last.unwrap().started_at_ms, Some(20));
    }
}
