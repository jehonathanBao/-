//! Geometry of already-observed levels, never an expected return.
use super::types::*;
pub fn build_opportunity(i: &ContextInputs, s: &StructureContext) -> OpportunityContext {
    let m = |u| Metric::unavailable(u, "structure_or_reference_not_observed");
    let mut o = OpportunityContext {
        state: OpportunityState::InsufficientEvidence,
        first_frozen_target: m("USD"),
        current_opposing_target: m("USD"),
        moved_since_first_seen: m("USD"),
        distance_to_opposing_zone: m("USD"),
        distance_to_invalidation: m("USD"),
        structural_ratio: m("ratio"),
        progress_to_frozen_zone: m("ratio"),
        cost_adjusted_distance: Metric::unavailable(
            "USD",
            "versioned_execution_costs_not_observed",
        ),
        reason_codes: vec![],
    };
    if i.validate().is_err() || s.current_price.status != EvidenceStatus::Available {
        o.reason_codes.push("unknown_or_stale_context".into());
        return o;
    }
    let Some(p) = &i.execution else { return o };
    let v = &p.market_validation;
    let sign = match v.source_direction_hypothesis.as_str() {
        "bullish" => 1.0,
        "bearish" => -1.0,
        _ => return o,
    };
    let (Some(current), Some(first)) = (
        s.current_price.value,
        i.first_seen_price.as_ref().filter(|p| {
            p.source == "monitor_btc_composite_mid"
                && p.source == s.current_price.source
                && p.valid_at(i.first_seen_at_ms)
                && i.first_seen_at_ms - p.source_at_ms <= 5000
        }),
    ) else {
        return o;
    };
    let metric = |x, u| {
        Metric::observed(
            x,
            u,
            "frozen_composite_structure_geometry",
            s.current_price.source_at_ms.unwrap_or(i.cutoff_ms),
            s.current_price.received_at_ms.unwrap_or(i.cutoff_ms),
            i.cutoff_ms,
        )
    };
    o.moved_since_first_seen = metric(sign * (current - first.price), "USD");
    let zones = s
        .zones
        .iter()
        .filter(|z| {
            z.frozen_at_ms <= i.first_seen_at_ms
                && z.known_at_ms <= z.frozen_at_ms
                && z.source == "monitor_btc_composite_mid"
        })
        .map(|z| if sign > 0.0 { z.lower_usd } else { z.upper_usd })
        .collect::<Vec<_>>();
    let first_target = zones
        .iter()
        .copied()
        .filter_map(|x| {
            let d = sign * (x - first.price);
            (d > 0.0).then_some((d, x))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let current_target = zones
        .iter()
        .copied()
        .filter_map(|x| {
            let d = sign * (x - current);
            (d > 0.0).then_some((d, x))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((initial, target)) = first_target {
        o.first_frozen_target = metric(target, "USD");
        o.progress_to_frozen_zone = metric(sign * (current - first.price) / initial, "ratio");
    }
    let (Some((room, target)), Some(boundary)) = (
        current_target,
        v.active_invalidation_boundary_usd
            .filter(|b| s.v2_boundary_proven && b.is_finite() && *b > 0.0),
    ) else {
        o.reason_codes
            .push("opposing_zone_or_causally_proven_buffered_invalidation_missing".into());
        return o;
    };
    if first_target.is_none() {
        return o;
    }
    o.current_opposing_target = metric(target, "USD");
    let risk = sign * (current - boundary);
    o.distance_to_opposing_zone = metric(room, "USD");
    o.distance_to_invalidation = metric(risk.max(0.0), "USD");
    if v.status == "invalidated" {
        o.state = OpportunityState::Invalidated;
        return o;
    }
    if risk <= 0.0 {
        o.reason_codes
            .push("nonpositive_invalidation_distance".into());
        return o;
    }
    let ratio = room / risk;
    o.structural_ratio = metric(ratio, "ratio");
    let confirmed = matches!(
        p.process.state,
        super::super::behavior_process::BehaviorProcessState::Confirmed
            | super::super::behavior_process::BehaviorProcessState::Strengthened
    ) && v.status == "accepted"
        && v.current_direction == v.source_direction_hypothesis
        && p.process.expires_at_ms > i.cutoff_ms
        && v.validated_at_ms <= i.cutoff_ms
        && v.valid_until_ms.is_some_and(|t| t > i.cutoff_ms);
    o.state = if !confirmed {
        OpportunityState::AwaitingConfirmation
    } else if o.progress_to_frozen_zone.value.is_some_and(|v| v >= 0.60) {
        OpportunityState::AlreadyExtended
    } else if ratio < 1.50 {
        OpportunityState::SpaceLimited
    } else {
        OpportunityState::ContextAvailable
    };
    o
}
