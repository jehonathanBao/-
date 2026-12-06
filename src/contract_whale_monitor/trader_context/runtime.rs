//! Single bounded background producer. No GET, venue connection or notification.
use super::{inputs, snapshot::build_snapshot_with_source, types::*, TraderContextRuntime};
use crate::{
    contract_whale_monitor::{
        execution_process::ExecutionProcess, read_deadline::ReadDeadline,
        types::ContractWhaleSignal,
    },
    storage::{trader_context_repo as repo, sqlite::ResearchSession, SqliteStore},
};
use rusqlite::Connection;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

fn deferred_write(error: &anyhow::Error) -> bool {
    matches!(error.downcast_ref::<rusqlite::Error>(),Some(rusqlite::Error::SqliteFailure(e,_))
        if matches!(e.code,rusqlite::ErrorCode::DatabaseBusy|rusqlite::ErrorCode::DatabaseLocked|rusqlite::ErrorCode::OperationInterrupted))
        || matches!(error.to_string().as_str(),"context_write_budget_exceeded"|"display_budget_exceeded"|"research_capture_budget_exceeded"|"context_capacity_preflight_changed"|"context_capacity_preflight_budget")
}

// Diagnostics contain fixed categories and clocks only. Preserve a bounded
// sequence of failures across a later successful run; never expose raw errors.
const WORK_PHASES: [&str; 9] = ["cohort","price_copy","intake","archive_read","inputs","baseline","snapshot","archive_write","publish"];
const MAX_CASE_SOURCE_LINKS: usize = 4096;

fn member_keys<'a>(
    process: &ExecutionProcess,
    sources: &std::collections::BTreeMap<&str, (&'a ContractWhaleSignal, &'a str)>,
) -> Option<Vec<(&'a str, &'a str)>> {
    let ids = &process.process.source_event_ids;
    if ids.is_empty() || ids.len() > 2248 || !ids.contains(&process.process.latest_source_event_id) {
        return None;
    }
    let mut seen = std::collections::BTreeSet::new();
    ids.iter().map(|id| {
        if !seen.insert(id) { return None; }
        let (source, key) = *sources.get(id.as_str())?;
        if source.id.is_empty() || source.id.len() > 512 || key.len() != 64 { return None; }
        Some((source.id.as_str(), key))
    }).collect()
}
#[derive(Default)]
struct WorkHistory {
    last: Option<ContextWorkDiagnostic>,
    failures: std::collections::VecDeque<ContextWorkDiagnostic>,
}
#[derive(Default)]
struct LedgerDiagnosticState {
    failures:std::collections::BTreeMap<String,u64>,
    last:Option<ContextLedgerFailure>,
}
#[derive(Clone,Copy)]
enum LedgerPhase {
    WriterAdmission,WriterSetup,Initialize,AnchorStart,Anchor(repo::AnchorWritePhase),AnchorFinalize,DuePrepare,OutcomeWrite,
}
impl LedgerPhase {
    fn as_str(self)->&'static str {
        match self {
            Self::WriterAdmission=>"writer_admission",Self::WriterSetup=>"writer_setup",Self::Initialize=>"initialize",
            Self::AnchorStart=>"anchor_start",Self::Anchor(phase)=>phase.as_str(),Self::AnchorFinalize=>"anchor_finalize",
            Self::DuePrepare=>"due_prepare",Self::OutcomeWrite=>"outcome_write",
        }
    }
}
fn record_ledger_failure(w:&Worker,phase:LedgerPhase,code:&'static str) {
    w.ledger_failures.fetch_add(1,Ordering::Relaxed);
    let mut state=w.ledger_diagnostics.lock();
    let count=state.failures.entry(phase.as_str().into()).or_default();
    *count=count.saturating_add(1);
    state.last=Some(ContextLedgerFailure{phase:phase.as_str().into(),error_code:code.into(),at_ms:crate::normalizers::trade::now_ms()});
}
fn ledger_write_error<T>(result:&anyhow::Result<Option<T>>)->&'static str {
    match result {Err(error)=>work_error_code(error),Ok(None)=>"writer_busy",Ok(Some(_))=>"operation_failed"}
}
struct WorkTrace {
    phase: usize,
    mark: Instant,
    durations: [u64;9],
    intake_deferred: Option<&'static str>,
    archive_deferred: Option<&'static str>,
    capacity_preflight_ms: Option<u64>,
    capacity_preflight_reason: Option<repo::CapacityPreparationReason>,
}
impl WorkTrace {
    fn new(at: Instant) -> Self { Self{phase:0,mark:at,durations:[0;9],intake_deferred:None,archive_deferred:None,capacity_preflight_ms:None,capacity_preflight_reason:None} }
    fn enter(&mut self, next: usize) {
        self.durations[self.phase]=self.durations[self.phase].saturating_add(self.mark.elapsed().as_millis().min(u64::MAX as u128) as u64);
        self.mark=Instant::now();self.phase=next;
    }
    fn finish(mut self, cutoff:i64, completed:i64, work_ms:u64, end:Instant, source_ms:u64, queue_ms:u64, status:&'static str, error:Option<&'static str>, source_timing:Option<ContextSourceTiming>) -> ContextWorkDiagnostic {
        self.enter(self.phase);
        let mut stages=WORK_PHASES.into_iter().zip(self.durations).map(|(name,ms)|(name.to_owned(),ms)).collect::<std::collections::BTreeMap<_,_>>();
        if let Some(ms)=self.capacity_preflight_ms {stages.insert("capacity_preflight".into(),ms);}
        stages.insert("source".into(),source_ms);stages.insert("queue".into(),queue_ms);
        ContextWorkDiagnostic{cutoff_ms:cutoff,completed_at_ms:completed,total_work_ms:work_ms,remaining_budget_ms:end.saturating_duration_since(Instant::now()).as_millis().min(u64::MAX as u128) as u64,phase:WORK_PHASES[self.phase].into(),status:status.into(),error_code:error.map(str::to_owned),intake_deferred_code:self.intake_deferred.map(str::to_owned),archive_deferred_code:self.archive_deferred.map(str::to_owned),phase_durations_ms:stages,capacity_preflight_reason:self.capacity_preflight_reason.map(|r|r.as_str().to_owned()),source_timing}
    }
}
fn work_error_code(error:&anyhow::Error) -> &'static str {
    if let Some(rusqlite::Error::SqliteFailure(e,_))=error.downcast_ref::<rusqlite::Error>() {
        return match e.code {
            rusqlite::ErrorCode::DatabaseBusy|rusqlite::ErrorCode::DatabaseLocked=>"storage_busy",
            rusqlite::ErrorCode::OperationInterrupted=>"storage_interrupted",
            _=>"storage_unavailable",
        };
    }
    if error.downcast_ref::<rusqlite::Error>().is_some(){return "storage_unavailable";}
    if error.downcast_ref::<serde_json::Error>().is_some(){return "payload_invalid";}
    if let Some(e)=error.downcast_ref::<ContextBuildError>() {
        return match e {ContextBuildError::InvalidClock=>"clock_invalid",ContextBuildError::SourceMismatch=>"source_mismatch",ContextBuildError::ObservationLimit=>"observation_limit"};
    }
    match error.to_string().as_str() {
        "research_capture_budget_exceeded"=>"capture_budget",
        "context_capacity_preflight_changed"=>"capacity_preflight_changed",
        "context_capacity_preflight_budget"=>"capacity_preflight_budget",
        "display_budget_exceeded"|"context_input_budget_exceeded"|"context_write_budget_exceeded"=>"phase_budget",
        "context_queue_or_clock_expired"=>"clock_or_queue_expired",
        "context_source_cohort_mismatch"|"context_source_identity_conflict"=>"source_mismatch",
        "context_research_budget_exceeded"=>"hard_budget",
        "context_source_byte_limit"|"context_input_cohort_overflow"|"research_source_cohort_overflow"=>"observation_limit",
        _=>"operation_failed",
    }
}

/// Read current genuine observations even when their research copy could not
/// acquire the writer. Conflicting identities remain unusable, not last-wins.
fn merge_live_prices(mut archived: Vec<ClockedPrice>, copied: &[ClockedPrice], cutoff: i64) -> anyhow::Result<Vec<ClockedPrice>> {
    anyhow::ensure!(archived.len()<=100000&&copied.len()<=4096,"context_price_merge_limit");
    archived.extend(copied.iter().cloned());
    anyhow::ensure!(archived.iter().all(|p|p.source=="monitor_btc_composite_mid"&&p.valid_at(cutoff)),"context_price_merge_invalid");
    archived.sort_by_key(|p|(p.source_at_ms,p.received_at_ms));
    anyhow::ensure!(!archived.windows(2).any(|w|w[0].source_at_ms==w[1].source_at_ms&&w[0].price!=w[1].price),"context_price_merge_conflict");
    archived.dedup_by_key(|p|p.source_at_ms);
    anyhow::ensure!(archived.len()<=100000,"context_price_merge_limit");
    Ok(archived)
}
type ProducerJob=Box<dyn FnOnce(&mut Option<ResearchSession>)+Send>;
#[derive(Default)]
pub(super) struct Worker {
    producer_sender:parking_lot::Mutex<Option<std::sync::mpsc::SyncSender<ProducerJob>>>,
    session_retained:AtomicBool,
    producer_closing:AtomicBool,
    #[cfg(test)]
    producer_idle_ms:AtomicU64,
    price_observer:parking_lot::RwLock<Option<Arc<parking_lot::Mutex<super::venue_prices::PriceObserver>>>>,
    work_history: parking_lot::RwLock<WorkHistory>,
    busy: AtomicBool,
    ledger_busy: AtomicBool,
    ledger_idle_until: parking_lot::Mutex<Option<Instant>>,
    ledger_idle_skips: AtomicU64,
    ledger_queue: std::sync::Mutex<std::collections::VecDeque<ContextAnchor>>,
    ledger_reader: parking_lot::RwLock<Option<super::ReferenceReader>>,
    #[cfg(test)]
    after_ledger_anchor_handled: std::sync::Mutex<Option<Box<dyn FnOnce()+Send>>>,
    ledger_enqueued: AtomicU64,
    ledger_persisted: AtomicU64,
    ledger_overflow: AtomicU64,
    ledger_failures: AtomicU64,
    ledger_diagnostics:parking_lot::Mutex<LedgerDiagnosticState>,
    ledger_work_ms: AtomicU64,
    ledger_over_budget: AtomicU64,
    ledger_coverage_incomplete: AtomicBool,
    update_busy: AtomicBool,
    delivery_boot_ms: AtomicI64,
    update_applied: AtomicU64,
    update_unavailable: AtomicU64,
    update_unknown: AtomicU64,
    update_wall_ms: AtomicU64,
    update_client_builds: AtomicU64,
    update_idle: parking_lot::Mutex<Option<UpdateIdle>>,
    #[cfg(test)]
    after_empty_update_scan: std::sync::Mutex<Option<Box<dyn FnOnce()+Send>>>,

