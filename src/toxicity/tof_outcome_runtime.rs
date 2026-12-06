//! Bounded, serialized SQLite writes for the receipt outcome ledger. No collectors,
//! notifications, or trading actions are started by this adapter.
use super::tof_alert_outcome::{
    self as ledger, DeliveryReceipt, PriceObservation, SuppressedCandidate,
};
use crate::{market_data::price_index::PriceSnapshot, storage::SqliteStore};
use serde::Serialize;
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

// Sample twice per receipt-relative coverage interval. A single sample on each
// five-second wall slot can alias receipt phases when the outer loop jitters.
const TICK_INTERVAL_MS: i64 = ledger::SAMPLE_INTERVAL_MS / 2;
// About 21 minutes at the capture cadence. Overflow remains an explicit gap;
// neither a busy database nor a stalled scheduler may synthesize price history.
const MAX_BUFFERED_PRICES: usize = 512;
const CLEANUP_INTERVAL_MS: i64 = 60_000;
const WRITE_WAIT: Duration = Duration::from_secs(3);

#[derive(Default)]
struct RuntimeState {
    last_flush_ms: AtomicI64,
    last_cleanup_ms: AtomicI64,
    initialized: AtomicBool,
    initialized_path: Mutex<Option<PathBuf>>,
    tick_in_flight: AtomicBool,
    sampler: Mutex<SamplerBuffer>,
    in_flight_skips: AtomicU64,
    write_errors: AtomicU64,
    write_timeouts: AtomicU64,
    last_write_started_at_ms: AtomicI64,
    last_write_queue_wait_ms: AtomicU64,
    max_write_queue_wait_ms: AtomicU64,
    last_write_work_ms: AtomicU64,
    max_write_work_ms: AtomicU64,
    last_write_finished_at_ms: AtomicI64,
    last_write_committed_at_ms: AtomicI64,
}

#[derive(Default)]
struct SamplerBuffer {
    observations: VecDeque<PriceObservation>,
    recent_references:VecDeque<PriceObservation>,
    last_slot_ms: i64,
    last_source_ts_ms: i64,
    last_received_at_ms: i64,
    max_capture_gap_ms: i64,
    captured: u64,
    persisted: u64,
    dropped_overflow: u64,
    rejected_invalid: u64,
    duplicates: u64,
    missing_snapshots: u64,
    last_persisted_source_ts_ms: i64,
}

/// Process-local sampler evidence. `received_at` means the time this sampler
/// actually saw the snapshot, never an inferred exchange/collector receipt time.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TofOutcomeSamplingSnapshot {
    pub sampling_interval_ms: i64,
    pub queue_capacity: usize,
    pub pending_observations: usize,
    pub captured_observations: u64,
    pub persisted_observations: u64,
    pub dropped_overflow_observations: u64,
    pub rejected_invalid_observations: u64,
    pub duplicate_observations: u64,
    pub missing_snapshot_slots: u64,
    pub in_flight_skips: u64,
    pub write_errors: u64,
    pub write_timeouts: u64,
    pub last_write_started_at_ms: i64,
    /// Blocking-pool scheduling, shared-writer wait and connection setup. This
    /// is not SQL work time and a caller timeout does not prove data was lost.
    pub last_write_queue_wait_ms: u64,
    pub max_write_queue_wait_ms: u64,
    pub last_write_work_ms: u64,
    pub max_write_work_ms: u64,
    pub last_write_finished_at_ms: i64,
    pub last_write_committed_at_ms: i64,
    pub write_in_flight: bool,
    pub last_captured_source_ts_ms: i64,
    pub last_captured_received_at_ms: i64,
    pub last_persisted_source_ts_ms: i64,
    pub max_capture_gap_ms: i64,
}
#[derive(Default)]
pub struct TofOutcomeRuntime {
    state: Arc<RuntimeState>,
}
struct TickGuard(Arc<RuntimeState>);
impl Drop for TickGuard {
    fn drop(&mut self) {
        self.0.tick_in_flight.store(false, Ordering::Release);
    }
}

