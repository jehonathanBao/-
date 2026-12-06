//! One verified case assembled from the shared context input contract.
use super::super::behavior_process::BehaviorProcessState;
use super::{
    confluence::build_confluence, opportunity::build_opportunity, pressure::build_pressure,
    structure::build_structure, types::*,
};
fn reference(price: Option<&ClockedPrice>, at: i64, reason: &str) -> Metric {
    price
        .filter(|p| {
            p.source == "monitor_btc_composite_mid" && p.valid_at(at) && at - p.source_at_ms <= 5000
        })
        .map(|p| {
            Metric::observed(
                p.price,
                "USD",
                &p.source,
                p.source_at_ms,
                p.received_at_ms,
                at,
            )
        })
        .unwrap_or_else(|| Metric::unavailable("USD", reason))
}
pub fn build_snapshot(i: &ContextInputs) -> Result<TraderContextSnapshot, ContextBuildError> {
    build_snapshot_with_source(i, None)
}
/// Source must be borrowed from the producer's same frozen cohort, never a later read.
pub fn build_snapshot_with_source(i: &ContextInputs, source: Option<&super::super::types::ContractWhaleSignal>) -> Result<TraderContextSnapshot, ContextBuildError> {
    i.validate()?;
    let Some(p) = &i.execution else {
        return Err(ContextBuildError::SourceMismatch);
    };
    let v = &p.market_validation;
    let structure = build_structure(i);
    let opportunity = build_opportunity(i, &structure);
    let pressure = build_pressure(i);
    let confluence = build_confluence(i);
    let live = structure.current_price.status == EvidenceStatus::Available
        && v.status == "accepted"
        && v.validated_at_ms <= i.cutoff_ms
        && v.valid_until_ms.is_some_and(|x| x > i.cutoff_ms)
        && p.process.expires_at_ms > i.cutoff_ms
        && matches!(
            p.process.state,
            BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened
        );
    let direction = if live {
        match v.current_direction.as_str() {
            "bullish" => Direction::Bullish,
            "bearish" => Direction::Bearish,
            _ => Direction::Unknown,
        }
    } else {
        Direction::Unknown
    };
    let mut expiry = i
        .cutoff_ms
        .saturating_add(SNAPSHOT_MAX_AGE_MS)
        .min(p.process.expires_at_ms);
    if let Some(t) = structure.current_price.source_at_ms {
        expiry = expiry.min(t.saturating_add(CURRENT_PRICE_MAX_AGE_MS));
    }
    if let Some(t) = v.valid_until_ms {
        expiry = expiry.min(t);
    }
    let stage = serde_json::to_value(p.process.state)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or("unknown".into());
    let mut missing = p
        .process
        .missing_evidence
        .iter()
        .take(20)
        .cloned()
        .collect::<Vec<_>>();
    missing.push("source_network_receipt_unknown_first_context_observation_used".into());
    missing.extend(i.missing_reasons.iter().take(12).cloned());
    if i.grade.is_none() {
        missing.push("canonical_grade_not_observed_for_same_source".into());
    }
    let first = reference(
        i.first_seen_price.as_ref(),
        i.first_seen_at_ms,
        "first_observation_reference_not_available_at_the_time",
    );
    let confirmed = i
        .confirmed_at_ms
        .filter(|at| *at >= i.first_seen_at_ms && *at <= i.cutoff_ms);
    let confirmation_price = reference(
        confirmed.and(i.confirmed_price.as_ref()),
        confirmed.unwrap_or(i.cutoff_ms),
        "confirmation_reference_not_observed",
    );
    let delivered = i.delivery_anchor.as_ref().filter(|a| {
        a.platform == "discord"
            && a.case_id == p.process.process_id
            && p.process.source_event_ids.contains(&a.source_event_id)
            && a.delivery_ack_at_ms <= i.cutoff_ms
            && a.rule_version == VERSION
    });
    let boundary = v
        .active_invalidation_boundary_usd
        .filter(|x| structure.v2_boundary_proven && x.is_finite() && *x > 0.0)
        .map(|x| {
            let at = v.boundary_frozen_at_ms.unwrap_or(0);
            Metric::observed(
                x,
                "USD",
                &v.price_source,
                at,
                v.validated_at_ms,
                i.cutoff_ms,
            )
        })
        .unwrap_or_else(|| Metric::unavailable("USD", "active_buffered_v2_boundary_not_observed"));
    let invalidation=InvalidationContext{boundary,semantics:"existing_v2_two_closed_15s_medians_with_actual_dynamic_buffer;reentry_only_after_observed_break".into(),status:if v.status=="invalidated"{"invalidated"}else if live{"active"}else{"unconfirmed"}.into(),criteria:vec!["two_closed_15s_medians_cross_actual_adverse_boundary".into(),"observed_break_then_two_closed_reentry_medians".into()]};
    let timeline = i
        .timeline
        .iter()
        .filter(|t| {
            t.observed_at_ms >= i.first_seen_at_ms
                && t.observed_at_ms <= i.cutoff_ms
                && p.process.source_event_ids.contains(&t.source_event_id)
        })
        .rev()
        .take(24)
        .cloned()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    // Invalid optional source evidence cannot erase the pre-existing parent
    // observation or another valid case. Reject it explicitly, never strengthen.
    let mut source_rejected = false;
    let behavior_explanation = match source.map(|source|super::explanation::build(i, source)) {
        Some(Ok(explanation)) => Some(explanation),
        Some(Err(_)) => {
            source_rejected = true;
            missing.push(super::explanation::SOURCE_REJECTION_REASON.into());
            None
        },
        None => None,
    };
    let mut case = TraderCaseContext {
        behavior_explanation,
        case_id: p.process.process_id.clone(),
        source_event_id: i.source_event_id.clone(),
        grade_process_id: i.grade.as_ref().map(|g| g.grade_process_id.clone()),
        execution_process_id: p.process.process_id.clone(),
        canonical_grade: i.grade.as_ref().map(|g| g.grade.clone()),
        event_at_ms: i.source_at_ms,
        first_seen_at_ms: i.first_seen_at_ms,
        first_seen_price: first,
        source_known_at_ms: i.source_known_at_ms,
        behavior_confirmed_at_ms: confirmed,
        confirmation_price,
        delivery_ack_at_ms: delivered.map(|a| a.delivery_ack_at_ms),
        delivery_reference_price: delivered
            .map(|a| a.reference_price.clone())
            .unwrap_or_else(|| Metric::unavailable("USD", "no_verified_real_delivery_ack")),
        behavior: p.process.behavior.clone(),
        behavior_stage: stage,
        direction,
        current_price_validation: structure.price_validation_status.clone(),
        expires_at_ms: expiry,
        pressure: Some(pressure),
        structure: Some(structure),
        opportunity: Some(opportunity),
        confluence: Some(confluence),
        invalidation: Some(invalidation),
        timeline,
        evaluation_summary: None,
        receipt_outcomes: vec![],
        message_update: MessageUpdateView::default(),
        missing_reasons: missing,
    };
    let mut snapshot = TraderContextSnapshot::empty(DataState::Fresh, "");
    snapshot.missing_reasons.clear();
    snapshot.as_of_ms = Some(i.cutoff_ms);
    snapshot.evidence_cutoff_ms = Some(i.cutoff_ms);
    snapshot.calculated_at_ms = Some(i.calculated_at_ms);
    snapshot.published_at_ms = Some(i.calculated_at_ms);
    snapshot.expires_at_ms = Some(i.cutoff_ms.saturating_add(SNAPSHOT_MAX_AGE_MS));
    if source_rejected && super::explanation::move_rejection_at_cap(&mut case) {
        snapshot.missing_reasons.push(super::explanation::SOURCE_REJECTION_REASON.into());
    }
    if super::explanation::omit_oversized(&mut case) {
        snapshot.missing_reasons.push(super::explanation::PAYLOAD_OMISSION_REASON.into());
    }
    snapshot.cases.push(case);
    Ok(snapshot)
}
