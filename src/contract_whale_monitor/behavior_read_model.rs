//! Frozen compatibility projection, computed by the observation worker, never GET.
use super::behavior_evaluation_runtime::load_shadow_sources_before;
use super::execution_process::{build_execution_processes_before, ExecutionPricePoint};
use super::read_deadline::ReadDeadline;
use super::trader_context::types::ContextSourceTiming;
use super::{
    behavior_evaluation,
    behavior_grade::{canonical_grade_version, BTC_BEHAVIOR_GRADE_POLICY},
    behavior_process::{build_behavior_processes, BEHAVIOR_PROCESS_VERSION},
    execution_process::{ExecutionProcess, EXECUTION_PROCESS_VERSION},
    types::ContractWhaleSignal,
};
use crate::storage::SqliteStore;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const MAX_AGE_MS: i64 = 15_000;
const WORK_BUDGET: Duration = Duration::from_secs(1);
const HISTORY_REFRESH_MS: i64 = 30_000;
const HISTORY_MAX_AGE_MS: i64 = 60_000;
const HISTORY_BUDGET: Duration = Duration::from_secs(3);

const SOURCE_PHASES: [&str; 8] = ["queue", "connection_setup", "source_read", "shadow_read",
    "price_read", "graph_compute", "snapshot_copy", "other_source"];
const OTHER_SOURCE: usize = 7;

/// Accumulate full durations before quantizing, including gaps between the
/// named operations. Every snapshot closes all intervals at the same Instant.
struct SourceTrace {
    queued: Instant,
    mark: Instant,
    phase: usize,
    durations: [Option<Duration>; 8],
}
impl SourceTrace {
    fn new(queued: Instant, began: Instant) -> Self {
        let mut durations = [None; 8];
        durations[0] = Some(began.duration_since(queued));
        Self { queued, mark: began, phase: OTHER_SOURCE, durations }
    }
    fn enter(&mut self, phase: usize) {
        let at = Instant::now();
        self.durations[self.phase] = Some(self.durations[self.phase].unwrap_or_default()
            .saturating_add(at.duration_since(self.mark)));
        self.mark = at;
        self.phase = phase;
    }
    fn snapshot(&self, at: Instant) -> ContextSourceTiming {
        let mut parts = self.durations;
        parts[self.phase] = Some(parts[self.phase].unwrap_or_default()
            .saturating_add(at.duration_since(self.mark)));
        let ms = parts.map(|part| part.map(|d| d.as_millis().min(u64::MAX as u128) as u64));
        ContextSourceTiming { queue: ms[0], connection_setup: ms[1], source_read: ms[2],
            shadow_read: ms[3], price_read: ms[4], graph_compute: ms[5], snapshot_copy: ms[6],
            other_source: ms[7], source_total: at.duration_since(self.queued)
                .as_millis().min(u64::MAX as u128) as u64 }
    }
}
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceDiagnostic {
    cutoff_ms: i64,
    phase: &'static str,
    status: &'static str,
    error_code: Option<&'static str>,
    timings: ContextSourceTiming,
}
#[derive(Default)]
struct SourceHistory {
    last: Option<SourceDiagnostic>,
    last_failure: Option<SourceDiagnostic>,
}
fn source_error_code(error: &anyhow::Error) -> &'static str {
    if let Some(rusqlite::Error::SqliteFailure(e, _)) = error.downcast_ref::<rusqlite::Error>() {
        return match e.code {
            rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked => "storage_busy",
            rusqlite::ErrorCode::OperationInterrupted => "storage_interrupted",
            _ => "storage_unavailable",
        };
    }
    if error.downcast_ref::<rusqlite::Error>().is_some() { return "storage_unavailable"; }
    if error.downcast_ref::<serde_json::Error>().is_some() { return "payload_invalid"; }
    match error.to_string().as_str() {
        "display_queue_budget_exceeded" => "queue_budget",
        "display_budget_exceeded" | "research_capture_budget_exceeded" => "source_budget",
        "historical_source_mismatch" => "source_mismatch",
        "historical_payload_oversized" | "historical_cohort_oversized" => "observation_limit",
        _ => "operation_failed",
    }
}

#[derive(Clone, Default)]
pub struct Runtime {
    inner: Arc<CacheState>,
}
#[derive(Default)]
struct CacheState {
    busy: AtomicBool,
    skipped: AtomicU64,
    failures: AtomicU64,
    over_budget: AtomicU64,
    last_work_ms: AtomicU64,
    last_queue_ms: AtomicU64,
    source_history: parking_lot::RwLock<SourceHistory>,
    cached: parking_lot::RwLock<Option<Value>>,
    history_busy: AtomicBool,
    history_attempt_at: AtomicI64,
    history_failures: AtomicU64,
    history_last_work_ms: AtomicU64,
    history_cached: parking_lot::RwLock<Option<(i64, Value)>>,
    #[cfg(test)]
    before_projection: std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>>,
    #[cfg(test)]
    before_history: std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>>,
    #[cfg(test)]
    source_stage_hook: std::sync::Mutex<Option<Box<dyn FnMut(&'static str) + Send>>>,
    #[cfg(test)]
    source_cost_sample: std::sync::Mutex<Option<([Option<Duration>; 8], Duration)>>,
}
struct CacheGuard(Arc<CacheState>);
impl Drop for CacheGuard {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::Release)
    }
}
struct HistoryGuard(Arc<CacheState>);
impl Drop for HistoryGuard {
    fn drop(&mut self) {self.0.history_busy.store(false, Ordering::Release);}
}