impl TofOutcomeRuntime {
    pub fn reference_at(&self,at:i64)->Option<PriceObservation>{reference_from_state(&self.state,at)}
    pub(crate) fn reference_reader(&self)->Arc<dyn Fn(i64)->Option<PriceObservation>+Send+Sync>{let weak=Arc::downgrade(&self.state);Arc::new(move|at|weak.upgrade().and_then(|state|reference_from_state(&state,at)))}
    /// Capture from an independently scheduled timer, without waiting for SQLite
    /// or receipt evaluation. Source freshness is checked at this actual receipt
    /// time. Re-reading an old snapshot never advances its source timestamp.
    pub fn sample_price(&self, price: Option<PriceSnapshot>, received_at_ms: i64) -> bool {
        if received_at_ms <= 0 {
            return false;
        }
        let mut sampler = self
            .state
            .sampler
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if sampler.last_slot_ms > 0
            && received_at_ms / TICK_INTERVAL_MS <= sampler.last_slot_ms / TICK_INTERVAL_MS
        {
            return false;
        }
        sampler.last_slot_ms = received_at_ms;
        let Some(price) = price else {
            sampler.missing_snapshots += 1;
            return false;
        };
        if !price.index_mid.is_finite()
            || price.index_mid <= 0.0
            || price.ts <= 0
            || price.ts > received_at_ms
            || received_at_ms.saturating_sub(price.ts) > ledger::P0_MAX_AGE_MS
        {
            sampler.rejected_invalid += 1;
            return false;
        }
        if price.ts <= sampler.last_source_ts_ms {
            sampler.duplicates += 1;
            return false;
        }
        if sampler.last_received_at_ms > 0 {
            sampler.max_capture_gap_ms = sampler
                .max_capture_gap_ms
                .max(received_at_ms.saturating_sub(sampler.last_received_at_ms));
        }
        sampler.last_source_ts_ms = price.ts;
        sampler.last_received_at_ms = received_at_ms;
        sampler.captured += 1;
        if sampler.observations.len() == MAX_BUFFERED_PRICES {
            sampler.observations.pop_front();
            sampler.dropped_overflow += 1;
        }
        let observation=PriceObservation{reference_source:ledger::COMPOSITE_REFERENCE_SOURCE.into(),price:price.index_mid,source_ts_ms:price.ts,received_at_ms};
        sampler.recent_references.push_back(observation.clone());
        while sampler.recent_references.len()>4 {sampler.recent_references.pop_front();}
        sampler.observations.push_back(observation);
        true
    }

    pub fn sampling_snapshot(&self) -> TofOutcomeSamplingSnapshot {
        let sampler = self
            .state
            .sampler
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        TofOutcomeSamplingSnapshot {
            sampling_interval_ms: TICK_INTERVAL_MS,
            queue_capacity: MAX_BUFFERED_PRICES,
            pending_observations: sampler.observations.len(),
            captured_observations: sampler.captured,
            persisted_observations: sampler.persisted,
            dropped_overflow_observations: sampler.dropped_overflow,
            rejected_invalid_observations: sampler.rejected_invalid,
            duplicate_observations: sampler.duplicates,
            missing_snapshot_slots: sampler.missing_snapshots,
            in_flight_skips: self.state.in_flight_skips.load(Ordering::Acquire),
            write_errors: self.state.write_errors.load(Ordering::Acquire),
            write_timeouts: self.state.write_timeouts.load(Ordering::Acquire),
            last_write_started_at_ms: self.state.last_write_started_at_ms.load(Ordering::Acquire),
            last_write_queue_wait_ms: self.state.last_write_queue_wait_ms.load(Ordering::Acquire),
            max_write_queue_wait_ms: self.state.max_write_queue_wait_ms.load(Ordering::Acquire),
            last_write_work_ms: self.state.last_write_work_ms.load(Ordering::Acquire),
            max_write_work_ms: self.state.max_write_work_ms.load(Ordering::Acquire),
            last_write_finished_at_ms: self.state.last_write_finished_at_ms.load(Ordering::Acquire),
            last_write_committed_at_ms: self
                .state
                .last_write_committed_at_ms
                .load(Ordering::Acquire),
            write_in_flight: self.state.tick_in_flight.load(Ordering::Acquire),
            last_captured_source_ts_ms: sampler.last_source_ts_ms,
            last_captured_received_at_ms: sampler.last_received_at_ms,
            last_persisted_source_ts_ms: sampler.last_persisted_source_ts_ms,
            max_capture_gap_ms: sampler.max_capture_gap_ms,
        }
    }

