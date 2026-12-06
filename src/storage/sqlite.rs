use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use anyhow::Context;
use rusqlite::{params, Connection, Transaction};

const SQLITE_BUSY_TIMEOUT: Duration = Duration::from_secs(30);
const SQLITE_WAL_AUTOCHECKPOINT_PAGES: i64 = 4_096;
const SQLITE_CACHE_SIZE_KIB: i64 = -32 * 1_024;

use super::migrations::MIGRATIONS;
mod writer_diagnostics;
mod wal_retention_lease;
mod behavior_staged_writer;
pub use writer_diagnostics::{WriterDiagnosticsSnapshot, WriterRole, WriterPhase, WriterResult, WriterDropOrder};
use writer_diagnostics::{DiagnosticOperation, WriterDiagnostics, TimedConnection, TimedWriterGuard};
pub(crate) use writer_diagnostics::WriterStage;
#[path="sqlite/behavior_write_profile.rs"]
mod behavior_write_profile;
pub(crate) use behavior_write_profile::{BehaviorWriteProfile,BehaviorWriteStep};
#[cfg(test)]
#[path = "sqlite/writer_diagnostics_tests.rs"]
mod r20_writer_diagnostics_tests;
#[cfg(test)]
#[path = "sqlite/maintenance_write_tests.rs"]
mod r32_maintenance_write_tests;
use crate::storage::spot_whale_repo::{
    SPOT_WHALE_BTC_PERMANENT_NET_DIRECTION_THRESHOLD_BASE,
    SPOT_WHALE_ETH_PERMANENT_NET_DIRECTION_THRESHOLD_BASE,
};

#[cfg(test)]
#[path = "sqlite/research_session_tests.rs"]
mod research_session_tests;

#[derive(Debug, Clone)]
pub struct SqliteStore {
    path: PathBuf,
    journal_mode_initializations: Arc<AtomicUsize>,
    /// Serialize writes that belong to the same process while leaving WAL reads
    /// free to serve the dashboard during retention/checkpoint work.
    write_lock: Arc<Mutex<()>>,
    writer_diagnostics: Arc<WriterDiagnostics>,
    /// Only the audited, synchronous maintenance job may own this private
    /// one-slot read lease. Normal requests and deadline/interrupt owners must
    /// keep using independent connections.
    maintenance_read_connection: Option<Arc<Mutex<Option<Connection>>>>,
    /// Separate from query-only reads, and only present on an audited grading
    /// backfill clone whose entire lifetime stays inside one blocking job.
    maintenance_write_connection: Option<Arc<Mutex<Option<Connection>>>>,
    #[cfg(test)]
    read_connection_opens: Arc<AtomicUsize>,
    #[cfg(test)]
    connection_opens: Arc<AtomicUsize>,
    #[cfg(test)]
    connection_init_pause:
        Arc<Mutex<Option<(std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>)>>>,
    #[cfg(test)]
    disable_batch_read_reuse: Arc<std::sync::atomic::AtomicBool>,
}