impl Runtime {
    /// Detached from the research worker's busy lifetime and writer lock.
    /// A slow/invalid historical display cannot suppress a later research tick.
    pub fn schedule(
        &self,
        store: SqliteStore,
        cutoff: i64,
        clock: i64,
        scoped_sources: Vec<ContractWhaleSignal>,
        prices: Vec<ExecutionPricePoint>,
        processes: Vec<ExecutionProcess>,
    ) -> bool {
        self.schedule_inner(
            store,
            cutoff,
            clock,
            scoped_sources,
            prices,
            processes,
            None,
            false,
        )
    }
    pub fn schedule_with_context(
        &self,
        store: SqliteStore,
        cutoff: i64,
        clock: i64,
        sources: Vec<ContractWhaleSignal>,
        prices: Vec<ExecutionPricePoint>,
        processes: Vec<ExecutionProcess>,
        context: super::trader_context::TraderContextRuntime,
    ) -> bool {
        self.schedule_inner(
            store,
            cutoff,
            clock,
            sources,
            prices,
            processes,
            Some(context),
            false,
        )
    }
    /// The existing timer may refresh committed public inputs even while its
    /// independent research writer is busy. No HTTP caller owns this work.
    pub(crate) fn schedule_current(
        &self, store: SqliteStore, cutoff: i64, clock: i64,
        context: super::trader_context::TraderContextRuntime,
    ) -> bool {
        self.schedule_inner(store, cutoff, clock, vec![], vec![], vec![], Some(context), true)
    }
    fn schedule_inner(
        &self,
        store: SqliteStore,
        cutoff: i64,
        clock: i64,
        scoped_sources: Vec<ContractWhaleSignal>,
        prices: Vec<ExecutionPricePoint>,
        processes: Vec<ExecutionProcess>,
        context: Option<super::trader_context::TraderContextRuntime>,
        from_storage: bool,
    ) -> bool {
        if self
            .inner
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            self.inner.skipped.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let state = self.inner.clone();
        let history_store = store.clone();
        let queued = Instant::now();
        tokio::task::spawn_blocking(move || {
            let _guard = CacheGuard(state.clone());
            let started = Instant::now();
            let mut source_trace = SourceTrace::new(queued, started);
            let mut source_run = None;
            state.last_queue_ms.store(
                queued.elapsed().as_millis().min(u64::MAX as u128) as u64,
                Ordering::Relaxed,
            );
            #[cfg(test)]
            if let Some(hook) = state.before_projection.lock().unwrap().take() {
                hook()
            }
            let result = (|| -> anyhow::Result<Value> {
                anyhow::ensure!(
                    queued.elapsed() < WORK_BUDGET,
                    "display_queue_budget_exceeded"
                );
                source_trace.enter(1);
                let mut conn = Connection::open_with_flags(
                    store.path(),
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                        | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
                )?;
                conn.busy_timeout(Duration::from_millis(200))?;
                let deadline = ReadDeadline::new(&conn, queued + WORK_BUDGET);
                deadline.check()?;
                let tx = conn.transaction()?;
                // Freeze bounded public rows, then release the WAL read snapshot
                // before doing historical process computation.
                source_trace.enter(2);
                #[cfg(test)]
                source_test_hook(&state, "source_read");
                let rows = read_sources(&tx, cutoff.saturating_sub(14_400_000), cutoff, &deadline)?;
                source_trace.enter(OTHER_SOURCE);
                let mut complete = rows.clone();
                source_trace.enter(3);
                #[cfg(test)]
                source_test_hook(&state, "shadow_read");
                complete.extend(load_shadow_sources_before(
                    &tx,
                    cutoff.saturating_sub(14_400_000),
                    cutoff,
                    Some(deadline.end()),
                )?);
                source_trace.enter(OTHER_SOURCE);
                // Prices and sources come from the same committed WAL view;
                // received_at <= cutoff remains enforced by the original loader.
                let current_prices = if from_storage {
                    source_trace.enter(4);
                    #[cfg(test)]
                    source_test_hook(&state, "price_read");
                    Some(super::behavior_evaluation_runtime::load_execution_prices(
                        &tx, cutoff.saturating_sub(7_200_000), cutoff)?)
                } else { None };
                source_trace.enter(OTHER_SOURCE);
                tx.commit()?;
                deadline.check()?;
                let same = !from_storage && complete.len() == scoped_sources.len()
                    && complete.iter().zip(&scoped_sources).all(|(a, b)| {
                        a.id == b.id
                            && a.ts == b.ts
                            && super::execution_process::causal_fingerprint(a)
                                == super::execution_process::causal_fingerprint(b)
                    });
                deadline.check()?;
                let historical = if same {
                    None
                } else {
                    source_trace.enter(5);
                    #[cfg(test)]
                    source_test_hook(&state, "graph_compute");
                    Some(
                        build_execution_processes_before(
                            &complete,
                            current_prices.as_deref().unwrap_or(&prices),
                            cutoff,
                            deadline.end(),
                        )
                        .ok_or_else(|| anyhow::anyhow!("display_budget_exceeded"))?,
                    )
                };
                source_trace.enter(OTHER_SOURCE);
                let mut execution = historical.unwrap_or(processes);
                deadline.check()?;
                let observed_clock = clock
                    .saturating_add(queued.elapsed().as_millis().min(i64::MAX as u128) as i64);
                if from_storage {
                    super::behavior_evaluation_runtime::retract_expired_processes(&mut execution, observed_clock);
                }
                if let Some(context) = &context {
                    source_trace.enter(6);
                    #[cfg(test)]
                    source_test_hook(&state, "snapshot_copy");
                    let sources = complete;
                    let processes = execution.to_vec();
                    deadline.check()?;
                    source_trace.enter(OTHER_SOURCE);
                    let observed_clock = clock
                        .saturating_add(queued.elapsed().as_millis().min(i64::MAX as u128) as i64);
                    let source_at = Instant::now();
                    let timing = source_trace.snapshot(source_at);
                    #[cfg(test)]
                    {
                        let mut parts = source_trace.durations;
                        parts[source_trace.phase] = Some(parts[source_trace.phase].unwrap_or_default()
                            .saturating_add(source_at.duration_since(source_trace.mark)));
                        *state.source_cost_sample.lock().unwrap() =
                            Some((parts, source_at.duration_since(source_trace.queued)));
                    }
                    source_run = Some(SourceDiagnostic {cutoff_ms: cutoff, phase: "completed",
                        status: "completed", error_code: None, timings: timing});
                    context.schedule_after_source_read_timed(
                        store.clone(),
                        cutoff,
                        observed_clock,
                        sources,
                        processes,
                        deadline.end(),
                        timing,
                    );
                }
                if source_run.is_none() {
                    source_run = Some(SourceDiagnostic {cutoff_ms: cutoff, phase: "completed",
                        status: "completed", error_code: None,
                        timings: source_trace.snapshot(Instant::now())});
                }
                let tx = conn.transaction()?;
                let metadata = read_metadata(&tx, &rows, &execution, cutoff, &deadline)?;
                tx.commit()?;
                deadline.check()?;
                if from_storage {
                    super::behavior_evaluation_runtime::retract_expired_processes(&mut execution,
                        clock.saturating_add(queued.elapsed().as_millis().min(i64::MAX as u128) as i64));
                }
                let value = finish_projection(metadata, &rows, &execution, cutoff, &deadline)?;
                deadline.check()?;
                Ok(value)
            })();
            let source_run = source_run.unwrap_or_else(|| {
                let at = Instant::now();
                SourceDiagnostic {cutoff_ms: cutoff, phase: SOURCE_PHASES[source_trace.phase],
                    status: if at >= queued + WORK_BUDGET {"over_budget"} else {"failed"},
                    error_code: result.as_ref().err().map(source_error_code),
                    timings: source_trace.snapshot(at)}
            });
            {
                let mut history = state.source_history.write();
                if source_run.status != "completed" {history.last_failure = Some(source_run.clone());}
                history.last = Some(source_run);
            }
            let elapsed = started.elapsed();
            let work_ms = elapsed.as_millis().min(u64::MAX as u128) as u64;
            state.last_work_ms.store(work_ms, Ordering::Relaxed);
            let total_ms = queued.elapsed().as_millis().min(i64::MAX as u128) as i64;
            let finished = clock.saturating_add(total_ms);
            if queued.elapsed() >= WORK_BUDGET {
                state.over_budget.fetch_add(1, Ordering::Relaxed);
            } else if let Ok(mut value) = result {
                if finished < cutoff.saturating_add(MAX_AGE_MS) {
                    value["calculatedAtMs"] = json!(finished);
                    value["publishedAtMs"] = json!(finished);
                    let mut cached = state.cached.write();
                    if cached
                        .as_ref()
                        .and_then(|v| v["asOfMs"].as_i64())
                        .is_none_or(|at| at < cutoff)
                    {
                        *cached = Some(value);
                    }
                    drop(cached);
                }
            } else {
                state.failures.fetch_add(1, Ordering::Relaxed);
            }
        });
        self.schedule_history(history_store, clock);
        true
    }