    /// Compatibility wrapper. A dedicated timer should call `sample_price`
    /// before spawning `flush`, so even SQLite's busy timeout cannot stall capture.
    pub async fn tick(
        &self,
        store: Option<SqliteStore>,
        price: Option<PriceSnapshot>,
        now_ms: i64,
    ) -> anyhow::Result<()> {
        if store.is_none() {
            return Ok(());
        }
        self.sample_price(price, now_ms);
        self.flush(store, now_ms).await
    }

    /// At most one blocking worker exists, including after the async caller has
    /// timed out. Buffered observations are acknowledged only after durable writes.
    pub async fn flush(&self, store: Option<SqliteStore>, now_ms: i64) -> anyhow::Result<()> {
        let Some(store) = store else { return Ok(()) };
        if now_ms <= 0 {
            return Ok(());
        }
        if self
            .state
            .tick_in_flight
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            self.state.in_flight_skips.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        let guard = TickGuard(self.state.clone());
        let last = self.state.last_flush_ms.load(Ordering::Acquire);
        // Compare fixed slots, not elapsed time since the last delayed call:
        // otherwise each outer-loop overrun permanently slows the cadence.
        // Missed slots are never replayed with the current snapshot.
        if last > 0 && now_ms / TICK_INTERVAL_MS <= last / TICK_INTERVAL_MS {
            return Ok(());
        }
        self.state.last_flush_ms.store(now_ms, Ordering::Release);
        self.state
            .last_write_started_at_ms
            .store(now_ms, Ordering::Release);
        let started = Instant::now();
        let state = self.state.clone();
        let task = tokio::task::spawn_blocking(move || {
            // Retain the guard in the blocking task, including after a caller timeout.
            // This prevents accumulating writes behind SQLite's busy timeout.
            let _guard = guard;
            store
                .with_write_connection_tagged(crate::storage::sqlite::WriterRole::PriceSampler,|conn| {
                    let wait = elapsed_ms(started);
                    state
                        .last_write_queue_wait_ms
                        .store(wait, Ordering::Release);
                    state
                        .max_write_queue_wait_ms
                        .fetch_max(wait, Ordering::AcqRel);
                    let work_started = Instant::now();
                    let result = (|| {
                        initialize_for_store(&state, &store, conn)?;
                        persist_captured_prices(&state, conn)?;
                        ledger::evaluate_pending(conn, now_ms)?;
                        let cleaned = state.last_cleanup_ms.load(Ordering::Acquire);
                        if cleaned == 0 || now_ms.saturating_sub(cleaned) >= CLEANUP_INTERVAL_MS {
                            ledger::cleanup(conn, now_ms)?;
                            state.last_cleanup_ms.store(now_ms, Ordering::Release);
                        }
                        Ok(())
                    })();
                    let work = elapsed_ms(work_started);
                    state.last_write_work_ms.store(work, Ordering::Release);
                    state.max_write_work_ms.fetch_max(work, Ordering::AcqRel);
                    let finished =
                        now_ms.saturating_add(elapsed_ms(started).min(i64::MAX as u64) as i64);
                    state
                        .last_write_finished_at_ms
                        .store(finished, Ordering::Release);
                    if result.is_ok() {
                        state
                            .last_write_committed_at_ms
                            .store(finished, Ordering::Release);
                    }
                    result
                })
                .map_err(|_| anyhow::anyhow!("tof_outcome_write_failed"))
        });
        let result = await_write(task).await;
        if let Err(error) = &result {
            self.state.write_errors.fetch_add(1, Ordering::Relaxed);
            if error.to_string() == "tof_outcome_write_timeout" {
                self.state.write_timeouts.fetch_add(1, Ordering::Relaxed);
            }
        }
        result
    }

