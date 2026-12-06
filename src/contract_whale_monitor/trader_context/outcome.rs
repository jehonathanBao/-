//! Receipt-relative sampled observations; never a trading or delivery path.
use super::types::*;
use std::collections::{BTreeMap, BTreeSet};
pub const EVALUATION_VERSION: &str = "trader_context_receipt_path_v1";
pub const SLOT_MS: i64 = 2500;
pub const MAX_GAP_MS: i64 = 10000;
pub fn valid_reference(a: &ContextAnchor) -> bool {
    let m = &a.reference_price;
    m.status == EvidenceStatus::Available
        && m.value.is_some_and(|p| p.is_finite() && p > 0.0)
        && m.unit == "USD"
        && m.source == "monitor_btc_composite_mid"
        && m.source_at_ms
            .is_some_and(|t| t > 0 && t <= a.delivery_ack_at_ms && a.delivery_ack_at_ms - t <= 5000)
        && m.received_at_ms
            .is_some_and(|t| t >= m.source_at_ms.unwrap_or(i64::MAX) && t <= a.delivery_ack_at_ms)
}
pub fn evaluate(
    a: &ContextAnchor,
    prices: &[ClockedPrice],
    now: i64,
    horizon_sec: u64,
) -> ContextOutcome {
    let end = a
        .delivery_ack_at_ms
        .saturating_add((horizon_sec.min(900) as i64) * 1000);
    let mut o = ContextOutcome {
        last_observed_source_at_ms:None,
        evaluated_at_ms:if now>=end{Some(now)}else{None},
        platform: a.platform.clone(),
        message_id: a.message_id.clone(),
        rule_version: EVALUATION_VERSION.into(),
        horizon_sec,
        horizon_end_ms: end,
        status: "pending".into(),
        coverage: 0.0,
        max_gap_ms: 0,
        mfe_usd: None,
        mae_usd: None,
        end_change_usd: None,
        favorable_500: None,
        adverse_500: None,
        first_touch: "unknown".into(),
        favorable_first_at_ms: None,
        adverse_first_at_ms: None,
        reason_codes: vec![
            "costs_and_executable_prices_unavailable_no_profit_claim".into(),
            "sampled_observed_order_not_complete_tick_path".into(),
        ],
    };
    if !matches!(horizon_sec, 60 | 300 | 900)
        || a.delivery_ack_at_ms <= 0
        || end <= a.delivery_ack_at_ms
        || now <= 0
        || prices.len() > 2000
    {
        o.status = "unknown".into();
        o.reason_codes
            .push("invalid_horizon_anchor_or_bounded_path".into());
        return o;
    }
    let at = now.min(end);
    let mut unique: BTreeMap<i64, &ClockedPrice> = BTreeMap::new();
    let mut conflict = false;
    for p in prices.iter().filter(|p| {
        p.source == "monitor_btc_composite_mid"
            && p.valid_at(at)
            && p.source_at_ms > a.delivery_ack_at_ms
            && p.source_at_ms <= end
    }) {
        if let Some(old) = unique.get(&p.source_at_ms) {
            if p.price.to_bits() != old.price.to_bits() {
                conflict = true;
            } else if p.received_at_ms < old.received_at_ms {
                unique.insert(p.source_at_ms, p);
            }
        } else {
            unique.insert(p.source_at_ms, p);
        }
    }
    let expected = (horizon_sec as i64 * 1000 / SLOT_MS) as usize;
    let slots = unique
        .values()
        .map(|p| (p.received_at_ms - a.delivery_ack_at_ms - 1) / SLOT_MS)
        .filter(|s| *s >= 0 && (*s as usize) < expected)
        .collect::<BTreeSet<_>>();
    o.coverage = slots.len() as f64 / expected as f64;
    o.last_observed_source_at_ms=unique.keys().next_back().copied();
    let mut previous = a.delivery_ack_at_ms;
    for p in unique.values() {
        o.max_gap_ms = o.max_gap_ms.max(p.source_at_ms - previous);
        previous = p.source_at_ms;
    }
    o.max_gap_ms = o.max_gap_ms.max(end - previous);
    if now < end {
        return o;
    }
    o.status = "unknown".into();
    if conflict {
        o.first_touch = "ambiguous".into();
        o.reason_codes
            .push("conflicting_same_source_timestamp_path_order_unknown".into());
        return o;
    }
    if !valid_reference(a) {
        o.reason_codes
            .push("reference_not_known_at_ack_within_5s_same_price_basis".into());
        return o;
    }
    if o.coverage < 0.95 || o.max_gap_ms > MAX_GAP_MS || unique.is_empty() {
        o.reason_codes
            .push("sample_plan_coverage_below_95pct_or_gap_above_10s".into());
        return o;
    }
    let p0 = a.reference_price.value.unwrap();
    let last = unique.values().next_back().unwrap();
    let change = last.price - p0;
    if !change.is_finite() {
        o.reason_codes.push("nonfinite_price_difference".into());
        return o;
    }
    o.end_change_usd = Some(change);
    o.status = "complete".into();
    let sign = match a.direction {
        Direction::Bullish => 1.0,
        Direction::Bearish => -1.0,
        Direction::Unknown => {
            o.first_touch = "direction_unknown".into();
            o.reason_codes
                .push("direction_unknown_not_directionally_evaluable".into());
            return o;
        }
    };
    let (mut mfe, mut mae) = (0.0_f64, 0.0_f64);
    for p in unique.values() {
        let aligned = sign * (p.price - p0);
        if !aligned.is_finite() {
            o.status = "unknown".into();
            o.end_change_usd = None;
            o.reason_codes
                .push("nonfinite_directional_difference".into());
            return o;
        }
        mfe = mfe.max(aligned);
        mae = mae.max(-aligned);
        if aligned >= 500.0 && o.favorable_first_at_ms.is_none() {
            o.favorable_first_at_ms = Some(p.source_at_ms);
        }
        if aligned <= -500.0 && o.adverse_first_at_ms.is_none() {
            o.adverse_first_at_ms = Some(p.source_at_ms);
        }
    }
    o.mfe_usd = Some(mfe);
    o.mae_usd = Some(mae);
    o.favorable_500 = Some(o.favorable_first_at_ms.is_some());
    o.adverse_500 = Some(o.adverse_first_at_ms.is_some());
    o.first_touch = match (o.favorable_first_at_ms, o.adverse_first_at_ms) {
        (Some(f), Some(b)) if f == b => "ambiguous",
        (Some(f), Some(b)) if f < b => "favorable",
        (Some(_), Some(_)) => "adverse",
        (Some(_), None) => "favorable",
        (None, Some(_)) => "adverse",
        (None, None) => "none",
    }
    .into();
    o
}