#[cfg(test)]
mod r31_preflight_tests {
    use super::*;
    use std::time::Instant;
    fn fixture()->(PathBuf,SqliteStore) {
        let path=std::env::temp_dir().join(format!("r31-store-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();
        store.with_write_connection(|c|{c.execute_batch("CREATE TABLE probe(n INTEGER)")?;Ok(())}).unwrap();
        (path,store)
    }
    #[test]
    fn r31_read_preflight_is_readonly_unlocked_and_timed_separately() {
        let(path,store)=fixture();
        let result=store.with_research_preflight(|c,gate|{
            gate.prepare(||{
                c.pragma_update(None,"query_only",true)?;
                let denied=c.execute("INSERT INTO probe VALUES(0)",[]).unwrap_err();
                assert!(matches!(denied,rusqlite::Error::SqliteFailure(e,_)if e.code==rusqlite::ErrorCode::ReadOnly));
                assert_eq!(store.try_with_write_connection(|other|{other.execute("INSERT INTO probe VALUES(1)",[])?;Ok(1)})?,Some(1));
                let d=store.writer_diagnostics();assert_eq!(d.waiting,0);assert!(d.active.is_none());Ok(())
            })?;
            gate.try_write(||{c.pragma_update(None,"query_only",false)?;c.execute("INSERT INTO probe VALUES(2)",[])?;Ok(2)})
        }).unwrap();
        assert_eq!(result,Some(2));
        let d=store.writer_diagnostics();let event=d.last.unwrap();
        assert!(event.read_preflight_ms.is_some());assert!(event.mutex_wait_ms.is_some());assert!(event.lock_hold_ms.is_some());
        assert!(event.close_attempted);assert_eq!(event.drop_order,WriterDropOrder::UnlockThenClose);
        assert_eq!(d.waiting,0);assert_eq!(d.opening,0);assert!(d.active.is_none());
        drop(store);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn r31_prepared_write_skips_busy_owner_without_running_write_callback() {
        let(path,store)=fixture();let entered=std::cell::Cell::new(false);
        store.with_write_connection(|_|{
            let value=store.with_research_preflight(|c,gate|{
                gate.prepare(||{c.query_row("SELECT COUNT(*)FROM probe",[],|r|r.get::<_,i64>(0))?;Ok(())})?;
                gate.try_write(||{entered.set(true);Ok(())})
            })?;
            assert!(value.is_none());Ok(())
        }).unwrap();
        assert!(!entered.get());assert_eq!(store.writer_diagnostics().waiting,0);
        drop(store);std::fs::remove_file(path).unwrap();
    }
    #[tokio::test]
    async fn r31_actual_preflight_sql_interrupt_never_holds_writer_or_runs_body() {
        let(path,store)=fixture();let worker=store.clone();
        let result=tokio::task::spawn_blocking(move||worker.with_research_preflight(|c,gate|{
            let deadline=crate::contract_whale_monitor::read_deadline::OwnedConnectionDeadline::new(c,Instant::now()+Duration::from_millis(25));
            gate.prepare(||{
                c.pragma_update(None,"query_only",true)?;
                assert_eq!(worker.try_with_write_connection(|other|{other.execute("INSERT INTO probe VALUES(1)",[])?;Ok(1)})?,Some(1));
                c.query_row("WITH RECURSIVE n(i)AS(SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<20000000)SELECT SUM(i)FROM n",[],|r|r.get::<_,i64>(0))?;
                Ok(())
            })?;
            deadline.check()?;
            gate.try_write(||->anyhow::Result<()>{panic!("interrupted preflight cannot enter write body")})
        }));
        let error=tokio::time::timeout(Duration::from_secs(3),result).await.unwrap().unwrap().unwrap_err();
        assert!(matches!(error.downcast_ref::<rusqlite::Error>(),Some(rusqlite::Error::SqliteFailure(e,_))if e.code==rusqlite::ErrorCode::OperationInterrupted));
        let event=store.writer_diagnostics().last.unwrap();
        assert_eq!(event.last_phase,WriterPhase::ReadPreflight);assert!(event.read_preflight_ms.is_some());assert!(event.mutex_wait_ms.is_none());
        store.with_write_connection(|c|{assert_eq!(c.query_row("SELECT COUNT(*)FROM probe",[],|r|r.get::<_,i64>(0))?,1);Ok(())}).unwrap();
        drop(store);std::fs::remove_file(path).unwrap();
    }
}

/// A single acquisition for one operation-owned connection's prepared write.
/// The preparation callback cannot retain the connection or this gate.
pub(crate) struct ResearchWriteGate<'a,'b> {
    store: &'a SqliteStore,
    diagnostic: &'a DiagnosticOperation<'b>,
    identity_connection: Option<&'a Connection>,
}
impl ResearchWriteGate<'_,'_> {
    pub(crate) fn prepare<T>(&self,op:impl FnOnce()->anyhow::Result<T>)->anyhow::Result<T> {
        let _span=self.diagnostic.span(WriterPhase::ReadPreflight);
        op()
    }
    pub(crate) fn try_write<T>(self,op:impl FnOnce()->anyhow::Result<T>)->anyhow::Result<Option<T>> {
        self.diagnostic.waiting_for_write();
        let _guard=match self.store.write_lock.try_lock() {
            Ok(g)=>TimedWriterGuard::new(g,self.diagnostic),
            Err(std::sync::TryLockError::WouldBlock)=>{self.diagnostic.skipped();return Ok(None)},
            Err(std::sync::TryLockError::Poisoned(e))=>TimedWriterGuard::new(e.into_inner(),self.diagnostic),
        };
        if let Some(c)=self.identity_connection {self.store.validate_research_path(c)?;anyhow::ensure!(!self.store.write_lock.is_poisoned(),"context_capacity_preflight_changed");}
        let _span=self.diagnostic.span(WriterPhase::Callback);
        op().map(Some)
    }
}

/// One job's capacity connection. Each admission owns a fresh diagnostic/gate;
/// a prepared proof may borrow this connection, never the short-lived gate.
pub(crate) struct ResearchOperation<'s,'c> {
    store:&'s SqliteStore,
    connection:&'c Connection,
    seed:Option<&'c super::trader_context_repo::SessionSeed>,
}
impl ResearchOperation<'_,'_> {
    pub(crate) fn prepare_capacity<'c>(&'c self,c:&'c Connection,end:std::time::Instant)->anyhow::Result<super::trader_context_repo::IntakeCapacity<'c>> {
        self.prepare_capacity_observed(c,end,&mut None)
    }
    pub(crate) fn prepare_capacity_observed<'c>(&'c self,c:&'c Connection,end:std::time::Instant,reason:&mut Option<super::trader_context_repo::CapacityPreparationReason>)->anyhow::Result<super::trader_context_repo::IntakeCapacity<'c>> {
        anyhow::ensure!(std::ptr::eq(c,self.connection),"context_capacity_preflight_changed");
        self.store.validate_research_path(c)?;
        super::trader_context_repo::IntakeCapacity::prepare_for_session_observed(c,self.seed,end,reason)?.bind_store_path(&self.store.path)
    }
    pub(crate) fn with_preflight<'c,T>(&'c self,
        op:impl FnOnce(&'c Connection,ResearchWriteGate<'_,'_>)->anyhow::Result<Option<T>>,
    )->anyhow::Result<Option<T>> {
        let diagnostic=self.store.writer_diagnostics.operation(WriterRole::Research);
        diagnostic.borrowed_for_preflight();
        diagnostic.retained_connection();
        let result=op(self.connection,ResearchWriteGate{store:self.store,diagnostic:&diagnostic,identity_connection:Some(self.connection)});
        if matches!(&result,Ok(Some(_))){diagnostic.success();}
        result
    }
}

/// Cache retention is separate from the business result. A clean no-write
/// attempt may discard its optional seed without turning a degraded snapshot
/// into a new error. Committed seeds retain the existing mandatory checks.
pub(crate) enum ResearchCacheReturn {
    Committed(super::trader_context_repo::SessionSeed),
    CleanNoWrite(super::trader_context_repo::SessionSeed),
}

/// Owned exclusively on one producer blocking thread, including destruction.
/// No borrowed prepared capacity, timer or diagnostic survives a job.
pub(crate) struct ResearchSession {
    connection:Option<Connection>,
    seed:Option<super::trader_context_repo::SessionSeed>,
    store:SqliteStore,
    wal_lease:Option<wal_retention_lease::WalRetentionLease>,
    wal_lease_retry_at:std::time::Instant,
}
impl ResearchSession {
    fn open(store:&SqliteStore)->anyhow::Result<Self> {
        let diagnostic=store.writer_diagnostics.operation(WriterRole::Research);
        let connection=Connection::open_with_flags(&store.path,rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE|rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        diagnostic.opened_for_preflight();diagnostic.retained_connection();diagnostic.success();
        Ok(Self{connection:Some(connection),seed:None,store:store.clone(),wal_lease:None,wal_lease_retry_at:std::time::Instant::now()})
    }
    pub(crate) fn maintain_wal_retention(&mut self) {
        let reason=self.wal_lease.as_ref().and_then(|lease|lease.release_reason(&self.store));
        if let Some(reason)=reason {
            if let Some(lease)=self.wal_lease.take() {lease.retire(reason);}
            // Offer normal writers a full producer period to checkpoint/reset;
            // repeatedly renewing a reader without a gap can starve checkpoints.
            self.wal_lease_retry_at=std::time::Instant::now()+wal_retention_lease::COOLDOWN;
        }
    }
    fn refresh_wal_retention(&mut self) {
        self.maintain_wal_retention();
        if self.wal_lease.is_none() && std::time::Instant::now()>=self.wal_lease_retry_at {
            self.wal_lease=wal_retention_lease::WalRetentionLease::try_open(&self.store);
            if self.wal_lease.is_none() {self.wal_lease_retry_at=std::time::Instant::now()+wal_retention_lease::COOLDOWN;}
        }
    }
    pub(crate) fn maintenance_wait(&self) -> std::time::Duration {
        if self.wal_lease.is_some() {wal_retention_lease::POLL_INTERVAL} else {std::time::Duration::MAX}
    }
}
impl Drop for ResearchSession {
    fn drop(&mut self) {
        drop(self.wal_lease.take());
        if let Some(connection)=self.connection.take() {
            let diagnostic=self.store.writer_diagnostics.operation(WriterRole::Research);
            diagnostic.borrowed_for_preflight();
            let timed=TimedConnection::new(connection,&diagnostic);
            drop(timed);diagnostic.success();
        }
    }
}

impl SqliteStore {
    pub fn open(path: &str) -> anyhow::Result<Self> {
        let path = PathBuf::from(path);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).with_context(|| {
                    format!("failed to create sqlite directory {}", parent.display())
                })?;
            }
        }
        let store = Self {
            path,
            journal_mode_initializations: Arc::new(AtomicUsize::new(0)),
            write_lock: Arc::new(Mutex::new(())),
            writer_diagnostics: Arc::new(WriterDiagnostics::default()),
            maintenance_read_connection: None,
            maintenance_write_connection: None,
            #[cfg(test)]
            read_connection_opens: Arc::new(AtomicUsize::new(0)),
            #[cfg(test)]
            connection_opens: Arc::new(AtomicUsize::new(0)),
            #[cfg(test)]
            connection_init_pause: Arc::new(Mutex::new(None)),
            #[cfg(test)]
            disable_batch_read_reuse: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        store.initialize_database()?;
        store.health_check()?;
        Ok(store)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn writer_diagnostics(&self) -> WriterDiagnosticsSnapshot {
        self.writer_diagnostics.snapshot()
    }

    #[doc(hidden)]
    pub fn journal_mode_initializations(&self) -> usize {
        self.journal_mode_initializations.load(Ordering::SeqCst)
    }

    pub fn migrate(&self) -> anyhow::Result<()> {
        let _write_guard = self.lock_write();
        let conn = self.open_connection()?;
        for migration in MIGRATIONS {
            conn.execute_batch(migration)
                .context("failed to run sqlite migration")?;
        }
        ensure_contract_whale_columns(&conn)?;
        ensure_spot_whale_columns(&conn)?;
        Ok(())
    }

    pub fn health_check(&self) -> anyhow::Result<()> {
        let conn = self.open_connection()?;
        conn.query_row("SELECT 1", [], |_row| Ok(()))
            .context("sqlite health check failed")?;
        Ok(())
    }

    pub fn with_connection<T, F>(&self, op: F) -> anyhow::Result<T>
    where
        F: FnOnce(&Connection) -> anyhow::Result<T>,
    {
        if let Some(session) = &self.maintenance_read_connection {
            let slot = match session.try_lock() {
                Ok(slot) => Some(slot),
                Err(std::sync::TryLockError::WouldBlock) => None,
                Err(std::sync::TryLockError::Poisoned(error)) => {
                    let mut slot = error.into_inner();
                    // Never recover a connection implicated in an unwind.
                    slot.take();
                    session.clear_poison();
                    Some(slot)
                }
            };
            if let Some(mut slot) = slot {
                // Remove before invoking user code: panic/error cannot leave a
                // suspicious connection cached. Nested reads use the ordinary
                // path instead of waiting for this lease.
                let conn = match slot.take() {
                    Some(conn) => conn,
                    None => {
                        let conn = self.open_read_connection()?;
                        conn.pragma_update(None, "query_only", true)?;
                        conn
                    }
                };
                let result = op(&conn);
                if result.is_ok() {
                    anyhow::ensure!(
                        conn.is_autocommit(),
                        "maintenance_read_transaction_unfinished"
                    );
                    *slot = Some(conn);
                }
                return result;
            }
        }
        let conn = self.open_read_connection()?;
        op(&conn)
    }

    /// Scope this clone to one maintenance blocking job. Do not store or return
    /// it from that job, install progress/interrupt/deadline callbacks on its
    /// reads, or pass it to realtime tasks. It shares the original writer lock;
    /// all write methods still create their original independent connections.
    pub(crate) fn for_maintenance_read_batch(&self) -> Self {
        #[cfg(test)]
        if self.disable_batch_read_reuse.load(Ordering::SeqCst) {
            return self.clone();
        }
        let mut session = self.clone();
        session.maintenance_read_connection = Some(Arc::new(Mutex::new(None)));
        session
    }

    /// Only the synchronous grading backfill may use this clone. Never return
    /// it from the job or install interrupt/progress/deadline callbacks, attach
    /// databases, change connection settings or retain connection handles.
    /// A new job gets new slots; each operation keeps its original writer lock
    /// and transaction boundary. Other maintenance jobs remain read-only leases.
    pub(crate) fn for_maintenance_grade_batch(&self) -> Self {
        let mut session = self.for_maintenance_read_batch();
        session.maintenance_write_connection = Some(Arc::new(Mutex::new(None)));
        session
    }

    fn open_read_connection(&self) -> anyhow::Result<Connection> {
        #[cfg(test)]
        self.read_connection_opens.fetch_add(1, Ordering::SeqCst);
        self.open_connection()
    }

    #[cfg(test)]
    pub(crate) fn read_connection_open_count(&self) -> usize {
        self.read_connection_opens.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    pub(crate) fn connection_open_count(&self) -> usize {
        self.connection_opens.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    pub(crate) fn disable_batch_read_reuse_for_test(&self) {
        self.disable_batch_read_reuse.store(true, Ordering::SeqCst);
    }

    pub fn with_transaction<T, F>(&self, op: F) -> anyhow::Result<T>
    where
        F: FnOnce(&Transaction<'_>) -> anyhow::Result<T>,
    {
        self.with_ordinary_writer(WriterRole::Transaction, |conn, diagnostic| {
            let transaction = {
                let _span=diagnostic.span(WriterPhase::TransactionBegin);
                conn.transaction().context("failed to begin sqlite transaction")?
            };
            let result = {let _span=diagnostic.span(WriterPhase::Callback);op(&transaction)}?;
            {
                let _span=diagnostic.span(WriterPhase::TransactionCommit);
                transaction.commit().context("failed to commit sqlite transaction")?;
            }
            Ok(result)
        })
    }

    /// Run a write operation while keeping ordinary WAL reads concurrent.
    pub fn with_write_connection<T, F>(&self, op: F) -> anyhow::Result<T>
    where
        F: FnOnce(&Connection) -> anyhow::Result<T>,
    {
        self.with_write_connection_tagged(WriterRole::Other,op)
    }

    pub(crate) fn with_write_connection_tagged<T,F>(&self,role:WriterRole,op:F)->anyhow::Result<T>
    where F:FnOnce(&Connection)->anyhow::Result<T>{
        self.with_ordinary_writer(role, |conn, diagnostic| {
            let _span=diagnostic.span(WriterPhase::Callback);
            op(conn)
        })
    }

    pub(crate) fn with_profiled_write_connection<T>(&self, role: WriterRole,
        op: impl FnOnce(&Connection, &DiagnosticOperation<'_>) -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        self.with_ordinary_writer(role, |conn, diagnostic| {
            let _span = diagnostic.span(WriterPhase::Callback);
            op(conn, diagnostic)
        })
    }

    fn with_ordinary_writer<T>(&self, role: WriterRole,
        op: impl FnOnce(&mut Connection, &DiagnosticOperation<'_>) -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        let diagnostic=self.writer_diagnostics.operation(role);
        let mut slot = self.maintenance_write_connection.as_ref().and_then(|session| {
            match session.try_lock() {
                Ok(slot) => Some(slot),
                Err(std::sync::TryLockError::WouldBlock) => None,
                Err(std::sync::TryLockError::Poisoned(error)) => {
                    let mut slot = error.into_inner();
                    slot.take();
                    session.clear_poison();
                    Some(slot)
                }
            }
        });
        let prepared = match slot.as_mut().and_then(|slot| slot.take()) {
            Some(conn) => conn,
            None => self.open_connection()?,
        };
        diagnostic.opened();
        let _write_guard=TimedWriterGuard::new(self.lock_write(),&diagnostic);
        // Errors and unwinds must close/rollback before this guard unlocks.
        let mut conn=TimedConnection::new(prepared,&diagnostic);
        let result=op(&mut conn, &diagnostic);
        if result.is_ok(){diagnostic.success();}
        if result.is_ok() && conn.is_autocommit() {
            if let Some(slot) = slot.as_mut() {
                **slot = Some(conn.into_retained());
            }
        }
        // A bare callback returning Ok with an unfinished transaction keeps
        // its original Ok return; close rolls it back rather than caching it.
        result
    }

    /// Opportunistic research writes never queue behind the monitor's writer.
    /// The callback owns this dedicated connection and must install its own SQL
    /// deadline before preparing statements. No existing writer is interrupted.
    pub(crate) fn try_with_write_connection<T,F>(&self,op:F)->anyhow::Result<Option<T>>
    where F:FnOnce(&Connection)->anyhow::Result<T> {
        let diagnostic=self.writer_diagnostics.operation(WriterRole::Research);
        // Preserve this entrypoint's original unlock-before-close declaration
        // order, including errors and unwinds. It differs from normal writes.
        let conn=TimedConnection::new(Connection::open_with_flags(&self.path,rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE|rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)?,&diagnostic);
        diagnostic.opened();
        let _guard=match self.write_lock.try_lock(){Ok(g)=>TimedWriterGuard::new(g,&diagnostic),Err(std::sync::TryLockError::WouldBlock)=>{diagnostic.skipped();return Ok(None)},Err(std::sync::TryLockError::Poisoned(e))=>TimedWriterGuard::new(e.into_inner(),&diagnostic)};
        let result={let _span=diagnostic.span(WriterPhase::Callback);op(&conn)};
        if result.is_ok(){diagnostic.success();}
        result.map(Some)
    }

    /// One fresh connection, one lock-free read preparation and at most one
    /// opportunistic write. The caller keeps both deadlines in this same job;
    /// no connection/interrupt handle is leased to a later operation.
    pub(crate) fn with_research_preflight<T>(
        &self,
        op:impl FnOnce(&Connection,ResearchWriteGate<'_,'_>)->anyhow::Result<Option<T>>,
    )->anyhow::Result<Option<T>> {
        let diagnostic=self.writer_diagnostics.operation(WriterRole::Research);
        let conn=TimedConnection::new(Connection::open_with_flags(&self.path,rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE|rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)?,&diagnostic);
        diagnostic.opened_for_preflight();
        let result=op(&conn,ResearchWriteGate{store:self,diagnostic:&diagnostic,identity_connection:None});
        if matches!(&result,Ok(Some(_))) {diagnostic.success();}
        result
    }

    /// A private connection exists only within this blocking producer job.
    /// Connection close completes before this call returns and is timed by its
    /// outer operation, independently from each short writer acquisition.
    pub(crate) fn with_research_operation<T>(&self,
        op:impl FnOnce(ResearchOperation<'_,'_>)->anyhow::Result<T>,
    )->anyhow::Result<T> {
        let diagnostic=self.writer_diagnostics.operation(WriterRole::Research);
        let connection=TimedConnection::new(Connection::open_with_flags(&self.path,rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE|rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)?,&diagnostic);
        diagnostic.opened_for_preflight();
        let result=op(ResearchOperation{store:self,connection:&connection,seed:None});
        if result.is_ok(){diagnostic.success();}
        result
    }

    /// Default-destroy lease: only an explicit post-COMMIT seed plus final
    /// original-deadline/mode checks can return this same owned connection.
    /// The slot, callback and destruction must remain on the producer actor.
    pub(crate) fn with_research_session<T>(&self,slot:&mut Option<ResearchSession>,end:std::time::Instant,
        op:impl FnOnce(ResearchOperation<'_,'_>)->anyhow::Result<(T,Option<super::trader_context_repo::SessionSeed>)>,
    )->anyhow::Result<T> {
        self.with_research_session_cache(slot,end,|operation| {
            let (value,seed)=op(operation)?;
            Ok((value,seed.map(ResearchCacheReturn::Committed)))
        })
    }

    pub(crate) fn with_research_session_cache<T>(&self,slot:&mut Option<ResearchSession>,end:std::time::Instant,
        op:impl FnOnce(ResearchOperation<'_,'_>)->anyhow::Result<(T,Option<ResearchCacheReturn>)>,
    )->anyhow::Result<T> {
        let previous=slot.take();
        anyhow::ensure!(!self.write_lock.is_poisoned(),"context_capacity_preflight_changed");
        anyhow::ensure!(std::time::Instant::now()<end,"context_capacity_preflight_budget");
        let mut session=match previous {
            Some(session) if Arc::ptr_eq(&session.store.write_lock,&self.write_lock) && session.store.path==self.path=>session,
            old=>{drop(old);anyhow::ensure!(std::time::Instant::now()<end,"context_capacity_preflight_budget");ResearchSession::open(self)?},
        };
        {
            let connection=session.connection.as_ref().expect("owned research connection");
            self.validate_research_path(connection)?;
            if let Some(seed)=session.seed.as_ref(){seed.validate_identity(connection)?;}
        }
        session.refresh_wal_retention();
        let connection=session.connection.as_ref().expect("owned research connection");
        let changes_before=connection.total_changes();
        let (value,seed)=op(ResearchOperation{store:self,connection,seed:session.seed.as_ref()})?;
        if let Some(disposition)=seed {
            let (seed,optional)=match disposition {
                ResearchCacheReturn::Committed(seed)=>(seed,false),
                ResearchCacheReturn::CleanNoWrite(seed)=>(seed,true),
            };
            let validated=(||->anyhow::Result<()> {
            anyhow::ensure!(!optional || connection.total_changes()==changes_before,"context_capacity_preflight_changed");
            anyhow::ensure!(!self.write_lock.is_poisoned(),"context_capacity_preflight_changed");
            if optional {seed.validate_clean_no_write(connection)?;}else{seed.validate_identity(connection)?;}
            self.validate_research_path(connection)?;
            connection.execute_batch("PRAGMA query_only=ON")?;
            anyhow::ensure!(connection.is_autocommit() && std::time::Instant::now()<end,"context_capacity_preflight_budget");
            Ok(())
            })();
            if optional && validated.is_err(){return Ok(value);}
            validated?;
            session.seed=Some(seed);
            session.maintain_wal_retention();
            let connection=session.connection.as_ref().expect("owned research connection");
            let valid=connection.is_autocommit() && std::time::Instant::now()<end;
            if optional && !valid {return Ok(value);}
            anyhow::ensure!(valid,"context_capacity_preflight_budget");
            *slot=Some(session);
        }
        Ok(value)
    }

    fn validate_research_path(&self,c:&Connection)->anyhow::Result<()> {
        validate_research_connection_path(&self.path,c)
    }

    fn open_connection(&self) -> anyhow::Result<Connection> {
        let conn = Connection::open(&self.path)
            .with_context(|| format!("failed to open sqlite {}", self.path.display()))?;
        conn.busy_timeout(SQLITE_BUSY_TIMEOUT)
            .context("failed to set sqlite busy_timeout")?;
        // Keep all connections on the same production-safe WAL profile. These
        // are connection-local settings, so applying them here avoids a read
        // connection silently reverting to SQLite defaults.
        conn.pragma_update(None, "synchronous", "NORMAL")
            .context("failed to set sqlite synchronous mode")?;
        conn.pragma_update(None, "wal_autocheckpoint", SQLITE_WAL_AUTOCHECKPOINT_PAGES)
            .context("failed to set sqlite WAL autocheckpoint")?;
        conn.pragma_update(None, "cache_size", SQLITE_CACHE_SIZE_KIB)
            .context("failed to set sqlite cache size")?;
        conn.pragma_update(None, "temp_store", "MEMORY")
            .context("failed to set sqlite temp store")?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .context("failed to enable sqlite foreign keys")?;
        #[cfg(test)]
        self.connection_opens.fetch_add(1, Ordering::SeqCst);
        #[cfg(test)]
        {
            let pause = self.connection_init_pause.lock().unwrap().take();
            if let Some((entered, resume)) = pause {
                entered.send(()).unwrap();
                resume.recv().unwrap();
            }
        }
        Ok(conn)
    }

    fn lock_write(&self) -> std::sync::MutexGuard<'_, ()> {
        self.write_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn initialize_database(&self) -> anyhow::Result<()> {
        let conn = self.open_connection()?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .context("failed to enable sqlite WAL journal mode")?;
        self.journal_mode_initializations
            .fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

pub(in crate::storage) fn validate_research_connection_path(path:&Path,c:&Connection)->anyhow::Result<()> {
        // SQLite resolves symlinks when opening main. HAS_MOVED alone checks
        // that resolved old target, not a subsequently retargeted Store alias.
        let configured=fs::canonicalize(path).map_err(|_|anyhow::anyhow!("context_capacity_preflight_changed"))?;
        let actual=c.path().ok_or_else(||anyhow::anyhow!("context_capacity_preflight_changed"))?;
        let opened=fs::canonicalize(actual).map_err(|_|anyhow::anyhow!("context_capacity_preflight_changed"))?;
        anyhow::ensure!(configured==opened,"context_capacity_preflight_changed");
        Ok(())
}

pub fn table_exists(conn: &Connection, table: &str) -> anyhow::Result<bool> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        [table],
        |row| row.get::<_, i64>(0),
    )
    .map(|value| value != 0)
    .with_context(|| format!("failed to inspect sqlite table {table}"))
}

pub fn column_exists(conn: &Connection, table: &str, column: &str) -> anyhow::Result<bool> {
    let pragma = format!("PRAGMA table_info({table})");
    let mut stmt = conn
        .prepare(&pragma)
        .with_context(|| format!("failed to inspect sqlite schema for {table}"))?;
    let columns = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .with_context(|| format!("failed to query sqlite schema for {table}"))?;
    let has_column = columns
        .flatten()
        .any(|existing| existing.eq_ignore_ascii_case(column));
    Ok(has_column)
}

fn ensure_contract_whale_columns(conn: &Connection) -> anyhow::Result<()> {
    ensure_column(
        conn,
        "contract_flow_1s",
        "market_type",
        "TEXT NOT NULL DEFAULT 'perp'",
    )?;
    ensure_column(
        conn,
        "contract_flow_1s",
        "source_role",
        "TEXT NOT NULL DEFAULT 'primary'",
    )?;
    ensure_column(conn, "contract_flow_1s", "product_id", "TEXT")?;

    ensure_column(
        conn,
        "contract_whale_signals",
        "market_type",
        "TEXT NOT NULL DEFAULT 'perp'",
    )?;
    ensure_column(
        conn,
        "contract_whale_signals",
        "source_role",
        "TEXT NOT NULL DEFAULT 'primary'",
    )?;
    ensure_column(
        conn,
        "contract_whale_signals",
        "active_sources_json",
        "TEXT NOT NULL DEFAULT '{\"contract\":[],\"spot\":[]}'",
    )?;
    ensure_column(
        conn,
        "contract_whale_signals",
        "threshold_profile",
        "TEXT NOT NULL DEFAULT 'three_exchange'",
    )?;
    ensure_column(
        conn,
        "contract_whale_signals",
        "storage_tier",
        "TEXT NOT NULL DEFAULT 'hot'",
    )?;
    ensure_column(conn, "contract_whale_signals", "archived_at_ms", "INTEGER")?;
    ensure_column(conn, "contract_whale_signals", "archive_reason", "TEXT")?;
    ensure_column(conn, "contract_whale_signal_outcomes", "episode_id", "TEXT")?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_contract_whale_signal_outcomes_episode ON contract_whale_signal_outcomes(episode_id)",
        [],
    )?;
    ensure_contract_whale_archive_columns(conn)?;
    ensure_column(
        conn,
        "contract_oi_snapshots",
        "ct_val_available",
        "INTEGER NOT NULL DEFAULT 1",
    )?;
    ensure_column(
        conn,
        "contract_oi_snapshots",
        "evidence_degraded_reason",
        "TEXT",
    )?;
    for (column, definition) in [
        ("absolute_return_30s_bps", "REAL"),
        ("absolute_return_2m_bps", "REAL"),
        ("absolute_return_5m_bps", "REAL"),
        ("realized_volatility_5m_bps", "REAL"),
        ("max_absolute_excursion_5m_bps", "REAL"),
        ("price_sample_count_5m", "INTEGER"),
        ("liquidity_recovered_5m", "INTEGER"),
        ("liquidity_recovery_ms", "INTEGER"),
        ("liquidity_recovery_reason", "TEXT"),
        ("setup_outcome", "TEXT"),
    ] {
        ensure_column(conn, "contract_whale_signal_outcomes", column, definition)?;
    }
    ensure_contract_flow_market_type_primary_key(conn)?;
    Ok(())
}

fn ensure_contract_whale_archive_columns(conn: &Connection) -> anyhow::Result<()> {
    for table in [
        "contract_whale_signal_archive",
        "contract_whale_signal_permanent",
    ] {
        ensure_column(conn, table, "market_type", "TEXT NOT NULL DEFAULT 'perp'")?;
        ensure_column(
            conn,
            table,
            "source_role",
            "TEXT NOT NULL DEFAULT 'primary'",
        )?;
        ensure_column(
            conn,
            table,
            "active_sources_json",
            "TEXT NOT NULL DEFAULT '{\"contract\":[],\"spot\":[]}'",
        )?;
        ensure_column(
            conn,
            table,
            "threshold_profile",
            "TEXT NOT NULL DEFAULT 'three_exchange'",
        )?;
        ensure_column(conn, table, "storage_tier", "TEXT NOT NULL DEFAULT 'cold'")?;
        ensure_column(conn, table, "archived_at_ms", "INTEGER")?;
        ensure_column(conn, table, "archive_reason", "TEXT")?;
    }

    // These columns make the permanent tier independently auditable even
    // when the source lifecycle row has already left the hot table.
    for table in [
        "contract_whale_signal_archive",
        "contract_whale_signal_permanent",
    ] {
        ensure_column(conn, table, "impact_grade", "TEXT")?;
        ensure_column(conn, table, "impact_grade_version", "TEXT")?;
        ensure_column(conn, table, "impact_grade_state", "TEXT")?;
        ensure_column(conn, table, "impact_reason_codes_json", "TEXT")?;
        ensure_column(conn, table, "impact_evidence_json", "TEXT")?;
    }

    conn.execute_batch(
        r#"
        DROP VIEW IF EXISTS contract_whale_signals_history;
        CREATE VIEW contract_whale_signals_history AS
        SELECT signal_id, ts, symbol, window_sec, signal_type, direction, severity,
               score, total_volume_btc, net_volume_btc, total_notional_usd, dominance,
               price_start, price_end, price_move_pct, main_exchange, market_type,
               source_role, exchanges_json, active_sources_json, threshold_profile,
               dynamic_multiple, data_quality, discord_eligible, discord_sent,
               discord_sent_at, payload_json, created_at, storage_tier,
               archived_at_ms, archive_reason
          FROM contract_whale_signals
        UNION ALL
        SELECT signal_id, ts, symbol, window_sec, signal_type, direction, severity,
               score, total_volume_btc, net_volume_btc, total_notional_usd, dominance,
               price_start, price_end, price_move_pct, main_exchange, market_type,
               source_role, exchanges_json, active_sources_json, threshold_profile,
               dynamic_multiple, data_quality, discord_eligible, discord_sent,
               discord_sent_at, payload_json, created_at, storage_tier,
               archived_at_ms, archive_reason
          FROM contract_whale_signal_archive
        UNION ALL
        SELECT signal_id, ts, symbol, window_sec, signal_type, direction, severity,
               score, total_volume_btc, net_volume_btc, total_notional_usd, dominance,
               price_start, price_end, price_move_pct, main_exchange, market_type,
               source_role, exchanges_json, active_sources_json, threshold_profile,
               dynamic_multiple, data_quality, discord_eligible, discord_sent,
               discord_sent_at, payload_json, created_at, storage_tier,
               archived_at_ms, archive_reason
          FROM contract_whale_signal_permanent;
        CREATE INDEX IF NOT EXISTS idx_contract_whale_signals_storage_tier_ts
          ON contract_whale_signals(storage_tier, ts DESC);
        CREATE INDEX IF NOT EXISTS idx_contract_event_impact_grades_event_state_grade
          ON contract_event_impact_grades(event_id, grade_version, state, grade);
        "#,
    )
    .context("failed to create contract whale hot/cold read model")?;
    Ok(())
}

fn ensure_spot_whale_columns(conn: &Connection) -> anyhow::Result<()> {
    ensure_column(
        conn,
        "spot_whale_signals",
        "is_permanent",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    conn.execute(
        r#"
        UPDATE spot_whale_signals
        SET is_permanent = CASE
          WHEN UPPER(TRIM(symbol)) = 'ETH'
            AND ABS(net_volume_base) >= ?1 THEN 1
          WHEN UPPER(TRIM(symbol)) != 'ETH'
            AND ABS(net_volume_base) >= ?2 THEN 1
          ELSE 0
        END
        WHERE is_permanent != CASE
          WHEN UPPER(TRIM(symbol)) = 'ETH'
            AND ABS(net_volume_base) >= ?1 THEN 1
          WHEN UPPER(TRIM(symbol)) != 'ETH'
            AND ABS(net_volume_base) >= ?2 THEN 1
          ELSE 0
        END
        "#,
        params![
            SPOT_WHALE_ETH_PERMANENT_NET_DIRECTION_THRESHOLD_BASE,
            SPOT_WHALE_BTC_PERMANENT_NET_DIRECTION_THRESHOLD_BASE,
        ],
    )
    .context("failed to backfill spot_whale_signals.is_permanent")?;
    Ok(())
}

fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> anyhow::Result<()> {
    let has_column = column_exists(conn, table, column)?;
    if has_column {
        return Ok(());
    }

    let sql = format!("ALTER TABLE {table} ADD COLUMN {column} {definition}");
    conn.execute_batch(&sql)
        .with_context(|| format!("failed to add {table}.{column}"))?;
    Ok(())
}

fn ensure_contract_flow_market_type_primary_key(conn: &Connection) -> anyhow::Result<()> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(contract_flow_1s)")
        .context("failed to inspect contract_flow_1s primary key")?;
    let columns = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(1)?, row.get::<_, i64>(5)?))
    })?;
    let mut market_type_in_primary_key = false;
    for column in columns {
        let (name, pk) = column?;
        if name.eq_ignore_ascii_case("market_type") && pk > 0 {
            market_type_in_primary_key = true;
            break;
        }
    }
    if market_type_in_primary_key {
        return Ok(());
    }

    conn.execute_batch(
        r#"
        DROP TABLE IF EXISTS contract_flow_1s_next;
        CREATE TABLE IF NOT EXISTS contract_flow_1s_next (
          ts_bucket INTEGER NOT NULL,
          exchange TEXT NOT NULL,
          symbol TEXT NOT NULL,
          market_type TEXT NOT NULL DEFAULT 'perp',
          source_role TEXT NOT NULL DEFAULT 'primary',
          product_id TEXT,
          buy_volume_btc REAL NOT NULL,
          sell_volume_btc REAL NOT NULL,
          buy_notional_usd REAL NOT NULL,
          sell_notional_usd REAL NOT NULL,
          trade_count INTEGER NOT NULL,
          max_single_trade_btc REAL,
          vwap REAL,
          created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
          PRIMARY KEY (ts_bucket, exchange, symbol, market_type)
        );
        INSERT OR REPLACE INTO contract_flow_1s_next (
          ts_bucket, exchange, symbol, market_type, source_role, product_id,
          buy_volume_btc, sell_volume_btc, buy_notional_usd, sell_notional_usd,
          trade_count, max_single_trade_btc, vwap, created_at
        )
        SELECT
          ts_bucket, exchange, symbol,
          COALESCE(NULLIF(market_type, ''), 'perp'),
          COALESCE(NULLIF(source_role, ''), 'primary'),
          product_id,
          buy_volume_btc, sell_volume_btc, buy_notional_usd, sell_notional_usd,
          trade_count, max_single_trade_btc, vwap, created_at
        FROM contract_flow_1s;
        DROP TABLE contract_flow_1s;
        ALTER TABLE contract_flow_1s_next RENAME TO contract_flow_1s;
        CREATE INDEX IF NOT EXISTS idx_contract_flow_1s_symbol_ts
          ON contract_flow_1s(symbol, ts_bucket DESC);
        "#,
    )
    .context("failed to rebuild contract_flow_1s primary key")?;
    Ok(())
}

#[cfg(test)]
mod maintenance_read_session_tests {
    use super::*;
    use std::sync::atomic::AtomicU64;
    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct TestDir(PathBuf);
    impl Drop for TestDir {
        fn drop(&mut self) {
            for name in ["session.sqlite", "session.sqlite-wal", "session.sqlite-shm"] {
                let _ = fs::remove_file(self.0.join(name));
            }
            let _ = fs::remove_dir(&self.0);
        }
    }

