//! Bounded observations from the latest frozen source only. No new detector or gate.
use serde::{Deserialize, Serialize};
use super::types::{ContextBuildError, ContextInputs, EvidenceStatus};
use super::super::{behavior_process::BehaviorProcessState, execution_process::evaluate_source_admission,
    types::{ContractWhaleMarketType, ContractWhaleSignal}};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Availability { Available, Gap, Stale, Invalidated, Expired }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum SourceState { Established, NotEstablished, Missing, Invalidated, Expired }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum PriceState { SameDirection, WeakOrOpposing, Unknown }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Side { ActiveBuy, ActiveSell, PassiveBid, PassiveAsk, Unknown }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HypothesisId { H1, H2 }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
pub struct Persistence {
    pub observed_bins: usize, pub expected_bins: usize,
    pub aligned_bin_fraction: f64, pub net_participation: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
pub struct Passive {
    pub quantity_basis: String,
    pub matched_normal_notional_usd: f64, pub replenished_normal_notional_usd: f64,
    pub independent_bins: usize, pub activity_coverage: f64,
    pub paired_side_normal_notional_usd: Option<f64>, pub paired_total_normal_notional_usd: Option<f64>,
    pub covered_duration_ms: Option<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
pub struct Hypothesis {
    pub id: HypothesisId, pub side: Side,
    pub quantity_basis: String,
    /// State at evidenceCutoffMs, not a claim of continuing present support.
    pub source_state: SourceState, pub price_state: PriceState,
    pub support: Vec<String>, pub conflicts: Vec<String>, pub missing: Vec<String>, pub alternatives: Vec<String>,
    pub persistence: Option<Persistence>, pub passive: Option<Passive>,
    pub aligned_response_bps: Option<f64>, pub price_basis: String, pub return_convention: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
pub struct Timing {
    pub confirmation_delay_ms: Option<i64>, pub price_change_usd: Option<f64>, pub price_change_bps: Option<f64>,
    pub price_basis: String, pub return_convention: String, pub reason_codes: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
pub struct BehaviorExplanation {
    pub schema_version: String, pub evidence_scope: String,
    pub source_event_id: String, pub source_known_at_ms: i64, pub evidence_cutoff_ms: i64,
    pub window_start_ms: i64, pub window_end_ms: i64,
    pub source_quality: bool, pub source_admitted: bool, pub source_price_accepted: bool, pub source_qualified: bool,
    pub process_confirmed: bool, pub availability: Availability,
    pub process_price_basis: String, pub same_venue_acceptance_proven: bool, pub process_evidence_scope: String,
    pub support: Vec<String>, pub conflicts: Vec<String>, pub missing: Vec<String>,
    pub hypotheses: [Hypothesis; 2], pub timing: Timing, pub validation_status: String,
}

// Never copy arbitrary diagnostic text, source reasons or source payloads.
fn selected<'a>(values: impl Iterator<Item=&'a String>) -> Vec<String> {
    const ALLOWED: &[&str] = &[
        "independent_closed_source_windows", "long_window_closed_minutes_confirmed",
        "matched_passive_execution_and_replenishment", "matched_execution_with_limited_event_price_response",
        "measured_signed_event_price_passes_declared_dynamic_threshold", "current_closed_price_accepts_observed_direction",
        "two_closed_samples_crossed_frozen_adverse_boundary", "observed_boundary_break_then_two_closed_reentry_samples",
        "latest_qualified_source_confirmation", "fresh_process_observation", "original_execution_anchor_not_loaded",
        "continuous_price_missing_invalid_future_unsorted_or_duplicate", "continuous_price_partial_closed_slot_path",
        "continuous_price_stale_or_anchor_outside_two_hour_retention", "frozen_prior_price_range_unavailable",
        "latest_source_price_and_confirmation_criteria", "measured_signed_event_price_acceptance",
        "current_closed_price_directional_acceptance", "directional_source_hypothesis",
    ];
    let mut out=Vec::new();
    for value in values { if ALLOWED.contains(&value.as_str()) && !out.contains(value) {
        out.push(value.clone()); if out.len()==8 {break}
    }}
    out
}
fn add(codes:&mut Vec<String>, code:&str) {
    if codes.len()<8 && !codes.iter().any(|c|c==code) { codes.push(code.into()); }
}
fn timing(i:&ContextInputs)->Timing {
    let mut out=Timing {confirmation_delay_ms:None,price_change_usd:None,price_change_bps:None,
        price_basis:"monitor_btc_composite_mid".into(),return_convention:"simple_bps".into(),reason_codes:vec![]};
    let Some(at)=i.confirmed_at_ms.filter(|at|i.first_seen_at_ms<=*at&&*at<=i.cutoff_ms) else {
        out.reason_codes.push("confirmation_anchor_pending".into());return out
    };
    let valid=|p:&super::types::ClockedPrice,t:i64|p.source=="monitor_btc_composite_mid"
        && p.valid_at(t) && t.saturating_sub(p.source_at_ms)<=5000;
    if let (Some(a),Some(b))=(&i.first_seen_price,&i.confirmed_price) {
        if valid(a,i.first_seen_at_ms)&&valid(b,at) {
            let usd=b.price-a.price;let bps=(b.price/a.price-1.0)*10000.0;
            if usd.is_finite()&&bps.is_finite() {
                out.confirmation_delay_ms=Some(at-i.first_seen_at_ms);out.price_change_usd=Some(usd);out.price_change_bps=Some(bps);
                return out
            }
        }
    }
    out.reason_codes.push("confirmation_reference_basis_or_clock_unavailable".into());out
}

pub(crate) fn build(i:&ContextInputs, row:&ContractWhaleSignal)->Result<BehaviorExplanation,ContextBuildError> {
    let p=i.execution.as_ref().ok_or(ContextBuildError::SourceMismatch)?;
    let end=row.ts.checked_add(1).ok_or(ContextBuildError::SourceMismatch)?;
    let width=i64::try_from(row.window_sec).ok().and_then(|w|w.checked_mul(1000)).ok_or(ContextBuildError::SourceMismatch)?;
    let start=end.checked_sub(width).ok_or(ContextBuildError::SourceMismatch)?;
    let identity=row.id==i.source_event_id && row.id==p.process.latest_source_event_id
        && p.process.source_event_ids.contains(&row.id) && row.ts==i.source_at_ms
        && row.symbol.eq_ignore_ascii_case(&p.process.symbol) && row.symbol.eq_ignore_ascii_case("BTC")
        && row.market_type==ContractWhaleMarketType::Perp && start>0 && end<=i.source_known_at_ms
        && i.source_known_at_ms<=i.cutoff_ms && p.process.latest_window_start_at_ms==start
        && p.process.windows.iter().any(|w|w.source_event_id==row.id&&w.start_at_ms==start&&w.end_at_ms==end)
        && (row.main_exchange.as_deref().is_some_and(|v|v.eq_ignore_ascii_case("binance"))
            || row.active_contract_sources.iter().any(|v|v.eq_ignore_ascii_case("binance")))
        && row.id.len()<=200 && row.id.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_: .".contains(&b))
        && row.passive_execution.as_ref().is_none_or(|e|e.assessed_at_ms<=i.cutoff_ms
            && e.discovery.as_ref().is_none_or(|d|d.first_interval_start_ms<=i.cutoff_ms&&d.last_interval_end_ms<=i.cutoff_ms))
        && row.spot_confirmation.latest_signal_at.is_none_or(|at|at<=i.cutoff_ms);
    if !identity {return Err(ContextBuildError::SourceMismatch)}
    let d=evaluate_source_admission(row);
    let v=&p.market_validation;
    let availability=if p.process.expires_at_ms<=i.cutoff_ms||p.process.state==BehaviorProcessState::Expired {Availability::Expired}
        else if p.process.state==BehaviorProcessState::Invalidated||v.status=="invalidated" {Availability::Invalidated}
        else if v.missing_evidence.iter().any(|r|r=="continuous_price_stale_or_anchor_outside_two_hour_retention") {Availability::Stale}
        else if v.missing_evidence.iter().any(|r|matches!(r.as_str(),"continuous_price_missing_invalid_future_unsorted_or_duplicate"|"continuous_price_partial_closed_slot_path")) {Availability::Gap}
        else {Availability::Available};
    let state=|has:bool,established:bool|if !has {SourceState::Missing}else if !established {SourceState::NotEstablished}else {
        match availability { Availability::Expired=>SourceState::Expired, Availability::Invalidated=>SourceState::Invalidated,
            _=>SourceState::Established }
    };
    let passive=row.passive_execution.as_ref().filter(|e|e.supports_visible(row)||e.supports_discovery(row));
    let any_passive=row.passive_execution.as_ref().is_some_and(|e|e.supports(row)||e.supports_visible(row)||e.supports_discovery(row));
    // The existing admission diagnostic takes the passive branch first. It must
    // never be reused as proof that an attached sustained annotation passed H1.
    let sustained=row.sustained_flow.as_ref().filter(|_|d.source_admitted&&!any_passive);
    let single_venue=row.main_exchange.as_deref().is_some_and(|v|v.eq_ignore_ascii_case("binance"))
        &&(!row.active_contract_sources.is_empty()||!row.exchanges.is_empty())
        &&row.active_contract_sources.iter().all(|s|s.eq_ignore_ascii_case("binance"))
        &&row.exchanges.iter().all(|e|e.exchange.eq_ignore_ascii_case("binance"));
    let mut h1=Hypothesis {id:HypothesisId::H1,quantity_basis:if single_venue&&sustained.is_some(){"q"}else{"unknown"}.into(),
        side:if row.net_volume_btc>0.0{Side::ActiveBuy}else if row.net_volume_btc<0.0{Side::ActiveSell}else{Side::Unknown},
        source_state:state(row.sustained_flow.is_some(),sustained.is_some()),price_state:PriceState::Unknown,
        support:vec![],conflicts:vec![],missing:vec![],alternatives:vec![],
        persistence:sustained.map(|s|Persistence {observed_bins:s.observed_bins,expected_bins:s.expected_bins,
            aligned_bin_fraction:s.aligned_bin_fraction,net_participation:s.net_participation}),passive:None,
        aligned_response_bps:None,price_basis:"unknown".into(),return_convention:"unknown".into()};
    let mut h2=Hypothesis {id:HypothesisId::H2,quantity_basis:if passive.is_some(){"nq"}else{"unknown"}.into(),
        side:passive.map(|e|if e.side=="buy"{Side::PassiveBid}else{Side::PassiveAsk}).unwrap_or(Side::Unknown),
        source_state:state(row.passive_execution.is_some(),passive.is_some()&&d.source_admitted),price_state:PriceState::Unknown,
        support:vec![],conflicts:vec![],missing:vec![],alternatives:vec![],persistence:None,
        passive:passive.filter(|_|d.source_admitted).map(|e|Passive {quantity_basis:"nq".into(),matched_normal_notional_usd:e.matched_notional_usd,
            replenished_normal_notional_usd:e.replenished_notional_usd,independent_bins:e.independent_bins,activity_coverage:e.coverage,
            paired_side_normal_notional_usd:e.discovery.as_ref().filter(|_|e.supports_discovery(row)).map(|d|d.paired_side_normal_notional_usd),
            paired_total_normal_notional_usd:e.discovery.as_ref().filter(|_|e.supports_discovery(row)).map(|d|d.paired_total_normal_notional_usd),
            covered_duration_ms:e.discovery.as_ref().filter(|_|e.supports_discovery(row)).map(|d|d.covered_duration_ms)}),
        aligned_response_bps:None,price_basis:"unknown".into(),return_convention:"unknown".into()};
    if h1.persistence.is_some(){add(&mut h1.support,"sustained_active_pressure_observed")}else{add(&mut h1.missing,"sustained_pressure_qualification_unavailable")}
    if h2.passive.is_some(){add(&mut h2.support,"matched_passive_execution_and_replenishment")}
        else{add(&mut h2.missing,"paired_normal_execution_not_retained_or_qualified_at_cutoff")}
    add(&mut h2.missing,"raw_pair_replay_unavailable");
    add(&mut h2.missing,"opposite_passive_side_not_observed_in_latest_source");
    let response=single_venue.then(||i.venue_price_paths.iter().find(|path|path.venue=="binance"&&path.market=="perp"
        &&path.window_start_at_ms==start&&path.window_end_at_ms==end)).flatten()
        .map(|path|path.metric_at(i.cutoff_ms)).filter(|m|m.status==EvidenceStatus::Available).and_then(|m|m.value);
    for h in [&mut h1,&mut h2] {
        let sign=match h.side {Side::ActiveBuy|Side::PassiveBid=>1.0,Side::ActiveSell|Side::PassiveAsk=>-1.0,Side::Unknown=>0.0};
        if let Some(r)=response.filter(|_|sign!=0.0) {
            h.aligned_response_bps=Some(r*sign);h.price_basis="binance_perp_last".into();h.return_convention="simple_bps".into();
            h.price_state=if r*sign>0.0{PriceState::SameDirection}else{PriceState::WeakOrOpposing};
            if r*sign<=0.0 {add(&mut h.conflicts,"same_window_weak_or_opposing_response")}
        } else {add(&mut h.missing,if single_venue{"same_venue_response_unavailable"}else{"source_price_scope_mismatch"})}
        add(&mut h.missing,"same_venue_frozen_range_acceptance_unavailable");
        add(&mut h.missing,"protocol_continuity_unknown");
        add(&mut h.alternatives,"actor_position_and_causality_unknown");
    }
    if h2.passive.is_none() && h1.price_state==PriceState::WeakOrOpposing {
        add(&mut h2.alternatives,"weak_response_without_passive_pairing");
    }
    if h2.passive.is_some() && ((h2.side==Side::PassiveAsk&&row.net_volume_btc>0.0)
        ||(h2.side==Side::PassiveBid&&row.net_volume_btc<0.0)) {
        add(&mut h1.conflicts,"opposing_visible_replenishment_observed");
        add(&mut h2.alternatives,"aggressive_pressure_opposed_by_visible_refill");
    }
    let mut missing=selected(p.process.missing_evidence.iter().chain(v.missing_evidence.iter()));
    add(&mut missing,"historical_source_pairing_detail_not_projected");
    if !d.source_admitted {add(&mut missing,"source_not_admitted")}
    if !d.source_qualified {add(&mut missing,"source_not_fully_qualified")}
    Ok(BehaviorExplanation {schema_version:"cwm_behavior_explanation_v1".into(),evidence_scope:"latest_frozen_source_window".into(),
        source_event_id:row.id.clone(),source_known_at_ms:i.source_known_at_ms,evidence_cutoff_ms:i.cutoff_ms,
        window_start_ms:start,window_end_ms:end,
        source_quality:d.source_quality,source_admitted:d.source_admitted,source_price_accepted:d.price_accepted,source_qualified:d.source_qualified,
        process_confirmed:matches!(p.process.state,BehaviorProcessState::Confirmed|BehaviorProcessState::Strengthened),availability,
        process_price_basis:"monitor_btc_composite_mid".into(),same_venue_acceptance_proven:false,
        process_evidence_scope:"existing_process_summary".into(),
        support:selected(p.process.supporting_evidence.iter().chain(v.supporting_evidence.iter())),
        conflicts:selected(p.process.contradicting_evidence.iter().chain(v.contradicting_evidence.iter())),missing,
        hypotheses:[h1,h2],timing:timing(i),validation_status:"unvalidated".into()})
}

pub(crate) fn retract(explanation:&mut BehaviorExplanation)->bool {
    // Original invalidation remains a historical fact even after cached expiry.
    if matches!(explanation.availability,Availability::Invalidated|Availability::Expired|Availability::Stale) {return false}
    explanation.availability=Availability::Stale;true
}

pub(crate) const PAYLOAD_OMISSION_REASON: &str = "behavior_explanation_omitted_payload_limit";
pub(crate) const SOURCE_REJECTION_REASON: &str = "behavior_source_rejected_identity_or_knowledge";
/// Mirror the unchanged per-case archive cap, not a whole-snapshot API cap.
/// Count the actual JSON without allocating/copying its payload. Work remains
/// inside the producer's existing job deadline; no SQL or new budget is added.
pub(crate) fn fits_archived_case(case: &super::types::TraderCaseContext) -> bool {
    struct Counter(usize);
    impl std::io::Write for Counter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 = self.0.saturating_add(bytes.len());
            if self.0 > 65536 { return Err(std::io::Error::other("context_snapshot_payload_limit")) }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }
    serde_json::to_writer(Counter(0), case).is_ok()
}
pub(crate) fn omit_oversized(case: &mut super::types::TraderCaseContext) -> bool {
    if case.behavior_explanation.is_none() || fits_archived_case(case) { return false }
    // Keep the original parent intact. If it was already oversized, the old
    // archive gate still fails. The reason belongs to the uncapped snapshot:
    // an exact-64KiB parent cannot accommodate even an extra case reason.
    case.behavior_explanation = None;
    true
}
/// Caller records that the current build appended this exact new reason.
/// Move only that newest annotation, never trim the original parent payload.
pub(crate) fn move_rejection_at_cap(case: &mut super::types::TraderCaseContext) -> bool {
    if fits_archived_case(case) { return false }
    if let Some(index)=case.missing_reasons.iter().rposition(|r|r==SOURCE_REJECTION_REASON) {
        case.missing_reasons.remove(index);
        return true
    }
    false
}
