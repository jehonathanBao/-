//! Public, allowlisted context contracts. No account, execution or raw payload fields.
use serde::{Deserialize, Serialize};
pub use super::price_path::{VenuePriceResponse,VenuePriceEndpoint};

pub const VERSION: &str = "trader_context_v1";
pub const CURRENT_PRICE_MAX_AGE_MS: i64 = 10_000;
pub const SNAPSHOT_MAX_AGE_MS: i64 = 15_000;
pub const MAX_CASES: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataState {
    Fresh,
    Stale,
    Unavailable,
    Disabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Bullish,
    Bearish,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceStatus {
    Available,
    Unavailable,
    Stale,
    Conflicting,
    InsufficientSamples,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Metric {
    pub status: EvidenceStatus,
    pub value: Option<f64>,
    pub unit: String,
    pub source: String,
    pub source_at_ms: Option<i64>,
    pub received_at_ms: Option<i64>,
    pub reason_codes: Vec<String>,
}
impl Metric {
    pub fn unavailable(unit: &str, reason: &str) -> Self {
        Self {
            status: EvidenceStatus::Unavailable,
            value: None,
            unit: unit.into(),
            source: String::new(),
            source_at_ms: None,
            received_at_ms: None,
            reason_codes: vec![reason.into()],
        }
    }
    pub fn observed(
        value: f64,
        unit: &str,
        source: &str,
        source_at: i64,
        known_at: i64,
        cutoff: i64,
    ) -> Self {
        if !value.is_finite()
            || source.is_empty()
            || source.len() > 100
            || source_at <= 0
            || known_at < source_at
            || known_at > cutoff
            || source_at > cutoff
        {
            return Self::unavailable(unit, "invalid_or_not_yet_known_observation");
        }
        Self {
            status: EvidenceStatus::Available,
            value: Some(value),
            unit: unit.into(),
            source: source.into(),
            source_at_ms: Some(source_at),
            received_at_ms: Some(known_at),
            reason_codes: vec![],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PressureContext {
    #[serde(default)]
    pub return_convention: Option<String>,
    pub window_sec: u64,
    pub aggressive_buy_btc: Metric,
    pub aggressive_sell_btc: Metric,
    pub aggressive_buy_notional_usd: Metric,
    pub aggressive_sell_notional_usd: Metric,
    pub net_notional_usd: Metric,
    pub imbalance: Metric,
    pub price_move_bps: Metric,
    pub aligned_response_bps: Metric,
    pub response_per_million_net: Metric,
    pub baseline_percentile: Metric,
    pub baseline_median_response: Metric,
    pub baseline_samples: usize,
    pub interpretation: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StructuralZone {
    pub kind: String,
    pub lower_usd: f64,
    pub upper_usd: f64,
    pub source: String,
    pub source_at_ms: i64,
    pub known_at_ms: i64,
    pub frozen_at_ms: i64,
    pub window_sec: u64,
    #[serde(default)]
    pub sampling: Option<StructureSampling>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StructureSampling {
    pub coverage: f64,
    pub observed_samples: usize,
    pub observed_slots: usize,
    pub expected_slots: usize,
    pub slot_ms: i64,
    pub max_gap_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StructureContext {
    pub zones: Vec<StructuralZone>,
    pub v2_boundary_proven: bool,
    pub current_price: Metric,
    pub price_validation_status: String,
    pub vwap: Metric,
    pub volume_profile_status: String,
    pub missing_reasons: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpportunityState {
    InsufficientEvidence,
    Invalidated,
    AwaitingConfirmation,
    AlreadyExtended,
    SpaceLimited,
    ContextAvailable,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpportunityContext {
    pub state: OpportunityState,
    pub first_frozen_target: Metric,
    pub current_opposing_target: Metric,
    pub moved_since_first_seen: Metric,
    pub distance_to_opposing_zone: Metric,
    pub distance_to_invalidation: Metric,
    pub structural_ratio: Metric,
    pub progress_to_frozen_zone: Metric,
    pub cost_adjusted_distance: Metric,
    pub reason_codes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VenueContext {
    pub venue: String,
    pub market: String,
    pub direction: Direction,
    pub status: EvidenceStatus,
    pub source_at_ms: Option<i64>,
    pub known_at_ms: Option<i64>,
    pub net_notional_usd: Option<f64>,
    pub window_start_at_ms: i64,
    pub window_end_at_ms: i64,
    pub activity_coverage: f64,
    pub price_response_bps: Metric,
    #[serde(default)]
    pub price_path: Option<VenuePriceResponse>,
    pub reason_codes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FundingContext {
    pub venue: String,
    pub rate: Metric,
    pub interval_hours: Metric,
    pub next_funding_time_ms: Option<i64>,
    pub kind: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OiWindowObservation {
    pub venue: String,
    pub market: String,
    pub window_start_at_ms: i64,
    pub window_end_at_ms: i64,
    pub start_source_at_ms: i64,
    pub end_source_at_ms: i64,
    pub start_known_at_ms: i64,
    pub end_known_at_ms: i64,
    pub start_quantity_btc: f64,
    pub end_quantity_btc: f64,
    pub delta: Metric,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfluenceContext {
    pub status: EvidenceStatus,
    pub sources: Vec<VenueContext>,
    pub oi: Metric,
    pub oi_sources: Vec<Metric>,
    #[serde(default)]
    pub oi_details: Vec<OiWindowObservation>,
    pub funding_sources: Vec<Metric>,
    pub funding_details: Vec<FundingContext>,
    pub lead_lag_status: String,
    pub coverage_semantics: String,
    pub funding: Metric,
    pub liquidation_sample_btc: Metric,
    pub supporting_evidence: Vec<String>,
    pub contradicting_evidence: Vec<String>,
    pub missing_reasons: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvalidationContext {
    pub boundary: Metric,
    pub semantics: String,
    pub status: String,
    pub criteria: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineEntry {
    pub observed_at_ms: i64,
    pub stage: String,
    pub direction: Direction,
    pub source_event_id: String,
    pub reason_codes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationSummary {
    pub status: String,
    pub case_count: usize,
    pub message_count: usize,
    pub complete: usize,
    pub pending: usize,
    pub unknown: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageUpdateView {
    pub status: String,
    pub observed_at_ms: Option<i64>,
    pub updated_at_ms: Option<i64>,
}
impl Default for MessageUpdateView {
    fn default() -> Self {
        Self {
            status: "unavailable".into(),
            observed_at_ms: None,
            updated_at_ms: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraderCaseContext {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behavior_explanation: Option<super::explanation::BehaviorExplanation>,
    pub case_id: String,
    pub source_event_id: String,
    pub grade_process_id: Option<String>,
    pub execution_process_id: String,
    pub canonical_grade: Option<String>,
    pub event_at_ms: i64,
    pub first_seen_at_ms: i64,
    pub first_seen_price: Metric,
    pub source_known_at_ms: i64,
    pub behavior_confirmed_at_ms: Option<i64>,
    pub confirmation_price: Metric,
    pub delivery_ack_at_ms: Option<i64>,
    pub delivery_reference_price: Metric,
    pub behavior: String,
    pub behavior_stage: String,
    pub direction: Direction,
    pub current_price_validation: String,
    pub expires_at_ms: i64,
    pub pressure: Option<PressureContext>,
    pub structure: Option<StructureContext>,
    pub opportunity: Option<OpportunityContext>,
    pub confluence: Option<ConfluenceContext>,
    pub invalidation: Option<InvalidationContext>,
    pub timeline: Vec<TimelineEntry>,
    pub evaluation_summary: Option<EvaluationSummary>,
    #[serde(default)]
    pub receipt_outcomes: Vec<ReceiptOutcomeView>,
    #[serde(default)]
    pub message_update: MessageUpdateView,
    pub missing_reasons: Vec<String>,
}

/// Nonoverlapping source intervals, sampled at one monotonic handoff/error
/// boundary. The source queue is already included in source_total. Millisecond
/// truncation can leave less than eight milliseconds between the sum and total.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextSourceTiming {
    pub queue: Option<u64>,
    pub connection_setup: Option<u64>,
    pub source_read: Option<u64>,
    pub shadow_read: Option<u64>,
    pub price_read: Option<u64>,
    pub graph_compute: Option<u64>,
    pub snapshot_copy: Option<u64>,
    pub other_source: Option<u64>,
    pub source_total: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextWorkDiagnostic {
    pub cutoff_ms: i64,
    pub completed_at_ms: i64,
    pub total_work_ms: u64,
    pub remaining_budget_ms: u64,
    pub phase: String,
    pub status: String,
    pub error_code: Option<String>,
    pub intake_deferred_code: Option<String>,
    pub archive_deferred_code: Option<String>,
    /// Fixed cache check/path only; never a committed-write or admission receipt.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub capacity_preflight_reason: Option<String>,
    /// Fixed producer stage names only; never SQL, source identities or errors.
    pub phase_durations_ms: std::collections::BTreeMap<String, u64>,
    /// Optional for callers that have only the legacy source aggregate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_timing: Option<ContextSourceTiming>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
pub struct ContextLedgerFailure {
    pub phase:String,
    pub error_code:String,
    pub at_ms:i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextRuntimeMetrics {
    #[serde(default)]
    pub storage_write_diagnostics: Option<crate::storage::sqlite::WriterDiagnosticsSnapshot>,
    #[serde(default)]
    pub last_run: Option<ContextWorkDiagnostic>,
    #[serde(default)]
    pub last_failure: Option<ContextWorkDiagnostic>,
    #[serde(default)]
    pub recent_failures: Vec<ContextWorkDiagnostic>,
    pub update_busy: bool,
    pub update_applied: u64,
    pub update_unavailable: u64,
    pub update_unknown: u64,
    pub update_wall_ms: u64,
    pub ledger_busy: bool,
    pub ledger_enqueued: u64,
    pub ledger_persisted: u64,
    pub ledger_overflow: u64,
    pub ledger_failures: u64,
    #[serde(default)]
    pub ledger_phase_failures: std::collections::BTreeMap<String,u64>,
    #[serde(default)]
    pub ledger_last_failure: Option<ContextLedgerFailure>,
    pub ledger_work_ms: u64,
    pub ledger_over_budget: u64,
    pub ledger_coverage_incomplete: bool,
    pub busy: bool,
    pub skipped: u64,
    pub failures: u64,
    pub over_budget: u64,
    pub last_queue_ms: u64,
    pub last_work_ms: u64,
    pub write_skipped: u64,
    pub source_stage_ms: u64,
    pub last_total_ms: u64,
    pub budget_ms: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraderContextSnapshot {
    pub runtime_metrics: Option<ContextRuntimeMetrics>,
    pub version: String,
    pub rule_version: String,
    pub symbol: String,
    pub server_time_ms: Option<i64>,
    pub as_of_ms: Option<i64>,
    pub calculated_at_ms: Option<i64>,
    pub published_at_ms: Option<i64>,
    pub evidence_cutoff_ms: Option<i64>,
    pub expires_at_ms: Option<i64>,
    pub data_state: DataState,
    pub forecast_status: String,
    pub read_only: bool,
    pub analysis_only: bool,
    pub execution_enabled: bool,
    pub cases: Vec<TraderCaseContext>,
    pub missing_reasons: Vec<String>,
}
impl TraderContextSnapshot {
    pub fn empty(state: DataState, reason: &str) -> Self {
        Self {
            runtime_metrics: None,
            version: VERSION.into(),
            rule_version: VERSION.into(),
            symbol: "BTC".into(),
            server_time_ms: None,
            as_of_ms: None,
            calculated_at_ms: None,
            published_at_ms: None,
            evidence_cutoff_ms: None,
            expires_at_ms: None,
            data_state: state,
            forecast_status: "unvalidated".into(),
            read_only: true,
            analysis_only: true,
            execution_enabled: false,
            cases: vec![],
            missing_reasons: vec![reason.into()],
        }
    }
}

/// These are internal public-market facts, not deserializable HTTP inputs.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClockedPrice {
    pub source: String,
    pub source_at_ms: i64,
    pub received_at_ms: i64,
    pub price: f64,
}
impl ClockedPrice {
    pub fn valid_at(&self, cutoff: i64) -> bool {
        self.source_at_ms > 0
            && self.source_at_ms <= self.received_at_ms
            && self.received_at_ms <= cutoff
            && self.price.is_finite()
            && self.price > 0.0
            && !self.source.is_empty()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WindowFlow {
    pub source: String,
    pub venue: String,
    pub market: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub known_at_ms: i64,
    pub buy_btc: f64,
    pub sell_btc: f64,
    pub buy_usd: f64,
    pub sell_usd: f64,
    pub coverage: f64,
}
impl WindowFlow {
    pub fn valid_at(&self, cutoff: i64) -> bool {
        self.start_ms > 0
            && self.end_ms > self.start_ms
            && self.end_ms <= self.known_at_ms
            && self.known_at_ms <= cutoff
            && !self.source.is_empty()
            && [self.buy_btc, self.sell_btc, self.buy_usd, self.sell_usd]
                .iter()
                .all(|v| v.is_finite() && *v >= 0.0)
            && self.coverage.is_finite()
            && (0.95..=1.0).contains(&self.coverage)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PressureBaseline {
    pub flow: WindowFlow,
    pub start: ClockedPrice,
    pub end: ClockedPrice,
}
#[derive(Clone, Debug)]
pub struct GradeAssociation {
    pub source_event_id: String,
    pub grade_process_id: String,
    pub causal_cutoff_ms: i64,
    pub grade: String,
}
#[derive(Clone, Debug)]
pub struct ContextInputs {
    pub missing_reasons: Vec<String>,
    pub cutoff_ms: i64,
    pub calculated_at_ms: i64,
    pub source_event_id: String,
    pub source_at_ms: i64,
    pub source_known_at_ms: i64,
    pub execution: Option<super::super::execution_process::ExecutionProcess>,
    pub grade: Option<GradeAssociation>,
    pub first_seen_at_ms: i64,
    pub first_seen_price: Option<ClockedPrice>,
    pub flow: Option<WindowFlow>,
    pub window_start_price: Option<ClockedPrice>,
    pub window_end_price: Option<ClockedPrice>,
    pub prices: Vec<ClockedPrice>,
    pub baseline: Vec<PressureBaseline>,
    pub venues: Vec<WindowFlow>,
    pub confirmed_at_ms: Option<i64>,
    pub confirmed_price: Option<ClockedPrice>,
    pub delivery_anchor: Option<ContextAnchor>,
    pub timeline: Vec<TimelineEntry>,
    pub frozen_zones: Vec<StructuralZone>,
    pub oi: Vec<Metric>,
    pub oi_windows: Vec<OiWindowObservation>,
    pub funding: Vec<Metric>,
    pub funding_observations: Vec<crate::aggregated_funding::model::FundingPoint>,
    pub venue_price_responses: Vec<(String, String, Metric)>,
    pub venue_price_paths: Vec<VenuePriceResponse>,
    pub liquidation: Option<Metric>,
}
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ContextBuildError {
    #[error("invalid_context_clock_or_bounds")]
    InvalidClock,
    #[error("context_source_identity_mismatch")]
    SourceMismatch,
    #[error("context_observation_limit")]
    ObservationLimit,
}
impl ContextInputs {
    pub fn observation(
        cutoff: i64,
        source_id: &str,
        source_at: i64,
    ) -> Result<Self, ContextBuildError> {
        let v = Self {
            missing_reasons: vec![],
            cutoff_ms: cutoff,
            calculated_at_ms: cutoff,
            source_event_id: source_id.into(),
            source_at_ms: source_at,
            source_known_at_ms: cutoff,
            execution: None,
            grade: None,
            first_seen_at_ms: cutoff,
            first_seen_price: None,
            flow: None,
            window_start_price: None,
            window_end_price: None,
            prices: vec![],
            baseline: vec![],
            venues: vec![],
            confirmed_at_ms: None,
            confirmed_price: None,
            delivery_anchor: None,
            timeline: vec![],
            frozen_zones: vec![],
            oi: vec![],
            oi_windows: vec![],
            funding: vec![],
            funding_observations: vec![],
            venue_price_responses: vec![],
            venue_price_paths: vec![],
            liquidation: None,
        };
        v.validate()?;
        Ok(v)
    }
    pub fn validate(&self) -> Result<(), ContextBuildError> {
        if self.cutoff_ms <= 0
            || self.source_at_ms <= 0
            || self.source_at_ms > self.source_known_at_ms
            || self.source_known_at_ms > self.cutoff_ms
            || self.first_seen_at_ms <= 0
            || self.first_seen_at_ms > self.cutoff_ms
            || self.calculated_at_ms < self.cutoff_ms
            || self.calculated_at_ms >= self.cutoff_ms.saturating_add(SNAPSHOT_MAX_AGE_MS)
        {
            return Err(ContextBuildError::InvalidClock);
        }
        if self.source_event_id.is_empty() || self.source_event_id.len() > 512 {
            return Err(ContextBuildError::SourceMismatch);
        }
        if self.prices.len() > 100_000
            || self.baseline.len() > 20_000
            || self.funding_observations.len() > 260
            || self.venue_price_responses.len() > 12
            || self.venue_price_paths.len() > 12
            || self.oi_windows.len() > 12
            || self.venues.len() > 12
            || self.frozen_zones.len() > 20
        {
            return Err(ContextBuildError::ObservationLimit);
        }
        if let Some(p) = &self.execution {
            let v = &p.market_validation;
            if v.validated_at_ms <= 0
                || v.validated_at_ms > self.cutoff_ms
                || v.latest_price_at_ms
                    .is_some_and(|t| t <= 0 || t > self.cutoff_ms)
                || v.price_source != "monitor_btc_composite_mid"
                || self.source_at_ms.saturating_add(1) > self.cutoff_ms
            {
                return Err(ContextBuildError::InvalidClock);
            }
            if !p.process.source_event_ids.contains(&self.source_event_id)
                || p.process.latest_source_event_id != self.source_event_id
                || p.process.symbol != "BTC"
                || p.process.last_observed_at_ms != self.source_at_ms.saturating_add(1)
            {
                return Err(ContextBuildError::SourceMismatch);
            }
        }
        if let Some(g) = &self.grade {
            if g.source_event_id != self.source_event_id
                || g.causal_cutoff_ms != self.source_at_ms.saturating_add(1)
                || g.grade_process_id.is_empty()
                || self
                    .execution
                    .as_ref()
                    .is_some_and(|p| p.process.process_id == g.grade_process_id)
                || !matches!(g.grade.as_str(), "B" | "A" | "S" | "C")
            {
                return Err(ContextBuildError::SourceMismatch);
            }
        }
        Ok(())
    }
}
/// An acknowledgement is platform success observed locally, never a user read.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextAnchor {
    pub case_identity_version: String,
    pub grade_process_id: Option<String>,
    pub execution_process_id: Option<String>,
    pub association_status: String,
    pub source_event_at_ms: i64,
    pub send_started_at_ms: i64,
    pub delivery_rule_version: String,
    pub direction_basis: String,
    pub context_at_delivery: Option<TraderCaseContext>,
    pub message_embeds: Vec<serde_json::Value>,
    pub platform: String,
    pub message_id: String,
    pub channel_id: String,
    pub route_key: String,
    pub case_id: String,
    pub source_event_id: String,
    pub stage: String,
    pub rule_version: String,
    pub delivery_ack_at_ms: i64,
    pub context_as_of_ms: Option<i64>,
    pub direction: Direction,
    pub reference_price: Metric,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextOutcome {
    #[serde(default)]
    pub last_observed_source_at_ms: Option<i64>,
    #[serde(default)]
    pub evaluated_at_ms: Option<i64>,
    pub platform: String,
    pub message_id: String,
    pub rule_version: String,
    pub horizon_sec: u64,
    pub horizon_end_ms: i64,
    pub status: String,
    pub coverage: f64,
    pub max_gap_ms: i64,
    pub mfe_usd: Option<f64>,
    pub mae_usd: Option<f64>,
    pub end_change_usd: Option<f64>,
    pub favorable_500: Option<bool>,
    pub adverse_500: Option<bool>,
    pub first_touch: String,
    pub favorable_first_at_ms: Option<i64>,
    pub adverse_first_at_ms: Option<i64>,
    pub reason_codes: Vec<String>,
}

/// Public result projection; no routing, recipient, message ID or raw template.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptOutcomeView {
    pub delivery_ack_at_ms: i64,
    pub direction: Direction,
    pub reference_price: Metric,
    pub rule_version: String,
    pub horizon_sec: u64,
    pub horizon_end_ms: i64,
    pub evaluated_at_ms: Option<i64>,
    pub last_observed_source_at_ms: Option<i64>,
    pub status: String,
    pub coverage: Option<f64>,
    pub max_gap_ms: Option<i64>,
    pub mfe_usd: Option<f64>,
    pub mae_usd: Option<f64>,
    pub end_change_usd: Option<f64>,
    pub favorable_500: Option<bool>,
    pub adverse_500: Option<bool>,
    pub first_touch: String,
    pub reason_codes: Vec<String>,
}