    fn store() -> (TestDir, SqliteStore) {
        let path = std::env::temp_dir().join(format!(
            "maintenance-session-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        let dir = TestDir(path);
        let path = dir.0.join("session.sqlite");
        let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
        store
            .with_write_connection(|c| {
                c.execute_batch("CREATE TABLE entries(value INTEGER)")?;
                Ok(())
            })
            .unwrap();
        (dir, store)
    }

    fn timeout(store: &SqliteStore) -> i64 {
        store
            .with_connection(|c| Ok(c.pragma_query_value(None, "busy_timeout", |r| r.get(0))?))
            .unwrap()
    }

    fn preparation_cannot_reserve_sampler_writer(transaction: bool) {
        let (_dir, original) = store();
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (resume_tx, resume_rx) = std::sync::mpsc::channel();
        *original.connection_init_pause.lock().unwrap() = Some((entered_tx, resume_rx));
        let other = original.clone();
        let worker = std::thread::spawn(move || {
            if transaction {
                other.with_transaction(|tx| {
                    tx.execute("INSERT INTO entries VALUES (1)", [])?;
                    Ok(())
                })
            } else {
                other.with_write_connection(|c| {
                    c.execute("INSERT INTO entries VALUES (1)", [])?;
                    Ok(())
                })
            }
        });
        let entered = entered_rx.recv_timeout(Duration::from_secs(2));
        let sampler = original.try_with_write_connection(|c| {
            c.execute("INSERT INTO entries VALUES (2)", [])?;
            Ok(())
        });
        resume_tx.send(()).unwrap();
        worker.join().unwrap().unwrap();
        assert!(
            entered.is_ok(),
            "writer did not reach connection preparation"
        );
        assert!(
            sampler.unwrap().is_some(),
            "connection preparation reserved the sampler writer"
        );
        original
            .with_connection(|c| {
                assert_eq!(
                    c.query_row("SELECT COUNT(*),SUM(value) FROM entries", [], |r| Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?
                    )))?,
                    (2, 3)
                );
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn r11_write_connection_preparation_does_not_block_sampler() {
        preparation_cannot_reserve_sampler_writer(false);
    }

    #[test]
    fn r11_transaction_preparation_does_not_block_sampler() {
        preparation_cannot_reserve_sampler_writer(true);
    }

    #[test]
    fn r11_prepared_writer_sees_schema_committed_while_waiting() {
        let (_dir, original) = store();
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (resume_tx, resume_rx) = std::sync::mpsc::channel();
        *original.connection_init_pause.lock().unwrap() = Some((entered_tx, resume_rx));
        let guard = original.lock_write();
        let other = original.clone();
        let worker = std::thread::spawn(move || {
            other.with_write_connection(|c| {
                assert_eq!(
                    c.query_row("SELECT value FROM newly_created", [], |r| r
                        .get::<_, i64>(0))?,
                    7
                );
                c.execute("INSERT INTO entries VALUES (3)", [])?;
                Ok(())
            })
        });
        let prepared = entered_rx.recv_timeout(Duration::from_secs(2));
        {
            let conn = original.open_connection().unwrap();
            conn.execute_batch(
                "CREATE TABLE newly_created(value INTEGER); INSERT INTO newly_created VALUES(7)",
            )
            .unwrap();
        }
        drop(guard);
        resume_tx.send(()).unwrap();
        worker.join().unwrap().unwrap();
        assert!(
            prepared.is_ok(),
            "connection could not prepare while another writer held the lock"
        );
    }

    #[test]
    fn r11_callback_errors_rollback_before_next_writer() {
        for transaction in [false, true] {
            let (_dir, original) = store();
            let result: anyhow::Result<()> = if transaction {
                original.with_transaction(|tx| {
                    tx.execute("INSERT INTO entries VALUES(1)", [])?;
                    anyhow::bail!("expected rollback");
                })
            } else {
                original.with_write_connection(|c| {
                    c.execute_batch("BEGIN; INSERT INTO entries VALUES(1)")?;
                    anyhow::bail!("expected rollback");
                })
            };
            assert!(result.is_err());
            original
                .with_write_connection(|c| {
                    assert_eq!(
                        c.query_row("SELECT COUNT(*) FROM entries", [], |r| r.get::<_, i64>(0))?,
                        0
                    );
                    c.execute("INSERT INTO entries VALUES(2)", [])?;
                    Ok(())
                })
                .unwrap();
        }
    }

    #[test]
    fn r11_callback_panics_rollback_and_keep_writer_recoverable() {
        for transaction in [false, true] {
            let (_dir, original) = store();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _: anyhow::Result<()> = if transaction {
                    original.with_transaction(|tx| {
                        tx.execute("INSERT INTO entries VALUES(1)", [])?;
                        panic!("expected unwind");
                    })
                } else {
                    original.with_write_connection(|c| {
                        c.execute_batch("BEGIN; INSERT INTO entries VALUES(1)")?;
                        panic!("expected unwind");
                    })
                };
            }));
            assert!(result.is_err());
            original
                .with_write_connection(|c| {
                    assert_eq!(
                        c.query_row("SELECT COUNT(*) FROM entries", [], |r| r.get::<_, i64>(0))?,
                        0
                    );
                    c.execute("INSERT INTO entries VALUES(2)", [])?;
                    Ok(())
                })
                .unwrap();
        }
    }