    /// Retained audit/results have their own connection, budget and clock. They
    /// never own the live projection guard or its transaction. Failures remain
    /// throttled, so a slow archive cannot turn into a five-second retry storm.
    fn schedule_history(&self, store: SqliteStore, clock: i64) -> bool {
        let state = &self.inner;
        if clock <= 0 || clock.saturating_sub(state.history_attempt_at.load(Ordering::Acquire)) < HISTORY_REFRESH_MS
            || state.history_busy.compare_exchange(false,true,Ordering::AcqRel,Ordering::Acquire).is_err() {return false;}
        state.history_attempt_at.store(clock,Ordering::Release);
        let state = state.clone();
        let queued=Instant::now();
        tokio::task::spawn_blocking(move || {
            let _guard=HistoryGuard(state.clone());
            let end=queued+HISTORY_BUDGET;
            let result=(|| -> anyhow::Result<(i64,Value)> {
                anyhow::ensure!(Instant::now()<end,"history_queue_budget_exceeded");
                #[cfg(test)]
                if let Some(hook)=state.before_history.lock().unwrap().take(){hook();}
                anyhow::ensure!(Instant::now()<end,"history_queue_budget_exceeded");
                let mut conn=Connection::open_with_flags(store.path(),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY|rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
                conn.busy_timeout(Duration::from_millis(100))?;
                let deadline=ReadDeadline::new(&conn,end);
                deadline.check()?;
                let tx=conn.transaction()?;
                // Pin the WAL snapshot before assigning its observation time.
                tx.query_row("SELECT COUNT(*) FROM sqlite_master",[],|r|r.get::<_,i64>(0))?;
                let at=crate::normalizers::trade::now_ms();
                let diagnostics=super::behavior_diagnostics::summary(&tx,at)?;
                deadline.check()?;
                let evaluation=behavior_evaluation::summary(&tx)?;
                deadline.check()?;
                tx.commit()?;
                deadline.check()?;
                Ok((at,json!({"diagnostics":diagnostics,"evaluationSummary":evaluation})))
            })();
            state.history_last_work_ms.store(queued.elapsed().as_millis().min(u64::MAX as u128)as u64,Ordering::Relaxed);
            match result {
                Ok(value) if Instant::now()<end => {*state.history_cached.write()=Some(value);}
                _ => {state.history_failures.fetch_add(1,Ordering::Relaxed);}
            }
        });
        true
    }

    fn attach_history(&self, result: &mut Value, now: i64) {
        result["diagnostics"]=Value::Null;
        result["evaluationSummary"]=Value::Null;
        result["historicalSummaryState"]=json!("warming_up");
        result["historicalSummarySemantics"]=json!("retained_audit_and_results_including_price_quality_frozen_at_independent_asof");
        let cached=self.inner.history_cached.read();
        let Some((at,fields))=cached.as_ref() else {
            if self.inner.history_failures.load(Ordering::Relaxed)>0 {result["historicalSummaryState"]=json!("unavailable");}
            return;
        };
        result["historicalSummaryAsOfMs"]=json!(at);
        result["historicalSummaryExpiresAtMs"]=json!(at.saturating_add(HISTORY_MAX_AGE_MS));
        let source_cutoff=result["asOfMs"].as_i64().unwrap_or(0);
        if *at<=0 || *at>now || *at>source_cutoff || now.saturating_sub(*at)>=HISTORY_MAX_AGE_MS {
            result["historicalSummaryState"]=json!(if *at>now||*at>source_cutoff {"unavailable"} else {"stale"});
            return;
        }
        result["historicalSummaryState"]=json!("fresh");
        result["diagnostics"]=fields["diagnostics"].clone();
        result["evaluationSummary"]=fields["evaluationSummary"].clone();
    }

    pub fn snapshot(&self, now: i64) -> Option<Value> {
        let mut result = self.inner.cached.read().clone()?;
        if result["asOfMs"]
            .as_i64()
            .is_none_or(|at| at <= 0 || at > now || now.saturating_sub(at) >= MAX_AGE_MS)
            || result["expiresAtMs"]
                .as_i64()
                .is_none_or(|until| until <= now)
        {
            result["dataState"] = json!("stale");
            result["errorCode"] = json!("snapshot_expired");
            result["items"] = json!([]);
            result["executionProcesses"] = json!([]);
            result["hunterCases"] = Value::Null;
        }
        result["readModelMetrics"] = self.metrics();
        self.attach_history(&mut result,now);
        Some(result)
    }

    pub fn metrics(&self) -> Value {
        let source = self.inner.source_history.read();
        json!({"busy":self.inner.busy.load(Ordering::Relaxed),
            "skipped":self.inner.skipped.load(Ordering::Relaxed),"failures":self.inner.failures.load(Ordering::Relaxed),
            "overBudget":self.inner.over_budget.load(Ordering::Relaxed),"lastWorkMs":self.inner.last_work_ms.load(Ordering::Relaxed),
            "lastQueueMs":self.inner.last_queue_ms.load(Ordering::Relaxed),"budgetMs":1000,
            "lastSourceRun":source.last,"lastSourceFailure":source.last_failure,
            "historyBusy":self.inner.history_busy.load(Ordering::Relaxed),
            "historyFailures":self.inner.history_failures.load(Ordering::Relaxed),
            "historyLastWorkMs":self.inner.history_last_work_ms.load(Ordering::Relaxed),
            "historyBudgetMs":3000,"historyRefreshMs":HISTORY_REFRESH_MS})
    }

    #[cfg(test)]
    pub(crate) fn pause_next(&self, hook: Box<dyn FnOnce() + Send>) {
        *self.inner.before_projection.lock().unwrap() = Some(hook);
    }

    #[cfg(test)]
    pub(crate) async fn wait_idle(&self, timeout: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + timeout;
        while self.inner.busy.load(Ordering::Acquire) && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        !self.inner.busy.load(Ordering::Acquire)
    }
}

#[cfg(test)]
fn source_test_hook(state: &CacheState, phase: &'static str) {
    if let Some(hook) = state.source_stage_hook.lock().unwrap().as_mut() {
        hook(phase);
    }
}

fn read_sources(
    connection: &Connection,
    from: i64,
    cutoff: i64,
    deadline: &ReadDeadline,
) -> anyhow::Result<Vec<ContractWhaleSignal>> {
    let mut statement=connection.prepare("SELECT signal_id,ts,CASE WHEN length(CAST(payload_json AS BLOB))<=262144 THEN payload_json ELSE NULL END FROM contract_whale_signals_history WHERE market_type='perp' AND symbol='BTC' AND ts>=?1 AND ts<?2 ORDER BY ts DESC,signal_id DESC LIMIT 200")?;
    let mut rows = statement.query(params![from, cutoff])?;
    let mut result = Vec::new();
    let mut bytes = 0usize;
    while let Some(row) = rows.next()? {
        deadline.check()?;
        let payload = row
            .get::<_, Option<String>>(2)?
            .ok_or_else(|| anyhow::anyhow!("historical_payload_oversized"))?;
        bytes = bytes.saturating_add(payload.len());
        anyhow::ensure!(bytes <= 32 * 1024 * 1024, "historical_cohort_oversized");
        let source: ContractWhaleSignal = serde_json::from_str(&payload)?;
        anyhow::ensure!(
            source.id == row.get::<_, String>(0)?
                && source.ts == row.get::<_, i64>(1)?
                && source.symbol == "BTC"
                && source.market_type == super::types::ContractWhaleMarketType::Perp,
            "historical_source_mismatch"
        );
        result.push(source);
    }
    deadline.check()?;
    Ok(result)
}

struct ProjectionMetadata {
    fields: Value,
    grades: std::collections::BTreeMap<String, (String, Value)>,
    grade_version: String,
}

fn read_metadata(
    connection: &Connection,
    rows: &[ContractWhaleSignal],
    execution_processes: &[ExecutionProcess],
    at: i64,
    deadline: &ReadDeadline,
) -> anyhow::Result<ProjectionMetadata> {
    deadline.check()?;
    let grade_version = canonical_grade_version(
        "BTC",
        &super::config::contract_whale_runtime_config()
            .impact_grade_v3
            .grade_version,
    );
    let mut result = json!({"readOnly":true,"analysisOnly":true,"executionEnabled":false,
  "symbol":"BTC","serverTime":at,"asOfMs":at,"evidenceCutoffMs":at,"expiresAtMs":at.saturating_add(MAX_AGE_MS),
  "behaviorVersion":BEHAVIOR_PROCESS_VERSION,"dataState":"fresh","items":[],
  "sourceBasis":"raw_persisted_event_time_evidence","forecastShadowOnly":true,"targetHorizonSec":900,"targetMoveUsd":500});
    let ids = rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>();
    let mut grades = std::collections::BTreeMap::new();
    let mut statement = connection.prepare("SELECT event_id, grade, CASE WHEN length(CAST(evidence_json AS BLOB))<=262144 THEN evidence_json ELSE NULL END FROM contract_event_impact_grades
            WHERE grade_version=?1 AND symbol='BTC' AND state='confirmed'
            AND event_id IN (SELECT value FROM json_each(?2)) LIMIT 200")?;
    let values = statement.query_map(
        params![grade_version, serde_json::to_string(&ids)?],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        },
    )?;
    let mut grade_bytes = 0usize;
    for value in values {
        deadline.check()?;
        let (id, grade, evidence) = value?;
        let evidence = evidence.ok_or_else(|| anyhow::anyhow!("grade_payload_oversized"))?;
        grade_bytes = grade_bytes.saturating_add(evidence.len());
        anyhow::ensure!(grade_bytes <= 32 * 1024 * 1024, "grade_cohort_oversized");
        let evidence: Value = serde_json::from_str(&evidence)?;
        let rating = &evidence["behaviorRating"];
        if matches!(grade.as_str(), "C" | "B" | "A" | "S")
            && rating["policyVersion"].as_str() == Some(BTC_BEHAVIOR_GRADE_POLICY)
            && rating["sourceEventId"].as_str() == Some(id.as_str())
            && rows.iter().any(|row| {
                row.id == id && rating["causalCutoffMs"].as_i64() == Some(row.ts.saturating_add(1))
            })
        {
            grades.insert(id, (grade, rating.clone()));
        }
    }
    deadline.check()?;
    let candidate_audit =
        crate::contract_whale_monitor::behavior_diagnostics::recent(&connection, 20).ok();
    deadline.check()?;
    let raw_observer = crate::contract_whale_monitor::raw_execution_observer::recent(
        &connection,
        at,
        &execution_processes,
    )
    .ok();
    deadline.check()?;
    let hunter_cases =
        crate::contract_whale_monitor::hunter_case_ledger::recent(&connection, at).ok();
    deadline.check()?;
    let passive_discovery =
        crate::contract_whale_monitor::hunter_observer::recent(&connection, at).ok();
    result["rawExecutionObserver"] = json!(raw_observer);
    result["hunterCases"] = json!(hunter_cases);
    result["passiveDiscovery"] = json!(passive_discovery);
    result["executionVersion"] = json!(EXECUTION_PROCESS_VERSION);
    result["candidateAudit"] = json!(candidate_audit.unwrap_or_default());

    deadline.check()?;
    Ok(ProjectionMetadata {
        fields: result,
        grades,
        grade_version,
    })
}

fn finish_projection(
    metadata: ProjectionMetadata,
    rows: &[ContractWhaleSignal],
    execution_processes: &[ExecutionProcess],
    at: i64,
    deadline: &ReadDeadline,
) -> anyhow::Result<Value> {
    let ProjectionMetadata {
        fields: mut result,
        grades,
        grade_version,
    } = metadata;
    let mut execution = Vec::with_capacity(execution_processes.len());
    for process in execution_processes {
        deadline.check()?;
        execution.push(serde_json::to_value(process)?);
    }
    result["executionProcesses"] = json!(execution);
    deadline.check()?;
    let processes = build_behavior_processes(&rows, at);
    let mut items = Vec::with_capacity(processes.len());
    for process in &processes {
        deadline.check()?;
        let mut item = json!(process);
        if let Some((grade, rating)) = grades.get(&process.latest_source_event_id) {
            item["behaviorGrade"] = json!(grade);
            item["behaviorGradeVersion"] = json!(grade_version);
            item["behaviorRating"] = rating.clone();
        }
        items.push(item);
    }
    result["items"] = json!(items);
    result["dataState"] = json!("fresh");
    result["sourceObservationCount"] = json!(rows.len());

    deadline.check()?;
    Ok(result)
}

#[cfg(test)]
mod queue_tests {
    use super::*;
    async fn wait_history_idle(runtime: &Runtime) {
        tokio::time::timeout(Duration::from_secs(3), async {
            while runtime.inner.history_busy.load(Ordering::Acquire) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("historical fixture worker must finish before cleanup");
    }
    #[tokio::test]
    async fn historical_summary_is_not_on_the_live_projection_deadline() {
        let path = std::env::temp_dir().join(format!("display-history-{}.sqlite", uuid::Uuid::new_v4()));
        let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
        store.migrate().unwrap();
        let runtime = Runtime::default();
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        *runtime.inner.before_history.lock().unwrap()=Some(Box::new(move || {
            let _ = ready_tx.send(());
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        }));
        let at = crate::normalizers::trade::now_ms();
        assert!(runtime.schedule(store.clone(), at, at, vec![], vec![], vec![]));
        ready_rx.await.unwrap();
        let published = runtime.wait_idle(Duration::from_millis(700)).await;
        let snapshot = runtime.snapshot(crate::normalizers::trade::now_ms());
        release_tx.send(()).unwrap();
        assert!(runtime.wait_idle(Duration::from_secs(3)).await);
        wait_history_idle(&runtime).await;
        drop(store);
        std::fs::remove_file(path).unwrap();
        assert!(published, "retained history must not hold the current projection busy guard");
        assert_eq!(snapshot.unwrap()["dataState"], json!("fresh"));
    }
    #[test]
    fn historical_cache_expiry_and_future_values_never_borrow_live_time() {
        let runtime=Runtime::default();
        let at=100_000;
        *runtime.inner.history_cached.write()=Some((at,json!({"diagnostics":{"available":true},"evaluationSummary":{"anchors":10}})));
        for now in [at+60_000,at+70_000] {
            *runtime.inner.cached.write()=Some(json!({"asOfMs":now,"expiresAtMs":now+15000,"dataState":"fresh"}));
            let value=runtime.snapshot(now).unwrap();
            assert_eq!(value["historicalSummaryState"],json!("stale"));
            assert_eq!(value["historicalSummaryAsOfMs"],json!(at));
            assert_eq!(value["historicalSummaryExpiresAtMs"],json!(at+60000));
            assert!(value["diagnostics"].is_null()&&value["evaluationSummary"].is_null());
            assert_eq!(value["asOfMs"],json!(now));
        }
        *runtime.inner.cached.write()=Some(json!({"asOfMs":at-1,"expiresAtMs":at+15000,"dataState":"fresh"}));
        let value=runtime.snapshot(at+1).unwrap();
        assert_eq!(value["historicalSummaryState"],json!("unavailable"));
        assert!(value["diagnostics"].is_null());
    }
    #[tokio::test]
    async fn failed_historical_attempt_is_throttled_and_does_not_replace_cache() {
        let path=std::env::temp_dir().join(format!("display-history-invalid-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();
        // Deliberately no migrated result tables: a real SQL failure.
        let runtime=Runtime::default();
        let at=crate::normalizers::trade::now_ms();
        *runtime.inner.history_cached.write()=Some((at-1,json!({"diagnostics":{"available":true}})));
        assert!(runtime.schedule_history(store.clone(),at));
        wait_history_idle(&runtime).await;
        assert_eq!(runtime.inner.history_failures.load(Ordering::Relaxed),1);
        assert_eq!(runtime.inner.history_cached.read().as_ref().unwrap().0,at-1);
        assert!(!runtime.schedule_history(store.clone(),at+5000));
        assert_eq!(runtime.inner.history_attempt_at.load(Ordering::Relaxed),at);
        drop(store);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn expired_history_queue_cannot_publish() {
        let executor=tokio::runtime::Builder::new_current_thread().enable_all().max_blocking_threads(1).build().unwrap();
        executor.block_on(async {
            let path=std::env::temp_dir().join(format!("display-history-queue-{}.sqlite",uuid::Uuid::new_v4()));
            let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
            let runtime=Runtime::default();
            let (ready_tx,ready_rx)=tokio::sync::oneshot::channel();let (release_tx,release_rx)=std::sync::mpsc::channel();
            let blocker=tokio::task::spawn_blocking(move||{let _=ready_tx.send(());release_rx.recv().unwrap();});
            ready_rx.await.unwrap();
            assert!(runtime.schedule_history(store.clone(),crate::normalizers::trade::now_ms()));
            tokio::time::sleep(Duration::from_millis(3100)).await;release_tx.send(()).unwrap();blocker.await.unwrap();
            wait_history_idle(&runtime).await;
            assert!(runtime.inner.history_cached.read().is_none());
            assert_eq!(runtime.inner.history_failures.load(Ordering::Relaxed),1);
            drop(store);std::fs::remove_file(path).unwrap();
        });
    }
    #[test]
    fn expired_queue_must_not_publish_or_read_history() {
        let executor = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(1)
            .build()
            .unwrap();
        executor.block_on(async {
            let path = std::env::temp_dir().join(format!(
                "display-expired-queue-{}.sqlite",
                uuid::Uuid::new_v4()
            ));
            let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
            store.migrate().unwrap();
            let runtime = Runtime::default();
            let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
            let (release_tx, release_rx) = std::sync::mpsc::channel();
            let blocker = tokio::task::spawn_blocking(move || {
                let _ = ready_tx.send(());
                release_rx.recv().unwrap();
            });
            ready_rx.await.unwrap();
            let at = crate::normalizers::trade::now_ms();
            assert!(runtime.schedule(store.clone(), at, at, vec![], vec![], vec![]));
            tokio::time::sleep(Duration::from_millis(1100)).await;
            release_tx.send(()).unwrap();
            blocker.await.unwrap();
            assert!(runtime.wait_idle(Duration::from_secs(3)).await);
            assert!(runtime
                .snapshot(crate::normalizers::trade::now_ms())
                .is_none());
            assert_eq!(runtime.metrics()["overBudget"], json!(1));
            assert_eq!(runtime.metrics()["failures"], json!(0));
            assert!(runtime.metrics()["lastQueueMs"].as_u64().unwrap() >= 1000);
            let failed = runtime.metrics()["lastSourceFailure"].clone();
            assert_eq!(failed["status"], "over_budget");
            assert_eq!(failed["errorCode"], "queue_budget");
            assert!(failed["timings"]["queue"].as_u64().unwrap() >= 1000);
            assert!(failed["timings"]["connection_setup"].is_null());
            super::source_timing_tests::reconciles(&failed["timings"]);
            wait_history_idle(&runtime).await;
            drop(store);
            std::fs::remove_file(path).unwrap();
        });
    }

    #[test]
    fn queue_wait_counts_toward_clock_and_budget() {
        let executor = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(1)
            .build()
            .unwrap();
        executor.block_on(async {
            let path =
                std::env::temp_dir().join(format!("display-queue-{}.sqlite", uuid::Uuid::new_v4()));
            let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
            store.migrate().unwrap();
            let runtime = Runtime::default();
            let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
            let (release_tx, release_rx) = std::sync::mpsc::channel();
            let blocker = tokio::task::spawn_blocking(move || {
                let _ = ready_tx.send(());
                release_rx.recv().unwrap();
            });
            ready_rx.await.unwrap();
            let at = crate::normalizers::trade::now_ms();
            assert!(runtime.schedule(store.clone(), at, at, vec![], vec![], vec![]));
            tokio::time::sleep(Duration::from_millis(75)).await;
            release_tx.send(()).unwrap();
            blocker.await.unwrap();
            assert!(runtime.wait_idle(Duration::from_secs(3)).await);
            assert!(runtime.metrics()["lastQueueMs"].as_u64().unwrap() >= 50);
            let value = runtime
                .snapshot(crate::normalizers::trade::now_ms())
                .expect("fresh empty projection must actually be published");
            {
                assert!(value["publishedAtMs"].as_i64().unwrap() >= at + 50);
                assert_eq!(value["asOfMs"], json!(at));
                assert_eq!(value["expiresAtMs"], json!(at + MAX_AGE_MS));
            }
            // The live projection is independently idle while the historical
            // task can still own a SQLite handle. Join that task before deleting
            // the fixture, without changing the projection's deadline assertions.
            wait_history_idle(&runtime).await;
            drop(store);
            std::fs::remove_file(path).unwrap();
        });
    }
}

#[cfg(test)]
mod source_timing_tests {
    use super::*;
    const PARTS: [&str; 8] = ["queue", "connection_setup", "source_read", "shadow_read",
        "price_read", "graph_compute", "snapshot_copy", "other_source"];

    pub(super) fn reconciles(timing: &Value) {
        let sum: u64 = PARTS.iter().filter_map(|key| timing[*key].as_u64()).sum();
        let total = timing["source_total"].as_u64().expect("direct source total");
        assert!(total >= sum && total - sum <= 8, "nonoverlapping parts={sum}, total={total}");
    }
    async fn drain(runtime: &Runtime, context: &super::super::trader_context::TraderContextRuntime) {
        assert!(runtime.wait_idle(Duration::from_secs(3)).await);
        assert!(context.wait_idle(Duration::from_secs(3)).await);
        tokio::time::timeout(Duration::from_secs(3), async {
            while runtime.inner.history_busy.load(Ordering::Acquire) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }).await.unwrap();
    }

    #[test]
    fn source_timing_separates_real_queue_reads_graph_and_same_cutoff_handoff() {
        let executor = tokio::runtime::Builder::new_current_thread().enable_all()
            .max_blocking_threads(1).build().unwrap();
        executor.block_on(async {
            let path = std::env::temp_dir().join(format!("source-timing-{}.sqlite",uuid::Uuid::new_v4()));
            let store = SqliteStore::open(path.to_str().unwrap()).unwrap(); store.migrate().unwrap();
            let runtime = Runtime::default();
            let context = super::super::trader_context::TraderContextRuntime::default();
            *runtime.inner.source_stage_hook.lock().unwrap() = Some(Box::new(|stage| {
                let delay = match stage {"source_read" => 40, "graph_compute" => 60,
                    "shadow_read" | "price_read" | "snapshot_copy" => 15, _ => 0};
                std::thread::sleep(Duration::from_millis(delay));
            }));
            let (ready, entered) = tokio::sync::oneshot::channel();
            let (release, blocked) = std::sync::mpsc::channel();
            let blocker = tokio::task::spawn_blocking(move || {
                ready.send(()).unwrap(); blocked.recv_timeout(Duration::from_secs(3)).unwrap();
            });
            entered.await.unwrap();
            let cutoff = crate::normalizers::trade::now_ms();
            assert!(runtime.schedule_current(store.clone(),cutoff,cutoff,context.clone()));
            tokio::time::sleep(Duration::from_millis(75)).await;
            release.send(()).unwrap(); blocker.await.unwrap();
            drain(&runtime,&context).await;
            let metrics = runtime.metrics();
            let source = &metrics["lastSourceRun"];
            assert_eq!(source["status"],"completed");
            assert_eq!(source["cutoffMs"],cutoff);
            let timing = &source["timings"];
            reconciles(timing);
            for (stage,min) in [("queue",50),("source_read",40),("graph_compute",60),
                ("shadow_read",15),("price_read",15),("snapshot_copy",15)] {
                assert!(timing[stage].as_u64().unwrap() >= min,"{stage}: {timing}");
            }
            assert!(timing["connection_setup"].is_u64());
            let diagnostic = context.diagnostics();
            let run = serde_json::to_value(diagnostic.last_run.as_ref().unwrap()).unwrap();
            assert_eq!(&run["sourceTiming"],timing,"same source boundary snapshot");
            assert_eq!(run["cutoffMs"],cutoff);
            let source_ms = timing["source_total"].as_u64().unwrap();
            assert_eq!(diagnostic.source_stage_ms,source_ms);
            let combined = source_ms + diagnostic.last_queue_ms + diagnostic.last_work_ms;
            assert!(diagnostic.last_total_ms.abs_diff(combined) <= 8,"source queue must not be added twice");
            let view = runtime.snapshot(cutoff+1000).unwrap();
            assert_eq!(view["asOfMs"],cutoff);
            assert_eq!(view["expiresAtMs"],cutoff+MAX_AGE_MS);
            drop(context); drop(store); std::fs::remove_file(path).unwrap();
        });
    }

    #[tokio::test]
    async fn source_timing_keeps_real_sql_failure_and_unexecuted_stages_empty_after_recovery() {
        let path = std::env::temp_dir().join(format!("source-timing-error-{}.sqlite",uuid::Uuid::new_v4()));
        let store = SqliteStore::open(path.to_str().unwrap()).unwrap(); // No tables: real source SQL error.
        let runtime = Runtime::default();
        let context = super::super::trader_context::TraderContextRuntime::default();
        *runtime.inner.source_stage_hook.lock().unwrap() = Some(Box::new(|stage| {
            if stage == "source_read" {std::thread::sleep(Duration::from_millis(30));}
        }));
        let cutoff = crate::normalizers::trade::now_ms();
        assert!(runtime.schedule_current(store.clone(),cutoff,cutoff,context.clone()));
        drain(&runtime,&context).await;
        let failed = runtime.metrics()["lastSourceFailure"].clone();
        assert_eq!(failed["status"],"failed");
        assert_eq!(failed["phase"],"source_read");
        assert_eq!(failed["errorCode"],"storage_unavailable");
        assert!(failed["timings"]["source_read"].as_u64().unwrap() >= 30);
        reconciles(&failed["timings"]);
        for stage in ["shadow_read","price_read","graph_compute","snapshot_copy"] {
            assert!(failed["timings"][stage].is_null(),"unexecuted {stage}");
        }
        assert!(context.diagnostics().last_run.is_none());
        store.migrate().unwrap();
        assert!(runtime.schedule_current(store.clone(),cutoff+5000,cutoff+5000,context.clone()));
        drain(&runtime,&context).await;
        assert_eq!(runtime.metrics()["lastSourceRun"]["status"],"completed");
        assert_eq!(runtime.metrics()["lastSourceFailure"],failed,"recovery must retain failure");
        drop(context); drop(store); std::fs::remove_file(path).unwrap();
    }

    #[tokio::test]
    async fn source_timing_retains_read_timeout_without_changing_original_budget() {
        let path = std::env::temp_dir().join(format!("source-timing-timeout-{}.sqlite",uuid::Uuid::new_v4()));
        let store = SqliteStore::open(path.to_str().unwrap()).unwrap(); store.migrate().unwrap();
        let runtime = Runtime::default();
        let context = super::super::trader_context::TraderContextRuntime::default();
        *runtime.inner.source_stage_hook.lock().unwrap() = Some(Box::new(|stage| {
            if stage == "source_read" {std::thread::sleep(Duration::from_millis(1100));}
        }));
        let cutoff = crate::normalizers::trade::now_ms();
        assert!(runtime.schedule_current(store.clone(),cutoff,cutoff,context.clone()));
        drain(&runtime,&context).await;
        let metrics = runtime.metrics();
        assert_eq!(metrics["overBudget"],1);
        assert_eq!(metrics["budgetMs"],1000);
        let failure = &metrics["lastSourceFailure"];
        assert_eq!(failure["status"],"over_budget");
        assert_eq!(failure["phase"],"source_read");
        assert!(failure["timings"]["source_read"].as_u64().unwrap() >= 1100);
        assert!(failure["timings"]["shadow_read"].is_null());
        reconciles(&failure["timings"]);
        assert!(context.diagnostics().last_run.is_none());
        assert!(runtime.snapshot(cutoff+1200).is_none());
        drop(context); drop(store); std::fs::remove_file(path).unwrap();
    }
}

#[cfg(test)]
#[path = "behavior_source_cost_tests.rs"]
mod source_cost_tests;
