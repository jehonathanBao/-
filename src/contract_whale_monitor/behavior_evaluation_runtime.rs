//! Bounded shadow observation worker. Reuses the existing public-price sampler.
use super::{
    behavior_evaluation::{self as ledger, BehaviorAnchor, EvaluationFeatures},
    behavior_process::BehaviorProcessState,
    execution_process::{
        build_execution_processes, sampled_forced_candidates, ExecutionPricePoint,
        EXECUTION_PROCESS_VERSION,
    },
    types::ContractWhaleSignal,
};
use crate::{
    storage::{contract_whale_repo::ContractWhaleRepo, SqliteStore},
    types::flow::FlowState,
};
use rusqlite::{params, Connection};
use std::sync::{
    atomic::{AtomicBool, AtomicI64, Ordering},
    Arc,
};

const SOURCE_LOOKBACK_MS: i64 = 14_400_000;
// At most four normal producer carriers per minute: sustained, sampled forced,
// and the two passive sides. This covers the whole4h horizon with headroom,
// while the byte and row guards reject an incomplete cohort explicitly.
const MAX_SHADOW_SOURCES: usize = 2_048;
const MAX_SHADOW_SOURCE_BYTES: usize = 32 * 1_024 * 1_024;
const MAX_SHADOW_PAYLOAD_BYTES: usize = 256 * 1_024;

#[cfg(test)]
type AfterComputeHook =
    Box<dyn FnOnce(&[super::execution_process::ExecutionProcess]) -> std::time::Duration + Send>;

#[derive(Default)]
struct RuntimeState {
    busy: AtomicBool,
    last_slot: AtomicI64,
    last_forced_slot: AtomicI64,
    last_raw_slot: AtomicI64,
    last_passive_slot: AtomicI64,
    read_model: super::behavior_read_model::Runtime,
    trader_context: super::trader_context::TraderContextRuntime,
    #[cfg(test)]
    after_compute: std::sync::Mutex<Option<AfterComputeHook>>,
    #[cfg(test)]
    after_candidate_audit: std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>>,
}
#[derive(Default)]
pub struct BehaviorEvaluationRuntime {
    state: Arc<RuntimeState>,
}
#[cfg(test)]
impl BehaviorEvaluationRuntime {
    pub(crate) fn pause_after_compute_for_tests(&self, hook: AfterComputeHook) {
        *self.state.after_compute.lock().unwrap() = Some(hook);
    }
    pub(crate) fn research_busy_for_tests(&self) -> bool {
        self.state.busy.load(Ordering::Acquire)
    }
}
struct Guard(Arc<RuntimeState>);
impl Drop for Guard {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::Release);
    }
}

pub fn load_execution_prices(
    conn: &Connection,
    from: i64,
    now: i64,
) -> rusqlite::Result<Vec<ExecutionPricePoint>> {
    let exists:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='tof_alert_price_observations')",[],|r|r.get(0))?;
    if !exists {
        return Ok(Vec::new());
    }
    let mut statement = conn.prepare(
        "SELECT source_ts_ms,price FROM tof_alert_price_observations
     WHERE reference_source=?1 AND source_ts_ms>=?2 AND source_ts_ms<=?3 AND received_at_ms<=?3
     ORDER BY source_ts_ms LIMIT 50000",
    )?;
    let rows = statement
        .query_map(
            params![
                crate::toxicity::tof_alert_outcome::COMPOSITE_REFERENCE_SOURCE,
                from,
                now
            ],
            |r| {
                Ok(ExecutionPricePoint {
                    ts_ms: r.get(0)?,
                    price: r.get(1)?,
                })
            },
        )?
        .collect();
    rows
}

pub fn load_sources(
    conn: &Connection,
    from: i64,
    now: i64,
) -> rusqlite::Result<Vec<ContractWhaleSignal>> {
    let mut statement = conn.prepare(
        "SELECT payload_json FROM contract_whale_signals_history
     WHERE symbol='BTC' AND market_type='perp' AND ts>=?1 AND ts<?2
     ORDER BY ts DESC,signal_id DESC LIMIT 200",
    )?;
    let values = statement
        .query_map(params![from, now], |r| r.get::<_, String>(0))?
        .map(|v| {
            v.and_then(|v| serde_json::from_str(&v).map_err(|_| rusqlite::Error::InvalidQuery))
        })
        .collect();
    values
}

/// Separate public-evidence carriers. These never enter V1 grading or Discord.
pub fn load_shadow_sources(
    conn: &Connection,
    from: i64,
    now: i64,
) -> rusqlite::Result<Vec<ContractWhaleSignal>> {
    load_shadow_sources_before(conn,from,now,None)
}