    #[test]
    fn r11_unfinished_callback_transaction_is_closed_before_next_writer() {
        let (_dir, original) = store();
        original
            .with_write_connection(|c| {
                c.execute_batch("BEGIN; INSERT INTO entries VALUES(1)")?;
                Ok(())
            })
            .unwrap();
        original
            .with_write_connection(|c| {
                assert_eq!(
                    c.query_row("SELECT COUNT(*) FROM entries", [], |r| r.get::<_, i64>(0))?,
                    0
                );
                c.execute("INSERT INTO entries VALUES(2)", [])?;
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn ordinary_and_realtime_clones_keep_independent_reads() {
        let (_dir, original) = store();
        let cloned = original.clone();
        let before = original.read_connection_open_count();
        assert_eq!(timeout(&original), 30_000);
        assert_eq!(timeout(&cloned), 30_000);
        assert_eq!(original.read_connection_open_count() - before, 2);
        assert!(original.maintenance_read_connection.is_none());
        assert!(cloned.maintenance_read_connection.is_none());
    }

    #[test]
    fn one_batch_reuses_one_read_schema_across_repo_clones() {
        let (_dir, original) = store();
        let session = original.for_maintenance_read_batch();
        let cloned = session.clone();
        let before = original.read_connection_open_count();
        for index in 0..32 {
            assert_eq!(
                timeout(if index % 2 == 0 { &session } else { &cloned }),
                30_000
            );
        }
        assert_eq!(original.read_connection_open_count() - before, 1);
        let next = original.for_maintenance_read_batch();
        assert_eq!(timeout(&next), 30_000);
        assert_eq!(original.read_connection_open_count() - before, 2);
    }

    #[test]
    fn nested_reads_use_independent_connection_without_waiting() {
        let (_dir, original) = store();
        let session = original.for_maintenance_read_batch();
        let before = original.read_connection_open_count();
        session
            .with_connection(|outer| {
                let query_only: bool =
                    outer.pragma_query_value(None, "query_only", |r| r.get(0))?;
                assert!(query_only);
                assert_eq!(timeout(&session), 30_000);
                Ok(())
            })
            .unwrap();
        assert_eq!(timeout(&session), 30_000);
        assert_eq!(original.read_connection_open_count() - before, 2);
    }

    #[test]
    fn concurrent_lease_falls_back_without_queuing_or_replacing_owner() {
        let (_dir, original) = store();
        let session = original.for_maintenance_read_batch();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut worker = None;
        let result = session.with_connection(|_| {
            let other = session.clone();
            worker = Some(std::thread::spawn(move || {
                let value = timeout(&other);
                tx.send(value).unwrap();
            }));
            let value = rx.recv_timeout(Duration::from_secs(2));
            anyhow::ensure!(value == Ok(30_000), "nested maintenance lease blocked");
            Ok(())
        });
        worker.unwrap().join().unwrap();
        result.unwrap();
        assert_eq!(original.read_connection_open_count(), 2);
    }

    #[test]
    fn consecutive_reads_see_other_connections_new_commits_and_schema() {
        let (_dir, original) = store();
        let session = original.for_maintenance_read_batch();
        let count = || {
            session
                .with_connection(|c| {
                    Ok(c.query_row("SELECT COUNT(*) FROM entries", [], |r| r.get::<_, i64>(0))?)
                })
                .unwrap()
        };
        assert_eq!(count(), 0);
        original
            .with_transaction(|tx| {
                tx.execute("INSERT INTO entries VALUES (7)", [])?;
                tx.execute_batch("CREATE TABLE newly_committed(value INTEGER)")?;
                Ok(())
            })
            .unwrap();
        assert_eq!(count(), 1);
        session
            .with_connection(|c| {
                c.query_row("SELECT COUNT(*) FROM newly_committed", [], |r| {
                    r.get::<_, i64>(0)
                })?;
                Ok(())
            })
            .unwrap();
        assert_eq!(original.read_connection_open_count(), 1);
    }

    #[test]
    fn errors_discard_connection_local_state() {
        let (_dir, original) = store();
        let session = original.for_maintenance_read_batch();
        let result: anyhow::Result<()> = session.with_connection(|c| {
            c.busy_timeout(Duration::from_millis(17))?;
            anyhow::bail!("expected read failure")
        });
        assert!(result.is_err());
        assert_eq!(timeout(&session), 30_000);
        assert_eq!(original.read_connection_open_count(), 2);
    }

    #[test]
    fn panic_leaves_empty_slot_and_poison_recovery_opens_new_connection() {
        let (_dir, original) = store();
        let session = original.for_maintenance_read_batch();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _: anyhow::Result<()> = session.with_connection(|c| {
                c.busy_timeout(Duration::from_millis(17))?;
                panic!("expected unwind");
            });
        }));
        assert!(result.is_err());
        assert_eq!(timeout(&session), 30_000);
        assert_eq!(original.read_connection_open_count(), 2);
    }