    skipped: AtomicU64,
    failures: AtomicU64,
    over_budget: AtomicU64,
    last_queue_ms: AtomicU64,
    last_work_ms: AtomicU64,
    last_cleanup: AtomicI64,
    write_skipped: AtomicU64,
    last_source_ms: AtomicU64,
    last_total_ms: AtomicU64,
    initialized: parking_lot::RwLock<Option<std::path::PathBuf>>,
    funding: parking_lot::RwLock<Vec<crate::aggregated_funding::model::FundingPoint>>,
    #[cfg(test)]
    capacity_read_hook: std::sync::Mutex<Option<Box<dyn FnOnce()+Send>>>,
    #[cfg(test)]
    archive_scan_observer: std::sync::Mutex<Option<Box<dyn FnOnce()+Send>>>,
    #[cfg(test)]
    capacity_scan_counter:std::sync::Mutex<Option<Arc<std::sync::atomic::AtomicUsize>>>,
    #[cfg(test)]
    force_legacy_archive:AtomicBool,
    #[cfg(test)]
    after_intake_commit:std::sync::Mutex<Option<Box<dyn FnOnce()+Send>>>,
    #[cfg(test)]
    before_context_read:std::sync::Mutex<Option<Box<dyn FnOnce()->anyhow::Result<()>+Send>>>,
    #[cfg(test)]
    during_write: std::sync::Mutex<
        Option<Box<dyn FnOnce(&rusqlite::Connection) -> anyhow::Result<()> + Send>>,
    >,
}
struct UpdateIdle {
    path: std::path::PathBuf,
    as_of_ms: i64,
    persisted_generation: u64,
    until: Instant,
}
struct Guard(Arc<Worker>);
impl Drop for Guard {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::Release)
    }
}
impl TraderContextRuntime {
    pub(crate) fn bind_price_observer(&self,observer:Arc<parking_lot::Mutex<super::venue_prices::PriceObserver>>) {
        *self.worker.price_observer.write()=Some(observer);
    }
    pub(crate) fn set_funding_observations(
        &self,
        observations: Vec<crate::aggregated_funding::model::FundingPoint>,
    ) {
        *self.worker.funding.write() = observations.into_iter().take(260).collect();
    }
    pub fn diagnostics(&self) -> ContextRuntimeMetrics {
        let w = &self.worker;
        let history=w.work_history.read();
        let ledger=w.ledger_diagnostics.lock();
        ContextRuntimeMetrics {
            storage_write_diagnostics: None,
            last_run:history.last.clone(),
            last_failure:history.failures.back().cloned(),
            recent_failures:history.failures.iter().cloned().collect(),
            ledger_busy: w.ledger_busy.load(Ordering::Acquire),
            ledger_enqueued: w.ledger_enqueued.load(Ordering::Relaxed),
            ledger_persisted: w.ledger_persisted.load(Ordering::Relaxed),
            ledger_overflow: w.ledger_overflow.load(Ordering::Relaxed),
            ledger_failures: w.ledger_failures.load(Ordering::Relaxed),
            ledger_phase_failures:ledger.failures.clone(),
            ledger_last_failure:ledger.last.clone(),
            ledger_work_ms: w.ledger_work_ms.load(Ordering::Relaxed),
            ledger_over_budget: w.ledger_over_budget.load(Ordering::Relaxed),
            ledger_coverage_incomplete: w.ledger_coverage_incomplete.load(Ordering::Relaxed),
            update_busy: w.update_busy.load(Ordering::Acquire),
            update_applied: w.update_applied.load(Ordering::Relaxed),
            update_unavailable: w.update_unavailable.load(Ordering::Relaxed),
            update_unknown: w.update_unknown.load(Ordering::Relaxed),
            update_wall_ms: w.update_wall_ms.load(Ordering::Relaxed),
            busy: w.busy.load(Ordering::Relaxed),
            skipped: w.skipped.load(Ordering::Relaxed),
            failures: w.failures.load(Ordering::Relaxed),
            over_budget: w.over_budget.load(Ordering::Relaxed),
            last_queue_ms: w.last_queue_ms.load(Ordering::Relaxed),
            last_work_ms: w.last_work_ms.load(Ordering::Relaxed),
            write_skipped: w.write_skipped.load(Ordering::Relaxed),
            source_stage_ms: w.last_source_ms.load(Ordering::Relaxed),
            last_total_ms: w.last_total_ms.load(Ordering::Relaxed),
            budget_ms: 1000,
        }
    }
    pub fn metrics(&self) -> serde_json::Value {
        let mut v = serde_json::to_value(self.diagnostics()).unwrap_or(serde_json::Value::Null);
        v["ledgerBusy"] = serde_json::json!(self.worker.ledger_busy.load(Ordering::Acquire));
        v["ledgerEnqueued"] =
            serde_json::json!(self.worker.ledger_enqueued.load(Ordering::Relaxed));
        v["ledgerPersisted"] =
            serde_json::json!(self.worker.ledger_persisted.load(Ordering::Relaxed));
        v["sessionRetained"] = serde_json::json!(self.worker.session_retained.load(Ordering::Acquire));
        v["ledgerOverflow"] =
            serde_json::json!(self.worker.ledger_overflow.load(Ordering::Relaxed));
        v["ledgerFailures"] =
            serde_json::json!(self.worker.ledger_failures.load(Ordering::Relaxed));
        v["ledgerWorkMs"] = serde_json::json!(self.worker.ledger_work_ms.load(Ordering::Relaxed));
        v["ledgerIdleSkips"] = serde_json::json!(self.worker.ledger_idle_skips.load(Ordering::Relaxed));
        v["updateClientBuilds"] = serde_json::json!(self.worker.update_client_builds.load(Ordering::Relaxed));
        v["ledgerCoverageIncomplete"] = serde_json::json!(self
            .worker
            .ledger_coverage_incomplete
            .load(Ordering::Relaxed));
        v
    }
    pub fn schedule(
        &self,
        store: SqliteStore,
        cutoff: i64,
        clock: i64,
        sources: Vec<ContractWhaleSignal>,
        processes: Vec<ExecutionProcess>,
    ) -> bool {
        self.schedule_inner(store, cutoff, clock, sources, processes, None)
    }
    #[allow(dead_code)] // Compatibility entry point for callers with aggregate timing only.
    pub(crate) fn schedule_after_source_read(
        &self,
        store: SqliteStore,
        cutoff: i64,
        clock: i64,
        sources: Vec<ContractWhaleSignal>,
        processes: Vec<ExecutionProcess>,
        source_end: Instant,
        source_ms: u64,
    ) -> bool {
        self.schedule_inner(
            store,
            cutoff,
            clock,
            sources,
            processes,
            Some((source_end, source_ms, None)),
        )
    }
    pub(crate) fn schedule_after_source_read_timed(
        &self,
        store: SqliteStore,
        cutoff: i64,
        clock: i64,
        sources: Vec<ContractWhaleSignal>,
        processes: Vec<ExecutionProcess>,
        source_end: Instant,
        timing: ContextSourceTiming,
    ) -> bool {
        self.schedule_inner(store, cutoff, clock, sources, processes,
            Some((source_end, timing.source_total, Some(timing))))
    }
    fn schedule_inner(
        &self,
        store: SqliteStore,
        cutoff: i64,
        clock: i64,
        sources: Vec<ContractWhaleSignal>,
        mut processes: Vec<ExecutionProcess>,
        source_budget: Option<(Instant, u64, Option<ContextSourceTiming>)>,
    ) -> bool {
        if self
            .worker
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            self.worker.skipped.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let runtime = self.clone();
        let queued = Instant::now();
        let source_ms = source_budget.map_or(0, |(_, ms, _)| ms);
        let source_timing = source_budget.and_then(|(_, _, timing)| timing);
        let end = source_budget.map_or(queued + Duration::from_secs(1), |(end, _, _)| {
            end.min(queued + Duration::from_secs(1))
        });
        let funding = runtime.worker.funding.read().clone();
        let guard=Guard(runtime.worker.clone());
        let job:ProducerJob=Box::new(move |session| {
            let _guard = guard;
            let began = Instant::now();
            let w = &runtime.worker;
            #[cfg(test)]
            let _capacity_scan_counter=w.capacity_scan_counter.lock().unwrap().take().map(repo::CapacityScanCounter::install);
            w.last_source_ms.store(source_ms, Ordering::Relaxed);
            w.last_queue_ms
                .store(queued.elapsed().as_millis() as u64, Ordering::Relaxed);
            let actual =
                || clock.saturating_add(queued.elapsed().as_millis().min(i64::MAX as u128) as i64);
            let mut trace=WorkTrace::new(began);
            // Only completed storage operations may remain parked while the
            // independent read connection fails. In-flight operations still
            // default-destroy through with_research_session_cache.
            let mut detached_read = false;
            let result = (|| -> anyhow::Result<TraderContextSnapshot> {
                anyhow::ensure!(
                    queued.elapsed() < Duration::from_secs(1)
                        && cutoff > 0
                        && clock >= cutoff
                        && clock < cutoff.saturating_add(15000),
                    "context_queue_or_clock_expired"
                );
                anyhow::ensure!(
                    sources.len() <= 2248 && processes.len() <= 4096,
                    "context_input_cohort_overflow"
                );
                let mut size = 0usize;
                let mut prepared_sources=Vec::with_capacity(sources.len());
                let mut by_id = std::collections::BTreeMap::new();
                for s in &sources {
                    anyhow::ensure!(s.ts>0&&s.ts<cutoff&&s.symbol=="BTC"&&s.market_type==crate::contract_whale_monitor::types::ContractWhaleMarketType::Perp,"context_source_cohort_mismatch");
                    size = size.saturating_add(serde_json::to_vec(s)?.len());
                    anyhow::ensure!(size <= 32 * 1024 * 1024, "context_source_byte_limit");
                    prepared_sources.push(repo::PreparedResearchSource::new(s));
                }
                for prepared in &prepared_sources {
                    let s=prepared.source();
                    let key=prepared.key();
                    if let Some((_, prior)) = by_id.get(s.id.as_str()) {
                        anyhow::ensure!(*prior == key, "context_source_identity_conflict");
                    } else {
                        by_id.insert(s.id.as_str(), (s, key));
                    }
                }
                processes.sort_by(|a, b| {
                    b.process
                        .last_observed_at_ms
                        .cmp(&a.process.last_observed_at_ms)
                        .then(a.process.process_id.cmp(&b.process.process_id))
                });
                processes.truncate(MAX_CASES);
                anyhow::ensure!(
                    processes.iter().try_fold(0usize, |total, p|
                        total.checked_add(p.process.source_event_ids.len()))
                        .is_some_and(|total| total <= MAX_CASE_SOURCE_LINKS),
                    "context_input_cohort_overflow"
                );
                // Complete exact member identities, not only the latest source.
                // A newly discovered middle window can otherwise change the
                // stage without changing the case/latest identity.
                let cohorts = processes.iter().map(|p| member_keys(p, &by_id)).collect::<Vec<_>>();
                trace.enter(1);
                let mut c = Connection::open_with_flags(
                    store.path(),
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                        | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
                )?;
                c.busy_timeout(Duration::from_millis(200))?;
                let deadline = ReadDeadline::new(&c, end);
                deadline.check()?;
                let tx = c.transaction()?;
                let copied = inputs::raw_price_copy(&tx, cutoff)?;
                tx.commit()?;
                deadline.check()?;
                let captured = actual();
                let first_price = inputs::nearest_price(&copied, captured, 5000);
                let price_observer=w.price_observer.read().clone();
                let price_work=price_observer.as_ref().and_then(|engine|engine.lock().work_if_active());
                let price_staged_at=crate::normalizers::trade::now_ms();
                let needs_init = runtime.worker.initialized.read().as_deref() != Some(store.path());
                let cleanup =
                    captured.saturating_sub(w.last_cleanup.load(Ordering::Relaxed)) >= 60000;
                let (intake,persistence_pending)=store.with_research_session_cache(session,end,|operation| {
                let mut committed_seed=None;
                let mut clean_no_write_seed=None;
                trace.enter(2);
                let intake_write = operation.with_preflight(|conn,gate| {
                    deadline.check()?;
                    let preflight_deadline=crate::contract_whale_monitor::read_deadline::OwnedConnectionDeadline::new(conn,end);
                    let read_began=Instant::now();
                    let prepared=gate.prepare(||{
                        conn.busy_timeout(Duration::from_millis(5))?;
                        conn.execute_batch("PRAGMA query_only=ON")?;
                        #[cfg(test)]
                        if let Some(hook)=w.capacity_read_hook.lock().unwrap().take(){hook();}
                        operation.prepare_capacity_observed(conn,preflight_deadline.end(),&mut trace.capacity_preflight_reason)
                    });
                    trace.capacity_preflight_ms=Some(read_began.elapsed().as_millis().min(u64::MAX as u128)as u64);
                    let read_check=preflight_deadline.check();
                    preflight_deadline.retire_for_reuse()?;
                    deadline.check()?;
                    read_check?;
                    let mut prepared=Some(prepared?);
                    let mut phase_deadline=None;
                    let wrote=gate.try_write(||{
                        let prepared=prepared.take().expect("write consumes prepared capacity once");
                        phase_deadline=Some(crate::contract_whale_monitor::read_deadline::OwnedConnectionDeadline::new(conn,end.min(Instant::now()+Duration::from_millis(100))));
                        let write_deadline=phase_deadline.as_ref().unwrap();
                        conn.execute_batch("PRAGMA query_only=OFF; PRAGMA synchronous=NORMAL; PRAGMA wal_autocheckpoint=4096; PRAGMA foreign_keys=ON")?;
                        write_deadline.check()?;
                        #[cfg(test)]
                        if let Some(hook)=w.during_write.lock().unwrap().take(){hook(conn)?;}
                        let prepared=if needs_init {prepared.initialize(write_deadline.end())?}else{prepared};
                        prepared.write_retained(write_deadline.end(),|tx|{
                            if cleanup {
                                repo::prune_observations(tx,captured)?;
                                let protected=price_observer.as_ref().and_then(|engine|engine.lock().retention_protection());
                                crate::storage::trader_context_venue_prices::prune(tx,captured,protected.as_ref().map(|(run,floor)|(run.as_str(),*floor)),write_deadline.end())?;
                            }
                            Ok(())
                        },|tx|{
                            repo::observe_prices(tx,&copied,cutoff,write_deadline.end())?;
                            repo::capture_prepared_research_sources(tx,&prepared_sources,captured,write_deadline.end())?;
                            if let (Some(engine),Some(work))=(&price_observer,&price_work) {
                                if engine.lock().is_run_active(work.run_id()) {
                                    crate::storage::trader_context_venue_prices::write_work(tx,work,price_staged_at,write_deadline.end())?;
                                }
                            }
                            for(p,members)in processes.iter().zip(&cohorts){
                                write_deadline.check()?;
                                let Some(members)=members else{continue};
                                for &(source,key)in members{
                                    write_deadline.check()?;
                                    repo::remember_source(tx,&p.process.process_id,source,key,captured,first_price.as_ref())?;
                                }
                            }
                            Ok(())
                        })
                    });
                    // The consuming gate has released its writer before any
                    // interrupt barrier can wait. Never retire on a Tokio worker.
                    #[cfg(test)]
                    if matches!(&wrote,Ok(Some(_))) {
                        if let Some(hook)=w.after_intake_commit.lock().unwrap().take(){hook();}
                    }
                    // COMMIT is an independent fact. Apply its memory-only
                    // witnesses before any later cancellation/budget failure.
                    if let Ok(Some((_,admitted)))=&wrote {
                        if *admitted {
                            if let (Some(engine),Some(work))=(&price_observer,&price_work) {
                                if !engine.lock().committed(work,crate::normalizers::trade::now_ms()) {
                                    trace.intake_deferred=Some("venue_price_state_deferred");
                                }
                            }
                        }
                        if needs_init {*w.initialized.write()=Some(store.path().to_path_buf());}
                        if cleanup {w.last_cleanup.store(captured,Ordering::Relaxed);}
                    }
                    if let Some(timer)=phase_deadline {timer.retire_for_reuse()?;}
                    deadline.check()?;
                    // Only precise WouldBlock leaves the prepared value intact:
                    // no write closure, transaction or admission ran. Reuse is
                    // optional; validation failure cannot alter this result.
                    if matches!(&wrote,Ok(None)) {
                        clean_no_write_seed=prepared.take().and_then(|p|p.into_session_seed().ok().flatten());
                    }
                    wrote
                });
                let (intake,persistence_pending) = match intake_write {
                    Ok(Some((prepared,intake))) => {committed_seed=prepared.into_session_seed()?;(intake,false)},
                    Ok(None) => {trace.intake_deferred=Some("writer_busy");w.write_skipped.fetch_add(1,Ordering::Relaxed);(false,true)},
                    Err(error) if deferred_write(&error) => {trace.intake_deferred=Some(work_error_code(&error));w.write_skipped.fetch_add(1,Ordering::Relaxed);(false,true)},
                    Err(error) => return Err(error),
                };
                let cache=committed_seed.map(crate::storage::sqlite::ResearchCacheReturn::Committed)
                    .or_else(||clean_no_write_seed.map(crate::storage::sqlite::ResearchCacheReturn::CleanNoWrite));
                Ok(((intake,persistence_pending),cache))
                })?;
                // All original seal/deadline/interrupt checks finished above.
                // A later read-C failure cannot undo that completed operation.
                detached_read = true;

                trace.enter(3);
                #[cfg(test)]
                if let Some(hook)=w.before_context_read.lock().unwrap().take(){hook()?;}
                deadline.check()?;
                let price_authority=price_observer.as_ref().and_then(|engine|engine.lock().read_authority(cutoff));
                let tx = c.transaction()?;
                let mut prices = merge_live_prices(repo::load_prices(&tx, cutoff)?, &copied, cutoff)?;
                let mut baseline = repo::load_baselines(&tx, cutoff)?;
                let mut frozen = Vec::new();
                let mut venue_price_cache=std::collections::HashMap::new();
                let mut unknown_member_cohort = false;
                trace.enter(4);
                for (p, members) in processes.iter().zip(&cohorts) {
                    deadline.check()?;
                    let Some(members) = members else { unknown_member_cohort = true; continue };
                    let Some(known) = repo::cohort_known_at(&tx, &p.process.process_id, members, cutoff, deadline.end())? else {
                        unknown_member_cohort = true;
                        continue;
                    };
                    let Some((source, key)) = by_id.get(p.process.latest_source_event_id.as_str())
                    else {
                        continue;
                    };
                    if let Some(mut i) =
                        inputs::make_input(&tx, p, key, cutoff, source.ts, deadline.end())?
                    {
                        i.source_known_at_ms = i.source_known_at_ms.max(known);
                        i.funding_observations = funding.clone();
                        inputs::attach_venue_price_paths(&tx,&mut i,price_authority.as_ref(),deadline.end(),&mut venue_price_cache)?;
                        if let Some(f) = &i.flow {
                            i.window_start_price = inputs::nearest_price(&prices, f.start_ms, 5000);
                            i.window_end_price = inputs::nearest_price(&prices, f.end_ms, 5000);
                        }
                        frozen.push(i);
                    }
                }
                // Every closed independent UTC window is eligible for baseline collection;
                // this is not a baseline selected from large-order detections.
                trace.enter(5);
                let mut new_baselines = Vec::new();
                if intake {
                    for width in [60000, 300000, 900000, 3600000] {
                        deadline.check()?;
                        let end = (cutoff - 5000).div_euclid(width) * width;
                        let start = end - width;
                        if start <= 0 {
                            continue;
                        }
                        let rows = inputs::flow_windows(&tx, start, end, cutoff)?;
                        if let (Some(flow), Some(a), Some(b)) = (
                            inputs::combined_perp(&rows, cutoff),
                            inputs::nearest_price(&prices, start, 5000),
                            inputs::nearest_price(&prices, end, 5000),
                        ) {
                            new_baselines.push(PressureBaseline {
                                flow,
                                start: a,
                                end: b,
                            });
                        }
                    }
                }
                tx.commit()?;
                deadline.check()?;
                trace.enter(6);
                let mut result =
                    TraderContextSnapshot::empty(DataState::Fresh, "no_observed_cases");
                result.as_of_ms = Some(cutoff);
                result.evidence_cutoff_ms = Some(cutoff);
                result.expires_at_ms = Some(cutoff.saturating_add(SNAPSHOT_MAX_AGE_MS));
                if unknown_member_cohort {
                    result.missing_reasons.push("source_cohort_not_yet_within_evidence_cutoff".into());
                }
                if !intake {
                    result
                        .missing_reasons
                        .push(if persistence_pending {"research_persistence_deferred_no_new_case_admission"} else {"research_intake_overflow_existing_monitor_unchanged"}.into());
                }
                // BEGIN is deferred: the view pins only on the first receipt
                // query. Never mix delivery versions within one publication.
                if !frozen.is_empty() {
                    repo::with_snapshot_read_view(&mut c, |receipt_view| {
                        for mut i in frozen {
                            deadline.check()?;
                            i.prices = std::mem::take(&mut prices);
                            i.baseline = std::mem::take(&mut baseline);
                            i.calculated_at_ms = actual();
                            let source = by_id.get(i.source_event_id.as_str()).map(|(source, _)| *source);
                            let mut s = build_snapshot_with_source(&i, source)?;
                            for reason in [super::explanation::PAYLOAD_OMISSION_REASON,super::explanation::SOURCE_REJECTION_REASON] {
                                if s.missing_reasons.iter().any(|r|r==reason) && !result.missing_reasons.iter().any(|r|r==reason) {
                                    result.missing_reasons.push(reason.into());
                                }
                            }
                            // The current source-rejection branch appends this marker
                            // last; remember it before receipt assembly adds parent reasons.
                            let source_rejected_in_case=s.cases.iter().any(|case|case.behavior_explanation.is_none()
                                && case.missing_reasons.last().is_some_and(|r|r==super::explanation::SOURCE_REJECTION_REASON));
                            prices = std::mem::take(&mut i.prices);
                            baseline = std::mem::take(&mut i.baseline);
                            for case in &mut s.cases {
                                deadline.check()?;
                                case.evaluation_summary =
                                    repo::evaluation_summary(receipt_view, &case.case_id, cutoff)?;
                                let (outcomes, malformed) =
                                    repo::receipt_outcomes(receipt_view, &case.case_id, cutoff)?;
                                case.receipt_outcomes = outcomes;
                                case.message_update = repo::message_update(
                                    receipt_view,
                                    &case.case_id,
                                    cutoff,
                                    case.current_price_validation == "invalidated"
                                        || matches!(
                                            case.behavior_stage.as_str(),
                                            "invalidated" | "reversed"
                                        ),
                                )?;
                                if malformed {
                                    case.evaluation_summary = None;
                                    case.missing_reasons
                                        .push("receipt_outcome_payload_unavailable".into());
                                }
                            }
                            // Receipt/timeline and all other parent fields are now final.
                            // Only optional new evidence may be shed at the old case cap.
                            for case in &mut s.cases {
                                if source_rejected_in_case && super::explanation::move_rejection_at_cap(case)
                                    && !result.missing_reasons.iter().any(|r|r==super::explanation::SOURCE_REJECTION_REASON) {
                                    result.missing_reasons.push(super::explanation::SOURCE_REJECTION_REASON.into());
                                }
                                if super::explanation::omit_oversized(case)
                                    && !result.missing_reasons.iter().any(|r|r==super::explanation::PAYLOAD_OMISSION_REASON) {
                                    result.missing_reasons.push(super::explanation::PAYLOAD_OMISSION_REASON.into());
                                }
                            }
                            result.cases.extend(s.cases);
                        }
                        Ok(())
                    })?;
                    deadline.check()?;
                }
                if !result.cases.is_empty() {
                    result.missing_reasons.retain(|r| r != "no_observed_cases");
                } else if !processes.is_empty() {
                    result
                        .missing_reasons
                        .push("first_observation_not_yet_within_evidence_cutoff".into());
                }
                if persistence_pending {
                    for case in &mut result.cases {case.missing_reasons.push("current_snapshot_archive_status_unconfirmed".into());}
                }
                if !persistence_pending && (!new_baselines.is_empty() || !result.cases.is_empty()) {
                    trace.enter(7);
                    #[cfg(test)]
                    let _scan_observer=w.archive_scan_observer.lock().unwrap().take().map(repo::CapacityScanObserver::install);
                    let observed = actual();
                    detached_read = false;
                    let deferred=store.with_research_session_cache(session,end,|operation| {
                    let mut completed_seed=None;
                    let wrote=operation.with_preflight(|conn,gate| {
                        deadline.check()?;
                        #[cfg(not(test))]
                        let legacy_prepared:Option<repo::ArchiveCapacity<'_>>=None;
                        #[cfg(test)]
                        let legacy_prepared=if w.force_legacy_archive.load(Ordering::Relaxed) {
                            // Explicit old/exact entry for its original writer
                            // availability and changed-epoch regressions only.
                            let timer=crate::contract_whale_monitor::read_deadline::OwnedConnectionDeadline::new(conn,end);
                            let legacy=gate.prepare(||{conn.execute_batch("PRAGMA query_only=ON")?;repo::ArchiveCapacity::prepare(conn,timer.end())});
                            let check=timer.check();timer.retire_for_reuse()?;deadline.check()?;check?;
                            Some(legacy?)
                        }else{None};
                        // A new operation must freshly validate the parked
                        // seed on this same owned connection. Never carry an
                        // IntakeCapacity across the independent read phase.
                        let prepared=if legacy_prepared.is_none() {
                            let timer=crate::contract_whale_monitor::read_deadline::OwnedConnectionDeadline::new(conn,end);
                            let prepared=gate.prepare(||{
                                conn.busy_timeout(Duration::from_millis(5))?;
                                conn.execute_batch("PRAGMA query_only=ON")?;
                                operation.prepare_capacity(conn,timer.end())
                            });
                            let check=timer.check();timer.retire_for_reuse()?;deadline.check()?;check?;
                            Some(prepared?)
                        }else{None};
                        let mut phase_deadline=None;
                        let wrote=gate.try_write(||{
                            phase_deadline=Some(crate::contract_whale_monitor::read_deadline::OwnedConnectionDeadline::new(conn,end.min(Instant::now()+Duration::from_millis(100))));
                            let write_deadline=phase_deadline.as_ref().unwrap();
                            conn.execute_batch("PRAGMA query_only=OFF; PRAGMA synchronous=NORMAL; PRAGMA wal_autocheckpoint=4096; PRAGMA foreign_keys=ON")?;
                            write_deadline.check()?;
                            if let Some(legacy)=legacy_prepared {
                                legacy.write(&new_baselines,&result.cases,cutoff,observed,write_deadline.end()).map(|_|None)
                            }else {
                                prepared.expect("archive operation owns its freshly prepared capacity").archive_for_session(&new_baselines,&result.cases,cutoff,observed,write_deadline.end())
                            }
                        });
                        if let Some(timer)=phase_deadline {timer.retire_for_reuse()?;}
                        deadline.check()?;
                        wrote
                    });
                    let deferred=match wrote {
                        Ok(Some(seed))=>{completed_seed=seed;false},
                        Ok(None)=>{trace.archive_deferred=Some("writer_busy");true},
                        Err(error) if deferred_write(&error)=>{trace.archive_deferred=Some(work_error_code(&error));true},
                        Err(error)=>return Err(error),
                    };
                    let cache=if deferred {None}else{completed_seed.map(crate::storage::sqlite::ResearchCacheReturn::Committed)};
                    Ok((deferred,cache))
                    })?;
                    if deferred {
                        w.write_skipped.fetch_add(1, Ordering::Relaxed);
                        result
                            .missing_reasons
                            .push("baseline_observation_write_skipped".into());
                        for case in &mut result.cases {case.missing_reasons.push("current_snapshot_archive_status_unconfirmed".into());}
                    }
                }
                deadline.check()?;
                let finished = actual();
                result.calculated_at_ms = Some(finished);
                result.published_at_ms = Some(finished);
                deadline.check()?;
                Ok(result)
            })();
            let (status,error)=if Instant::now() >= end {
                w.over_budget.fetch_add(1, Ordering::Relaxed);
                ("over_budget",Some(result.as_ref().err().map(work_error_code).unwrap_or("global_budget")))
            } else if let Ok(s) = result {
                trace.enter(8);
                if !runtime.publish(s, actual()) {
                    w.failures.fetch_add(1, Ordering::Relaxed);
                    ("publish_rejected",Some("publish_rejected"))
                } else {("published",None)}
            } else {
                w.failures.fetch_add(1, Ordering::Relaxed);
                ("failed",result.as_ref().err().map(work_error_code))
            };
            let completed_storage_read_failure=detached_read
                && matches!(status,"failed"|"over_budget")
                && (3..=6).contains(&trace.phase);
            if status!="published" && !completed_storage_read_failure {drop(session.take());}
            w.session_retained.store(session.is_some(),Ordering::Release);
            w.last_work_ms.store(began.elapsed().as_millis() as u64,Ordering::Relaxed);
            w.last_total_ms.store(source_ms.saturating_add(queued.elapsed().as_millis() as u64),Ordering::Relaxed);
            let run=trace.finish(cutoff,actual(),began.elapsed().as_millis().min(u64::MAX as u128) as u64,end,source_ms,w.last_queue_ms.load(Ordering::Relaxed),status,error,source_timing);
            let mut history=w.work_history.write();
            if status!="published" {
                if history.failures.len()==8{history.failures.pop_front();}
                history.failures.push_back(run.clone());
            }
            history.last=Some(run);
        });
        self.enqueue_producer(job)
    }
    fn enqueue_producer(&self,mut job:ProducerJob)->bool {
        use std::sync::mpsc::{sync_channel,TrySendError,RecvTimeoutError};
        let mut slot=self.worker.producer_sender.lock();
        if self.worker.producer_closing.load(Ordering::Acquire) {self.worker.skipped.fetch_add(1,Ordering::Relaxed);return false;}
        if let Some(sender)=slot.as_ref() {
            match sender.try_send(job) {
                Ok(())=>return true,
                Err(TrySendError::Full(_job))=>{self.worker.skipped.fetch_add(1,Ordering::Relaxed);return false},
                Err(TrySendError::Disconnected(returned))=>{job=returned;slot.take();},
            }
        }
        let(sender,receiver)=sync_channel::<ProducerJob>(1);
        sender.try_send(job).ok().expect("new bounded producer mailbox");
        *slot=Some(sender);
        let worker=Arc::downgrade(&self.worker);
        let idle=Duration::from_secs(30);
        #[cfg(test)]
        let idle=match self.worker.producer_idle_ms.load(Ordering::Relaxed){0=>idle,ms=>Duration::from_millis(ms)};
        tokio::task::spawn_blocking(move||{
            // No strong Worker/Runtime owner is held while idle: dropping the
            // last runtime closes the sender. All SQLite disposal stays here.
            let mut session:Option<ResearchSession>=None;
            let mut pending=None;
            let mut idle_deadline=Instant::now()+idle;
            loop {
                if let Some(current)=session.as_mut(){current.maintain_wal_retention();}
                let remaining=idle_deadline.saturating_duration_since(Instant::now());
                let wait=remaining.min(session.as_ref().map_or(Duration::MAX,ResearchSession::maintenance_wait));
                let received=match pending.take(){Some(job)=>Ok(job),None=>receiver.recv_timeout(wait)};
                match received {
                    Ok(job)=>{
                        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(||job(&mut session))).is_err() {
                            drop(session.take());
                            if let Some(w)=worker.upgrade(){w.session_retained.store(false,Ordering::Release);w.failures.fetch_add(1,Ordering::Relaxed);}
                        }
                        idle_deadline=Instant::now()+idle;
                    }
                    Err(RecvTimeoutError::Timeout)=>{
                        if Instant::now()<idle_deadline {continue;}
                        let Some(w)=worker.upgrade() else {break};
                        // Serialize the final queue check with enqueue. A job
                        // arriving at the timeout boundary must not be lost.
                        let mut sender=w.producer_sender.lock();
                        if let Ok(job)=receiver.try_recv(){pending=Some(job);drop(sender);continue;}
                        w.producer_closing.store(true,Ordering::Release);
                        sender.take();
                        drop(sender);
                        // Closing remains on this blocking thread. Enqueue
                        // skips while closing, rather than opening a second c.
                        drop(session.take());
                        w.session_retained.store(false,Ordering::Release);
                        w.producer_closing.store(false,Ordering::Release);
                        break;
                    }
                    Err(RecvTimeoutError::Disconnected)=>break,
                }
            }
            drop(session);
        });
        true
    }
    #[cfg(test)]
    pub(crate) async fn wait_idle(&self, timeout: Duration) -> bool {
        let end = tokio::time::Instant::now() + timeout;
        while (self.worker.busy.load(Ordering::Acquire)
            || self.worker.ledger_busy.load(Ordering::Acquire))
            && tokio::time::Instant::now() < end
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        !self.worker.busy.load(Ordering::Acquire)
            && !self.worker.ledger_busy.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod write_isolation_tests {
    use super::*;
    #[test]
    fn r45_actor_idle_exits_even_while_runtime_owner_survives() {
        let rt=TraderContextRuntime::default();
        rt.worker.producer_idle_ms.store(20,Ordering::Relaxed);
        let worker=rt.worker.clone();let producer=rt.clone();
        let(done_tx,done_rx)=std::sync::mpsc::channel();
        let thread=std::thread::spawn(move||{
            let executor=tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            executor.block_on(async move {
                let(tx,rx)=tokio::sync::oneshot::channel();
                assert!(producer.enqueue_producer(Box::new(move|_|{let _=tx.send(());})));rx.await.unwrap();
            });
            drop(executor);let _=done_tx.send(());
        });
        let result=done_rx.recv_timeout(Duration::from_secs(2));
        // On a regression, release sender ownership before joining so even
        // the negative case has bounded cleanup rather than hanging tests.
        if result.is_err(){worker.producer_sender.lock().take();}
        thread.join().unwrap();
        assert!(result.is_ok(),"idle actor held Tokio shutdown while runtime owner survived");
        assert!(rt.worker.producer_sender.lock().is_none());
        assert!(!rt.worker.producer_closing.load(Ordering::Acquire));
    }
    #[tokio::test]
    async fn r45_actor_queue_is_bounded_and_retains_fifo_after_panic() {
        let rt=TraderContextRuntime::default();rt.worker.producer_idle_ms.store(20,Ordering::Relaxed);
        let(tx,rx)=tokio::sync::oneshot::channel();let(release,wait)=std::sync::mpsc::channel();
        assert!(rt.enqueue_producer(Box::new(move|_|{let _=tx.send(());wait.recv_timeout(Duration::from_secs(2)).unwrap();panic!("intentional producer panic");})));
        rx.await.unwrap();
        let(finished,done)=tokio::sync::oneshot::channel();
        assert!(rt.enqueue_producer(Box::new(move|_|{let _=finished.send(2);}))); // one waiting slot
        let extra=Arc::new(AtomicBool::new(false));let ran=extra.clone();
        assert!(!rt.enqueue_producer(Box::new(move|_|{ran.store(true,Ordering::Relaxed);}))); // no unbounded tail
        release.send(()).unwrap();
        assert_eq!(tokio::time::timeout(Duration::from_secs(2),done).await.unwrap().unwrap(),2);
        assert!(!extra.load(Ordering::Relaxed));
        assert_eq!(rt.worker.failures.load(Ordering::Relaxed),1);
        assert_eq!(rt.worker.skipped.load(Ordering::Relaxed),1);
    }

    use rusqlite::OptionalExtension;
    #[tokio::test]
    async fn r31_capacity_read_preparation_does_not_hold_shared_writer() {
        let path=std::env::temp_dir().join(format!("r31-capacity-preflight-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        store.with_write_connection(|c|{repo::initialize(c)?;c.execute_batch("CREATE TABLE unrelated_capacity_probe(n INTEGER)")?;Ok(())}).unwrap();
        let rt=TraderContextRuntime::default();
        let(entered_tx,entered_rx)=tokio::sync::oneshot::channel();
        let(release_tx,release_rx)=std::sync::mpsc::channel();
        *rt.worker.capacity_read_hook.lock().unwrap()=Some(Box::new(move||{
            let _=entered_tx.send(());
            let _=release_rx.recv_timeout(Duration::from_secs(2));
        }));
        let now=1_800_000_030_000;
        assert!(rt.schedule(store.clone(),now,now,vec![],vec![]));
        tokio::time::timeout(Duration::from_secs(3),entered_rx).await.unwrap().unwrap();
        let probe_store=store.clone();
        let probe=tokio::task::spawn_blocking(move||probe_store.try_with_write_connection(|c|{
            c.execute("INSERT INTO unrelated_capacity_probe VALUES(1)",[])?;Ok(1)
        })).await.unwrap();
        let _=release_tx.send(());
        assert!(rt.wait_idle(Duration::from_secs(3)).await,"real producer must finish before fixture cleanup");
        drop(rt);drop(store);std::fs::remove_file(path).unwrap();
        assert_eq!(probe.unwrap(),Some(1),"capacity read preparation held the shared monitor writer lock");
    }
    #[tokio::test]
    async fn r35_real_archive_capacity_scan_leaves_shared_writer_available() {
        r35_archive_writer_probe(false).await;
    }
    #[tokio::test]
    async fn r35_real_archive_scan_allows_external_insert_then_defers_stale_preparation() {
        r35_archive_writer_probe(true).await;
    }
    #[tokio::test]
    async fn r40_real_producer_uses_one_capacity_preparation_for_intake_and_archive() {
        let(store,rt,now,sources,process,scans)=r35_archive_fixture();
        let path=store.path().to_path_buf();
        // R65 has two independently sealed operations. One scan requires an
        // actual native generation; absent proof must conservatively rescan.
        let keeper=rusqlite::Connection::open(&path).unwrap();
        keeper.execute("INSERT INTO r35_unrelated_probe VALUES(1)",[]).unwrap();
        let wal=std::fs::read(format!("{}-wal",path.display())).unwrap();
        assert!(wal.len()>=32);
        assert!(wal[..4]==[0x37,0x7f,0x06,0x82] || wal[..4]==[0x37,0x7f,0x06,0x83]);
        assert!(rt.schedule(store.clone(),now+5000,now+5000,sources,vec![process]));
        assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let snapshot=rt.snapshot(true,now+5001);
        assert_eq!(snapshot.as_of_ms,Some(now+5000));
        assert_eq!(snapshot.cases.len(),1);
        assert!(!snapshot.cases[0].missing_reasons.iter().any(|r|r=="current_snapshot_archive_status_unconfirmed"),"one scan must not mean archive was skipped");
        assert_eq!(store.with_connection(|c|Ok(c.query_row("SELECT COUNT(*) FROM contract_trader_context_current",[],|r|r.get::<_,i64>(0))?)).unwrap(),1,"real case archive must commit");
        assert_eq!(rt.diagnostics().last_run.as_ref().unwrap().status,"published");
        let writers=store.writer_diagnostics();
        assert_eq!(writers.opening,0);assert_eq!(writers.waiting,0);assert!(writers.active.is_none());
        let count=scans.load(Ordering::Relaxed);
        drop(keeper);drop(rt);drop(store);std::fs::remove_file(path).unwrap();
        assert_eq!(count,1,"same native-backed warm producer job repeated its exact namespace preparation");
    }
    #[cfg(all(target_os="linux",target_arch="x86_64"))]
    #[tokio::test]
    async fn r65_missing_native_generation_reprepares_archive_exactly() {
        let(store,rt,now,sources,process,scans)=r35_archive_fixture();
        let path=store.path().to_path_buf();
        let no_generation=std::fs::read(format!("{}-wal",path.display()))
            .map_or(true,|bytes|bytes.len()<32);
        assert!(no_generation,"the fallback fixture must start without native WAL authority");
        assert!(rt.schedule(store.clone(),now+5000,now+5000,sources,vec![process.clone()]));
        assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let snapshot=rt.snapshot(true,now+5001);
        assert_eq!(snapshot.as_of_ms,Some(now+5000));assert_eq!(snapshot.cases.len(),1);
        assert!(!snapshot.cases[0].missing_reasons.iter().any(|r|r=="current_snapshot_archive_status_unconfirmed"));
        let (cutoff,first):(i64,i64)=store.with_connection(|c|Ok((
            c.query_row("SELECT MAX(evidence_cutoff_ms) FROM contract_trader_context_current",[],|r|r.get(0))?,
            c.query_row("SELECT MIN(observed_at_ms) FROM contract_trader_context_first_observations WHERE case_id=?1",[&process.process.process_id],|r|r.get(0))?,
        ))).unwrap();
        assert_eq!(cutoff,now+5000);assert_eq!(first,now-5000);
        let count=scans.load(Ordering::Relaxed);
        drop(rt);drop(store);std::fs::remove_file(path).unwrap();
        assert_eq!(count,2,"a new operation without native authority must perform its own exact preparation");
    }
    #[cfg(target_os="linux")]
    #[tokio::test]
    async fn r45_stable_native_generation_reuses_exact_baseline_across_real_jobs() {
        use crate::toxicity::tof_alert_outcome as price_repo;
        let(store,rt,now,sources,process,scans)=r35_archive_fixture();
        let path=store.path().to_path_buf();
        // Keep a real valid generation available before the first preflight;
        // no transaction or writer lock remains held during either producer.
        let keeper=rusqlite::Connection::open(&path).unwrap();
        keeper.execute("INSERT INTO r35_unrelated_probe VALUES(1)",[]).unwrap();
        for ts in (now+1000..=now+10000).step_by(1000) {
            price_repo::observe_price(&keeper,&price_repo::PriceObservation{reference_source:price_repo::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:ts,received_at_ms:ts,price:100.4},ts).unwrap();
        }
        assert!(keeper.is_autocommit());
        let wal_path=format!("{}-wal",path.display());
        let header=std::fs::read(&wal_path).unwrap()[..32].to_vec();
        for offset in [5000,10000] {
            *rt.worker.capacity_scan_counter.lock().unwrap()=Some(scans.clone());
            assert!(rt.schedule(store.clone(),now+offset,now+offset,sources.clone(),vec![process.clone()]));
            assert!(rt.wait_idle(Duration::from_secs(3)).await);
            let snapshot=rt.snapshot(true,now+offset+1);
            assert_eq!(snapshot.as_of_ms,Some(now+offset));assert_eq!(snapshot.cases.len(),1);
            assert!(!snapshot.cases[0].missing_reasons.iter().any(|r|r=="current_snapshot_archive_status_unconfirmed"));
            assert_eq!(rt.diagnostics().last_run.as_ref().unwrap().status,"published");
            assert_eq!(&std::fs::read(&wal_path).unwrap()[..32],header.as_slice(),"fixture must preserve the real native WAL generation");
        }
        let cutoff=store.with_connection(|c|Ok(c.query_row("SELECT MAX(evidence_cutoff_ms) FROM contract_trader_context_current",[],|r|r.get::<_,i64>(0))?)).unwrap();
        let writers=store.writer_diagnostics();let count=scans.load(Ordering::Relaxed);
        assert_eq!(cutoff,now+10000,"the second real archive cannot be skipped to save its scan");
        assert_eq!(writers.opening,0);assert_eq!(writers.waiting,0);assert!(writers.active.is_none());
        drop(keeper);drop(rt);drop(store);std::fs::remove_file(path).unwrap();
        assert_eq!(count,1,"stable same-session generation repeated exact accounting across producer jobs");
    }
    #[cfg(all(target_os="linux",target_arch="x86_64"))]
    #[tokio::test]
    async fn r48_external_checkpoint_reuses_one_baseline_across_real_jobs() {
        use crate::toxicity::tof_alert_outcome as price_repo;
        let(store,rt,now,sources,process,scans)=r35_archive_fixture();
        let path=store.path().to_path_buf();
        // Keep a real valid generation available before the first preflight;
        // no transaction or writer lock remains held during either producer.
        let keeper=rusqlite::Connection::open(&path).unwrap();
        keeper.execute("INSERT INTO r35_unrelated_probe VALUES(1)",[]).unwrap();
        for ts in (now+1000..=now+10000).step_by(1000) {
            price_repo::observe_price(&keeper,&price_repo::PriceObservation{reference_source:price_repo::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:ts,received_at_ms:ts,price:100.4},ts).unwrap();
        }
        assert!(keeper.is_autocommit());
        let wal_path=format!("{}-wal",path.display());
        assert!(std::fs::metadata(&wal_path).unwrap().len()>32);
        for offset in [5000,10000] {
            *rt.worker.capacity_scan_counter.lock().unwrap()=Some(scans.clone());
            assert!(rt.schedule(store.clone(),now+offset,now+offset,sources.clone(),vec![process.clone()]));
            assert!(rt.wait_idle(Duration::from_secs(3)).await);
            let snapshot=rt.snapshot(true,now+offset+1);
            assert_eq!(snapshot.as_of_ms,Some(now+offset));assert_eq!(snapshot.cases.len(),1);
            assert!(!snapshot.cases[0].missing_reasons.iter().any(|r|r=="current_snapshot_archive_status_unconfirmed"));
            assert_eq!(rt.diagnostics().last_run.as_ref().unwrap().status,"published");
            keeper.execute_batch("PRAGMA wal_checkpoint(PASSIVE)").unwrap();
            keeper.execute("INSERT INTO r35_unrelated_probe VALUES(?1)",[offset]).unwrap();
        }
        let cutoff=store.with_connection(|c|Ok(c.query_row("SELECT MAX(evidence_cutoff_ms) FROM contract_trader_context_current",[],|r|r.get::<_,i64>(0))?)).unwrap();
        let writers=store.writer_diagnostics();let count=scans.load(Ordering::Relaxed);
        assert_eq!(cutoff,now+10000,"the second real archive cannot be skipped to save its scan");
        assert_eq!(writers.opening,0);assert_eq!(writers.waiting,0);assert!(writers.active.is_none());
        drop(keeper);drop(rt);drop(store);std::fs::remove_file(path).unwrap();
        assert_eq!(count,1,"unrelated commits plus normal checkpoints forced repeated exact scans");
    }
    #[cfg(all(target_os="linux",target_arch="x86_64"))]
    #[tokio::test]
    async fn r49_retained_large_allocation_reuses_baseline_across_real_jobs() {
        use crate::toxicity::tof_alert_outcome as price_repo;
        let(store,rt,now,sources,process,scans)=r35_archive_fixture();
        let path=store.path().to_path_buf();
        // Keep a real valid generation available before the first preflight;
        // no transaction or writer lock remains held during either producer.
        let keeper=rusqlite::Connection::open(&path).unwrap();
        keeper.execute("INSERT INTO r35_unrelated_probe VALUES(1)",[]).unwrap();
        for ts in (now+1000..=now+10000).step_by(1000) {
            price_repo::observe_price(&keeper,&price_repo::PriceObservation{reference_source:price_repo::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:ts,received_at_ms:ts,price:100.4},ts).unwrap();
        }
        keeper.execute_batch("PRAGMA wal_autocheckpoint=0;CREATE TABLE r49_retained_space(p);INSERT INTO r49_retained_space VALUES(zeroblob(35000000));PRAGMA wal_checkpoint(RESTART)").unwrap();
        keeper.execute("INSERT INTO r35_unrelated_probe VALUES(2)",[]).unwrap();
        assert!(std::fs::metadata(format!("{}-wal",path.display())).unwrap().len()>32*1024*1024);
        assert!(keeper.is_autocommit());
        let wal_path=format!("{}-wal",path.display());
        assert!(std::fs::metadata(&wal_path).unwrap().len()>32);
        for offset in [5000,10000] {
            *rt.worker.capacity_scan_counter.lock().unwrap()=Some(scans.clone());
            assert!(rt.schedule(store.clone(),now+offset,now+offset,sources.clone(),vec![process.clone()]));
            assert!(rt.wait_idle(Duration::from_secs(3)).await);
            let snapshot=rt.snapshot(true,now+offset+1);
            assert_eq!(snapshot.as_of_ms,Some(now+offset));assert_eq!(snapshot.cases.len(),1);
            assert!(!snapshot.cases[0].missing_reasons.iter().any(|r|r=="current_snapshot_archive_status_unconfirmed"));
            assert_eq!(rt.diagnostics().last_run.as_ref().unwrap().status,"published");
            keeper.execute_batch("PRAGMA wal_checkpoint(PASSIVE)").unwrap();
            keeper.execute("INSERT INTO r35_unrelated_probe VALUES(?1)",[offset]).unwrap();
        }
        let cutoff=store.with_connection(|c|Ok(c.query_row("SELECT MAX(evidence_cutoff_ms) FROM contract_trader_context_current",[],|r|r.get::<_,i64>(0))?)).unwrap();
        let writers=store.writer_diagnostics();let count=scans.load(Ordering::Relaxed);
        assert_eq!(cutoff,now+10000,"the second real archive cannot be skipped to save its scan");
        assert_eq!(writers.opening,0);assert_eq!(writers.waiting,0);assert!(writers.active.is_none());
        drop(keeper);drop(rt);drop(store);std::fs::remove_file(path).unwrap();
        assert_eq!(count,1,"unrelated commits plus normal checkpoints forced repeated exact scans");
    }
    #[cfg(all(target_os="linux",target_arch="x86_64"))]
    #[tokio::test]
    async fn r48_idle_actor_releases_auxiliary_snapshot_before_original_idle_exit() {
        let(store,rt,now,sources,process,scans)=r35_archive_fixture();
        let path=store.path().to_path_buf();
        let keeper=rusqlite::Connection::open(&path).unwrap();
        keeper.execute("INSERT INTO r35_unrelated_probe VALUES(1)",[]).unwrap();
        for ts in (now+1000..=now+10000).step_by(1000) {
            let repo=&crate::toxicity::tof_alert_outcome::PriceObservation {reference_source:crate::toxicity::tof_alert_outcome::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:ts,received_at_ms:ts,price:100.4};
            crate::toxicity::tof_alert_outcome::observe_price(&keeper,repo,ts).unwrap();
        }
        *rt.worker.capacity_scan_counter.lock().unwrap()=Some(scans.clone());
        assert!(rt.schedule(store.clone(),now+5000,now+5000,sources.clone(),vec![process.clone()]));
        assert!(rt.wait_idle(Duration::from_secs(3)).await);
        assert_eq!(store.writer_diagnostics().wal_retention.active,1);
        let first_seen=store.with_connection(|c|Ok(c.query_row("SELECT MIN(observed_at_ms) FROM contract_trader_context_first_observations",[],|r|r.get::<_,i64>(0))?)).unwrap();
        tokio::time::sleep(Duration::from_secs(16)).await;
        let retention=store.writer_diagnostics().wal_retention;
        assert_eq!(retention.active,0,"idle actor must not pin a WAL until its 30s session exit");
        assert_eq!(serde_json::to_value(retention.last_end_reason).unwrap(),serde_json::json!("age"));
        assert!(rt.worker.producer_sender.lock().is_some(),"auxiliary expiry must preserve original actor idle lifetime");
        assert_eq!(keeper.query_row("PRAGMA wal_checkpoint(TRUNCATE)",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        keeper.execute("INSERT INTO r35_unrelated_probe VALUES(2)",[]).unwrap();
        *rt.worker.capacity_scan_counter.lock().unwrap()=Some(scans.clone());
        assert!(rt.schedule(store.clone(),now+10000,now+10000,sources,vec![process]));
        assert!(rt.wait_idle(Duration::from_secs(3)).await);
        assert_eq!(rt.diagnostics().last_run.as_ref().unwrap().status,"published");
        assert_eq!(scans.load(Ordering::Relaxed),2,"new generation after expiry must perform a fresh exact scan");
        let (last_cutoff,still_first)=store.with_connection(|c|Ok((
            c.query_row("SELECT MAX(evidence_cutoff_ms) FROM contract_trader_context_current",[],|r|r.get::<_,i64>(0))?,
            c.query_row("SELECT MIN(observed_at_ms) FROM contract_trader_context_first_observations",[],|r|r.get::<_,i64>(0))?
        ))).unwrap();
        assert_eq!(last_cutoff,now+10000);assert_eq!(still_first,first_seen);
        drop(keeper);drop(rt);drop(store);std::fs::remove_file(path).unwrap();
    }
    #[cfg(all(target_os="linux",target_arch="x86_64"))]
    #[tokio::test]
    async fn r59_clean_busy_does_not_force_a_second_exact_capacity_scan_or_backdate_anchor(){
        use crate::contract_whale_monitor::execution_process::{build_execution_processes,ExecutionPricePoint};
        use crate::toxicity::tof_alert_outcome as price_repo;
        let(store,rt,now,mut sources,process,scans)=r35_archive_fixture();let path=store.path().to_path_buf();
        let keeper=rusqlite::Connection::open(&path).unwrap();keeper.execute_batch("PRAGMA wal_autocheckpoint=0;INSERT INTO r35_unrelated_probe VALUES(7)").unwrap();
        let first_at=now+5000;let second_at=now+10000;
        for at in [first_at,second_at]{price_repo::observe_price(&keeper,&price_repo::PriceObservation{reference_source:price_repo::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:at,received_at_ms:at,price:100.4},at).unwrap();}
        let new_source=r18_fixture::moderate("r59-new-source",first_at,true);let new_earlier=r18_fixture::moderate("r59-new-earlier",first_at-60000,true);
        let prices=(now-210000..=second_at).step_by(1000).map(|ts_ms|ExecutionPricePoint{ts_ms,price:if ts_ms<now-150000{100.0}else{100.4}}).collect::<Vec<_>>();
        let unseen=build_execution_processes(&[new_earlier.clone(),new_source.clone()],&prices,first_at).pop().unwrap();assert_ne!(unseen.process.process_id,process.process.process_id);let unseen_id=unseen.process.process_id.clone();
        sources.extend([new_earlier,new_source]);let processes=vec![process.clone(),unseen];
        let invoked=Arc::new(std::sync::atomic::AtomicUsize::new(0));let count=invoked.clone();*rt.worker.during_write.lock().unwrap()=Some(Box::new(move|_|{count.fetch_add(1,Ordering::Relaxed);Ok(())}));
        let(held_tx,held_rx)=tokio::sync::oneshot::channel();let(release_tx,release_rx)=std::sync::mpsc::channel();let blocker=store.clone();
        let blocking=tokio::task::spawn_blocking(move||blocker.with_write_connection(|_|{let _=held_tx.send(());release_rx.recv_timeout(Duration::from_secs(5)).unwrap();Ok(())}));held_rx.await.unwrap();
        assert!(rt.schedule(store.clone(),first_at,first_at,sources.clone(),processes.clone()));let first_idle=rt.wait_idle(Duration::from_secs(3)).await;
        release_tx.send(()).unwrap();blocking.await.unwrap().unwrap();assert!(first_idle);
        let first_runs=invoked.load(Ordering::Relaxed);let first_scans=scans.load(Ordering::Relaxed);let first=rt.snapshot(true,first_at+1);let first_diag=rt.diagnostics();
        let rows_before=store.with_connection(|c|Ok(c.query_row("SELECT COUNT(*)FROM contract_trader_context_first_observations WHERE case_id=?1",[&unseen_id],|r|r.get::<_,i64>(0))?)).unwrap();
        let first_json=serde_json::to_value(first_diag.last_run.as_ref().unwrap()).unwrap();
        assert_eq!(first_json.get("capacityPreflightReason").and_then(|v|v.as_str()),Some("no_seed"));
        let mut old_json=first_json.clone();old_json.as_object_mut().unwrap().remove("capacityPreflightReason");
        let old_diagnostic:ContextWorkDiagnostic=serde_json::from_value(old_json).unwrap();
        assert!(old_diagnostic.capacity_preflight_reason.is_none());
        assert_eq!(old_diagnostic.status,first_diag.last_run.as_ref().unwrap().status);
        assert_eq!(first_runs,0);assert_eq!(rows_before,0);assert!(first.missing_reasons.iter().any(|r|r=="research_persistence_deferred_no_new_case_admission"));assert_eq!(first_diag.last_run.as_ref().unwrap().intake_deferred_code.as_deref(),Some("writer_busy"));
        assert_eq!(rt.worker.last_cleanup.load(Ordering::Relaxed),now);
        *rt.worker.capacity_scan_counter.lock().unwrap()=Some(scans.clone());assert!(rt.schedule(store.clone(),second_at,second_at,sources,processes));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let total_scans=scans.load(Ordering::Relaxed);let second_diag=rt.diagnostics();
        let (new_first,old_first,archived):(i64,i64,i64)=store.with_connection(|c|Ok((c.query_row("SELECT MIN(observed_at_ms)FROM contract_trader_context_first_observations WHERE case_id=?1",[&unseen_id],|r|r.get(0))?,c.query_row("SELECT MIN(observed_at_ms)FROM contract_trader_context_first_observations WHERE case_id=?1",[&process.process.process_id],|r|r.get(0))?,c.query_row("SELECT MAX(evidence_cutoff_ms)FROM contract_trader_context_current",[],|r|r.get(0))?))).unwrap();
        let second_json=serde_json::to_value(second_diag.last_run.as_ref().unwrap()).unwrap();
        assert_eq!(second_json.get("capacityPreflightReason").and_then(|v|v.as_str()),Some("hit"));
        assert_eq!(invoked.load(Ordering::Relaxed),1);assert_eq!(second_diag.last_run.as_ref().unwrap().status,"published");assert!(new_first>=second_at);assert_eq!(old_first,now-5000);assert_eq!(archived,second_at);
        println!("R59_CLEAN_BUSY {}",serde_json::json!({"firstScans":first_scans,"totalScans":total_scans,"firstWriteRuns":first_runs,"firstNewAnchorRows":rows_before,"newFirstAt":new_first,"secondCutoff":second_at,"oldFirstAt":old_first}));
        drop(keeper);drop(rt);drop(store);std::fs::remove_file(path).unwrap();assert_eq!(first_scans,1);assert_eq!(total_scans,1,"clean no-write contention must not discard the validated same-handle baseline");
    }

    #[tokio::test]
    async fn r40_post_commit_deadline_does_not_erase_intake_witness_state() {
        let(store,rt,now,sources,process,_)=r35_archive_fixture();
        let path=store.path().to_path_buf();
        *rt.worker.initialized.write()=None;
        rt.worker.last_cleanup.store(0,Ordering::Relaxed);
        let committed=Arc::new(AtomicBool::new(false));let marker=committed.clone();
        *rt.worker.after_intake_commit.lock().unwrap()=Some(Box::new(move||{marker.store(true,Ordering::Relaxed);std::thread::sleep(Duration::from_millis(1100));}));
        assert!(rt.schedule(store.clone(),now+5000,now+5000,sources,vec![process]));
        assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let (capture,prices)=store.with_connection(|c|Ok((
            c.query_row("SELECT COUNT(*) FROM contract_trader_context_research_capture WHERE id=1",[],|r|r.get::<_,i64>(0))?,
            c.query_row("SELECT COUNT(*) FROM contract_trader_context_prices",[],|r|r.get::<_,i64>(0))?
        ))).unwrap();
        let initialized=rt.worker.initialized.read().clone();
        let cleanup=rt.worker.last_cleanup.load(Ordering::Relaxed);
        let published=rt.snapshot(true,now+7000).as_of_ms;
        let status=rt.diagnostics().last_run.as_ref().unwrap().status.clone();
        drop(rt);drop(store);std::fs::remove_file(&path).unwrap();
        assert!(committed.load(Ordering::Relaxed));
        assert_eq!(capture,1,"capture clock is inserted by the real intake body, not schema initialization");
        assert!(prices>0,"real intake price observations must commit before forced expiry");
        assert_eq!(initialized,Some(path),"later deadline must not erase successful initialization");
        assert!(cleanup>=now+5000,"later deadline must not erase committed cleanup");
        assert!(published.is_none(),"spent original budget must still reject publication");
        assert_eq!(status,"over_budget");
    }
    #[cfg(all(target_os="linux",target_arch="x86_64"))]
    #[tokio::test]
    async fn r59_write_closure_busy_even_without_changes_drops_seed(){
        use crate::contract_whale_monitor::execution_process::{build_execution_processes,ExecutionPricePoint};
        use crate::toxicity::tof_alert_outcome as price_repo;
        let(store,rt,now,mut sources,process,scans)=r35_archive_fixture();let path=store.path().to_path_buf();
        let keeper=rusqlite::Connection::open(&path).unwrap();keeper.execute_batch("PRAGMA wal_autocheckpoint=0;INSERT INTO r35_unrelated_probe VALUES(7)").unwrap();
        let first_at=now+5000;let second_at=now+10000;
        for at in [first_at,second_at]{price_repo::observe_price(&keeper,&price_repo::PriceObservation{reference_source:price_repo::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:at,received_at_ms:at,price:100.4},at).unwrap();}
        let new_source=r18_fixture::moderate("r59-new-source",first_at,true);let new_earlier=r18_fixture::moderate("r59-new-earlier",first_at-60000,true);
        let prices=(now-210000..=second_at).step_by(1000).map(|ts_ms|ExecutionPricePoint{ts_ms,price:if ts_ms<now-150000{100.0}else{100.4}}).collect::<Vec<_>>();
        let unseen=build_execution_processes(&[new_earlier.clone(),new_source.clone()],&prices,first_at).pop().unwrap();assert_ne!(unseen.process.process_id,process.process.process_id);let unseen_id=unseen.process.process_id.clone();
        sources.extend([new_earlier,new_source]);let processes=vec![process.clone(),unseen];
        let invoked=Arc::new(std::sync::atomic::AtomicUsize::new(0));let count=invoked.clone();
        *rt.worker.during_write.lock().unwrap()=Some(Box::new(move|_|{count.fetch_add(1,Ordering::Relaxed);Err(rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),None).into())}));
        assert!(rt.schedule(store.clone(),first_at,first_at,sources.clone(),processes.clone()));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let first_runs=invoked.load(Ordering::Relaxed);let first_scans=scans.load(Ordering::Relaxed);let first=rt.snapshot(true,first_at+1);let first_diag=rt.diagnostics();
        let rows_before=store.with_connection(|c|Ok(c.query_row("SELECT COUNT(*)FROM contract_trader_context_first_observations WHERE case_id=?1",[&unseen_id],|r|r.get::<_,i64>(0))?)).unwrap();
        assert_eq!(first_runs,1);assert_eq!(rows_before,0);assert!(first.missing_reasons.iter().any(|r|r=="research_persistence_deferred_no_new_case_admission"));assert_eq!(first_diag.last_run.as_ref().unwrap().intake_deferred_code.as_deref(),Some("storage_busy"));
        assert_eq!(rt.worker.last_cleanup.load(Ordering::Relaxed),now);
        let count=invoked.clone();*rt.worker.during_write.lock().unwrap()=Some(Box::new(move|_|{count.fetch_add(1,Ordering::Relaxed);Ok(())}));
        *rt.worker.capacity_scan_counter.lock().unwrap()=Some(scans.clone());assert!(rt.schedule(store.clone(),second_at,second_at,sources,processes));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let total_scans=scans.load(Ordering::Relaxed);let second_diag=rt.diagnostics();
        let (new_first,old_first,archived):(i64,i64,i64)=store.with_connection(|c|Ok((c.query_row("SELECT MIN(observed_at_ms)FROM contract_trader_context_first_observations WHERE case_id=?1",[&unseen_id],|r|r.get(0))?,c.query_row("SELECT MIN(observed_at_ms)FROM contract_trader_context_first_observations WHERE case_id=?1",[&process.process.process_id],|r|r.get(0))?,c.query_row("SELECT MAX(evidence_cutoff_ms)FROM contract_trader_context_current",[],|r|r.get(0))?))).unwrap();
        assert_eq!(invoked.load(Ordering::Relaxed),2);assert_eq!(second_diag.last_run.as_ref().unwrap().status,"published");assert!(new_first>=second_at);assert_eq!(old_first,now-5000);assert_eq!(archived,second_at);
        println!("R59_CLEAN_BUSY {}",serde_json::json!({"firstScans":first_scans,"totalScans":total_scans,"firstWriteRuns":first_runs,"firstNewAnchorRows":rows_before,"newFirstAt":new_first,"secondCutoff":second_at,"oldFirstAt":old_first}));
        drop(keeper);drop(rt);drop(store);std::fs::remove_file(path).unwrap();assert_eq!(first_scans,1);assert_eq!(total_scans,2,"an entered write closure must discard the baseline even with zero SQL changes");
    }

    #[cfg(all(target_os="linux",target_arch="x86_64"))]
    async fn r65_committed_intake_read_failure_probe(expire:bool) {
        use crate::toxicity::tof_alert_outcome as price_repo;
        let(store,rt,now,sources,process,scans)=r35_archive_fixture();
        let path=store.path().to_path_buf();
        let keeper=rusqlite::Connection::open(&path).unwrap();
        keeper.execute_batch("PRAGMA wal_autocheckpoint=0;INSERT INTO r35_unrelated_probe VALUES(7)").unwrap();
        let first_at=now+5000;let second_at=now+10000;
        for at in [first_at,second_at] {
            price_repo::observe_price(&keeper,&price_repo::PriceObservation {
                reference_source:price_repo::COMPOSITE_REFERENCE_SOURCE.into(),
                source_ts_ms:at,received_at_ms:at,price:100.4,
            },at).unwrap();
        }
        *rt.worker.before_context_read.lock().unwrap()=Some(Box::new(move|| {
            if expire {std::thread::sleep(Duration::from_millis(1100));Ok(())}
            else {anyhow::bail!("fixture_independent_read_failure")}
        }));
        assert!(rt.schedule(store.clone(),first_at,first_at,sources.clone(),vec![process.clone()]));
        assert!(rt.wait_idle(Duration::from_secs(4)).await);
        let first_scans=scans.load(Ordering::Relaxed);
        let failed=rt.diagnostics().last_run.unwrap();
        assert_eq!(failed.status,if expire {"over_budget"}else{"failed"});
        assert_ne!(rt.snapshot(true,first_at+1101).as_of_ms,Some(first_at),"a failed read cannot publish");
        let committed_price:i64=keeper.query_row("SELECT MAX(source_at_ms) FROM contract_trader_context_prices",[],|r|r.get(0)).unwrap();
        assert_eq!(committed_price,first_at,"intake committed independently before the forced read failure");
        *rt.worker.capacity_scan_counter.lock().unwrap()=Some(scans.clone());
        assert!(rt.schedule(store.clone(),second_at,second_at,sources,vec![process.clone()]));
        assert!(rt.wait_idle(Duration::from_secs(4)).await);
        let second=rt.diagnostics().last_run.unwrap();
        let total_scans=scans.load(Ordering::Relaxed);
        let first:i64=keeper.query_row("SELECT MIN(observed_at_ms) FROM contract_trader_context_first_observations WHERE case_id=?1",[&process.process.process_id],|r|r.get(0)).unwrap();
        assert_eq!(second.status,"published");assert_eq!(first,now-5000);
        println!("R65_COMMITTED_READ_FAILURE {}",serde_json::json!({"expiredRead":expire,"firstStatus":failed.status,"firstScans":first_scans,"totalScans":total_scans,"secondReason":second.capacity_preflight_reason,"oldFirstAt":first,"committedPriceAt":committed_price}));
        drop(keeper);drop(rt);drop(store);std::fs::remove_file(path).unwrap();
        assert_eq!(first_scans,1);
        assert_eq!(total_scans,1,"a later independent read failure must not discard a completed intake cache operation");
    }
    #[cfg(all(target_os="linux",target_arch="x86_64"))]
    #[tokio::test]
    async fn r65_committed_intake_read_failure_keeps_completed_seed() {
        r65_committed_intake_read_failure_probe(false).await;
    }
    #[cfg(all(target_os="linux",target_arch="x86_64"))]
    #[tokio::test]
    async fn r65_committed_intake_expired_read_keeps_completed_seed() {
        r65_committed_intake_read_failure_probe(true).await;
    }

    fn r35_archive_fixture()->(SqliteStore,TraderContextRuntime,i64,Vec<ContractWhaleSignal>,ExecutionProcess,Arc<std::sync::atomic::AtomicUsize>) {
        use crate::contract_whale_monitor::execution_process::{build_execution_processes,ExecutionPricePoint};
        use crate::toxicity::tof_alert_outcome as price_repo;
        let path=std::env::temp_dir().join(format!("r35-archive-preflight-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        let now=r18_fixture::NOW;let end=now-30000;
        let sources=vec![r18_fixture::moderate("a",end-60000,true),r18_fixture::moderate("b",end,true)];
        let prices=(end-180000..=now).step_by(1000).map(|ts_ms|ExecutionPricePoint{ts_ms,price:if ts_ms<end-120000{100.0}else{100.4}}).collect::<Vec<_>>();
        let process=build_execution_processes(&sources,&prices,now).pop().unwrap();
        store.with_write_connection(|c|{
            repo::initialize(c)?;price_repo::initialize(c)?;
            c.execute_batch("CREATE TABLE r35_unrelated_probe(n INTEGER)")?;
            for p in &prices{price_repo::observe_price(c,&price_repo::PriceObservation{reference_source:price_repo::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:p.ts_ms,received_at_ms:p.ts_ms,price:p.price},now)?;}
            for source in &sources {let prepared=repo::PreparedResearchSource::new(source);repo::remember_source(c,&process.process.process_id,&source.id,prepared.key(),now-5000,None)?;}
            Ok(())
        }).unwrap();
        let rt=TraderContextRuntime::default();
        let scans=Arc::new(std::sync::atomic::AtomicUsize::new(0));
        *rt.worker.capacity_scan_counter.lock().unwrap()=Some(scans.clone());
        *rt.worker.initialized.write()=Some(store.path().to_path_buf());
        rt.worker.last_cleanup.store(now,Ordering::Relaxed);
        (store,rt,now,sources,process,scans)
    }
    #[tokio::test]
    async fn p11_real_frozen_source_reaches_snapshot_without_changing_parent() {
        let (store, rt, now, sources, process, _) = r35_archive_fixture();
        let path=store.path().to_path_buf();
        assert!(rt.schedule(store.clone(),now+5000,now+5000,sources,vec![process]));
        assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let snapshot=rt.snapshot(true,now+5001);
        assert_eq!(snapshot.cases.len(),1,"{}",rt.metrics());
        let value=serde_json::to_value(&snapshot.cases[0]).unwrap();
        assert_eq!(value["behaviorExplanation"]["schemaVersion"],"cwm_behavior_explanation_v1");
        assert_eq!(value["behaviorExplanation"]["sourceEventId"],"b");
        assert_eq!(value["behaviorExplanation"]["evidenceScope"],"latest_frozen_source_window");
        assert_eq!(snapshot.rule_version,VERSION);
        drop(rt);drop(store);std::fs::remove_file(path).unwrap();
    }
    #[tokio::test]
    async fn p11_unproven_optional_source_does_not_drop_other_producer_cases() {
        use crate::contract_whale_monitor::execution_process::{build_execution_processes,ExecutionPricePoint};
        let (store,rt,now,mut sources,process,_)=r35_archive_fixture();
        let path=store.path().to_path_buf();let end=now-30000;
        let legacy_sources=vec![r18_fixture::moderate("legacy-a",end-120000,true),r18_fixture::moderate("legacy-b",end-60000,true)];
        let prices=(end-180000..=now).step_by(1000).map(|ts_ms|ExecutionPricePoint{ts_ms,price:if ts_ms<end-120000{100.0}else{99.6}}).collect::<Vec<_>>();
        let mut legacy=build_execution_processes(&legacy_sources,&prices,now).pop().unwrap();
        // Existing input validation accepts a legacy partial window projection.
        // New explanation proof must fail closed without destroying its parent.
        legacy.process.windows.clear();let legacy_id=legacy.process.process_id.clone();
        assert_ne!(legacy_id,process.process.process_id,"independent fixture process anchors");
        store.with_write_connection(|c|{
            for source in &legacy_sources {let prepared=repo::PreparedResearchSource::new(source);repo::remember_source(c,&legacy_id,&source.id,prepared.key(),now-5000,None)?;}Ok(())
        }).unwrap();sources.extend(legacy_sources);
        assert!(rt.schedule(store.clone(),now+5000,now+5000,sources,vec![process,legacy]));
        assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let snapshot=rt.snapshot(true,now+5001);
        assert_eq!(rt.metrics()["lastRun"]["status"],"published");assert_eq!(snapshot.cases.len(),2);
        let missing=snapshot.cases.iter().find(|c|c.case_id==legacy_id).unwrap();
        assert!(missing.behavior_explanation.is_none());
        assert!(missing.missing_reasons.iter().any(|r|r=="behavior_source_rejected_identity_or_knowledge"));
        assert!(snapshot.cases.iter().find(|c|c.case_id!=legacy_id).unwrap().behavior_explanation.is_some());
        drop(rt);drop(store);std::fs::remove_file(path).unwrap();
    }
    #[tokio::test]
    async fn p11_confirmation_timing_uses_actual_archive_without_backfilling_old_snapshot() {
        use crate::contract_whale_monitor::execution_process::{build_execution_processes,ExecutionPricePoint};
        use crate::toxicity::tof_alert_outcome as price_repo;
        let path=std::env::temp_dir().join(format!("p11-real-timing-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        let now=r18_fixture::NOW;let end=now-30000;
        let sources=vec![r18_fixture::moderate("a",end-60000,true),r18_fixture::moderate("b",end,true)];
        let prices=(end-180000..=now+10000).step_by(1000).map(|ts_ms|ExecutionPricePoint{ts_ms,
            price:if ts_ms<end-120000 {100.0}else if ts_ms<=now{100.4}else{100.5}}).collect::<Vec<_>>();
        let original=prices.iter().filter(|p|p.ts_ms<=now).cloned().collect::<Vec<_>>();
        let process=build_execution_processes(&sources,&original,now).pop().unwrap();
        store.with_write_connection(|c|{
            repo::initialize(c)?;price_repo::initialize(c)?;
            for p in &prices {price_repo::observe_price(c,&price_repo::PriceObservation{reference_source:price_repo::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:p.ts_ms,received_at_ms:p.ts_ms,price:p.price},p.ts_ms)?;}Ok(())
        }).unwrap();
        let rt=TraderContextRuntime::default();
        assert!(rt.schedule(store.clone(),now,now,sources.clone(),vec![process.clone()]));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        assert!(rt.schedule(store.clone(),now+5000,now+5000,sources.clone(),vec![process.clone()]));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let first=rt.snapshot(true,now+5001);assert_eq!(first.cases.len(),1,"{}",rt.metrics());
        assert!(first.cases[0].behavior_explanation.as_ref().unwrap().timing.confirmation_delay_ms.is_none());
        let (actual_confirmation_at,archived)=store.with_connection(|c|Ok(c.query_row("SELECT observed_at_ms,payload_json FROM contract_trader_context_snapshots WHERE case_id=?1 ORDER BY observed_at_ms LIMIT 1",[&process.process.process_id],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?)))?)).unwrap();
        assert!((now+5000..now+7000).contains(&actual_confirmation_at));
        assert!(rt.schedule(store.clone(),now+7000,now+7000,sources,vec![process.clone()]));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let next=rt.snapshot(true,now+7001);assert_eq!(next.cases.len(),1,"{}",rt.metrics());let case=&next.cases[0];
        assert_eq!(case.behavior_confirmed_at_ms,Some(actual_confirmation_at));
        let t=&case.behavior_explanation.as_ref().unwrap().timing;
        assert_eq!(t.confirmation_delay_ms,Some(actual_confirmation_at-case.first_seen_at_ms));
        assert!((t.price_change_usd.unwrap()-0.1).abs()<1e-8);
        assert!((t.price_change_bps.unwrap()-(100.5/100.4-1.0)*10000.0).abs()<1e-8);
        let old=store.with_connection(|c|Ok(c.query_row("SELECT payload_json FROM contract_trader_context_snapshots WHERE case_id=?1 AND observed_at_ms=?2",rusqlite::params![process.process.process_id,actual_confirmation_at],|r|r.get::<_,String>(0))?)).unwrap();
        assert_eq!(archived,old,"later confirmation cannot backfill an older snapshot");
        drop(rt);drop(store);std::fs::remove_file(path).unwrap();
    }
    async fn r35_archive_writer_probe(insert:bool)->usize {
        let(store,rt,now,sources,process,scans)=r35_archive_fixture();
        rt.worker.force_legacy_archive.store(true,Ordering::Relaxed);
        let path=store.path().to_path_buf();
        let probe_store=store.clone();let(observed_tx,observed_rx)=tokio::sync::oneshot::channel();
        *rt.worker.archive_scan_observer.lock().unwrap()=Some(Box::new(move||{
            let acquired=probe_store.try_with_write_connection(|c|{
                if insert {c.execute("INSERT INTO r35_unrelated_probe VALUES(1)",[])?;}
                Ok(())
            }).unwrap().is_some();
            let _=observed_tx.send(acquired);
        }));
        assert!(rt.schedule(store.clone(),now+5000,now+5000,sources,vec![process]));
        let reached=tokio::time::timeout(Duration::from_secs(3),observed_rx).await;
        assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let diagnostics=rt.diagnostics();
        let snapshot=rt.snapshot(true,now+5001);
        assert_eq!(snapshot.as_of_ms,Some(now+5000));
        assert_eq!(snapshot.cases.len(),1);
        if insert {
            assert_eq!(store.with_connection(|c|Ok(c.query_row("SELECT COUNT(*) FROM r35_unrelated_probe",[],|r|r.get::<_,i64>(0))?)).unwrap(),1);
            assert!(snapshot.cases[0].missing_reasons.iter().any(|r|r=="current_snapshot_archive_status_unconfirmed"));
        }
        drop(rt);drop(store);std::fs::remove_file(path).unwrap();
        let acquired=reached.expect("actual archive scan was never reached").expect("actual scan observer was dropped");
        assert!(acquired,"actual archive exact capacity scan held the shared writer: {diagnostics:?}");
        scans.load(Ordering::Relaxed)
    }
    mod r18_fixture {
        use crate::contract_whale_monitor::types::ContractWhaleSignal;
        pub const NOW: i64 = 1_800_000_030_000;
        pub fn moderate(id: &str, end: i64, buy: bool) -> ContractWhaleSignal {
            assert!(buy);
            let mut value:serde_json::Value=serde_json::from_str(r#"{
                "id":"fixture","ts":1,"symbol":"BTC","windowSec":60,
                "signalType":"aggressive_buy","direction":"buy","severity":"medium","score":50,
                "totalVolumeBtc":100.0,"netVolumeBtc":20.0,"totalNotionalUsd":10000.0,"dominance":0.2,"orderPriceUsd":100.0,
                "priceMovePct":0.15,"priceResponseType":"no_clear_response","flowDirection":"balanced",
                "dynamicThresholds":{"followPct":0.05,"noFollowPct":0.02},"mainExchange":"binance","activeContractSources":["binance"],"exchanges":[],
                "dataQuality":95,"discordEligible":false,"discordSent":false,"discordReason":"candidate","finalResult":"candidate",
                "readOnly":true,"analysisOnly":true,"executionEnabled":false,
                "spotConfirmation":{"status":"confirmed","confirmationType":"confirms_contract_direction","direction":"buy","score":80,"latestSignalAt":1},
                "sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":60,"observedBins":6,"expectedBins":6,"baselineBins":120,"coverage":1.0,
                "alignedBinFraction":1.0,"netParticipation":0.2,"anomalyPercentile":99.0,"admissionReason":"concentrated_directional_flow","status":"candidate","attribution":"persistent_buy_pressure_unattributed"}
            }"#).unwrap();
            value["id"]=id.into();value["ts"]=(end-1).into();value["spotConfirmation"]["latestSignalAt"]=(end-1).into();
            serde_json::from_value(value).unwrap()
        }
    }
    #[test]
    fn r22_member_mapping_is_complete_unique_and_contains_the_latest() {
        use crate::contract_whale_monitor::execution_process::{build_execution_processes,ExecutionPricePoint};
        let now=r18_fixture::NOW;let end=now-30000;
        let sources=vec![r18_fixture::moderate("a",end-60000,true),r18_fixture::moderate("b",end,true)];
        let prices=(end-180000..=now).step_by(1000).map(|ts_ms|ExecutionPricePoint{ts_ms,price:if ts_ms<end-120000{100.0}else{100.4}}).collect::<Vec<_>>();
        let process=build_execution_processes(&sources,&prices,now).pop().unwrap();
        let prepared=sources.iter().map(repo::PreparedResearchSource::new).collect::<Vec<_>>();
        let map=prepared.iter().map(|p|(p.source().id.as_str(),(p.source(),p.key()))).collect();
        let expected=member_keys(&process,&map).unwrap();assert_eq!(expected.len(),2);
        let mut reordered=process.clone();reordered.process.source_event_ids.reverse();
        let mut reversed=member_keys(&reordered,&map).unwrap();reversed.reverse();assert_eq!(reversed,expected);
        for ids in [vec![],vec!["a".into()],vec!["b".into(),"b".into()],vec!["missing".into(),"b".into()],vec!["b".into();2249]] {
            let mut invalid=process.clone();invalid.process.source_event_ids=ids;
            assert!(member_keys(&invalid,&map).is_none());
        }
    }
    #[tokio::test]
    async fn r22_preboot_members_admit_without_research_capture_and_total_work_is_bounded() {
        use crate::contract_whale_monitor::execution_process::{build_execution_processes,ExecutionPricePoint};
        use crate::toxicity::tof_alert_outcome as price_repo;
        let path=std::env::temp_dir().join(format!("r22-preboot-members-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        let now=r18_fixture::NOW;let end=now-30000;
        let sources=vec![r18_fixture::moderate("a",end-60000,true),r18_fixture::moderate("b",end,true)];
        let prices=(end-180000..=now).step_by(1000).map(|ts_ms|ExecutionPricePoint{ts_ms,price:if ts_ms<end-120000{100.0}else{100.4}}).collect::<Vec<_>>();
        let process=build_execution_processes(&sources,&prices,now).pop().unwrap();
        store.with_write_connection(|c|{price_repo::initialize(c)?;for p in &prices{price_repo::observe_price(c,&price_repo::PriceObservation{reference_source:price_repo::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:p.ts_ms,received_at_ms:p.ts_ms,price:p.price},p.ts_ms)?;}Ok(())}).unwrap();
        let rt=TraderContextRuntime::default();
        for at in [now,now+5000] {
            assert!(rt.schedule(store.clone(),at,at,sources.clone(),vec![process.clone()]));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        }
        let before=rt.snapshot(true,now+5001);assert_eq!(before.cases.len(),1);
        store.with_connection(|c|{
            let start:i64=c.query_row("SELECT start_ms FROM contract_trader_context_research_capture WHERE id=1",[],|r|r.get(0))?;
            assert!(sources.iter().all(|s|s.ts<start));
            assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_research_sources",[],|r|r.get::<_,i64>(0))?,0);
            let (count,known):(i64,i64)=c.query_row("SELECT COUNT(*),MAX(observed_at_ms) FROM contract_trader_context_first_observations WHERE case_id=?1",[&process.process.process_id],|r|Ok((r.get(0)?,r.get(1)?)))?;
            assert_eq!(count,2);assert_eq!(before.cases[0].source_known_at_ms,known);
            Ok(())
        }).unwrap();
        let mut oversized=process;oversized.process.source_event_ids=vec!["b".into();2248];
        assert!(rt.schedule(store.clone(),now+10000,now+10000,sources,vec![oversized.clone(),oversized]));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let diagnostic=serde_json::to_value(rt.diagnostics()).unwrap();
        assert_eq!(diagnostic["lastRun"]["status"],"failed");assert_eq!(diagnostic["lastRun"]["phase"],"cohort");
        assert_eq!(rt.snapshot(true,now+10001).as_of_ms,before.as_of_ms,"over-limit input cannot renew the preceding snapshot");
        drop(store);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn r18_real_capture_deadline_is_deferred_but_invalid_capture_is_not() {
        let c=Connection::open_in_memory().unwrap();repo::initialize(&c).unwrap();
        repo::capture_research_sources(&c,&[],r18_fixture::NOW-10000,Instant::now()+Duration::from_secs(1)).unwrap();
        let source=r18_fixture::moderate("deadline",r18_fixture::NOW,true);
        let e=repo::capture_research_sources(&c,&[source],r18_fixture::NOW,Instant::now()-Duration::from_millis(1)).unwrap_err();
        assert_eq!(e.to_string(),"research_capture_budget_exceeded");
        assert!(deferred_write(&e),"a genuine local capture deadline must not reject the whole display");
        assert!(!deferred_write(&anyhow::anyhow!("research_source_cohort_overflow")));
        assert!(!deferred_write(&anyhow::anyhow!("context_source_identity_conflict")));
        assert!(!deferred_write(&anyhow::anyhow!("context_research_budget_exceeded")));
    }
    #[tokio::test]
    async fn r18_failure_diagnostics_are_phase_specific_and_never_echo_source_identity() {
        let path=std::env::temp_dir().join(format!("context-diagnostic-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        let rt=TraderContextRuntime::default();let now=r18_fixture::NOW;
        let mut source=r18_fixture::moderate("secret-like-untrusted-identity",now-1000,true);source.symbol="ETH".into();
        assert!(rt.schedule(store.clone(),now,now,vec![source],vec![]));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let value=serde_json::to_value(rt.diagnostics()).unwrap();
        assert_eq!(value["lastRun"]["phase"],"cohort");
        assert_eq!(value["lastRun"]["errorCode"],"source_mismatch");
        assert_eq!(value["lastRun"]["status"],"failed");
        assert_eq!(value["lastFailure"],value["lastRun"]);
        assert!(!value.to_string().contains("secret-like-untrusted-identity"));
        assert_eq!(rt.metrics()["failures"],1);assert_eq!(rt.metrics()["overBudget"],0);
        drop(store);std::fs::remove_file(path).unwrap();
    }
    #[tokio::test]
    async fn r18_capture_deadline_keeps_existing_cases_fresh_and_never_admits_an_unseen_case() {
        use crate::contract_whale_monitor::execution_process::{build_execution_processes,ExecutionPricePoint};
        use crate::toxicity::tof_alert_outcome as price_repo;
        let path=std::env::temp_dir().join(format!("context-capture-defer-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        let now=r18_fixture::NOW;let end=now-30000;
        let mut sources=vec![r18_fixture::moderate("a",end-60000,true),r18_fixture::moderate("b",end,true)];
        let prices=(end-180000..=now).step_by(1000).map(|ts_ms|ExecutionPricePoint{ts_ms,price:if ts_ms<end-120000{100.0}else{100.4}}).collect::<Vec<_>>();
        let process=build_execution_processes(&sources,&prices,now).pop().unwrap();
        store.with_write_connection(|c|{price_repo::initialize(c)?;for p in &prices{price_repo::observe_price(c,&price_repo::PriceObservation{reference_source:price_repo::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:p.ts_ms,received_at_ms:p.ts_ms,price:p.price},now)?;}Ok(())}).unwrap();
        let rt=TraderContextRuntime::default();
        // This scenario starts with an already-known old case. A fixed number
        // of cold 100ms intake attempts does not establish that precondition.
        let reference=ClockedPrice{source:price_repo::COMPOSITE_REFERENCE_SOURCE.into(),source_at_ms:now,received_at_ms:now,price:prices.last().unwrap().price};
        store.with_write_connection(|c|{
            repo::initialize(c)?;
            repo::capture_research_sources(c,&[],now-120000,Instant::now()+Duration::from_secs(3))?;
            for source in &sources {
                let prepared=repo::PreparedResearchSource::new(source);
                repo::remember_source(c,&process.process.process_id,&source.id,prepared.key(),now,Some(&reference))?;
            }
            let (count,first,last):(i64,i64,i64)=c.query_row("SELECT COUNT(*),MIN(observed_at_ms),MAX(observed_at_ms) FROM contract_trader_context_first_observations WHERE case_id=?1",[&process.process.process_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
            assert_eq!((count,first,last),(2,now,now));
            Ok(())
        }).unwrap();
        assert!(rt.schedule(store.clone(),now+5000,now+5000,sources.clone(),vec![process.clone()]));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let before=rt.snapshot(true,now+5001);assert_eq!(before.cases.len(),1,"known fixture must project: {:?}",rt.diagnostics());let first=before.cases[0].first_seen_at_ms;
        assert_eq!(first,now);assert_eq!(before.cases[0].first_seen_price.value,Some(reference.price));
        assert_eq!(before.cases[0].first_seen_price.source_at_ms,Some(now));
        assert_eq!(before.cases[0].first_seen_price.received_at_ms,Some(now));
        let at=now+10000;
        store.with_write_connection(|c|{price_repo::observe_price(c,&price_repo::PriceObservation{reference_source:price_repo::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:at,received_at_ms:at,price:100.9},at)?;Ok(())}).unwrap();
        let new_source=r18_fixture::moderate("new-unadmitted-source",at,true);
        let new_earlier=r18_fixture::moderate("new-unadmitted-earlier",at-60000,true);
        let mut new_path=prices.clone();new_path.push(ExecutionPricePoint{ts_ms:at,price:100.9});
        let unseen=build_execution_processes(&[new_earlier.clone(),new_source.clone()],&new_path,at).pop().unwrap();
        assert_ne!(unseen.process.process_id,process.process.process_id);
        let unseen_id=unseen.process.process_id.clone();
        let mut valid=ContextInputs::observation(at,&new_source.id,new_source.ts).unwrap();valid.execution=Some(unseen.clone());assert!(valid.validate().is_ok());
        let captured_source=new_source.clone();
        *rt.worker.during_write.lock().unwrap()=Some(Box::new(move|c|{
            let error=repo::capture_research_sources(c,&[captured_source],at,Instant::now()-Duration::from_millis(1)).unwrap_err();
            assert_eq!(error.to_string(),"research_capture_budget_exceeded");Err(error)
        }));
        sources.extend([new_earlier,new_source]);
        let failures=rt.diagnostics().failures;
        assert!(rt.schedule(store.clone(),at,at,sources.clone(),vec![process.clone(),unseen.clone()]));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let after=rt.snapshot(true,at+1);
        assert_eq!(after.as_of_ms,Some(at),"local capture deadline must not keep serving an old snapshot");
        assert_eq!(after.data_state,DataState::Fresh);assert_eq!(after.cases.len(),1);assert_eq!(after.cases[0].first_seen_at_ms,first);
        assert!(after.missing_reasons.iter().any(|x|x=="research_persistence_deferred_no_new_case_admission"));
        assert!(after.cases[0].missing_reasons.iter().any(|x|x=="current_snapshot_archive_status_unconfirmed"));
        assert_eq!(rt.diagnostics().failures,failures);
        let diagnostic=serde_json::to_value(rt.diagnostics()).unwrap();
        assert_eq!(diagnostic["lastRun"]["status"],"published");assert_eq!(diagnostic["lastRun"]["intakeDeferredCode"],"capture_budget");
        assert_eq!(store.with_connection(|c|Ok(c.query_row("SELECT COUNT(*) FROM contract_trader_context_first_observations WHERE case_id=?1",[&unseen_id],|r|r.get::<_,i64>(0))?)).unwrap(),0);
        // The same real builder output must become visible after normal intake;
        // the prior absence cannot be explained by an invalid fixture.
        let recovery_end=Instant::now()+Duration::from_secs(3);
        let mut recovered=None;
        for tick in 1..=6 {
            assert!(Instant::now()<recovery_end,"normal intake did not recover within test completion bound: {:?}",rt.diagnostics());
            let observed=at+tick*5000;
            store.with_write_connection(|c|{price_repo::observe_price(c,&price_repo::PriceObservation{reference_source:price_repo::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:observed,received_at_ms:observed,price:100.9},observed)?;Ok(())}).unwrap();
            assert!(rt.schedule(store.clone(),observed,observed,sources.clone(),vec![process.clone(),unseen.clone()]));
            assert!(rt.wait_idle(recovery_end.saturating_duration_since(Instant::now())).await,"recovery worker exceeded remaining test bound");
            assert!(Instant::now()<recovery_end,"recovery completed after the total test deadline");
            let run=serde_json::to_value(rt.diagnostics()).unwrap();
            assert_eq!(run["lastRun"]["status"],"published","unexpected recovery error: {run}");
            assert_eq!(rt.diagnostics().failures,failures);
            let snapshot=rt.snapshot(true,observed+1);
            if snapshot.cases.iter().any(|c|c.case_id==unseen_id) {
                // Only the actual producer may admit the new case, after every
                // exact member has really committed before its later cutoff.
                let max_known=store.with_connection(|c|{
                    let mut max_known=0;
                    for source in sources.iter().filter(|s|unseen.process.source_event_ids.contains(&s.id)) {
                        let prepared=repo::PreparedResearchSource::new(source);
                        let known:i64=c.query_row("SELECT observed_at_ms FROM contract_trader_context_first_observations WHERE case_id=?1 AND source_event_id=?2 AND evidence_key=?3",rusqlite::params![unseen_id,source.id,prepared.key()],|r|r.get(0))?;
                        assert!(known>=at+5000&&known<=observed,"visible new member must already be known at its cutoff");
                        max_known=max_known.max(known);
                    }
                    Ok(max_known)
                }).unwrap();
                // Zero-ms elapsed is a legal same-cutoff admission. Verify at
                // a strictly later cutoff before declaring recovery complete.
                if max_known<observed {
                    assert!(Instant::now()<recovery_end,"recovery verification exceeded total test bound");
                    recovered=Some(snapshot);break;
                }
            }
        }
        let recovered=recovered.expect("valid new case appears after genuine normal intake within six original 5s logical ticks");let admitted=recovered.cases.iter().find(|c|c.case_id==unseen_id).unwrap();
        assert!(admitted.first_seen_at_ms>=at+5000,"deferred intake cannot backdate the new observation");
        drop(store);std::fs::remove_file(path).unwrap();
    }
    #[tokio::test]
    async fn r18_recent_failures_remain_bounded_and_survive_a_successful_recovery() {
        let path=std::env::temp_dir().join(format!("context-diagnostic-history-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();let rt=TraderContextRuntime::default();
        for n in 0..10 {
            let now=r18_fixture::NOW+n*5000;let mut source=r18_fixture::moderate("never-echo",now-1000,true);source.symbol="ETH".into();
            assert!(rt.schedule(store.clone(),now,now,vec![source],vec![]));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        }
        let before=serde_json::to_value(rt.diagnostics()).unwrap();let history=before["recentFailures"].as_array().expect("bounded diagnostic history");
        assert_eq!(history.len(),8);
        for (index,run) in history.iter().enumerate() {
            assert_eq!(run["cutoffMs"],r18_fixture::NOW+10000+index as i64*5000);
            assert_eq!(run["phase"],"cohort");assert_eq!(run["errorCode"],"source_mismatch");assert_eq!(run["status"],"failed");
        }
        assert_eq!(before["lastFailure"],history[7]);
        let now=r18_fixture::NOW+50000;
        assert!(rt.schedule(store.clone(),now,now,vec![],vec![]));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let after=serde_json::to_value(rt.diagnostics()).unwrap();
        assert_eq!(after["lastRun"]["status"],"published");assert!(after["lastRun"]["errorCode"].is_null());
        assert_eq!(after["recentFailures"],before["recentFailures"]);assert_eq!(after["lastFailure"],before["lastFailure"]);
        assert_eq!(rt.diagnostics().failures,10);assert_eq!(rt.snapshot(true,now+1).as_of_ms,Some(now));
        assert!(after.to_string().len()<16000);assert!(!after.to_string().contains("never-echo"));
        drop(store);std::fs::remove_file(path).unwrap();
    }
    #[tokio::test]
    async fn r18_unknown_errors_are_allowlisted_without_echoing_raw_paths_or_payloads() {
        let path=std::env::temp_dir().join(format!("context-redacted-diagnostic-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();let rt=TraderContextRuntime::default();
        *rt.worker.during_write.lock().unwrap()=Some(Box::new(|_|Err(anyhow::anyhow!("UNTRUSTED_DIAGNOSTIC_SENTINEL /fake/private/path raw_payload_value"))));
        let now=r18_fixture::NOW;assert!(rt.schedule(store.clone(),now,now,vec![],vec![]));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let v=serde_json::to_value(rt.diagnostics()).unwrap();
        assert_eq!(v["lastRun"]["phase"],"intake");assert_eq!(v["lastRun"]["errorCode"],"operation_failed");assert_eq!(v["lastRun"]["status"],"failed");
        for marker in ["UNTRUSTED_DIAGNOSTIC_SENTINEL","/fake/private/path","raw_payload_value"]{assert!(!v.to_string().contains(marker));assert!(!rt.metrics().to_string().contains(marker));}
        drop(store);std::fs::remove_file(path).unwrap();
    }
    fn lifecycle_fixture() -> (TraderContextRuntime, SqliteStore, crate::contract_whale_monitor::discord_notifier::ContractWhaleDiscordSettings, i64) {
        let path=std::env::temp_dir().join(format!("empty-lifecycle-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        store.with_write_connection(|c|{repo::initialize(c)?;Ok(())}).unwrap();
        let now=crate::normalizers::trade::now_ms();
        let rt=TraderContextRuntime::default();rt.worker.delivery_boot_ms.store(now-1000,Ordering::Release);
        let mut snapshot=TraderContextSnapshot::empty(DataState::Fresh,"unit_fixture");
        snapshot.as_of_ms=Some(now);snapshot.evidence_cutoff_ms=Some(now);snapshot.calculated_at_ms=Some(now);snapshot.published_at_ms=Some(now);snapshot.expires_at_ms=Some(now+15000);
        let unknown=Metric::unavailable("USD","unit_fixture");
        snapshot.cases.push(TraderCaseContext {
            behavior_explanation: None,
            case_id:"case:empty-update".into(),source_event_id:"source:1".into(),grade_process_id:None,execution_process_id:"case:empty-update".into(),canonical_grade:None,
            event_at_ms:now-2000,first_seen_at_ms:now-1000,first_seen_price:unknown.clone(),source_known_at_ms:now-1000,behavior_confirmed_at_ms:None,confirmation_price:unknown.clone(),
            delivery_ack_at_ms:None,delivery_reference_price:unknown,behavior:"persistent_buy_pressure".into(),behavior_stage:"invalidated".into(),direction:Direction::Unknown,current_price_validation:"invalidated".into(),expires_at_ms:now+15000,
            pressure:None,structure:Some(StructureContext {zones:vec![],v2_boundary_proven:false,current_price:Metric::observed(100000.0,"USD","monitor_btc_composite_mid",now,now,now),price_validation_status:"invalidated".into(),vwap:Metric::unavailable("USD","unit_fixture"),volume_profile_status:"unavailable".into(),missing_reasons:vec![]}),opportunity:None,confluence:None,invalidation:None,timeline:vec![],evaluation_summary:None,receipt_outcomes:vec![],message_update:MessageUpdateView::default(),missing_reasons:vec![],
        });
        assert!(rt.publish(snapshot,now));
        let settings=crate::contract_whale_monitor::discord_notifier::ContractWhaleDiscordSettings {enabled:true,dry_run:false,webhook_url:Some("https://discord.com/api/webhooks/123/unit-fixture-unused".into()),timeout_ms:1500,max_attempts:1,cooldown_sec:30};
        (rt,store,settings,now)
    }
    async fn lifecycle_drained(rt:&TraderContextRuntime) {
        for _ in 0..600 {
            if !rt.worker.update_busy.load(Ordering::Acquire){return;}
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("lifecycle did not drain");
    }
    async fn lifecycle_empty_ready(rt:&TraderContextRuntime,store:&SqliteStore,settings:&crate::contract_whale_monitor::discord_notifier::ContractWhaleDiscordSettings,now:i64) {
        let started=Instant::now();
        tokio::time::timeout(Duration::from_secs(3),async {
            loop {
                rt.schedule_lifecycle(store.clone(),settings.clone(),now+started.elapsed().as_millis()as i64);
                lifecycle_drained(rt).await;
                if rt.worker.update_idle.lock().is_some(){return;}
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }).await.unwrap_or_else(|_|panic!("successful empty lifecycle scan unavailable: {}",rt.metrics()));
    }
    #[tokio::test]
    async fn empty_lifecycle_scan_does_not_construct_a_tls_client() {
        let (rt,store,settings,now)=lifecycle_fixture();
        lifecycle_empty_ready(&rt,&store,&settings,now).await;
        assert_eq!(rt.metrics()["updateClientBuilds"],0,"an empty update scan must not initialize TLS");
    }
    #[tokio::test]
    async fn empty_lifecycle_scan_is_not_repeated_for_the_same_snapshot() {
        let (rt,store,settings,now)=lifecycle_fixture();
        lifecycle_empty_ready(&rt,&store,&settings,now).await;
        assert!(!rt.schedule_lifecycle(store.clone(),settings,now+250),"unchanged empty snapshot should not reopen SQLite every tick");
    }
    #[tokio::test]
    async fn empty_lifecycle_scan_cannot_absorb_a_receipt_persisted_while_it_runs() {
        let (rt,store,settings,now)=lifecycle_fixture();
        let worker=rt.worker.clone();
        *rt.worker.after_empty_update_scan.lock().unwrap()=Some(Box::new(move||{worker.ledger_persisted.fetch_add(1,Ordering::Release);}));
        lifecycle_empty_ready(&rt,&store,&settings,now).await;
        assert!(rt.schedule_lifecycle(store.clone(),settings.clone(),now+250),"the receipt generation captured BEFORE the scan must remain visible");lifecycle_drained(&rt).await;
        assert!(!rt.schedule_lifecycle(store.clone(),settings.clone(),now+500));
        rt.worker.update_idle.lock().as_mut().unwrap().until=Instant::now()-Duration::from_millis(1);
        assert!(rt.schedule_lifecycle(store.clone(),settings.clone(),now+750),"external anchors must be rediscovered after the bounded monotonic idle");lifecycle_drained(&rt).await;
        let mut snapshot=rt.snapshot.read().clone().unwrap();snapshot.as_of_ms=Some(now+1);snapshot.evidence_cutoff_ms=Some(now+1);snapshot.calculated_at_ms=Some(now+1);snapshot.published_at_ms=Some(now+1);
        assert!(rt.publish(snapshot,now+1));
        assert!(rt.schedule_lifecycle(store.clone(),settings,now+1),"a new snapshot bypasses an old empty scan");lifecycle_drained(&rt).await;
    }
    #[tokio::test]
    async fn failed_lifecycle_scan_keeps_retrying_without_creating_a_client() {
        let (rt,store,settings,now)=lifecycle_fixture();
        store.with_write_connection(|c|{c.execute_batch("DROP TABLE contract_trader_context_anchors")?;Ok(())}).unwrap();
        assert!(rt.schedule_lifecycle(store.clone(),settings.clone(),now));lifecycle_drained(&rt).await;
        assert!(rt.worker.update_idle.lock().is_none());
        assert!(rt.schedule_lifecycle(store.clone(),settings,now+250));lifecycle_drained(&rt).await;
        assert_eq!(rt.metrics()["updateClientBuilds"],0);
        assert_eq!(rt.metrics()["updateUnavailable"],2);
    }
    #[tokio::test]
    async fn empty_lifecycle_scan_does_not_cross_database_paths() {
        let (rt,store,settings,now)=lifecycle_fixture();
        let (_,other,_,_)=lifecycle_fixture();
        lifecycle_empty_ready(&rt,&store,&settings,now).await;
        assert!(rt.schedule_lifecycle(other,settings,now+250),"empty scans are scoped to the exact database path");lifecycle_drained(&rt).await;
        assert_eq!(rt.metrics()["updateClientBuilds"],0);
    }
    #[tokio::test]
    async fn nonempty_lifecycle_scan_is_not_cached_and_durable_intent_is_not_retried() {
        let (rt,store,mut settings,now)=lifecycle_fixture();
        // This origin is rejected before HTTP. No test message or local HTTP
        // server is needed to exercise a real pending-update transaction.
        settings.webhook_url=Some("http://127.0.0.1/never-requested".into());
        lifecycle_empty_ready(&rt,&store,&settings,now).await;
        let mut case=rt.snapshot.read().as_ref().unwrap().cases[0].clone();
        case.structure.as_mut().unwrap().current_price=Metric::observed(100000.0,"USD","monitor_btc_composite_mid",now-500,now-500,now-500);
        let mut a=ledger_test_anchor("123456789012345003");
        a.case_identity_version="cwm_execution_process_v2".into();a.case_id=case.case_id.clone();a.execution_process_id=Some(case.case_id.clone());a.grade_process_id=None;
        a.source_event_id=case.source_event_id.clone();a.source_event_at_ms=case.event_at_ms;a.context_as_of_ms=Some(now-500);a.send_started_at_ms=now-200;a.delivery_ack_at_ms=now-100;
        a.reference_price=Metric::observed(100000.0,"USD","monitor_btc_composite_mid",now-250,now-250,now-100);
        a.association_status="context_attached_at_send".into();a.context_at_delivery=Some(case);a.message_embeds=vec![serde_json::json!({"title":"Unit fixture","fields":[]})];
        store.with_write_connection(|c|repo::record_anchor(c,&a)).unwrap();
        assert!(!rt.schedule_lifecycle(store.clone(),settings.clone(),now),"external rows do not falsely increment the local receipt generation");
        rt.worker.update_idle.lock().as_mut().unwrap().until=Instant::now()-Duration::from_millis(1);
        let held=store.clone();
        let (ready_tx,ready_rx)=tokio::sync::oneshot::channel();
        let (release_tx,release_rx)=std::sync::mpsc::channel();
        let holder=tokio::task::spawn_blocking(move||held.with_write_connection(|_|{
            let _=ready_tx.send(());release_rx.recv().unwrap();Ok(())
        }));
        tokio::time::timeout(Duration::from_secs(3),ready_rx).await.unwrap().unwrap();
        assert!(rt.schedule_lifecycle(store.clone(),settings.clone(),now));lifecycle_drained(&rt).await;
        assert_eq!(rt.metrics()["updateClientBuilds"],1);
        assert!(rt.worker.update_idle.lock().is_none(),"a nonempty result must not establish idle");
        assert_eq!(store.with_connection(|c|Ok(c.query_row("SELECT COUNT(*) FROM contract_trader_context_message_updates",[],|r|r.get::<_,i64>(0))?)).unwrap(),0,"a busy writer must not pretend an update intent exists");
        release_tx.send(()).unwrap();holder.await.unwrap().unwrap();
        let started=Instant::now();
        let intent=tokio::time::timeout(Duration::from_secs(3),async {
            loop {
                rt.schedule_lifecycle(store.clone(),settings.clone(),now+250+started.elapsed().as_millis()as i64);
                lifecycle_drained(&rt).await;
                let row=store.with_connection(|c|Ok(c.query_row("SELECT status,observed_at_ms,updated_at_ms FROM contract_trader_context_message_updates WHERE platform='discord' AND message_id='123456789012345003' AND kind='invalidation'",[],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?))).optional()?)).unwrap();
                if let Some(row)=row{return row;}
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }).await.unwrap_or_else(|_|panic!("update intent did not persist: {}",rt.metrics()));
        assert!(matches!(intent.0.as_str(),"prepared"|"unavailable"|"update_unknown"),"invalid origin cannot produce an applied update");
        assert!(intent.1>=a.delivery_ack_at_ms && intent.2>=intent.1);
        assert!(rt.worker.update_idle.lock().is_none(),"a nonempty scan must not establish idle even when intent persistence is deferred");
        let builds=rt.metrics()["updateClientBuilds"].clone();
        assert!(builds.as_u64().unwrap()>=2,"the initial busy claim did not persist an intent");
        assert!(rt.schedule_lifecycle(store.clone(),settings,now+500));lifecycle_drained(&rt).await;
        assert_eq!(rt.metrics()["updateClientBuilds"],builds,"a durable intent, including prepared/unknown, must not be retried");
        let stored=store.with_connection(|c|repo::load_anchor(c,"discord",&a.message_id)).unwrap().unwrap();
        assert_eq!(serde_json::to_value(stored).unwrap(),serde_json::to_value(a).unwrap());
        assert_eq!(store.with_connection(|c|Ok(c.query_row("SELECT COUNT(*) FROM contract_trader_context_message_updates",[],|r|r.get::<_,i64>(0))?)).unwrap(),1);
    }
    fn ledger_test_anchor(message: &str) -> ContextAnchor {
        let ack=1_800_000_000_000;
        ContextAnchor {
            platform:"discord".into(),message_id:message.into(),channel_id:"223456789012345678".into(),route_key:"route:323456789012345678".into(),
            case_id:"grade-btc:1".into(),source_event_id:"source:1".into(),stage:"waiting".into(),rule_version:VERSION.into(),delivery_ack_at_ms:ack,context_as_of_ms:None,
            direction:Direction::Bullish,reference_price:Metric::observed(100000.0,"USD","monitor_btc_composite_mid",ack-1000,ack-500,ack),
            case_identity_version:"cwm_behavior_process_v1".into(),grade_process_id:Some("grade-btc:1".into()),execution_process_id:None,association_status:"context_unavailable".into(),
            source_event_at_ms:ack-10000,send_started_at_ms:ack-100,delivery_rule_version:"btc_behavior_grade_v1".into(),direction_basis:"delivered_pressure_hypothesis".into(),context_at_delivery:None,message_embeds:vec![],
        }
    }
    async fn ledger_drained(rt:&TraderContextRuntime) {
        for _ in 0..600 {
            if !rt.worker.ledger_busy.load(Ordering::Acquire) {return;}
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("ledger did not drain");
    }
    #[tokio::test]
    async fn r34_ledger_failures_expose_fixed_phases_and_never_raw_errors() {
        for (target,phase) in [("contract_trader_context_anchors","anchor_insert"),("contract_trader_context_outcomes","pending_outcomes"),("missing_outcomes","due_prepare")] {
            let path=std::env::temp_dir().join(format!("ledger-phase-{}.sqlite",uuid::Uuid::new_v4()));
            let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
            store.with_write_connection(|c|{repo::initialize(c)?;if target=="missing_outcomes" {c.execute_batch("DROP TABLE contract_trader_context_outcomes")?;}else{
                c.execute_batch(&format!("CREATE TRIGGER fixture_failure BEFORE INSERT ON {target} BEGIN SELECT RAISE(ABORT,'fixture-private-not-for-diagnostics');END;"))?;
            }Ok(())}).unwrap();
            let rt=TraderContextRuntime::default();*rt.worker.initialized.write()=Some(store.path().to_path_buf());
            if target!="missing_outcomes" {rt.worker.ledger_queue.lock().unwrap().push_back(ledger_test_anchor("123456789012345001"));}
            assert!(rt.schedule_ledger(store.clone(),1_800_000_000_000));ledger_drained(&rt).await;
            let metrics=serde_json::to_value(rt.diagnostics()).unwrap();
            assert_eq!(metrics["ledgerPhaseFailures"][phase],1,"failure source must be attributable: {metrics}");
            assert_eq!(metrics["ledgerLastFailure"]["phase"],phase);
            assert!(metrics["ledgerLastFailure"]["atMs"].as_i64().unwrap()>0);
            let text=metrics.to_string();
            for private in ["fixture-private-not-for-diagnostics","223456789012345678","123456789012345001","route:323456789012345678"]{assert!(!text.contains(private));}
            assert_eq!(rt.worker.ledger_queue.lock().unwrap().len(),usize::from(target!="missing_outcomes"));
            assert_eq!(store.with_connection(|c|Ok(c.query_row("SELECT COUNT(*) FROM contract_trader_context_anchors",[],|r|r.get::<_,i64>(0))?)).unwrap(),0,"a pending-outcome failure must roll its anchor back too");
            drop(rt);drop(store);std::fs::remove_file(path).unwrap();
        }
    }
    async fn ledger_empty_ready(rt:&TraderContextRuntime,store:&SqliteStore,now:i64) {
        let started=Instant::now();
        tokio::time::timeout(Duration::from_secs(3),async {
            loop {
                rt.schedule_ledger(store.clone(),now+started.elapsed().as_millis()as i64);
                ledger_drained(rt).await;
                if rt.worker.ledger_idle_until.lock().is_some(){return;}
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }).await.unwrap_or_else(|_|panic!("successful empty ledger discovery unavailable: {}",rt.metrics()));
    }
    #[tokio::test]
    async fn idle_ledger_cannot_hide_a_new_queue_or_unmatured_pending_work() {
        let path=std::env::temp_dir().join(format!("idle-pending-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        let rt=TraderContextRuntime::default();let now=1_800_000_000_000;
        ledger_empty_ready(&rt,&store,now).await;
        assert!(!rt.schedule_ledger(store.clone(),now+1000000),"wall-clock forward must not bypass monotonic idle");
        rt.worker.ledger_queue.lock().unwrap().push_back(ledger_test_anchor("123456789012345001"));
        let held=store.clone();
        let (ready_tx,ready_rx)=tokio::sync::oneshot::channel();
        let (release_tx,release_rx)=std::sync::mpsc::channel();
        let holder=tokio::task::spawn_blocking(move||held.with_write_connection(|_|{
            let _=ready_tx.send(());release_rx.recv().unwrap();Ok(())
        }));
        tokio::time::timeout(Duration::from_secs(3),ready_rx).await.unwrap().unwrap();
        assert!(rt.schedule_ledger(store.clone(),now+250));ledger_drained(&rt).await;
        assert_eq!(rt.metrics()["ledgerPersisted"],0,"a deferred write remains queued");
        assert_eq!(rt.worker.ledger_queue.lock().unwrap().len(),1);
        release_tx.send(()).unwrap();holder.await.unwrap().unwrap();
        let started=Instant::now();
        tokio::time::timeout(Duration::from_secs(3),async {
            while rt.metrics()["ledgerPersisted"]!=1 {
                // Drive the original retry cadence. Do not enqueue again or
                // rewrite the receipt's immutable observation clocks.
                tokio::time::sleep(Duration::from_millis(250)).await;
                rt.schedule_ledger(store.clone(),now+250+started.elapsed().as_millis()as i64);
                ledger_drained(&rt).await;
            }
        }).await.unwrap_or_else(|_|panic!("queued receipt did not persist: {}",rt.metrics()));
        assert_eq!(rt.metrics()["ledgerPersisted"],1);
        assert!(rt.worker.ledger_queue.lock().unwrap().is_empty());
        assert_eq!(rt.metrics()["ledgerOverflow"],0);
        let stored=store.with_connection(|c|repo::load_anchor(c,"discord","123456789012345001")).unwrap().unwrap();
        assert_eq!(serde_json::to_value(stored).unwrap(),serde_json::to_value(ledger_test_anchor("123456789012345001")).unwrap());
        assert!(rt.schedule_ledger(store.clone(),now+500),"unmatured pending is not an empty ledger");ledger_drained(&rt).await;
        assert!(rt.worker.ledger_idle_until.lock().is_none());
        drop(store);std::fs::remove_file(path).unwrap();
    }
    #[tokio::test]
    async fn committed_receipt_leaves_retry_queue_even_when_later_batch_deadline_fails() {
        let path=std::env::temp_dir().join(format!("ledger-after-commit-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        let rt=TraderContextRuntime::default();let now=1_800_000_000_000;
        ledger_empty_ready(&rt,&store,now).await;
        let first=ledger_test_anchor("123456789012345011");
        let second=ledger_test_anchor("123456789012345012");
        rt.worker.ledger_queue.lock().unwrap().extend([first.clone(),second.clone()]);
        let fired=Arc::new(AtomicBool::new(false));let witness=fired.clone();
        *rt.worker.after_ledger_anchor_handled.lock().unwrap()=Some(Box::new(move||{
            witness.store(true,Ordering::Release);
            // Force the post-commit deadline check, rather than SQLite commit, to fail.
            std::thread::sleep(Duration::from_millis(120));
        }));
        let before=rt.worker.ledger_failures.load(Ordering::Relaxed);
        assert!(rt.schedule_ledger(store.clone(),now+250));ledger_drained(&rt).await;
        assert!(fired.load(Ordering::Acquire),"must cross a real committed anchor");
        assert_eq!(rt.worker.ledger_persisted.load(Ordering::Relaxed),1);
        assert!(rt.worker.ledger_failures.load(Ordering::Relaxed)>before,"late failure remains visible");
        let saved=store.with_connection(|c|repo::load_anchor(c,"discord",&first.message_id)).unwrap().unwrap();
        assert_eq!(serde_json::to_value(saved).unwrap(),serde_json::to_value(&first).unwrap());
        assert!(store.with_connection(|c|repo::load_anchor(c,"discord",&second.message_id)).unwrap().is_none());
        assert_eq!(store.with_connection(|c|Ok(c.query_row("SELECT COUNT(*) FROM contract_trader_context_outcomes WHERE status='pending'",[],|r|r.get::<_,i64>(0))?)).unwrap(),3);
        let queued=rt.worker.ledger_queue.lock().unwrap().iter().map(|a|a.message_id.clone()).collect::<Vec<_>>();
        assert_eq!(queued,vec![second.message_id],"only uncommitted work belongs in retry queue");
        assert_eq!(rt.worker.ledger_overflow.load(Ordering::Relaxed),0);
        drop(rt);drop(store);std::fs::remove_file(path).unwrap();
    }
    #[tokio::test]
    async fn ledger_multiple_commits_and_duplicate_preserve_each_pending_cohort() {
        let path=std::env::temp_dir().join(format!("ledger-multi-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        let rt=TraderContextRuntime::default();let now=1_800_000_000_000;
        ledger_empty_ready(&rt,&store,now).await;
        let first=ledger_test_anchor("123456789012345021");
        let second=ledger_test_anchor("123456789012345022");
        let third=ledger_test_anchor("123456789012345023");
        let mut duplicate=first.clone();duplicate.rule_version="invalid-duplicate-payload".into();
        rt.worker.ledger_queue.lock().unwrap().extend([first.clone(),second.clone(),duplicate,third.clone()]);
        assert!(rt.schedule_ledger(store.clone(),now+250));ledger_drained(&rt).await;
        let metrics=rt.metrics();
        assert_eq!(metrics["ledgerPersisted"],3,"{metrics}");
        assert_eq!(metrics["ledgerFailures"],0,"duplicate identity must terminate before payload validation: {metrics}");
        assert!(rt.worker.ledger_queue.lock().unwrap().is_empty());
        store.with_connection(|c|{
            for original in [&first,&second,&third] {
                let saved=repo::load_anchor(c,"discord",&original.message_id)?.unwrap();
                assert_eq!(serde_json::to_value(saved)?,serde_json::to_value(original)?);
                let n:i64=c.query_row("SELECT COUNT(*) FROM contract_trader_context_outcomes WHERE message_id=?1 AND status='pending'",[&original.message_id],|r|r.get(0))?;
                assert_eq!(n,3);
            }
            Ok(())
        }).unwrap();
        drop(rt);drop(store);std::fs::remove_file(path).unwrap();
    }
    #[tokio::test]
    async fn ledger_external_schema_change_preserves_committed_prefix() {
        let path=std::env::temp_dir().join(format!("ledger-schema-prefix-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        let rt=TraderContextRuntime::default();let now=1_800_000_000_000;
        ledger_empty_ready(&rt,&store,now).await;
        let first=ledger_test_anchor("123456789012345011");
        let second=ledger_test_anchor("123456789012345012");
        rt.worker.ledger_queue.lock().unwrap().extend([first.clone(),second.clone()]);
        let fired=Arc::new(AtomicBool::new(false));let witness=fired.clone();let external_path=path.clone();
        *rt.worker.after_ledger_anchor_handled.lock().unwrap()=Some(Box::new(move||{
            witness.store(true,Ordering::Release);
            let external=rusqlite::Connection::open(external_path).unwrap();
            external.execute_batch("CREATE TABLE external_ledger_schema_change(n INTEGER)").unwrap();
        }));
        let before=rt.worker.ledger_failures.load(Ordering::Relaxed);
        assert!(rt.schedule_ledger(store.clone(),now+250));ledger_drained(&rt).await;
        assert!(fired.load(Ordering::Acquire),"must cross a real committed anchor");
        assert_eq!(rt.worker.ledger_persisted.load(Ordering::Relaxed),1);
        assert!(rt.worker.ledger_failures.load(Ordering::Relaxed)>before,"late failure remains visible");
        let saved=store.with_connection(|c|repo::load_anchor(c,"discord",&first.message_id)).unwrap().unwrap();
        assert_eq!(serde_json::to_value(saved).unwrap(),serde_json::to_value(&first).unwrap());
        assert!(store.with_connection(|c|repo::load_anchor(c,"discord",&second.message_id)).unwrap().is_none());
        assert_eq!(store.with_connection(|c|Ok(c.query_row("SELECT COUNT(*) FROM contract_trader_context_outcomes WHERE status='pending'",[],|r|r.get::<_,i64>(0))?)).unwrap(),3);
        let queued=rt.worker.ledger_queue.lock().unwrap().iter().map(|a|a.message_id.clone()).collect::<Vec<_>>();
        assert_eq!(queued,vec![second.message_id],"only uncommitted work belongs in retry queue");
        assert_eq!(rt.worker.ledger_overflow.load(Ordering::Relaxed),0);
        drop(rt);drop(store);std::fs::remove_file(path).unwrap();
    }
    #[tokio::test]
    async fn idle_discovery_rechecks_external_pending_and_query_errors_do_not_idle() {
        let path=std::env::temp_dir().join(format!("idle-external-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        let rt=TraderContextRuntime::default();let now=1_800_000_000_000;
        ledger_empty_ready(&rt,&store,now).await;
        store.with_write_connection(|c|repo::record_anchor(c,&ledger_test_anchor("123456789012345002"))).unwrap();
        *rt.worker.ledger_idle_until.lock()=Some(Instant::now()-Duration::from_millis(1));
        assert!(rt.schedule_ledger(store.clone(),now+250));ledger_drained(&rt).await;
        assert!(rt.worker.ledger_idle_until.lock().is_none(),"external pending must restore fast polling");
        store.with_write_connection(|c|{c.execute_batch("DROP TABLE contract_trader_context_outcomes")?;Ok(())}).unwrap();
        let failures=rt.worker.ledger_failures.load(Ordering::Relaxed);
        assert!(rt.schedule_ledger(store.clone(),now+500));ledger_drained(&rt).await;
        assert!(rt.worker.ledger_failures.load(Ordering::Relaxed)>failures);
        assert!(rt.worker.ledger_idle_until.lock().is_none());
        assert!(rt.schedule_ledger(store.clone(),now+750));ledger_drained(&rt).await;
        drop(store);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn live_price_merge_preserves_first_receipt_and_rejects_conflicting_or_future_observations() {
        let point = |received_at_ms, price| ClockedPrice {
            source: "monitor_btc_composite_mid".into(),
            source_at_ms: 1000,
            received_at_ms,
            price,
        };
        let merged = merge_live_prices(vec![point(1100, 100.0)], &[point(1050, 100.0)], 1200).unwrap();
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].received_at_ms, 1050);
        assert!(merge_live_prices(vec![point(1100, 100.0)], &[point(1050, 101.0)], 1200).is_err());
        assert!(merge_live_prices(vec![], &[point(1201, 100.0)], 1200).is_err());
        assert!(merge_live_prices(vec![], &[point(1100, f64::NAN)], 1200).is_err());
    }
    #[tokio::test]
    async fn slow_context_sql_cannot_hold_sampler_writer_beyond_the_context_write_budget() {
        let path = std::env::temp_dir().join(format!(
            "context-write-isolation-{}.sqlite",
            uuid::Uuid::new_v4()
        ));
        let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
        store.migrate().unwrap();
        store
            .with_write_connection(|c| {
                c.execute_batch("CREATE TABLE sampler_commit_evidence(ts INTEGER)")?;
                Ok(())
            })
            .unwrap();
        let rt = TraderContextRuntime::default();
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        *rt.worker.during_write.lock().unwrap() = Some(Box::new(move |c| {
            let _ = ready_tx.send(());
            c.query_row("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<20000000)SELECT SUM(i) FROM n",[],|r|r.get::<_,i64>(0))?;
            Ok(())
        }));
        let now = crate::normalizers::trade::now_ms();
        assert!(rt.schedule(store.clone(), now, now, vec![], vec![]));
        tokio::time::timeout(Duration::from_secs(3), ready_rx)
            .await
            .unwrap()
            .unwrap();
        let sampling = store.clone();
        let began = Instant::now();
        let mut task = tokio::task::spawn_blocking(move || {
            sampling.with_write_connection(|c| {
                c.execute("INSERT INTO sampler_commit_evidence VALUES(1)", [])?;
                Ok(())
            })
        });
        let timely = tokio::time::timeout(Duration::from_millis(250), &mut task).await;
        let passed = match timely {
            Ok(r) => r.unwrap().is_ok(),
            Err(_) => {
                task.await.unwrap().unwrap();
                false
            }
        };
        for _ in 0..2000 {
            if !rt.worker.busy.load(Ordering::Acquire) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(!rt.worker.busy.load(Ordering::Acquire));
        let elapsed = began.elapsed();
        drop(store);
        std::fs::remove_file(path).unwrap();
        assert!(
            passed,
            "context SQL blocked original sampler for {elapsed:?}"
        );
    }
}

struct LedgerGuard(Arc<Worker>);
impl Drop for LedgerGuard {
    fn drop(&mut self) {
        self.0.ledger_busy.store(false, Ordering::Release);
    }
}
struct UpdateGuard(Arc<Worker>, Instant);
impl Drop for UpdateGuard {
    fn drop(&mut self) {
        self.0.update_busy.store(false, Ordering::Release);
        self.0
            .update_wall_ms
            .store(self.1.elapsed().as_millis() as u64, Ordering::Relaxed);
    }
}
async fn update_write(
    store: SqliteStore,
    a: ContextAnchor,
    status: Option<&'static str>,
    now: i64,
) -> anyhow::Result<bool> {
    tokio::task::spawn_blocking(move || {
        let end = Instant::now() + Duration::from_millis(100);
        store
            .try_with_write_connection(|c| {
                let deadline =
                    crate::contract_whale_monitor::read_deadline::OwnedConnectionDeadline::new(
                        c, end,
                    );
                c.busy_timeout(Duration::from_millis(5))?;
                c.execute_batch("PRAGMA synchronous=NORMAL;PRAGMA foreign_keys=ON")?;
                deadline.check()?;
                let result = if let Some(status) = status {
                    repo::finish_update(c, &a, status, now)?;
                    true
                } else {
                    repo::claim_update_intent(c, &a, now)?
                };
                deadline.check()?;
                Ok(result)
            })?
            .ok_or_else(|| anyhow::anyhow!("context_update_writer_busy"))
    })
    .await?
}
impl TraderContextRuntime {
    pub fn schedule_lifecycle(
        &self,
        store: SqliteStore,
        settings: crate::contract_whale_monitor::discord_notifier::ContractWhaleDiscordSettings,
        now: i64,
    ) -> bool {
        if !settings.enabled
            || settings.dry_run
            || settings.webhook_url.is_none()
            || self.worker.delivery_boot_ms.load(Ordering::Acquire) <= 0
        {
            return false;
        }
        let snapshot = self.snapshot(true, now);
        if snapshot.data_state != DataState::Fresh
            || !snapshot.cases.iter().any(|c| {
                c.current_price_validation == "invalidated"
                    || matches!(c.behavior_stage.as_str(), "invalidated" | "reversed")
            })
        {
            return false;
        }
        let Some(asof)=snapshot.as_of_ms else {return false;};
        // Capture before the scan: an anchor persisted while it runs must make
        // this successful-empty result obsolete, never be absorbed into it.
        let generation=self.worker.ledger_persisted.load(Ordering::Acquire);
        if self.worker.update_idle.lock().as_ref().is_some_and(|idle|
            idle.path.as_path()==store.path() && idle.as_of_ms==asof
                && idle.persisted_generation==generation && Instant::now()<idle.until) {
            return false;
        }
        if self
            .worker
            .update_busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }
        let runtime = self.clone();
        tokio::spawn(async move {
            let _guard = UpdateGuard(runtime.worker.clone(), Instant::now());
            let boot = runtime.worker.delivery_boot_ms.load(Ordering::Acquire);
            let Some(asof) = snapshot.as_of_ms else {
                return;
            };
            let read_store = store.clone();
            let jobs=tokio::task::spawn_blocking(move||->anyhow::Result<Vec<(ContextAnchor,TraderCaseContext,serde_json::Value)>>{
    let c=Connection::open_with_flags(read_store.path(),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY|rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)?;c.busy_timeout(Duration::from_millis(5))?;let deadline=ReadDeadline::new(&c,Instant::now()+Duration::from_millis(100));let mut jobs=Vec::new();
    for case in &snapshot.cases{deadline.check()?;if !(case.current_price_validation=="invalidated"||matches!(case.behavior_stage.as_str(),"invalidated"|"reversed")){continue}for a in repo::pending_update_anchors(&c,&case.case_id,boot)?{if let Some(payload)=super::lifecycle::invalidation_update(&a,case,asof,now){jobs.push((a,case.clone(),payload));if jobs.len()>=2{return Ok(jobs)}}}}
    deadline.check()?;Ok(jobs)
   }).await;
            let Ok(Ok(jobs)) = jobs else {
                runtime
                    .worker
                    .update_unavailable
                    .fetch_add(1, Ordering::Relaxed);
                return;
            };
            if jobs.is_empty() {
                #[cfg(test)]
                if let Some(hook)=runtime.worker.after_empty_update_scan.lock().unwrap().take(){hook();}
                *runtime.worker.update_idle.lock()=Some(UpdateIdle {
                    path:store.path().to_path_buf(),as_of_ms:asof,persisted_generation:generation,
                    until:Instant::now()+Duration::from_secs(5),
                });
                return;
            }
            // Only complete successful empty scans can establish idle. A
            // pending update keeps its original intent/unknown-result policy.
            *runtime.worker.update_idle.lock()=None;
            let webhook = settings.webhook_url.unwrap();
            runtime.worker.update_client_builds.fetch_add(1, Ordering::Relaxed);
            let Ok(client) = crate::alerts::discord_delivery::DiscordDeliveryClient::new(
                Duration::from_millis(1500),
            ) else {
                runtime
                    .worker
                    .update_unavailable
                    .fetch_add(1, Ordering::Relaxed);
                return;
            };
            for (a, case, payload) in jobs {
                let at = crate::normalizers::trade::now_ms();
                if super::lifecycle::invalidation_update(&a, &case, asof, at).is_none() {
                    continue;
                }
                if !matches!(
                    update_write(store.clone(), a.clone(), None, at).await,
                    Ok(true)
                ) {
                    continue;
                }
                let at = crate::normalizers::trade::now_ms();
                let remaining = case
                    .expires_at_ms
                    .saturating_sub(at)
                    .min(asof.saturating_add(SNAPSHOT_MAX_AGE_MS).saturating_sub(at))
                    .clamp(0, 2500);
                let status = if remaining == 0 {
                    "unavailable"
                } else {
                    match tokio::time::timeout(
                        Duration::from_millis(remaining as u64),
                        client.edit_verified(
                            &webhook,
                            &a.message_id,
                            &a.channel_id,
                            &a.route_key,
                            &payload,
                        ),
                    )
                    .await
                    {
                        Ok(Ok(())) => "applied",
                        Ok(Err(
                            crate::alerts::discord_delivery::DiscordDeliveryError::InvalidWebhook
                            | crate::alerts::discord_delivery::DiscordDeliveryError::HttpStatus(
                                400 | 401 | 403 | 404 | 429,
                            ),
                        )) => "unavailable",
                        _ => "update_unknown",
                    }
                };
                let saved = update_write(
                    store.clone(),
                    a,
                    Some(status),
                    crate::normalizers::trade::now_ms(),
                )
                .await
                .is_ok();
                let w = &runtime.worker;
                if !saved || status == "update_unknown" {
                    w.update_unknown.fetch_add(1, Ordering::Relaxed);
                } else if status == "applied" {
                    w.update_applied.fetch_add(1, Ordering::Relaxed);
                } else {
                    w.update_unavailable.fetch_add(1, Ordering::Relaxed);
                }
            }
        });
        true
    }
    pub(super) fn set_reference_reader(&self, reader: super::ReferenceReader) {
        *self.worker.ledger_reader.write() = Some(reader);
        let _ = self.worker.delivery_boot_ms.compare_exchange(
            0,
            crate::normalizers::trade::now_ms(),
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }
    pub(super) fn enqueue_actual_receipt(
        &self,
        signal: &ContractWhaleSignal,
        receipt: &crate::alerts::discord_delivery::DiscordDeliveryReceipt,
        webhook: &str,
        send_started: i64,
        ack: i64,
        payload: &serde_json::Value,
        used: Option<(&TraderCaseContext, i64)>,
    ) -> bool {
        if signal.symbol != "BTC"
            || signal.market_type
                != crate::contract_whale_monitor::types::ContractWhaleMarketType::Perp
            || signal.ts <= 0
            || signal.ts > send_started
            || send_started > ack
            || ack <= 0
        {
            return false;
        }
        let Ok(route) =
            crate::alerts::discord_delivery::confirmed_route_fingerprint(webhook, receipt)
        else {
            return false;
        };
        let phase =
            crate::contract_whale_monitor::behavior_process::behavior_phase_metadata(signal);
        let direction = if phase.is_some() {
            let text =
                crate::contract_whale_monitor::behavior_process::behavior_public_text(signal);
            if text.starts_with("[行为过程] 偏多 ·") {
                Direction::Bullish
            } else if text.starts_with("[行为过程] 偏空 ·") {
                Direction::Bearish
            } else {
                Direction::Unknown
            }
        } else {
            match signal.direction {
                crate::contract_whale_monitor::types::ContractWhaleDirection::Buy => {
                    Direction::Bullish
                }
                crate::contract_whale_monitor::types::ContractWhaleDirection::Sell => {
                    Direction::Bearish
                }
                _ => Direction::Unknown,
            }
        };
        let (case, grade, stage, identity) = if let Some(p) = phase {
            let stage = serde_json::to_value(p.state)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or("unassociated".into());
            (
                p.process_id.clone(),
                Some(p.process_id),
                stage,
                crate::contract_whale_monitor::behavior_process::BEHAVIOR_PROCESS_VERSION
                    .to_owned(),
            )
        } else {
            (
                format!("unassociated:{}", signal.id),
                None,
                "unassociated".into(),
                "unassociated_source_v1".into(),
            )
        };
        let reader = self.worker.ledger_reader.read().clone();
        let reference = reader
            .and_then(|read| read(ack))
            .filter(|p| {
                p.valid_at(ack)
                    && p.source == "monitor_btc_composite_mid"
                    && ack - p.source_at_ms <= 5000
            })
            .map(|p| {
                Metric::observed(
                    p.price,
                    "USD",
                    &p.source,
                    p.source_at_ms,
                    p.received_at_ms,
                    ack,
                )
            })
            .unwrap_or_else(|| Metric::unavailable("USD", "not_known_at_ack_within_5s"));
        let embeds = payload
            .get("embeds")
            .and_then(serde_json::Value::as_array)
            .filter(|v| v.len() <= 10)
            .cloned()
            .unwrap_or_default();
        let mut anchor = ContextAnchor {
            platform: "discord".into(),
            message_id: receipt.message_id.clone(),
            channel_id: receipt.channel_id.clone(),
            route_key: route,
            case_id: case,
            source_event_id: signal.id.clone(),
            stage,
            rule_version: VERSION.into(),
            delivery_ack_at_ms: ack,
            context_as_of_ms: None,
            direction,
            reference_price: reference,
            case_identity_version: identity,
            grade_process_id: grade,
            execution_process_id: None,
            association_status: "context_unavailable".into(),
            source_event_at_ms: signal.ts,
            send_started_at_ms: send_started,
            delivery_rule_version: signal
                .impact_grade_version
                .clone()
                .unwrap_or("unknown".into()),
            direction_basis: "delivered_pressure_hypothesis".into(),
            context_at_delivery: None,
            message_embeds: embeds,
        };
        if let Some((c, at)) = used {
            let mut linked = anchor.clone();
            linked.case_id = c.case_id.clone();
            linked.case_identity_version = "cwm_execution_process_v2".into();
            linked.execution_process_id = Some(c.execution_process_id.clone());
            linked.association_status = "context_attached_at_send".into();
            linked.context_as_of_ms = Some(at);
            linked.context_at_delivery = Some(c.clone());
            if repo::validate_anchor(&linked).is_ok() {
                anchor = linked;
            } else {
                self.worker
                    .ledger_coverage_incomplete
                    .store(true, Ordering::Relaxed);
            }
        }
        if repo::validate_anchor(&anchor).is_err()
            || serde_json::to_vec(&anchor).map_or(true, |j| j.len() > 65536)
        {
            self.worker
                .ledger_coverage_incomplete
                .store(true, Ordering::Relaxed);
            self.worker.ledger_overflow.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let mut queue = self
            .worker
            .ledger_queue
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if queue
            .iter()
            .any(|a| a.platform == anchor.platform && a.message_id == anchor.message_id)
        {
            return true;
        }
        if queue.len() >= 512 {
            self.worker
                .ledger_coverage_incomplete
                .store(true, Ordering::Relaxed);
            self.worker.ledger_overflow.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        queue.push_back(anchor);
        *self.worker.ledger_idle_until.lock() = None;
        self.worker.ledger_enqueued.fetch_add(1, Ordering::Relaxed);
        true
    }
    pub fn schedule_ledger(&self, store: SqliteStore, now: i64) -> bool {
        // This is a monotonic idle-discovery bound, not a market-time clock.
        // New receipt intake always bypasses it; existing pending jobs retain
        // their original 250ms scheduling cadence and operation-owned reader.
        if now > 0 && self.worker.initialized.read().as_deref() == Some(store.path())
            && self.worker.ledger_queue.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
            && self.worker.ledger_idle_until.lock().is_some_and(|until| Instant::now() < until)
        {
            self.worker.ledger_idle_skips.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        if now <= 0
            || self
                .worker
                .ledger_busy
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
        {
            return false;
        }
        let runtime = self.clone();
        let queued = Instant::now();
        tokio::task::spawn_blocking(move || {
            let _guard = LedgerGuard(runtime.worker.clone());
            let w = &runtime.worker;
            let end = queued + Duration::from_millis(250);
            let batch = w
                .ledger_queue
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>();
            let mut handled = Vec::new();
            let write_phase=std::cell::Cell::new(LedgerPhase::WriterAdmission);
            let write=if batch.is_empty() && w.initialized.read().as_deref()==Some(store.path()) {Ok(Some(()))} else {store.with_research_preflight(|c,gate|{
                write_phase.set(LedgerPhase::Anchor(repo::AnchorWritePhase::IntakeCapacity));
                let read_deadline=crate::contract_whale_monitor::read_deadline::OwnedConnectionDeadline::new(c,end);
                let prepared=gate.prepare(||{
                    c.busy_timeout(Duration::from_millis(5))?;
                    c.execute_batch("PRAGMA query_only=ON")?;
                    repo::IntakeCapacity::prepare(c,read_deadline.end())
                })?;
                read_deadline.check()?;
                drop(read_deadline);
                write_phase.set(LedgerPhase::WriterAdmission);
                gate.try_write(||{
                write_phase.set(LedgerPhase::WriterSetup);
                let deadline=crate::contract_whale_monitor::read_deadline::OwnedConnectionDeadline::new(c,end.min(Instant::now()+Duration::from_millis(100)));
                c.busy_timeout(Duration::from_millis(5))?;
                c.execute_batch("PRAGMA query_only=OFF; PRAGMA synchronous=NORMAL;PRAGMA wal_autocheckpoint=4096;PRAGMA foreign_keys=ON")?;
                deadline.check()?;
                let mut prepared=if w.initialized.read().as_deref()!=Some(store.path()){
                    write_phase.set(LedgerPhase::Initialize);prepared.initialize(deadline.end())?
                }else{prepared};
                for a in &batch {
                    write_phase.set(LedgerPhase::AnchorStart);deadline.check()?;
                    match prepared.record_anchor(a,|phase|write_phase.set(LedgerPhase::Anchor(phase)))? {
                        repo::AnchorWriteStatus::Written=>{w.ledger_persisted.fetch_add(1,Ordering::Relaxed);},
                        repo::AnchorWriteStatus::IntakeOverflow=>{w.ledger_overflow.fetch_add(1,Ordering::Relaxed);w.ledger_coverage_incomplete.store(true,Ordering::Relaxed);},
                        repo::AnchorWriteStatus::Duplicate=>{},
                    }
                    handled.push((a.platform.clone(),a.message_id.clone()));
                    #[cfg(test)]
                    if let Some(hook)=w.after_ledger_anchor_handled.lock().unwrap().take(){hook();}
                }
                write_phase.set(LedgerPhase::AnchorFinalize);deadline.check()?;Ok(())
                })
            })};
            let write_ok = matches!(&write, Ok(Some(())));
            if write_ok {
                *w.initialized.write() = Some(store.path().to_path_buf());
            } else {
                record_ledger_failure(w,write_phase.get(),ledger_write_error(&write));
            }
            // Each handled key has already returned a committed/duplicate
            // terminal result. A later item or final deadline can still fail;
            // retain only the unhandled suffix for the next bounded attempt.
            // Do this after releasing the writer, preserving lock order.
            if !handled.is_empty() {
                let mut queue = w.ledger_queue.lock().unwrap_or_else(|e| e.into_inner());
                queue.retain(|a| {
                    !handled
                        .iter()
                        .any(|(p, m)| p == &a.platform && m == &a.message_id)
                });
            }
            if Instant::now() < end {
                let result = (|| -> anyhow::Result<_> {
                    let c = Connection::open_with_flags(
                        store.path(),
                        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                            | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
                    )?;
                    c.busy_timeout(Duration::from_millis(5))?;
                    let deadline = ReadDeadline::new(&c, end);
                    deadline.check()?;
                    let outcomes = repo::prepare_due(&c, now, deadline.end())?;
                    let pending: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM contract_trader_context_outcomes WHERE status='pending')", [], |r| r.get(0))?;
                    deadline.check()?;
                    Ok((outcomes, pending))
                })();
                if let Ok((mut outcomes, pending)) = result {
                    *w.ledger_idle_until.lock() = if !pending && write_ok {
                        Some(Instant::now() + Duration::from_secs(5))
                    } else { None };
                    let completed_at = now
                        .saturating_add(queued.elapsed().as_millis().min(i64::MAX as u128) as i64);
                    for o in &mut outcomes {
                        o.evaluated_at_ms = Some(completed_at);
                    }
                    if !outcomes.is_empty() {
                        let result=store.try_with_write_connection(|c|{let deadline=crate::contract_whale_monitor::read_deadline::OwnedConnectionDeadline::new(c,end.min(Instant::now()+Duration::from_millis(100)));c.busy_timeout(Duration::from_millis(5))?;c.execute_batch("PRAGMA synchronous=NORMAL;PRAGMA wal_autocheckpoint=4096;PRAGMA foreign_keys=ON")?;deadline.check()?;repo::commit_outcomes(c,&outcomes,deadline.end())?;deadline.check()?;Ok(())});
                        if !matches!(result, Ok(Some(()))) {
                            record_ledger_failure(w,LedgerPhase::OutcomeWrite,ledger_write_error(&result));
                        }
                    }
                } else {
                    *w.ledger_idle_until.lock() = None;
                    let code=result.as_ref().err().map_or("operation_failed",work_error_code);
                    record_ledger_failure(w,LedgerPhase::DuePrepare,code);
                }
            }
            w.ledger_work_ms
                .store(queued.elapsed().as_millis() as u64, Ordering::Relaxed);
            if Instant::now() >= end {
                w.ledger_over_budget.fetch_add(1, Ordering::Relaxed);
            }
        });
        true
    }
}

#[cfg(test)]
mod venue_price_intake_tests {
    use super::*;
    #[tokio::test]
    async fn real_execution_bus_reaches_existing_intake_then_next_transaction_confirmation(){
        use crate::{market_data::{event_bus::MarketDataBus,execution_stream::{ExecutionStreamEvent,VisibleExecutionTrade,ExecutionProvenance,ExecutionMarket}},types::market::{NormalizedTrade,Venue,AggressorSide}};
        let path=std::env::temp_dir().join(format!("context-venue-intake-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        store.with_write_connection(|c|{repo::initialize(c)?;Ok(())}).unwrap();
        let bus=MarketDataBus::new(32);let service=super::super::venue_prices::PriceObservationService::new(bus.clone());service.start();
        let rt=TraderContextRuntime::default();*rt.worker.price_observer.write()=Some(service.observer.clone());
        let now=crate::normalizers::trade::now_ms();
        bus.publish_execution(ExecutionStreamEvent::Trade(VisibleExecutionTrade{trade:NormalizedTrade{venue:Venue::Binance,symbol:"BTC-PERP".into(),ts:now,
            price:100000.0,size_btc:1.0,size_usd:100000.0,aggressor_side:AggressorSide::Buy,trade_id:Some(now.to_string())},
            provenance:ExecutionProvenance{market:ExecutionMarket::BinanceUsdsPerpetual,provider_symbol:"BTCUSDT".into(),epoch:1,
                received_at_ms:now,event_time_ms:now,transaction_time_ms:now},total_quantity:1.0,normal_quantity:1.0}));
        tokio::time::timeout(Duration::from_secs(1),async{while service.observer.lock().batch().is_empty(){tokio::task::yield_now().await;}}).await.unwrap();
        let frozen=service.observer.lock().work_if_active().unwrap();
        let failures_before=rt.diagnostics().failures;
        store.with_write_connection(|c|{c.execute_batch("CREATE TRIGGER reject_venue_price BEFORE INSERT ON contract_trader_context_venue_price_batches BEGIN SELECT RAISE(ABORT,'test_venue_price_rejected'); END")?;Ok(())}).unwrap();
        let now=crate::normalizers::trade::now_ms();
        assert!(rt.schedule(store.clone(),now,now,vec![],vec![]));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        let read=Connection::open(&path).unwrap();
        assert_eq!(read.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_batches",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        let failed=rt.diagnostics();assert_eq!(failed.failures,failures_before+1);
        let failure=failed.last_run.as_ref().unwrap();
        assert_eq!(failure.status,"failed");assert_eq!(failure.phase,"intake");
        assert_eq!(failure.error_code.as_deref(),Some("storage_unavailable"));
        assert_eq!(service.observer.lock().work_if_active().unwrap(),frozen);
        assert!(service.observer.lock().activated_batches(i64::MAX).is_empty());
        store.with_write_connection(|c|{c.execute_batch("DROP TRIGGER reject_venue_price")?;Ok(())}).unwrap();
        let now=crate::normalizers::trade::now_ms();
        assert!(rt.schedule(store.clone(),now,now,vec![],vec![]));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        assert_eq!(read.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_batches",[],|r|r.get::<_,i64>(0)).unwrap(),1,"actual intake diagnostic: {:?}",rt.diagnostics().last_run);
        assert_eq!(read.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_confirmations",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        assert!(service.observer.lock().activated_batches(i64::MAX).is_empty());
        let now=crate::normalizers::trade::now_ms();assert!(rt.schedule(store.clone(),now,now,vec![],vec![]));assert!(rt.wait_idle(Duration::from_secs(3)).await);
        assert_eq!(read.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_confirmations",[],|r|r.get::<_,i64>(0)).unwrap(),1);
        assert_eq!(service.observer.lock().activated_batches(i64::MAX).len(),1);
        assert!(service.observer.lock().activated_batches(now).is_empty());service.stop();
        drop(read);drop(store);drop(rt);drop(service);
        // Only this UUID-owned fixture and its SQLite sidecars are eligible.
        for file in [path.clone(),std::path::PathBuf::from(format!("{}-wal",path.display())),std::path::PathBuf::from(format!("{}-shm",path.display()))] {
            assert!(file.starts_with(std::env::temp_dir()));
            if let Err(error)=std::fs::remove_file(file){assert_eq!(error.kind(),std::io::ErrorKind::NotFound,"fixture cleanup must report unexpected failures");}
        }
    }
}