pub(crate) fn load_shadow_sources_before(
    conn:&Connection,from:i64,now:i64,deadline:Option<std::time::Instant>
)->rusqlite::Result<Vec<ContractWhaleSignal>> {
    let exists:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='contract_execution_shadow_sources')",[],|r|r.get(0))?;
    if !exists {
        return Ok(Vec::new());
    }
    let mut statement = conn.prepare(
        "SELECT source_event_id,ts,
        CASE WHEN length(CAST(payload_json AS BLOB))<=?3 THEN payload_json ELSE NULL END
        FROM contract_execution_shadow_sources WHERE ts>=?1 AND ts<?2
        ORDER BY ts DESC,source_event_id DESC LIMIT ?4",
    )?;
    let mut rows = statement.query(params![
        from.max(now.saturating_sub(SOURCE_LOOKBACK_MS)),
        now,
        MAX_SHADOW_PAYLOAD_BYTES as i64,
        (MAX_SHADOW_SOURCES + 1) as i64
    ])?;
    let mut result = Vec::new();
    let mut bytes = 0usize;
    while let Some(row) = rows.next()? {
        if deadline.is_some_and(|end|std::time::Instant::now()>=end) {return Err(rusqlite::Error::InvalidQuery)}
        if result.len() >= MAX_SHADOW_SOURCES {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let payload = row
            .get::<_, Option<String>>(2)?
            .ok_or(rusqlite::Error::InvalidQuery)?;
        bytes = bytes.saturating_add(payload.len());
        if bytes > MAX_SHADOW_SOURCE_BYTES {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let source: ContractWhaleSignal =
            serde_json::from_str(&payload).map_err(|_| rusqlite::Error::InvalidQuery)?;
        if source.id != row.get::<_, String>(0)? || source.ts != row.get::<_, i64>(1)? {
            return Err(rusqlite::Error::InvalidQuery);
        }
        result.push(source);
    }
    Ok(result)
}

/// Only invoked after Discord returns a real successful message receipt. A V1
/// receipt stays versioned V1; it never masquerades as a V2 delivery or backtest.
pub async fn record_real_delivery(
    store: Option<SqliteStore>,
    signal: &ContractWhaleSignal,
    message_id: &str,
    at: i64,
) {
    let Some(store) = store else {
        return;
    };
    let Some(phase) = super::behavior_process::behavior_phase_metadata(signal) else {
        return;
    };
    if !matches!(
        phase.state,
        BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened
    ) {
        return;
    }
    let detection = super::behavior_assessment::build_detection_behavior(signal, None, signal.ts);
    let direction = serde_json::to_value(detection.direction_bias)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_else(|| "unknown".into());
    let behavior = serde_json::to_value(detection.hypothesis)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_else(|| "unclear_public_flow".into());
    let anchor = BehaviorAnchor {
        process_id: phase.process_id,
        source_event_id: signal.id.clone(),
        behavior_version: super::behavior_process::BEHAVIOR_PROCESS_VERSION.into(),
        behavior,
        direction,
        phase: "delivered".into(),
        observed_at_ms: at,
        source_at_ms: signal.ts,
        suppression_reason: None,
        features: EvaluationFeatures::default(),
    };
    let message_id = message_id.to_owned();
    let task = tokio::task::spawn_blocking(move || {
        store.with_write_connection(|conn| {
            ledger::initialize(conn)?;
            ledger::record_delivery(conn, &anchor, &message_id, at)?;
            Ok(())
        })
    });
    if !matches!(
        tokio::time::timeout(std::time::Duration::from_secs(2), task).await,
        Ok(Ok(Ok(())))
    ) {
        // Delivery already succeeded. A research write failure must not retry it.
        tracing::warn!("behavior_delivery_observation_unavailable");
    }
}

impl BehaviorEvaluationRuntime {
    pub(crate) fn schedule_current_projection(&self, store: SqliteStore, now: i64) -> bool {
        self.state.read_model.schedule_current(store, now, now, self.state.trader_context.clone())
    }

    pub(crate) fn bind_trader_price_observer(&self,observer:Arc<parking_lot::Mutex<super::trader_context::venue_prices::PriceObserver>>) {
        self.state.trader_context.bind_price_observer(observer);
    }
    pub fn set_trader_context_funding(&self, observations:Vec<crate::aggregated_funding::model::FundingPoint>){self.state.trader_context.set_funding_observations(observations);}
    pub fn bind_trader_delivery_observer(&self,store:&SqliteStore,reader:super::trader_context::ReferenceReader)->bool{self.state.trader_context.bind_delivery_observer(store,reader)}
    pub fn schedule_trader_ledger(&self,store:SqliteStore,now:i64)->bool{self.state.trader_context.schedule_ledger(store,now)}
    pub fn schedule_trader_lifecycle(&self,store:SqliteStore,settings:super::discord_notifier::ContractWhaleDiscordSettings,now:i64)->bool{self.state.trader_context.schedule_lifecycle(store,settings,now)}
    pub fn trader_context_snapshot(&self, enabled: bool, now: i64) -> super::trader_context::types::TraderContextSnapshot {
        self.state.trader_context.snapshot(enabled, now)
    }

    pub(crate) fn trader_context_response_snapshot(&self, enabled: bool)->super::trader_context::types::TraderContextSnapshot {
        self.state.trader_context.snapshot_with_clock(enabled, crate::normalizers::trade::now_ms)
    }

    pub fn read_model_snapshot(&self, now:i64)->Option<serde_json::Value> {
        self.state.read_model.snapshot(now)
    }

    pub fn read_model_metrics(&self)->serde_json::Value {self.state.read_model.metrics()}
    pub fn trader_context_metrics(&self)->serde_json::Value {self.state.trader_context.metrics()}

    pub async fn tick(
        &self,
        store: Option<SqliteStore>,
        flow: FlowState,
        now: i64,
        booted: i64,
    ) -> anyhow::Result<()> {
        self.tick_with_source_enricher(store, flow, now, booted, |_| {})
            .await
    }

    /// Production supplies only event-aligned public spot/visible-book evidence.
    /// No read endpoint, rating projection or notification path invokes this.
    pub async fn tick_with_source_enricher<F>(
        &self,
        store: Option<SqliteStore>,
        flow: FlowState,
        now: i64,
        booted: i64,
        enrich: F,
    ) -> anyhow::Result<()>
    where
        F: FnOnce(&mut [ContractWhaleSignal]) + Send + 'static,
    {
        self.tick_with_discovery(store, flow, now, booted, enrich, |_, _, _| {
            super::hunter_observer::HunterDiscoveryBatch::default()
        })
        .await
    }

    /// Independent passive discovery is retried for the closed minute even when
    /// a sustained source has already frozen its own first observation.
    pub async fn tick_with_discovery<F, D>(
        &self,
        store: Option<SqliteStore>,
        flow: FlowState,
        now: i64,
        booted: i64,
        enrich: F,
        discover: D,
    ) -> anyhow::Result<()>
    where
        F: FnOnce(&mut [ContractWhaleSignal]) + Send + 'static,
        D: FnOnce(
                &[super::types::ContractFlowBucket],
                &super::types::ContractWhaleMarketContext,
                &super::config::ContractWhaleRuntimeConfig,
            ) -> super::hunter_observer::HunterDiscoveryBatch
            + Send
            + 'static,
    {
        self.tick_with_discovery_projection(store, flow, now, booted, enrich, discover, true, None).await
    }

    /// Production's dispatcher owns its current projection independently. The
    /// coupled entry remains compatible for callers running one explicit tick.
    pub(crate) async fn tick_with_discovery_projection<F, D>(
        &self, store: Option<SqliteStore>, flow: FlowState, now: i64, booted: i64,
        enrich: F, discover: D, coupled_projection: bool,
        owner: Option<Arc<()>>,
    ) -> anyhow::Result<()>
    where
        F: FnOnce(&mut [ContractWhaleSignal]) + Send + 'static,
        D: FnOnce(
            &[super::types::ContractFlowBucket],
            &super::types::ContractWhaleMarketContext,
            &super::config::ContractWhaleRuntimeConfig,
        ) -> super::hunter_observer::HunterDiscoveryBatch + Send + 'static,
    {
        let started = std::time::Instant::now();
        let Some(store) = store else {
            return Ok(());
        };
        if now <= 0
            || self
                .state
                .busy
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
        {
            return Ok(());
        }
        let guard = Guard(self.state.clone());
        let slot = now / 5000;
        if self.state.last_slot.load(Ordering::Acquire) >= slot {
            return Ok(());
        }
        self.state.last_slot.store(slot, Ordering::Release);
        let forced_slot = now / 60_000;
        let produce_forced = self.state.last_forced_slot.load(Ordering::Acquire) < forced_slot;
        let produce_raw = self.state.last_raw_slot.load(Ordering::Acquire) < forced_slot;
        let produce_passive = self.state.last_passive_slot.load(Ordering::Acquire) < forced_slot;
        let runtime_state = self.state.clone();
        let task = tokio::task::spawn_blocking(move || {
            // Own the accepted tail across timeout/cancellation. Bound before
            // Guard so reverse drop order releases busy before the last owner.
            let _owner = owner;
            let _guard = guard;
            // Query actual sampled exchange buckets before taking the serialized
            // writer. Context is frozen at the same closed-window cutoff.
            let (forced, mut raw, bucket_count, discovery) = if produce_forced
                || produce_raw
                || produce_passive
            {
                let end = super::sustained_flow::closed_window_end(now);
                let cutoff = end - 1;
                let config = super::config::contract_whale_runtime_config();
                let window = FlowState {
                    symbol: "BTC".into(),
                    updated_at: cutoff,
                    windows: Default::default(),
                };
                let context =
                    crate::api::contract_whale_routes::load_market_context(&store, &window, "BTC");
                let buckets =
                    store.list_contract_flow_buckets_between("BTC", end - 3 * 3_600_000, cutoff)?;
                let liquidations =
                    store.list_contract_liquidation_buckets_between("BTC", end - 60_000, cutoff)?;
                let forced = if produce_forced {
                    sampled_forced_candidates(
                        &buckets,
                        &liquidations,
                        "BTC",
                        now,
                        booted,
                        &context,
                        &config,
                    )
                } else {
                    Vec::new()
                };
                let raw = if produce_raw {
                    super::sustained_flow::sampled_sustained_candidates(
                        &buckets, "BTC", now, booted, &context, &config,
                    )
                } else {
                    Vec::new()
                };
                let current_seconds =
                    super::sustained_flow::sampled_current_seconds(&buckets, "BTC", now, &config);
                let discovery = if produce_passive {
                    discover(&buckets, &context, &config)
                } else {
                    super::hunter_observer::HunterDiscoveryBatch::default()
                };
                (forced, raw, current_seconds, discovery)
            } else {
                (
                    Vec::new(),
                    Vec::new(),
                    0,
                    super::hunter_observer::HunterDiscoveryBatch::default(),
                )
            };
            enrich(&mut raw);
            let forced_observed = !forced.is_empty();
            let raw_observed = !raw.is_empty();
            // Only persist the bounded new source batch under the writer. Reads
            // of historical payloads and process computation must not block the
            // independent price sampler behind the same serialized write lock.
            let raw_recorded=store.with_write_connection_tagged(crate::storage::sqlite::WriterRole::BehaviorSource,|conn|{
                ledger::initialize(conn)?;
                super::behavior_diagnostics::initialize(conn)?;
                super::raw_execution_observer::initialize(conn)?;
                super::hunter_observer::initialize(conn)?;
                super::hunter_case_ledger::initialize(conn)?;
                for source in forced {
                    conn.execute("INSERT OR IGNORE INTO contract_execution_shadow_sources(source_event_id,ts,payload_json) VALUES(?1,?2,?3)",params![source.id,source.ts,serde_json::to_string(&source)?])?;
                }
                let read_at=now.saturating_add(started.elapsed().as_millis().min(i64::MAX as u128) as i64);
                let raw_recorded = if produce_raw {
                    super::raw_execution_observer::record_scan(conn,
                        super::sustained_flow::closed_window_end(now),read_at,booted,bucket_count,&raw)?
                } else {false};
                if produce_raw && !raw_recorded {
                    return Err(anyhow::anyhow!("raw_execution_scan_rejected"));
                }
                if produce_passive && !super::hunter_observer::record_scan(conn,
                    super::sustained_flow::closed_window_end(now),read_at,booted,&discovery)? {
                    return Err(anyhow::anyhow!("passive_execution_scan_rejected"));
                }
                Ok(raw_recorded)
            }).map_err(|_|anyhow::anyhow!("behavior_observation_source_write_failed"))?;
            let read_at =
                now.saturating_add(started.elapsed().as_millis().min(i64::MAX as u128) as i64);
            let (sources, prices) = store
                .with_connection(|conn| {
                    // A deferred read transaction gives sources/prices one coherent
                    // WAL snapshot without acquiring the process-local write lock.
                    let snapshot = conn.unchecked_transaction()?;
                    let from=read_at.saturating_sub(SOURCE_LOOKBACK_MS).max(booted);
                    let mut sources=load_sources(&snapshot,from,read_at)?;
                    sources.extend(load_shadow_sources(&snapshot,from,read_at)?);
                    let prices = load_execution_prices(
                        &snapshot,
                        read_at.saturating_sub(7_200_000),
                        read_at,
                    )?;
                    snapshot.commit()?;
                    Ok((sources, prices))
                })
                .map_err(|_| anyhow::anyhow!("behavior_observation_read_failed"))?;
            let mut processes = build_execution_processes(&sources, &prices, read_at);
            // Unit tests can park this stage and advance elapsed time without a
            // wall-clock sleep. No hook or clock override exists in production.
            #[cfg(test)]
            let started = {
                let hook = runtime_state.after_compute.lock().unwrap().take();
                if let Some(hook) = hook {
                    started.checked_sub(hook(&processes)).unwrap()
                } else {
                    started
                }
            };
            let write_result = (|| -> anyhow::Result<()> {
                    use crate::storage::sqlite::WriterStage;
                    let batch = store.behavior_write_batch();
                    let (observed_at, features) = batch.profiled_stage(WriterStage::CandidateAudit, |conn,profile| {
                    let observed_at = now
                        .saturating_add(started.elapsed().as_millis().min(i64::MAX as u128) as i64);
                    // Waiting for persistence cannot renew an old validation. The
                    // actual observation/anchor time remains after lock acquisition.
                    retract_expired_processes(&mut processes, observed_at);
                    let features = flow_features(&flow, observed_at, booted).unwrap_or_default();
                        super::behavior_diagnostics::record_decisions_profiled(
                        conn,
                        &sources,
                        &processes,
                        observed_at,
                        booted,
                        profile,
                        )?;
                        Ok((observed_at, features))
                    })?;
                    #[cfg(test)]
                    {
                        let hook = runtime_state.after_candidate_audit.lock().unwrap().take();
                        if let Some(hook) = hook { hook(); }
                    }
                    batch.profiled_stage(WriterStage::HunterCases, |conn,profile| {
                        super::hunter_case_ledger::observe_profiled(conn, &processes, observed_at, booted,profile)?;
                        Ok(())
                    })?;
                    batch.stage(WriterStage::ProcessAnchors, |conn| {
                    for value in &processes {
                        let process = &value.process;
                        // Observation time is when this worker actually knew the hypothesis.
                        // Restart never manufactures new observation anchors from pre-boot history.
                        if process.last_observed_at_ms <= booted
                            || observed_at.saturating_sub(process.last_observed_at_ms) > 180_000
                        {
                            continue;
                        }
                        if process.state == BehaviorProcessState::Invalidated {
                            ledger::record_invalidation(
                                conn,
                                &process.process_id,
                                EXECUTION_PROCESS_VERSION,
                                observed_at,
                            )?;
                        }
                        let mut anchor = BehaviorAnchor {
                            process_id: process.process_id.clone(),
                            source_event_id: process.latest_source_event_id.clone(),
                            behavior_version: EXECUTION_PROCESS_VERSION.into(),
                            behavior: process.behavior.clone(),
                            direction: process.direction_bias.clone(),
                            phase: "detected".into(),
                            observed_at_ms: observed_at,
                            source_at_ms: process.last_observed_at_ms,
                            suppression_reason: Some(
                                if !process.contradicting_evidence.is_empty() {
                                    "contradictory_evidence"
                                } else if process.state == BehaviorProcessState::Observed {
                                    "source_or_price_evidence_incomplete"
                                } else {
                                    "awaiting_confirmation"
                                }
                                .into(),
                            ),
                            features: features.clone(),
                        };
                        ledger::record_anchor(conn, &anchor, observed_at)?;
                        if matches!(
                            process.state,
                            BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened
                        ) {
                            anchor.phase = "confirmed".into();
                            anchor.suppression_reason = None;
                            ledger::record_anchor(conn, &anchor, observed_at)?;
                        }
                    }
                    Ok(())
                    })?;
                    batch.stage(WriterStage::ControlAnchors, |conn| {
                        record_controls(conn, &flow, observed_at, booted)?;
                        Ok(())
                    })?;
                    batch.stage(WriterStage::PendingOutcomes, |conn| {
                        ledger::evaluate_pending(conn, observed_at)?;
                        Ok(())
                    })?;
                    // A first empty read is not a durable absence: flow and force
                    // snapshots flush independently. Retry this closed minute for a
                    // bounded grace, freezing the first actual positive carrier.
                    if forced_observed || now.rem_euclid(60_000) >= 30_000 {
                        runtime_state
                            .last_forced_slot
                            .store(forced_slot, Ordering::Release);
                    }
                    if raw_recorded && (raw_observed || now.rem_euclid(60_000) >= 30_000) {
                        runtime_state
                            .last_raw_slot
                            .store(forced_slot, Ordering::Release);
                    }
                    if produce_passive && now.rem_euclid(60_000) >= 30_000 {
                        runtime_state
                            .last_passive_slot
                            .store(forced_slot, Ordering::Release);
                    }
                    Ok(())
            })()
                .map_err(|_| anyhow::anyhow!("behavior_observation_write_failed"));
            // Research admission is finished. Neither a historical display read
            // nor a slow context consumer owns the research busy guard from here.
            drop(_guard);
            let published=now.saturating_add(started.elapsed().as_millis().min(i64::MAX as u128) as i64);
            if coupled_projection {
                runtime_state.read_model.schedule_with_context(store,read_at,published,sources,prices,processes,runtime_state.trader_context.clone());
            }
            // Research persistence is reported independently. A failed audit or
            // outcome write must still attempt the existing bounded projection
            // from the coherent input captured before that write. Its original
            // cutoff/expiry and independent context admission remain authoritative.
            write_result
        });
        match tokio::time::timeout(std::time::Duration::from_secs(3), task).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(anyhow::anyhow!("behavior_observation_worker_failed")),
            Err(_) => Err(anyhow::anyhow!("behavior_observation_write_timeout")),
        }
    }
}

