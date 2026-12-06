//! Bounded, observation-time audit of the existing shadow-only execution gates.
//! This module cannot grade, notify, identify an actor, or execute a trade.
use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{
    behavior_process::BehaviorProcessState,
    execution_process::{evaluate_source_admission, ExecutionProcess, EXECUTION_PROCESS_VERSION},
    types::{ContractWhaleMarketType, ContractWhaleSignal},
};

const MAX_SOURCES: usize = 1_024;
const MAX_PROCESSES: usize = 1_024;
const MAX_PROCESS_LINKS: usize = 4_096;
const MAX_ROWS: usize = 20_000;
const MAX_REASONS: usize = 48;
const RETENTION_MS: i64 = 7 * 24 * 3_600_000;
const FRESH_MS: i64 = 180_000;
const REFRESH_MS: i64 = 30_000;
const SLOT_MS: i64 = 5_000;

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS contract_behavior_candidate_audit (
 process_id TEXT NOT NULL,
 source_event_id TEXT NOT NULL,
 behavior_version TEXT NOT NULL,
 decision_key TEXT NOT NULL,
 first_observed_at_ms INTEGER NOT NULL,
 last_observed_at_ms INTEGER NOT NULL,
 payload_json TEXT NOT NULL,
 PRIMARY KEY(process_id,source_event_id,behavior_version,decision_key)
);
CREATE INDEX IF NOT EXISTS contract_behavior_audit_recent
 ON contract_behavior_candidate_audit(first_observed_at_ms DESC,process_id,source_event_id);
CREATE INDEX IF NOT EXISTS contract_behavior_audit_source_first
 ON contract_behavior_candidate_audit(source_event_id,behavior_version,first_observed_at_ms);
CREATE INDEX IF NOT EXISTS contract_behavior_audit_retention
 ON contract_behavior_candidate_audit(last_observed_at_ms);
-- Reverse ASC timestamp + implicit ASC rowid matches the exact cap tie order.
CREATE INDEX IF NOT EXISTS contract_behavior_audit_cap_order
 ON contract_behavior_candidate_audit(first_observed_at_ms ASC);
"#;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateDecisionAudit {
    pub candidate_id: String,
    pub source_at_ms: i64,
    pub as_of_ms: i64,
    pub behavior_version: String,
    pub behavior: String,
    pub direction: String,
    pub decision: String,
    pub reasons: Vec<String>,
    pub supporting_evidence: Vec<String>,
    pub missing_evidence: Vec<String>,
    pub process_id: String,
    pub process_formed: bool,
    pub hypothesis_direction: String,
    pub price_validation_status: String,
    pub source_admitted: bool,
    pub source_qualified: bool,
    pub first_observed_at_ms: i64,
    pub last_observed_at_ms: i64,
    pub source_first_observed_at_ms: i64,
    pub decision_key: String,
    #[serde(default)]
    pub source_metrics: Option<SourceMetrics>,
}

/// Only source-owned scalar gate inputs; no mutable forecast/outcome or raw
/// source payload enters the diagnostic API.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceMetrics {
    pub window_sec: u64,
    pub total_volume_btc: Option<f64>,
    pub net_volume_btc: Option<f64>,
    pub data_quality: u8,
    pub price_move_pct: Option<f64>,
    pub net_participation: Option<f64>,
    pub anomaly_percentile: Option<f64>,
    pub baseline_bins: Option<usize>,
    pub coverage: Option<f64>,
    pub aligned_bin_fraction: Option<f64>,
    pub spot_score: u8,
    pub follow_threshold_pct: Option<f64>,
    pub spot_status: String,
}

