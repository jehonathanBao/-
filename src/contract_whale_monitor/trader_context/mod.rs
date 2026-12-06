//! Read-only contextual observations; canonical grading and execution remain elsewhere.
pub mod confluence;
pub mod explanation;
mod inputs;
pub(crate) mod venue_prices;
pub(crate) mod price_path;
pub mod lifecycle;
pub mod opportunity;
pub mod outcome;
pub mod pressure;
mod runtime;
mod read_clock;
pub(crate) use read_clock::apply_snapshot_read_clock;
pub mod snapshot;
pub mod structure;
pub mod types;

use parking_lot::RwLock;
use std::sync::Arc;
use types::{
    DataState, TraderContextSnapshot, MAX_CASES,
    SNAPSHOT_MAX_AGE_MS, VERSION,
};

#[derive(Clone, Default)]
pub struct TraderContextRuntime {
    snapshot: Arc<RwLock<Option<TraderContextSnapshot>>>,
    worker: Arc<runtime::Worker>,
}
impl TraderContextRuntime {
    /// Only the background producer publishes. HTTP readers cannot renew clocks.
    pub fn publish(&self, snapshot: TraderContextSnapshot, now_ms: i64) -> bool {
        let (Some(as_of), Some(cutoff), Some(calculated), Some(published), Some(expires)) = (
            snapshot.as_of_ms,
            snapshot.evidence_cutoff_ms,
            snapshot.calculated_at_ms,
            snapshot.published_at_ms,
            snapshot.expires_at_ms,
        ) else {
            return false;
        };
        if snapshot.version != VERSION
            || snapshot.rule_version != VERSION
            || snapshot.symbol != "BTC"
            || !snapshot.read_only
            || !snapshot.analysis_only
            || snapshot.execution_enabled
            || snapshot.forecast_status != "unvalidated"
            || snapshot.data_state != DataState::Fresh
            || as_of <= 0
            || cutoff != as_of
            || calculated < cutoff
            || published < calculated
            || published > now_ms
            || expires <= now_ms
            || expires > as_of.saturating_add(SNAPSHOT_MAX_AGE_MS)
            || snapshot.cases.len() > MAX_CASES
        {
            return false;
        }
        let mut current = self.snapshot.write();
        if current
            .as_ref()
            .and_then(|v| v.as_of_ms)
            .is_some_and(|at| at >= as_of)
        {
            return false;
        }
        *current = Some(snapshot);
        true
    }
    pub fn snapshot(&self, enabled: bool, now_ms: i64) -> TraderContextSnapshot {
        self.snapshot_with_clock(enabled, || now_ms)
    }
    pub(crate) fn snapshot_with_clock(&self, enabled: bool, clock: impl FnOnce()->i64)->TraderContextSnapshot {
        if !enabled {
            return TraderContextSnapshot::empty(DataState::Disabled, "monitor_disabled");
        }
        let mut snapshot = self.snapshot.read().clone().unwrap_or_else(|| {
            TraderContextSnapshot::empty(DataState::Unavailable, "context_not_observed")
        });
        snapshot.runtime_metrics = Some(self.diagnostics());
        apply_snapshot_read_clock(&mut snapshot, clock());
        snapshot
    }
}

pub type ReferenceReader=Arc<dyn Fn(i64)->Option<types::ClockedPrice>+Send+Sync>;
struct Binding{worker:std::sync::Weak<runtime::Worker>,snapshot:std::sync::Weak<RwLock<Option<TraderContextSnapshot>>>}
static BINDINGS:std::sync::OnceLock<std::sync::Mutex<std::collections::BTreeMap<std::path::PathBuf,Binding>>>=std::sync::OnceLock::new();
fn bindings()->&'static std::sync::Mutex<std::collections::BTreeMap<std::path::PathBuf,Binding>>{BINDINGS.get_or_init(Default::default)}
impl TraderContextRuntime {
    pub fn bind_delivery_observer(&self,store:&crate::storage::SqliteStore,reader:ReferenceReader)->bool{
        self.set_reference_reader(reader);
        let mut registry=bindings().lock().unwrap_or_else(|e|e.into_inner());registry.retain(|_,b|b.worker.strong_count()>0&&b.snapshot.strong_count()>0);
        if registry.len()>=16&&!registry.contains_key(store.path()){return false;}
        registry.insert(store.path().to_path_buf(),Binding{worker:Arc::downgrade(&self.worker),snapshot:Arc::downgrade(&self.snapshot)});true
    }
}
fn bound_runtime(store:&crate::storage::SqliteStore)->Option<TraderContextRuntime>{let registry=bindings().lock().unwrap_or_else(|e|e.into_inner());let b=registry.get(store.path())?;Some(TraderContextRuntime{worker:b.worker.upgrade()?,snapshot:b.snapshot.upgrade()?})}
pub fn observe_confirmed_delivery(store:&crate::storage::SqliteStore,signal:&super::types::ContractWhaleSignal,receipt:&crate::alerts::discord_delivery::DiscordDeliveryReceipt,configured_webhook:&str,send_started:i64,ack:i64,payload:&serde_json::Value)->bool{
 let Some(runtime)=bound_runtime(store)else{return false};
 runtime.enqueue_actual_receipt(signal,receipt,configured_webhook,send_started,ack,payload,None)
}
pub(crate) fn delivery_envelope(store:Option<&crate::storage::SqliteStore>,signal:&super::types::ContractWhaleSignal,payload:serde_json::Value,now:i64)->lifecycle::DeliveryEnvelope{
 let Some(runtime)=store.and_then(bound_runtime)else{return lifecycle::DeliveryEnvelope{payload,used_context:None,as_of_ms:None}};
 lifecycle::enrich(&runtime.snapshot(true,now),signal,payload,now)
}
pub(crate) fn observe_delivery_envelope(store:&crate::storage::SqliteStore,signal:&super::types::ContractWhaleSignal,receipt:&crate::alerts::discord_delivery::DiscordDeliveryReceipt,webhook:&str,start:i64,ack:i64,envelope:&lifecycle::DeliveryEnvelope)->bool{
 let Some(runtime)=bound_runtime(store)else{return false};let used=envelope.used_context.as_ref().zip(envelope.as_of_ms);
 let accepted=runtime.enqueue_actual_receipt(signal,receipt,webhook,start,ack,&envelope.payload,used);if accepted{runtime.schedule_ledger(store.clone(),ack);}accepted
}