/// Reuse the original lock-time validation rule in the independent read path.
/// It retracts evidence without replacing any validation/observation clock.
pub(crate) fn retract_expired_processes(
    processes: &mut [super::execution_process::ExecutionProcess], observed_at: i64,
) {
    for value in processes {
        if value.market_validation.valid_until_ms.is_none_or(|until| until <= observed_at)
            || observed_at.saturating_sub(value.market_validation.validated_at_ms) > 30_000 {
            value.process.direction_bias = "unknown".into();
            value.market_validation.current_direction = "unknown".into();
            if matches!(value.process.state,
                BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened) {
                value.process.state = BehaviorProcessState::Waiting;
                value.market_validation.status = "unknown".into();
                value.market_validation.missing_evidence
                    .push("current_price_validation_stale_or_missing".into());
            }
        }
    }
}

/// Clock and simple rules share the same worker, receipt-relative price source,
/// and actual observation instant. They are controls, never external alerts.
fn record_controls(
    conn: &Connection,
    flow: &FlowState,
    now: i64,
    booted: i64,
) -> rusqlite::Result<()> {
    let Some(features) = flow_features(flow, now, booted) else {
        return Ok(());
    };
    ledger::record_context_sample(conn, &features, now)?;
    let total = features.volume_btc.unwrap();
    let net = features.net_participation.unwrap();
    let movement = features.preceding_move_bps;
    let direction = if net > 0.0 {
        "bullish"
    } else if net < 0.0 {
        "bearish"
    } else {
        "unknown"
    };
    for (cohort, selected) in [
        ("clock_baseline", true),
        ("large_volume_baseline", total >= 500.0),
        (
            "volume_momentum_baseline",
            net.abs() >= 0.15 && movement.is_some_and(|v| v.abs() >= 2.0 && v * net > 0.0),
        ),
    ] {
        if !selected {
            continue;
        }
        let anchor = BehaviorAnchor {
            process_id: format!("cwm-control:{cohort}:BTC:{}", now / 60_000),
            source_event_id: format!("flow-clock:BTC:{}", flow.updated_at),
            behavior_version: EXECUTION_PROCESS_VERSION.into(),
            behavior: cohort.into(),
            direction: direction.into(),
            phase: "control".into(),
            observed_at_ms: now,
            source_at_ms: flow.updated_at,
            suppression_reason: None,
            features: features.clone(),
        };
        ledger::record_anchor(conn, &anchor, now)?;
    }
    Ok(())
}