fn source_metrics(row: &ContractWhaleSignal) -> SourceMetrics {
    let finite = |v: f64| v.is_finite().then_some(v);
    let sustained = row.sustained_flow.as_ref();
    SourceMetrics {
        window_sec: row.window_sec,
        total_volume_btc: finite(row.total_volume_btc),
        net_volume_btc: finite(row.net_volume_btc),
        data_quality: row.data_quality,
        price_move_pct: row.price_move_pct.and_then(finite),
        net_participation: sustained.and_then(|e| finite(e.net_participation)),
        anomaly_percentile: sustained.and_then(|e| finite(e.anomaly_percentile)),
        baseline_bins: sustained.map(|e| e.baseline_bins),
        coverage: sustained.and_then(|e| finite(e.coverage)),
        aligned_bin_fraction: sustained.and_then(|e| finite(e.aligned_bin_fraction)),
        spot_score: row.spot_confirmation.score,
        follow_threshold_pct: finite(row.classification_v2.dynamic_thresholds.follow_pct),
        spot_status: match row.spot_confirmation.status.as_str() {
            "confirmed" | "divergent" | "missing" | "unavailable" | "pending" | "not_confirmed" => {
                row.spot_confirmation.status.clone()
            }
            _ => "unknown".into(),
        },
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceQuality {
    pub available: bool,
    pub sample_count: usize,
    pub observed_slots: usize,
    pub expected_slots: usize,
    pub coverage: f64,
    pub max_gap_ms: Option<i64>,
    pub latest_source_at_ms: Option<i64>,
    pub latest_received_at_ms: Option<i64>,
    pub source_age_ms: Option<i64>,
    pub received_age_ms: Option<i64>,
    pub latest_receive_delay_ms: Option<i64>,
    pub complete: bool,
    pub coverage_semantics: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsSummary {
    pub available: bool,
    pub candidates: usize,
    pub decisions: usize,
    pub audit_rows: usize,
    pub decision_counts: BTreeMap<String, usize>,
    pub reason_counts: BTreeMap<String, usize>,
    pub latest_observed_at_ms: Option<i64>,
    pub price_quality_last_15m: PriceQuality,
}

pub fn initialize(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(SCHEMA)
}

fn exists(conn: &Connection, table: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        [table],
        |r| r.get(0),
    )
}

fn hash(value: &[u8]) -> String {
    format!("{:x}", Sha256::digest(value))
}

fn identity(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 512
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_: .".contains(&b))
        && !value.contains(' ')
}

fn source_id(row: &ContractWhaleSignal) -> String {
    if identity(&row.id) {
        row.id.clone()
    } else {
        format!("invalid-source:{}", hash(row.id.as_bytes()))
    }
}

fn behavior(value: &str) -> &str {
    match value {
        "persistent_buy_pressure"
        | "persistent_sell_pressure"
        | "downside_absorption"
        | "upside_suppression"
        | "long_liquidation_cascade"
        | "short_squeeze" => value,
        _ => "unclear_public_flow",
    }
}

// Evidence is a fixed vocabulary produced by the process builder. Never echo
// external degradation strings, descriptions, payloads or notification fields.
fn evidence_code(value: &str) -> bool {
    matches!(
        value,
        "independent_closed_source_windows"
            | "long_window_closed_minutes_confirmed"
            | "event_aligned_spot_confirmation"
            | "oi_context_available_not_actor_identity"
            | "matched_passive_execution_and_replenishment"
            | "source_evidence_degraded"
            | "spot_contract_divergence"
            | "aggregate_amount_overflow"
            | "closed_persistent_flow_or_matched_passive_execution"
            | "oi_unavailable_position_attribution_unknown"
            | "original_execution_anchor_not_loaded"
            | "new_independent_opposing_public_pressure_confirmed"
            | "measured_signed_event_price_passes_declared_dynamic_threshold"
            | "measured_signed_event_price_acceptance"
            | "direct_sampled_forced_flow_not_full_market_liquidations"
            | "latest_source_price_and_confirmation_criteria"
            | "two_nonoverlapping_supported_windows_or_15_closed_minutes"
            | "btc_composite_cannot_validate_other_symbols"
            | "continuous_price_missing_invalid_future_unsorted_or_duplicate"
            | "continuous_price_stale_or_anchor_outside_two_hour_retention"
            | "continuous_price_partial_closed_slot_path"
            | "frozen_prior_price_range_unavailable"
            | "positive_declared_dynamic_follow_threshold"
            | "directional_source_hypothesis"
            | "continuous_closed_15s_medians_two_sample_minimum"
            | "prior_60s_range_frozen_before_execution"
            | "observed_boundary_break_then_two_closed_reentry_samples"
            | "two_closed_samples_crossed_frozen_adverse_boundary"
            | "current_closed_price_accepts_observed_direction"
            | "current_closed_price_directional_acceptance"
            | "latest_qualified_source_confirmation"
            | "fresh_process_observation"
    )
}

fn bounded_codes(values: impl IntoIterator<Item = String>) -> Vec<String> {
    values
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(MAX_REASONS)
        .collect()
}

fn audit_row(
    row: &ContractWhaleSignal,
    process: Option<&ExecutionProcess>,
    observed_at: i64,
    booted_at: i64,
    conflicting: bool,
    source_first_observed_at: i64,
) -> CandidateDecisionAudit {
    let admission = evaluate_source_admission(row);
    let valid_id = identity(&row.id);
    let source_id = source_id(row);
    let process_id = process
        .map(|p| p.process.process_id.as_str())
        .filter(|id| identity(id))
        .map(str::to_string)
        .unwrap_or_else(|| format!("cwm-source-audit:{}", hash(source_id.as_bytes())));
    let hypothesis = if row.net_volume_btc.is_finite() && row.net_volume_btc > 0.0 {
        "bullish"
    } else if row.net_volume_btc.is_finite() && row.net_volume_btc < 0.0 {
        "bearish"
    } else {
        "unknown"
    };
    let mut reasons = admission.reasons;
    let mut supporting = vec![];
    let mut missing = vec![];
    if !valid_id {
        reasons.push("source_event_id_invalid".into());
    }
    if conflicting {
        reasons.push("source_conflicting_immutable_evidence".into());
    }
    let valid_amounts = row.total_volume_btc.is_finite()
        && row.total_volume_btc > 0.0
        && row.net_volume_btc.is_finite()
        && row.net_volume_btc.abs() <= row.total_volume_btc
        && row.total_notional_usd.is_finite()
        && row.total_notional_usd > 0.0;
    if !valid_amounts {
        reasons.push("source_amounts_invalid".into());
    }
    if row.execution_enabled {
        reasons.push("source_execution_enabled_not_shadow_safe".into());
    }
    let outside_process_window = !(1..=3_600).contains(&row.window_sec);
    if outside_process_window {
        reasons.push("source_window_outside_1_3600_seconds".into());
    }
    let preboot_window = row
        .window_sec
        .checked_mul(1_000)
        .and_then(|v| i64::try_from(v).ok())
        .and_then(|v| row.ts.checked_add(1)?.checked_sub(v))
        .is_none_or(|start| start < booted_at);
    if preboot_window {
        reasons.push("source_window_started_before_boot".into());
    }
    let stale = observed_at.saturating_sub(row.ts) > FRESH_MS;
    if stale {
        reasons.push("source_observation_older_than_180s".into());
    }
    if source_first_observed_at.saturating_sub(row.ts) > FRESH_MS {
        reasons.push("source_first_observed_after_freshness_window".into());
    }
    if admission.source_admitted {
        supporting.push("source_admission_passed_existing_execution_gate".into());
    }
    if admission.price_accepted {
        supporting.push("source_event_price_passed_existing_execution_gate".into());
    }
    if admission.source_qualified {
        supporting.push("source_qualification_passed_existing_execution_gate".into());
    }
    let mut decision = if stale {
        "expired"
    } else if !valid_id
        || conflicting
        || !valid_amounts
        || row.execution_enabled
        || outside_process_window
        || row.market_type != ContractWhaleMarketType::Perp
        || !admission.source_admitted
    {
        "rejected"
    } else if preboot_window || !admission.source_qualified {
        "suppressed"
    } else {
        "candidate"
    };
    let mut direction = "unknown";
    let mut price_status = "not_evaluated_without_process";
    let mut kind = "unclear_public_flow";
    if let Some(value) = process {
        let p = &value.process;
        if !p.read_only || !p.analysis_only || p.execution_enabled || !p.forecast_shadow_only {
            decision = "rejected";
            reasons.push("process_not_shadow_safe".into());
        }
        kind = behavior(&p.behavior);
        price_status = match value.market_validation.status.as_str() {
            "unknown" | "accepted" | "invalidated" | "observe" | "source_unconfirmed"
            | "source_expired" => &value.market_validation.status,
            _ => "unknown",
        };
        supporting.extend(
            p.supporting_evidence
                .iter()
                .chain(&value.market_validation.supporting_evidence)
                .filter(|v| evidence_code(v))
                .cloned(),
        );
        missing.extend(
            p.missing_evidence
                .iter()
                .chain(&value.market_validation.missing_evidence)
                .filter(|v| evidence_code(v))
                .cloned(),
        );
        reasons.extend(
            p.contradicting_evidence
                .iter()
                .chain(&value.market_validation.contradicting_evidence)
                .filter(|v| evidence_code(v))
                .cloned(),
        );
        if !matches!(price_status, "accepted") {
            reasons.push("continuous_price_not_accepted".into());
        }
        if !p.latest_window_qualified {
            reasons.push("latest_process_source_not_qualified".into());
        }
        if decision == "candidate" {
            if p.state == BehaviorProcessState::Expired {
                decision = "expired";
                reasons.push("process_source_expired".into());
            } else if p.state == BehaviorProcessState::Invalidated || price_status == "invalidated"
            {
                decision = "invalidated";
                reasons.push("continuous_price_invalidated_process".into());
            } else if matches!(
                p.state,
                BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened
            ) && price_status == "accepted"
                && p.latest_window_qualified
                && matches!(
                    value.market_validation.current_direction.as_str(),
                    "bullish" | "bearish"
                )
                && value.market_validation.current_direction == p.direction_bias
            {
                decision = "confirmed";
                direction = &value.market_validation.current_direction;
                reasons.push("qualified_process_and_current_price_confirmed".into());
            } else {
                decision = "suppressed";
                reasons.push("process_confirmation_criteria_not_met".into());
            }
        }
    } else {
        reasons.push("process_not_formed_from_loaded_source".into());
        missing.push("execution_process_for_loaded_source".into());
    }
    let reasons = bounded_codes(reasons);
    let supporting = bounded_codes(supporting);
    let missing = bounded_codes(missing);
    // Source causal evidence has a fixed identity; observation clocks, live
    // validation timestamps and outcome decorations never refresh this key.
    let causal = serde_json::to_vec(&(
        kind,
        direction,
        decision,
        &reasons,
        &supporting,
        &missing,
        hypothesis,
        price_status,
        admission.source_admitted,
        admission.source_qualified,
        admission.causal_evidence_key,
    ))
    .expect("bounded audit fields serialize");
    CandidateDecisionAudit {
        candidate_id: source_id,
        source_at_ms: row.ts,
        as_of_ms: observed_at,
        behavior_version: EXECUTION_PROCESS_VERSION.into(),
        behavior: kind.into(),
        direction: direction.into(),
        decision: decision.into(),
        reasons,
        supporting_evidence: supporting,
        missing_evidence: missing,
        process_id,
        process_formed: process.is_some(),
        hypothesis_direction: hypothesis.into(),
        price_validation_status: price_status.into(),
        source_admitted: admission.source_admitted,
        source_qualified: admission.source_qualified,
        first_observed_at_ms: observed_at,
        last_observed_at_ms: observed_at,
        source_first_observed_at_ms: source_first_observed_at,
        decision_key: hash(&causal),
        source_metrics: Some(source_metrics(row)),
    }
}

/// Returns inserted rows plus infrequent last-seen refreshes. It changes only
/// this diagnostic table; caller supplies the actual observation time.
pub fn record_decisions(
    conn: &Connection,
    sources: &[ContractWhaleSignal],
    processes: &[ExecutionProcess],
    observed_at: i64,
    booted_at: i64,
) -> rusqlite::Result<usize> {
    record_decisions_profiled(conn,sources,processes,observed_at,booted_at,&crate::storage::sqlite::BehaviorWriteProfile::default())
}
pub(crate) fn record_decisions_profiled(
    conn:&Connection,sources:&[ContractWhaleSignal],processes:&[ExecutionProcess],observed_at:i64,booted_at:i64,
    profile:&crate::storage::sqlite::BehaviorWriteProfile,
)->rusqlite::Result<usize>{
    use crate::storage::sqlite::BehaviorWriteStep as Step;
    if observed_at <= 0 || booted_at <= 0 || booted_at > observed_at {
        return Ok(0);
    }
    let (unique,linked)=profile.measure(Step::Prepare,||{
    let mut selected = sources
        .iter()
        .filter(|s| s.symbol.eq_ignore_ascii_case("BTC") && s.ts >= booted_at && s.ts < observed_at)
        .collect::<Vec<_>>();
    selected.sort_by(|a, b| b.ts.cmp(&a.ts).then(a.id.cmp(&b.id)));
    selected.truncate(MAX_SOURCES);
    if selected.is_empty() {
        return Ok((BTreeMap::new(),BTreeMap::new()));
    }
    let mut linked = BTreeMap::<&str, Vec<&ExecutionProcess>>::new();
    let mut links = 0;
    for p in processes
        .iter()
        .take(MAX_PROCESSES)
        .filter(|p| p.process.symbol == "BTC")
    {
        for id in p
            .process
            .source_event_ids
            .iter()
            .take(MAX_PROCESS_LINKS.saturating_sub(links))
        {
            linked.entry(id).or_default().push(p);
            links += 1;
        }
    }
    let mut unique = BTreeMap::<&str, (&ContractWhaleSignal, String, bool)>::new();
    for row in selected {
        let key = evaluate_source_admission(row).causal_evidence_key;
        unique
            .entry(&row.id)
            .and_modify(|old| old.2 |= old.1 != key)
            .or_insert((row, key, false));
    }
    Ok::<_,rusqlite::Error>((unique,linked))
    })?;
    if unique.is_empty(){return Ok(0);}
    let tx = profile.measure(Step::Begin,||conn.unchecked_transaction())?;
    let mut written = 0;
    {
        let mut first = profile.measure(Step::StatementPrepare,||tx.prepare_cached("SELECT MIN(first_observed_at_ms) FROM contract_behavior_candidate_audit WHERE source_event_id=?1 AND behavior_version=?2"))?;
        let mut insert = profile.measure(Step::StatementPrepare,||tx.prepare_cached("INSERT INTO contract_behavior_candidate_audit(process_id,source_event_id,behavior_version,decision_key,first_observed_at_ms,last_observed_at_ms,payload_json)
         VALUES(?1,?2,?3,?4,?5,?5,?6)
         ON CONFLICT(process_id,source_event_id,behavior_version,decision_key)
         DO UPDATE SET last_observed_at_ms=excluded.last_observed_at_ms
         WHERE excluded.last_observed_at_ms-contract_behavior_candidate_audit.last_observed_at_ms>=?7"))?;
        for (row, _, conflicting) in unique.into_values() {
            let first_observed = profile.measure(Step::Lookup,||first
                .query_row(params![source_id(row), EXECUTION_PROCESS_VERSION], |r| {
                    r.get::<_, Option<i64>>(0)
                }))?
                .unwrap_or(observed_at);
            let matches = linked.get(row.id.as_str());
            let values = matches
                .map(|v| v.iter().take(8).map(|p| Some(*p)).collect::<Vec<_>>())
                .unwrap_or_else(|| vec![None]);
            for process in values {
                let audit = profile.measure(Step::Build,||Ok::<_,rusqlite::Error>(audit_row(
                    row,
                    process,
                    observed_at,
                    booted_at,
                    conflicting,
                    first_observed,
                )))?;
                let payload =
                    profile.measure(Step::Encode,||serde_json::to_string(&audit).map_err(|_| rusqlite::Error::InvalidQuery))?;
                written += profile.measure(Step::Write,||insert.execute(params![
                    audit.process_id,
                    audit.candidate_id,
                    audit.behavior_version,
                    audit.decision_key,
                    observed_at,
                    payload,
                    REFRESH_MS
                ]))?;
            }
        }
    }
    // No maintenance writes on a duplicate five-second poll. Retention remains
    // bounded by both age and row count whenever a durable observation changes.
    profile.measure(Step::Retention,||{
    if written > 0 {
        tx.execute(
            "DELETE FROM contract_behavior_candidate_audit WHERE last_observed_at_ms<?1",
            [observed_at.saturating_sub(RETENTION_MS)],
        )?;
        tx.execute("DELETE FROM contract_behavior_candidate_audit WHERE rowid IN (SELECT rowid FROM contract_behavior_candidate_audit ORDER BY first_observed_at_ms DESC,rowid DESC LIMIT -1 OFFSET ?1)", [MAX_ROWS as i64])?;
    }
    Ok::<_,rusqlite::Error>(())
    })?;
    profile.measure(Step::Commit,||tx.commit())?;
    Ok(written)
}

fn visit_rows(
    conn: &Connection,
    limit: usize,
    mut visit: impl FnMut(CandidateDecisionAudit),
) -> rusqlite::Result<()> {
    if limit == 0 || !exists(conn, "contract_behavior_candidate_audit")? {
        return Ok(());
    }
    let mut statement = conn.prepare("SELECT payload_json,first_observed_at_ms,last_observed_at_ms FROM contract_behavior_candidate_audit WHERE length(payload_json)<=32768 ORDER BY first_observed_at_ms DESC,process_id,source_event_id,decision_key LIMIT ?1")?;
    let rows = statement.query_map([limit.min(MAX_ROWS) as i64], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    for row in rows {
        let (payload, first, last) = row?;
        if let Ok(mut audit) = serde_json::from_str::<CandidateDecisionAudit>(&payload) {
            audit.as_of_ms = first;
            audit.first_observed_at_ms = first;
            audit.last_observed_at_ms = last;
            visit(audit);
        }
    }
    Ok(())
}

pub fn recent(conn: &Connection, limit: usize) -> rusqlite::Result<Vec<CandidateDecisionAudit>> {
    let mut result = Vec::new();
    visit_rows(conn, limit.min(50), |row| result.push(row))?;
    Ok(result)
}

fn price_quality(conn: &Connection, now: i64) -> rusqlite::Result<PriceQuality> {
    let mut quality = PriceQuality {
        expected_slots: 180,
        coverage_semantics: "received_public_price_5s_slots_not_exchange_feed_completeness".into(),
        ..PriceQuality::default()
    };
    if now <= 0 || !exists(conn, "tof_alert_price_observations")? {
        return Ok(quality);
    }
    quality.available = true;
    let end = now.div_euclid(SLOT_MS) * SLOT_MS;
    let start = end.saturating_sub(900_000);
    let mut statement = conn.prepare("SELECT source_ts_ms,received_at_ms,price FROM tof_alert_price_observations WHERE reference_source=?1 AND source_ts_ms>=?2 AND source_ts_ms<=?3 AND received_at_ms<=?3 ORDER BY source_ts_ms DESC LIMIT 5000")?;
    let rows = statement.query_map(
        params![
            crate::toxicity::tof_alert_outcome::COMPOSITE_REFERENCE_SOURCE,
            start,
            now
        ],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, f64>(2)?,
            ))
        },
    )?;
    let mut slots = BTreeSet::new();
    let mut newer: Option<i64> = None;
    for row in rows {
        let (source, received, price) = row?;
        if source <= 0 || received < source || !price.is_finite() || price <= 0.0 {
            continue;
        }
        quality.sample_count += 1;
        if quality.latest_source_at_ms.is_none() {
            quality.latest_source_at_ms = Some(source);
            quality.latest_receive_delay_ms = Some(received - source);
        }
        quality.latest_received_at_ms = Some(
            quality
                .latest_received_at_ms
                .map_or(received, |at| at.max(received)),
        );
        if let Some(newer) = newer {
            quality.max_gap_ms = Some(quality.max_gap_ms.unwrap_or(0).max(newer - source));
        }
        newer = Some(source);
        if source < end {
            slots.insert(source.div_euclid(SLOT_MS));
        }
    }
    quality.observed_slots = slots.len();
    quality.coverage = quality.observed_slots as f64 / quality.expected_slots as f64;
    quality.source_age_ms = quality.latest_source_at_ms.map(|ts| now.saturating_sub(ts));
    quality.received_age_ms = quality
        .latest_received_at_ms
        .map(|ts| now.saturating_sub(ts));
    if let (Some(oldest), Some(latest)) = (newer, quality.latest_source_at_ms) {
        quality.max_gap_ms = Some(
            quality
                .max_gap_ms
                .unwrap_or(0)
                .max(oldest.saturating_sub(start))
                .max(now.saturating_sub(latest)),
        );
    }
    quality.complete = quality.coverage >= 0.95
        && quality.max_gap_ms.is_some_and(|gap| gap <= 30_000)
        && quality.source_age_ms.is_some_and(|age| age <= 10_000);
    Ok(quality)
}

pub fn summary(conn: &Connection, now: i64) -> rusqlite::Result<DiagnosticsSummary> {
    let mut result = DiagnosticsSummary {
        available: exists(conn, "contract_behavior_candidate_audit")?,
        price_quality_last_15m: price_quality(conn, now)?,
        ..DiagnosticsSummary::default()
    };
    if !result.available {
        return Ok(result);
    }
    let mut sources = BTreeSet::new();
    let mut latest = BTreeSet::new();
    // Stream one bounded payload at a time; the API does not materialize the
    // retained twenty-thousand-row ledger as a second in-memory read model.
    visit_rows(conn, MAX_ROWS, |row| {
        result.audit_rows += 1;
        sources.insert(row.candidate_id.clone());
        result.latest_observed_at_ms = Some(
            result
                .latest_observed_at_ms
                .map_or(row.last_observed_at_ms, |at| {
                    at.max(row.last_observed_at_ms)
                }),
        );
        if latest.insert((row.process_id, row.candidate_id, row.behavior_version)) {
            result.decisions += 1;
            *result.decision_counts.entry(row.decision).or_default() += 1;
            for reason in row.reasons {
                *result.reason_counts.entry(reason).or_default() += 1;
            }
        }
    })?;
    result.candidates = sources.len();
    Ok(result)
}