    #[test]
    fn unfinished_transaction_is_rejected_and_discarded() {
        let (_dir, original) = store();
        let session = original.for_maintenance_read_batch();
        let result = session.with_connection(|c| {
            c.execute_batch("BEGIN; SELECT COUNT(*) FROM entries")?;
            Ok(())
        });
        assert_eq!(
            result.unwrap_err().to_string(),
            "maintenance_read_transaction_unfinished"
        );
        assert_eq!(timeout(&session), 30_000);
        assert_eq!(original.read_connection_open_count(), 2);
    }

    #[test]
    fn read_session_rejects_writes_but_all_write_methods_remain_independent() {
        let (_dir, original) = store();
        let session = original.for_maintenance_read_batch();
        assert!(session
            .with_connection(|c| {
                c.execute("INSERT INTO entries VALUES (0)", [])?;
                Ok(())
            })
            .is_err());
        session
            .with_transaction(|tx| {
                tx.execute("INSERT INTO entries VALUES (1)", [])?;
                Ok(())
            })
            .unwrap();
        session
            .with_write_connection(|c| {
                c.execute("INSERT INTO entries VALUES (2)", [])?;
                Ok(())
            })
            .unwrap();
        assert!(session
            .try_with_write_connection(|c| {
                c.execute("INSERT INTO entries VALUES (3)", [])?;
                Ok(())
            })
            .unwrap()
            .is_some());
        session
            .with_connection(|c| {
                assert_eq!(
                    c.query_row("SELECT COUNT(*) FROM entries", [], |r| r.get::<_, i64>(0))?,
                    3
                );
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn scoped_clone_shares_original_writer_arbitration() {
        let (_dir, original) = store();
        let session = original.for_maintenance_read_batch();
        assert!(Arc::ptr_eq(&session.write_lock, &original.write_lock));
        original
            .with_write_connection(|_| {
                assert!(session
                    .try_with_write_connection(|_| -> anyhow::Result<()> {
                        panic!("must not acquire another writer lock")
                    })
                    .unwrap()
                    .is_none());
                Ok(())
            })
            .unwrap();
    }
}