/// The same preceding 60-second public-flow context is recorded for every
/// behavior and control. Event totals over 5/15/60 minutes are not comparable.
fn flow_features(flow: &FlowState, now: i64, booted: i64) -> Option<EvaluationFeatures> {
    if !matches!(flow.symbol.as_str(), "BTC" | "BTC-PERP")
        || flow.updated_at < booted
        || flow.updated_at > now
        || now - flow.updated_at > 10_000
    {
        return None;
    }
    let window = flow.windows.values().find(|w| w.window_ms == 60_000)?;
    let total = window.aggressive_buy_btc + window.aggressive_sell_btc;
    let net = (window.aggressive_buy_btc - window.aggressive_sell_btc) / total;
    if !matches!(window.symbol.as_str(), "BTC" | "BTC-PERP")
        || window.now_ts != flow.updated_at
        || window.trade_count == 0
        || !total.is_finite()
        || total <= 0.0
        || !net.is_finite()
        || net.abs() > 1.0
    {
        return None;
    }
    Some(EvaluationFeatures {
        volume_btc: Some(total),
        net_participation: Some(net),
        preceding_move_bps: window.price_move_bps.filter(|v| v.is_finite()),
        lookback_sec: Some(60),
        as_of_ms: Some(flow.updated_at),
    })
}