    /// Only pass a successful real receipt. A write error never changes external
    /// delivery state or triggers a resend; callers must report this separately.
    pub async fn record_delivery(
        &self,
        store: Option<SqliteStore>,
        receipt: DeliveryReceipt,
    ) -> anyhow::Result<bool> {
        let Some(store) = store else { return Ok(false) };
        let state = self.state.clone();
        let task = tokio::task::spawn_blocking(move || {
            store
                .with_write_connection(|conn| {
                    initialize_for_store(&state, &store, conn)?;
                    Ok(ledger::record_delivery(conn, &receipt)?)
                })
                .map_err(|_| anyhow::anyhow!("tof_outcome_write_failed"))
        });
        await_write(task).await
    }

    pub async fn record_suppressed(
        &self,
        store: Option<SqliteStore>,
        candidate: SuppressedCandidate,
    ) -> anyhow::Result<bool> {
        let Some(store) = store else { return Ok(false) };
        let state = self.state.clone();
        let task = tokio::task::spawn_blocking(move || {
            store
                .with_write_connection(|conn| {
                    initialize_for_store(&state, &store, conn)?;
                    Ok(ledger::record_suppressed(conn, &candidate)?)
                })
                .map_err(|_| anyhow::anyhow!("tof_outcome_write_failed"))
        });
        await_write(task).await
    }
}

fn elapsed_ms(started: Instant) -> u64 {
    started.elapsed().as_millis().min(u64::MAX as u128) as u64
}

fn persist_captured_prices(
    state: &RuntimeState,
    conn: &rusqlite::Connection,
) -> anyhow::Result<()> {
    let observations: Vec<_> = state
        .sampler
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .observations
        .iter()
        .cloned()
        .collect();
    let Some(last) = observations.last() else {
        return Ok(());
    };
    let transaction = conn.unchecked_transaction()?;
    let mut inserted = 0;
    for observation in &observations {
        // The snapshot was fresh when genuinely captured. Persistence lag is
        // separate from source lag; preserve receipt time and never backdate it.
        inserted += u64::from(ledger::observe_price(
            &transaction,
            observation,
            observation.received_at_ms,
        )?);
    }
    transaction.commit()?;
    let mut sampler = state
        .sampler
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    sampler
        .observations
        .retain(|observation| observation.source_ts_ms > last.source_ts_ms);
    sampler.persisted += inserted;
    sampler.last_persisted_source_ts_ms = last.source_ts_ms;
    Ok(())
}

fn initialize_for_store(
    state: &RuntimeState,
    store: &SqliteStore,
    conn: &rusqlite::Connection,
) -> anyhow::Result<()> {
    let mut path = state
        .initialized_path
        .lock()
        .map_err(|_| anyhow::anyhow!("tof_outcome_state_unavailable"))?;
    if !state.initialized.load(Ordering::Acquire) || path.as_deref() != Some(store.path()) {
        ledger::initialize(conn)?;
        *path = Some(store.path().to_path_buf());
        state.initialized.store(true, Ordering::Release);
    }
    Ok(())
}

async fn await_write<T: Send + 'static>(
    task: tokio::task::JoinHandle<anyhow::Result<T>>,
) -> anyhow::Result<T> {
    match tokio::time::timeout(WRITE_WAIT, task).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err(anyhow::anyhow!("tof_outcome_worker_failed")),
        // A timeout does not cancel an in-progress SQLite write. The receipt is
        // immutable/idempotent; do not resend a Discord message on this error.
        Err(_) => Err(anyhow::anyhow!("tof_outcome_write_timeout")),
    }
}

fn reference_from_state(state:&RuntimeState,at:i64)->Option<PriceObservation>{
 if at<=0{return None;}
 state.sampler.lock().unwrap_or_else(|e|e.into_inner()).recent_references.iter().rev().find(|p|p.reference_source==ledger::COMPOSITE_REFERENCE_SOURCE&&p.price.is_finite()&&p.price>0.0&&p.source_ts_ms>0&&p.source_ts_ms<=p.received_at_ms&&p.received_at_ms<=at&&at-p.source_ts_ms<=5000).cloned()
}