#[cfg(test)]
mod reliability_tests {
    use super::*;
    include!("behavior_current_projection_tests.rs");
    include!("behavior_staged_writer_tests.rs");
    use crate::{
        market_data::price_index::PriceSnapshot,
        toxicity::{tof_alert_outcome as price_ledger, tof_outcome_runtime::TofOutcomeRuntime},
    };
    use std::time::Duration;

    const END: i64 = 1_800_000_000_000;
    const NOW: i64 = END + 30_000;

    fn qualified_source(id: &str, end: i64) -> ContractWhaleSignal {
        let mut value: serde_json::Value = serde_json::from_str(r#"{
            "id":"fixture","ts":1,"symbol":"BTC","windowSec":60,
            "signalType":"aggressive_buy","direction":"buy","severity":"medium","score":50,
            "totalVolumeBtc":100.0,"netVolumeBtc":20.0,"totalNotionalUsd":10000.0,
            "dominance":0.2,"orderPriceUsd":100.0,"priceMovePct":0.15,
            "priceResponseType":"no_clear_response","flowDirection":"balanced",
            "dynamicThresholds":{"followPct":0.05,"noFollowPct":0.02},
            "mainExchange":"binance","activeContractSources":["binance"],"exchanges":[],
            "dataQuality":95,"discordEligible":false,"discordSent":false,
            "discordReason":"candidate","finalResult":"candidate",
            "readOnly":true,"analysisOnly":true,"executionEnabled":false,
            "spotConfirmation":{"status":"confirmed","confirmationType":"confirms_contract_direction",
                "direction":"buy","score":80,"latestSignalAt":1},
            "sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":60,
                "observedBins":6,"expectedBins":6,"baselineBins":120,"coverage":1.0,
                "alignedBinFraction":1.0,"netParticipation":0.2,"anomalyPercentile":99.0,
                "admissionReason":"concentrated_directional_flow","status":"candidate",
                "attribution":"persistent_buy_pressure_unattributed"}
        }"#).unwrap();
        value["id"] = id.into();
        value["ts"] = (end - 1).into();
        value["spotConfirmation"]["latestSignalAt"] = (end - 1).into();
        serde_json::from_value(value).unwrap()
    }

    #[tokio::test]
    async fn blocked_display_worker_cannot_block_next_research_observation() {
        let path=std::env::temp_dir().join(format!("display-isolation-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        let runtime=BehaviorEvaluationRuntime::default();
        let (ready_tx,ready_rx)=tokio::sync::oneshot::channel();
        let (release_tx,release_rx)=std::sync::mpsc::channel();
        runtime.state.read_model.pause_next(Box::new(move || {
            let _=ready_tx.send(());
            release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        }));
        let flow=FlowState{symbol:"BTC".into(),updated_at:0,windows:Default::default()};
        runtime.tick(Some(store.clone()),flow.clone(),NOW,END-600_000).await.unwrap();
        tokio::time::timeout(Duration::from_secs(3),ready_rx).await.unwrap().unwrap();
        let next=NOW+5_000;
        let source=qualified_source("display-isolation-next",next);
        store.upsert_contract_whale_signals(&[source.clone()]).unwrap();
        let second=runtime.tick(Some(store.clone()),flow,next,END-600_000).await;
        let count=store.with_connection(|conn|Ok(conn.query_row(
            "SELECT COUNT(*) FROM contract_behavior_candidate_audit WHERE source_event_id=?1",[&source.id],|r|r.get::<_,i64>(0))?)).unwrap();
        let skipped=runtime.state.read_model.metrics()["skipped"].as_u64().unwrap();
        release_tx.send(()).unwrap();
        r21_wait_projection_workers(&runtime).await;
        assert!(second.is_ok());
        assert!(count>0,"second research decision was blocked by display work");
        assert_eq!(runtime.state.last_slot.load(Ordering::Acquire),next/5000);
        assert_eq!(skipped,1,"display projection must skip overlap instead of queueing");
        drop(store);std::fs::remove_file(path).unwrap();
    }

    #[tokio::test]
    async fn interstage_delay_retracts_expired_confirmation_while_sampler_can_commit() {
        let path =
            std::env::temp_dir().join(format!("hunter-interstage-{}.sqlite", uuid::Uuid::new_v4()));
        let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
        store.migrate().unwrap();
        store
            .upsert_contract_whale_signals(&[
                qualified_source("interstage-first", END - 60_000),
                qualified_source("interstage-second", END),
            ])
            .unwrap();
        store
            .with_write_connection(|conn| {
                ledger::initialize(conn)?;
                price_ledger::initialize(conn)?;
                for ts in (END - 180_000..=NOW).step_by(1_000) {
                    assert!(price_ledger::observe_price(
                        conn,
                        &price_ledger::PriceObservation {
                            reference_source: price_ledger::COMPOSITE_REFERENCE_SOURCE.into(),
                            source_ts_ms: ts,
                            received_at_ms: ts,
                            price: if ts < END - 120_000 { 100.0 } else { 100.4 },
                        },
                        ts,
                    )?);
                }
                Ok(())
            })
            .unwrap();
        let runtime = Arc::new(BehaviorEvaluationRuntime::default());
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        *runtime.state.after_compute.lock().unwrap() = Some(Box::new(move |processes| {
            let was_confirmed = processes.iter().any(|p| {
                p.process.state == BehaviorProcessState::Confirmed
                    && p.process.direction_bias == "bullish"
            });
            let _ = ready_tx.send(was_confirmed);
            release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
            Duration::from_secs(31)
        }));
        let worker = runtime.clone();
        let worker_store = store.clone();
        let task = tokio::spawn(async move {
            worker
                .tick(
                    Some(worker_store),
                    FlowState {
                        symbol: "BTC".into(),
                        updated_at: 0,
                        windows: Default::default(),
                    },
                    NOW,
                    END - 600_000,
                )
                .await
        });
        let was_confirmed = tokio::time::timeout(Duration::from_secs(5), ready_rx)
            .await
            .unwrap()
            .unwrap();
        // The behavior worker is parked after its coherent read/compute. A
        // distinct sampler must acquire the shared writer and commit meanwhile.
        let sampler = TofOutcomeRuntime::default();
        let sampled_at = NOW + 25_000;
        let sampled = sampler
            .tick(
                Some(store.clone()),
                Some(PriceSnapshot {
                    ts: sampled_at,
                    index_mid: 100.4,
                    spread_bps_median: None,
                    imbalance_10bps_median: None,
                    bid_depth_btc_10bps_median: None,
                    ask_depth_btc_10bps_median: None,
                }),
                sampled_at,
            )
            .await;
        release_tx.send(()).unwrap();
        sampled.unwrap();
        assert!(
            was_confirmed,
            "fixture must exercise confirmation before expiry"
        );
        task.await.unwrap().unwrap();
        let snapshot = sampler.sampling_snapshot();
        assert_eq!(snapshot.captured_observations, 1);
        assert_eq!(snapshot.persisted_observations, 1);
        store.with_connection(|conn| {
            let (source, received): (i64, i64) = conn.query_row(
                "SELECT source_ts_ms,received_at_ms FROM tof_alert_price_observations WHERE source_ts_ms=?1",
                [sampled_at], |r| Ok((r.get(0)?, r.get(1)?)))?;
            assert_eq!((source, received), (sampled_at, sampled_at));
            let outcomes = ledger::recent(conn, 100)?;
            assert_eq!(outcomes.len(), 3, "only detected horizons, never confirmed anchors");
            let first_seen = outcomes[0].anchor_at_ms;
            assert!(first_seen >= NOW + 31_000);
            assert!(outcomes.iter().all(|o| o.phase == "detected" && o.direction == "unknown"
                && o.anchor_at_ms == first_seen && o.source_at_ms == END));
            // A later price may provide a fresh reference, but cannot renew the
            // confirmation computed from the earlier snapshot.
            let cases = super::super::hunter_case_ledger::recent(conn, first_seen)?;
            assert_eq!(cases.items.len(), 1);
            assert_eq!(cases.items[0].direction, "unknown");
            assert_eq!(cases.items[0].first_seen_at_ms, first_seen);
            assert_eq!(cases.items[0].stage, "waiting");
            Ok(())
        }).unwrap();
        r21_wait_projection_workers(&runtime).await;
        drop(store);
        std::fs::remove_file(path).unwrap();
    }
    async fn r21_wait_projection_workers(runtime: &BehaviorEvaluationRuntime) {
        assert!(runtime.state.read_model.wait_idle(Duration::from_secs(3)).await);
        assert!(runtime.state.trader_context.wait_idle(Duration::from_secs(3)).await);
        // Historical projection owns an independent worker and connection.
        // Wait for it as well before deleting a Windows SQLite fixture.
        let end=tokio::time::Instant::now()+Duration::from_secs(3);
        while runtime.read_model_metrics()["historyBusy"]==true&&tokio::time::Instant::now()<end {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(runtime.read_model_metrics()["historyBusy"],false);
    }

    #[tokio::test]
    async fn r21_research_write_errors_still_attempt_original_cutoff_projection() {
        for (late,rebuild) in [(false,false),(true,false),(false,true)] {
            let path=std::env::temp_dir().join(format!("r21-refresh-{}.sqlite",uuid::Uuid::new_v4()));
            let store=SqliteStore::open(path.to_str().unwrap()).unwrap();
            store.migrate().unwrap();
            let mut sources=vec![qualified_source("r21-first",END-60_000),qualified_source("r21-second",END)];
            if rebuild {sources.push(qualified_source("r21-preboot",END-700_000));}
            store.upsert_contract_whale_signals(&sources).unwrap();
            store.with_write_connection(|c|{
                ledger::initialize(c)?;
                crate::contract_whale_monitor::behavior_diagnostics::initialize(c)?;
                crate::contract_whale_monitor::hunter_case_ledger::initialize(c)?;
                price_ledger::initialize(c)?;
                for ts in (END-180_000..=NOW).step_by(1_000){
                    price_ledger::observe_price(c,&price_ledger::PriceObservation{
                        reference_source:price_ledger::COMPOSITE_REFERENCE_SOURCE.into(),
                        source_ts_ms:ts,received_at_ms:ts,price:if ts<END-120_000{100.0}else{100.4}
                    },ts)?;
                }
                let table=if late{"contract_hunter_cases"}else{"contract_behavior_candidate_audit"};
                c.execute_batch(&format!("CREATE TRIGGER r21_write_failure BEFORE INSERT ON {table} BEGIN SELECT RAISE(ABORT,'r21_write_abort_fixture'); END"))?;
                Ok(())
            }).unwrap();
            let runtime=BehaviorEvaluationRuntime::default();
            let flow=FlowState{symbol:"BTC".into(),updated_at:0,windows:Default::default()};
            let error=runtime.tick(Some(store.clone()),flow.clone(),NOW,END-600_000).await.unwrap_err();
            assert_eq!(error.to_string(),"behavior_observation_write_failed");
            r21_wait_projection_workers(&runtime).await;
            let projection=runtime.read_model_snapshot(NOW+1_000).expect("research error cannot bypass the independent projection");
            assert_eq!(projection["dataState"],"fresh");
            let cutoff=projection["asOfMs"].as_i64().unwrap();
            assert!(cutoff>=NOW&&cutoff<NOW+1_000);
            assert_eq!(projection["evidenceCutoffMs"],cutoff);
            let context_run=serde_json::to_value(runtime.state.trader_context.diagnostics().last_run).unwrap();
            assert_eq!(context_run["cutoffMs"],cutoff,"context must actually be attempted from the same captured cutoff");
            assert_eq!(projection["expiresAtMs"],cutoff+15_000);
            assert_eq!(projection["sourceObservationCount"],sources.len());
            assert_eq!(projection["readOnly"],true);
            assert_eq!(projection["executionEnabled"],false);
            assert_eq!(runtime.read_model_snapshot(cutoff+15_001).unwrap()["dataState"],"stale");
            store.with_connection(|c|{
                let audit:i64=c.query_row("SELECT COUNT(*) FROM contract_behavior_candidate_audit",[],|r|r.get(0))?;
                assert_eq!(audit>0,late,"a later failure retains the independently committed audit prefix");
                let cases:i64=c.query_row("SELECT COUNT(*) FROM contract_hunter_cases",[],|r|r.get(0))?;
                let anchors:i64=c.query_row("SELECT COUNT(*) FROM contract_behavior_phase_outcomes",[],|r|r.get(0))?;
                assert_eq!((cases,anchors),(0,0));
                for table in ["contract_trader_context_anchors","contract_trader_context_message_updates"]{
                    if crate::storage::trader_context_repo::exists(c,table)?{
                        let count:i64=c.query_row(&format!("SELECT COUNT(*) FROM {table}"),[],|r|r.get(0))?;
                        assert_eq!(count,0,"projection must not manufacture delivery or update intent");
                    }
                }
                if crate::storage::trader_context_repo::exists(c,"contract_trader_context_research_sources")?{
                    let mut st=c.prepare("SELECT source_event_id,source_at_ms,observed_at_ms FROM contract_trader_context_research_sources")?;
                    for row in st.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?)))?{
                        let(id,source,known)=row?;
                        assert!(sources.iter().any(|s|s.id==id&&s.ts==source));
                        assert!(source<cutoff&&known>=cutoff);
                    }
                }
                Ok(())
            }).unwrap();
            store.with_write_connection(|c|{c.execute_batch("DROP TRIGGER r21_write_failure")?;Ok(())}).unwrap();
            runtime.tick(Some(store.clone()),flow,NOW+5_000,END-600_000).await.unwrap();
            r21_wait_projection_workers(&runtime).await;
            let recovered=runtime.read_model_snapshot(NOW+6_000).unwrap();
            assert!(recovered["asOfMs"].as_i64().unwrap()>cutoff);
            assert_eq!(recovered["dataState"],"fresh");
            drop(store);std::fs::remove_file(path).unwrap();
        }
    }
    #[tokio::test]
    async fn r22_late_middle_member_cannot_strengthen_an_earlier_context_cutoff() {
        use crate::contract_whale_monitor::execution_process::{build_execution_processes,causal_fingerprint};
        use crate::storage::trader_context_repo as context_repo;
        let path=std::env::temp_dir().join(format!("r22-late-member-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        let a=qualified_source("r22-a",NOW-150_000);
        let b=qualified_source("r22-b",NOW-90_000);
        let c=qualified_source("r22-c",NOW-30_000);
        let initial=vec![a.clone(),c.clone()];let complete=vec![a.clone(),b.clone(),c.clone()];
        let prices=(NOW-270_000..=NOW).step_by(1_000).map(|ts_ms|ExecutionPricePoint{
            ts_ms,price:if ts_ms<NOW-210_000{100.0}else{100.4}
        }).collect::<Vec<_>>();
        let before=build_execution_processes(&initial,&prices,NOW).pop().unwrap();
        let rebuilt=build_execution_processes(&complete,&prices,NOW).pop().unwrap();
        assert_eq!(before.process.state,BehaviorProcessState::Waiting);
        assert_eq!(rebuilt.process.state,BehaviorProcessState::Strengthened);
        assert_eq!(before.process.process_id,rebuilt.process.process_id);
        assert_eq!(before.process.latest_source_event_id,c.id);
        assert_eq!(rebuilt.process.latest_source_event_id,c.id);
        assert_eq!(causal_fingerprint(&initial[1]),causal_fingerprint(&complete[2]));
        let case_id=before.process.process_id.clone();
        store.upsert_contract_whale_signals(&initial).unwrap();
        store.with_write_connection(|conn|{
            context_repo::initialize(conn)?;
            crate::contract_whale_monitor::behavior_diagnostics::initialize(conn)?;
            price_ledger::initialize(conn)?;
            for p in &prices {
                price_ledger::observe_price(conn,&price_ledger::PriceObservation{
                    reference_source:price_ledger::COMPOSITE_REFERENCE_SOURCE.into(),
                    source_ts_ms:p.ts_ms,received_at_ms:p.ts_ms,price:p.price
                },p.ts_ms)?;
            }
            for s in &initial {
                let prepared=context_repo::PreparedResearchSource::new(s);
                context_repo::remember_source(conn,&case_id,&s.id,prepared.key(),NOW-1_000,None)?;
            }
            conn.execute_batch("CREATE TRIGGER r22_audit_failure BEFORE INSERT ON contract_behavior_candidate_audit BEGIN SELECT RAISE(ABORT,'r22_audit_abort_fixture'); END")?;
            Ok(())
        }).unwrap();
        let runtime=BehaviorEvaluationRuntime::default();
        let insert_store=store.clone();let inserted=b.clone();
        *runtime.state.after_compute.lock().unwrap()=Some(Box::new(move|processes|{
            assert!(processes.iter().any(|p|p.process.state==BehaviorProcessState::Waiting));
            insert_store.upsert_contract_whale_signals(&[inserted]).unwrap();
            Duration::from_millis(100)
        }));
        let flow=FlowState{symbol:"BTC".into(),updated_at:0,windows:Default::default()};
        let error=runtime.tick(Some(store.clone()),flow.clone(),NOW,NOW-600_000).await.unwrap_err();
        assert_eq!(error.to_string(),"behavior_observation_write_failed");
        r21_wait_projection_workers(&runtime).await;
        let display=runtime.read_model_snapshot(NOW+1_000).unwrap();
        assert_eq!(display["sourceObservationCount"],3,"must exercise the real post-write reread");
        let cutoff=display["asOfMs"].as_i64().unwrap();
        let context=runtime.trader_context_snapshot(true,NOW+1_000);
        assert_eq!(context.as_of_ms,Some(cutoff));
        assert_eq!(context.data_state,crate::contract_whale_monitor::trader_context::types::DataState::Fresh);
        assert!(context.cases.iter().all(|case|case.case_id!=case_id),
            "late b cannot borrow c's earlier first-known timestamp to strengthen the old cutoff");
        let first_b=store.with_connection(|conn|Ok(conn.query_row(
            "SELECT MIN(observed_at_ms) FROM contract_trader_context_first_observations WHERE case_id=?1 AND source_event_id=?2",
            params![case_id,b.id],|r|r.get::<_,i64>(0))?)).unwrap();
        assert!(first_b>cutoff,"new member observation must use actual capture, never backdate the cutoff");
        store.with_write_connection(|conn|{conn.execute_batch("DROP TRIGGER r22_audit_failure")?;Ok(())}).unwrap();
        runtime.tick(Some(store.clone()),flow,NOW+5_000,NOW-600_000).await.unwrap();
        r21_wait_projection_workers(&runtime).await;
        let recovered=runtime.trader_context_snapshot(true,NOW+6_000);
        let case=recovered.cases.iter().find(|case|case.case_id==case_id).expect("all known members admit on a later genuine cutoff");
        assert_eq!(case.behavior_stage,"strengthened");
        assert_eq!(case.first_seen_at_ms,NOW-1_000);
        assert_eq!(case.source_known_at_ms,first_b);
        assert!(case.source_known_at_ms<=recovered.evidence_cutoff_ms.unwrap());
        store.with_connection(|conn|{
            assert_eq!(conn.query_row("SELECT COUNT(*) FROM contract_trader_context_anchors",[],|r|r.get::<_,i64>(0))?,0);
            assert_eq!(conn.query_row("SELECT COUNT(*) FROM contract_trader_context_message_updates",[],|r|r.get::<_,i64>(0))?,0);
            Ok(())
        }).unwrap();
        drop(store);std::fs::remove_file(path).unwrap();
    }


    #[tokio::test]
    async fn r21_source_write_failure_cannot_publish_uncaptured_inputs() {
        let path=std::env::temp_dir().join(format!("r21-source-fail-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        store.with_write_connection(|c|{
            crate::contract_whale_monitor::raw_execution_observer::initialize(c)?;
            c.execute_batch("CREATE TRIGGER r21_source_failure BEFORE INSERT ON contract_execution_raw_scans BEGIN SELECT RAISE(ABORT,'r21_source_abort_fixture'); END")?;
            Ok(())
        }).unwrap();
        let runtime=BehaviorEvaluationRuntime::default();
        let flow=FlowState{symbol:"BTC".into(),updated_at:0,windows:Default::default()};
        let e=runtime.tick(Some(store.clone()),flow.clone(),NOW,END-600_000).await.unwrap_err();
        assert_eq!(e.to_string(),"behavior_observation_source_write_failed");
        assert!(runtime.read_model_snapshot(NOW+1_000).is_none());
        assert!(runtime.state.trader_context.diagnostics().last_run.is_none());
        store.with_write_connection(|c|{c.execute_batch("DROP TRIGGER r21_source_failure")?;Ok(())}).unwrap();
        runtime.tick(Some(store.clone()),flow,NOW+5_000,END-600_000).await.unwrap();
        r21_wait_projection_workers(&runtime).await;
        assert_eq!(runtime.read_model_snapshot(NOW+6_000).unwrap()["dataState"],"fresh");
        drop(store);std::fs::remove_file(path).unwrap();
    }

    #[tokio::test]
    async fn r21_failed_research_cannot_renew_expired_evidence_after_rebuild() {
        let path=std::env::temp_dir().join(format!("r21-expired-refresh-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        // Pre-boot history is outside the research input but inside the display
        // cohort; this forces the display's independently bounded rebuild.
        store.upsert_contract_whale_signals(&[qualified_source("r21-expired-preboot",END-700_000),qualified_source("r21-expired-current",END)]).unwrap();
        store.with_write_connection(|c|{
            crate::contract_whale_monitor::behavior_diagnostics::initialize(c)?;
            c.execute_batch("CREATE TRIGGER r21_expired_failure BEFORE INSERT ON contract_behavior_candidate_audit BEGIN SELECT RAISE(ABORT,'r21_expired_abort_fixture'); END")?;
            Ok(())
        }).unwrap();
        let runtime=BehaviorEvaluationRuntime::default();
        *runtime.state.after_compute.lock().unwrap()=Some(Box::new(|_|Duration::from_secs(31)));
        let e=runtime.tick(Some(store.clone()),FlowState{symbol:"BTC".into(),updated_at:0,windows:Default::default()},NOW,END-600_000).await.unwrap_err();
        assert_eq!(e.to_string(),"behavior_observation_write_failed");
        r21_wait_projection_workers(&runtime).await;
        assert!(runtime.read_model_snapshot(NOW+32_000).is_none(),"late completion cannot mint a newer evidence cutoff");
        assert_eq!(runtime.read_model_metrics()["failures"],0);
        // The ordinary budget/expiry path rejects publication rather than
        // turning the research write error into a successful observation.
        assert!(runtime.state.trader_context.diagnostics().last_run.is_none_or(|r|r.status!="published"));
        drop(store);std::fs::remove_file(path).unwrap();
    }
}
