//! Online chronology for anonymous execution observations. Transition rows are
//! immutable; only the writer refreshes case metadata or prunes bounded history.
//! This module cannot grade, notify, identify accounts, or execute trades.
use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use super::{
    behavior_process::BehaviorProcessState,
    execution_process::{ExecutionProcess, EXECUTION_PROCESS_VERSION},
};

pub const VERSION: &str = "anonymous_behavior_hunter_v1";
const RETENTION_MS: i64 = 7 * 24 * 3_600_000;
const SOURCE_FRESH_MS: i64 = 180_000;
const PRICE_FRESH_MS: i64 = 30_000;
const MAX_INPUTS: usize = 1_024;
const MAX_CASES: usize = 500;
const MAX_TRANSITIONS: usize = 20_000;
const CASE_LIMIT: usize = 6;
const TRANSITION_LIMIT: usize = 8;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS contract_hunter_cases (
 case_id TEXT PRIMARY KEY, first_seen_at_ms INTEGER NOT NULL,
 last_seen_at_ms INTEGER NOT NULL, booted_at_ms INTEGER NOT NULL,
 seq INTEGER NOT NULL, stage_started_at_ms INTEGER NOT NULL, payload_json TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_hunter_case_recent ON contract_hunter_cases(last_seen_at_ms DESC);
CREATE TABLE IF NOT EXISTS contract_hunter_case_transitions (
 case_id TEXT NOT NULL, seq INTEGER NOT NULL, observed_at_ms INTEGER NOT NULL,
 payload_json TEXT NOT NULL, PRIMARY KEY(case_id,seq)
);
CREATE INDEX IF NOT EXISTS idx_hunter_transition_time
 ON contract_hunter_case_transitions(observed_at_ms DESC);
-- Keep the existing recent index; this reverse walk also orders rowid DESC.
CREATE INDEX IF NOT EXISTS idx_hunter_transition_cap_order
 ON contract_hunter_case_transitions(observed_at_ms ASC);
"#;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HunterTransition {
    pub seq: i64,
    pub observed_at_ms: i64,
    pub source_at_ms: i64,
    pub source_event_id: String,
    pub from_stage: Option<String>,
    pub stage: String,
    pub direction: String,
    pub price_validation_status: String,
    pub previous_residence_ms: Option<i64>,
    pub reasons: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HunterCase {
    pub case_id: String,
    pub behavior_version: String,
    pub behavior: String,
    pub first_seen_at_ms: i64,
    pub last_seen_at_ms: i64,
    pub source_at_ms: i64,
    pub source_event_id: String,
    pub stage: String,
    pub direction: String,
    pub price_validation_status: String,
    pub price_validated_at_ms: Option<i64>,
    pub price_valid_until_ms: Option<i64>,
    pub expires_at_ms: i64,
    pub reasons: Vec<String>,
    pub transitions: Vec<HunterTransition>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HunterSnapshot {
    pub version: &'static str,
    pub available: bool,
    pub as_of_ms: i64,
    pub items: Vec<HunterCase>,
    pub read_only: bool,
    pub analysis_only: bool,
    pub execution_enabled: bool,
    pub forecast_shadow_only: bool,
}

struct StoredCase {
    item: HunterCase,
    booted_at_ms: i64,
    seq: i64,
    stage_started_at_ms: i64,
}

pub fn initialize(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(SCHEMA)
}

fn token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 512
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_: .".contains(&b))
        && !value.contains(' ')
}

fn behavior(value: &str) -> bool {
    matches!(
        value,
        "persistent_buy_pressure"
            | "persistent_sell_pressure"
            | "downside_absorption"
            | "upside_suppression"
            | "long_liquidation_cascade"
            | "short_squeeze"
            | "unclear_public_flow"
    )
}

fn stage(value: &str) -> bool {
    matches!(
        value,
        "observed"
            | "waiting"
            | "confirmed"
            | "strengthened"
            | "invalidated"
            | "expired"
            | "unknown"
    )
}

fn price_status(value: &str) -> &str {
    match value {
        "accepted" | "observe" | "unknown" | "invalidated" | "source_unconfirmed"
        | "source_expired" | "not_observed" => value,
        _ => "unknown",
    }
}

// Public diagnostics accept only these known codes, never arbitrary source text.
fn reason(value: &str) -> bool {
    matches!(
        value,
        "qualified_process_and_current_price_confirmed"
            | "awaiting_process_confirmation"
            | "source_qualification_not_met"
            | "current_price_validation_stale_or_missing"
            | "process_not_observed_in_current_scan"
            | "case_session_changed_requires_new_process"
            | "case_observation_stale"
            | "fresh_process_observation"
            | "opposing_process_requires_independent_case"
            | "temporally_adjacent_qualified_source_windows_or_15_closed_minutes"
            | "two_nonoverlapping_supported_windows_or_15_closed_minutes"
            | "latest_source_price_and_confirmation_criteria"
            | "latest_qualified_source_confirmation"
            | "source_evidence_degraded"
            | "spot_contract_divergence"
            | "continuous_price_partial_closed_slot_path"
            | "continuous_price_missing_invalid_future_unsorted_or_duplicate"
            | "continuous_price_stale_or_anchor_outside_two_hour_retention"
            | "frozen_prior_price_range_unavailable"
            | "original_execution_anchor_not_loaded"
            | "current_closed_price_directional_acceptance"
            | "measured_signed_event_price_acceptance"
            | "positive_declared_dynamic_follow_threshold"
            | "directional_source_hypothesis"
            | "two_closed_samples_crossed_frozen_adverse_boundary"
            | "observed_boundary_break_then_two_closed_reentry_samples"
            | "closed_persistent_flow_or_matched_passive_execution"
    )
}

fn bounded_reasons(values: impl IntoIterator<Item = String>) -> Vec<String> {
    values
        .into_iter()
        .filter(|v| reason(v))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(16)
        .collect()
}

fn from_process(value: &ExecutionProcess, now: i64, booted: i64) -> Option<HunterCase> {
    let p = &value.process;
    let v = &value.market_validation;
    if p.symbol != "BTC"
        || p.behavior_version != EXECUTION_PROCESS_VERSION
        || !p.process_id.starts_with("cwm-execution-v2:")
        || !token(&p.process_id)
        || !token(&p.latest_source_event_id)
        || !behavior(&p.behavior)
        || !p.read_only
        || !p.analysis_only
        || p.execution_enabled
        || !p.forecast_shadow_only
        || p.started_at_ms < booted
        || p.latest_window_start_at_ms < booted
        || p.last_observed_at_ms <= booted
        || p.last_observed_at_ms > now
        || p.last_observed_at_ms < p.started_at_ms
        || p.latest_window_start_at_ms > p.last_observed_at_ms
        || now.saturating_sub(p.last_observed_at_ms) > SOURCE_FRESH_MS
        || p.expires_at_ms <= p.last_observed_at_ms
        || p.expires_at_ms
            .min(p.last_observed_at_ms.saturating_add(SOURCE_FRESH_MS))
            <= now
        || !p.source_event_ids.contains(&p.latest_source_event_id)
    {
        return None;
    }
    let validated =
        (v.validated_at_ms > 0 && v.validated_at_ms <= now).then_some(v.validated_at_ms);
    let latest_price = v.latest_price_at_ms.filter(|at| *at > 0 && *at <= now);
    let until = v
        .valid_until_ms
        .zip(validated)
        .zip(latest_price)
        .filter(|((until, at), _)| until > at)
        .map(|((until, at), source_at)| {
            until
                .min(at.saturating_add(PRICE_FRESH_MS))
                .min(source_at.saturating_add(PRICE_FRESH_MS))
        });
    let accepted = p.latest_window_qualified
        && matches!(
            p.state,
            BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened
        )
        && v.status == "accepted"
        && v.price_source == "monitor_btc_composite_mid"
        && matches!(p.direction_bias.as_str(), "bullish" | "bearish")
        && p.direction_bias == v.current_direction
        && validated.is_some_and(|at| now.saturating_sub(at) <= PRICE_FRESH_MS)
        && latest_price.is_some_and(|at| now.saturating_sub(at) <= PRICE_FRESH_MS)
        && until.is_some_and(|at| at > now);
    let mut reasons = p
        .missing_evidence
        .iter()
        .chain(&p.contradicting_evidence)
        .chain(&v.missing_evidence)
        .chain(&v.contradicting_evidence)
        .filter(|r| reason(r))
        .cloned()
        .collect::<Vec<_>>();
    let next_stage = if v.status == "invalidated" {
        "invalidated"
    } else {
        match p.state {
            BehaviorProcessState::Observed => "observed",
            BehaviorProcessState::Waiting => "waiting",
            BehaviorProcessState::Invalidated => "invalidated",
            BehaviorProcessState::Expired => "expired",
            BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened if accepted => {
                reasons.push("qualified_process_and_current_price_confirmed".into());
                if p.state == BehaviorProcessState::Confirmed {
                    "confirmed"
                } else {
                    "strengthened"
                }
            }
            BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened => {
                reasons.push(
                    if !p.latest_window_qualified {
                        "source_qualification_not_met"
                    } else {
                        "current_price_validation_stale_or_missing"
                    }
                    .into(),
                );
                if !p.latest_window_qualified {
                    "waiting"
                } else {
                    "unknown"
                }
            }
            BehaviorProcessState::Reversed => {
                reasons.push("opposing_process_requires_independent_case".into());
                "unknown"
            }
        }
    };
    if next_stage == "waiting" {
        reasons.push("awaiting_process_confirmation".into());
    }
    Some(HunterCase {
        case_id: p.process_id.clone(),
        behavior_version: p.behavior_version.clone(),
        behavior: p.behavior.clone(),
        first_seen_at_ms: now,
        last_seen_at_ms: now,
        source_at_ms: p.last_observed_at_ms,
        source_event_id: p.latest_source_event_id.clone(),
        stage: next_stage.into(),
        direction: if accepted {
            p.direction_bias.clone()
        } else {
            "unknown".into()
        },
        price_validation_status: price_status(&v.status).into(),
        price_validated_at_ms: validated,
        price_valid_until_ms: until,
        expires_at_ms: p
            .expires_at_ms
            .min(p.last_observed_at_ms.saturating_add(SOURCE_FRESH_MS)),
        reasons: bounded_reasons(reasons),
        transitions: vec![],
    })
}

fn load_cases(conn: &Connection, now: i64) -> rusqlite::Result<BTreeMap<String, StoredCase>> {
    let mut result = BTreeMap::new();
    let mut query = conn.prepare(
        "SELECT booted_at_ms,seq,stage_started_at_ms,payload_json
      FROM contract_hunter_cases WHERE last_seen_at_ms>=?1 AND length(payload_json)<=32768
      ORDER BY last_seen_at_ms DESC,case_id DESC LIMIT ?2",
    )?;
    let rows = query.query_map(
        params![now.saturating_sub(RETENTION_MS), MAX_CASES as i64],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
            ))
        },
    )?;
    for row in rows {
        let (booted, seq, started, payload) = row?;
        if let Ok(item) = serde_json::from_str::<HunterCase>(&payload) {
            if safe_case(&item) && seq > 0 && started >= item.first_seen_at_ms {
                result.insert(
                    item.case_id.clone(),
                    StoredCase {
                        item,
                        booted_at_ms: booted,
                        seq,
                        stage_started_at_ms: started,
                    },
                );
            }
        }
    }
    Ok(result)
}

fn safe_case(item: &HunterCase) -> bool {
    token(&item.case_id)
        && item.case_id.starts_with("cwm-execution-v2:")
        && item.behavior_version == EXECUTION_PROCESS_VERSION
        && behavior(&item.behavior)
        && token(&item.source_event_id)
        && stage(&item.stage)
        && matches!(item.direction.as_str(), "bullish" | "bearish" | "unknown")
        && item.first_seen_at_ms > 0
        && item.last_seen_at_ms >= item.first_seen_at_ms
        && item.source_at_ms > 0
        && item.source_at_ms <= item.last_seen_at_ms
        && item.expires_at_ms > item.source_at_ms
}

fn same_state(a: &HunterCase, b: &HunterCase) -> bool {
    a.stage == b.stage
        && a.direction == b.direction
        && a.price_validation_status == b.price_validation_status
        && a.reasons == b.reasons
}

/// Called only by the online producer. An empty scan explicitly withdraws current
/// evidence; it neither fabricates a source nor changes the first observation.
pub fn observe(
    conn: &Connection,
    processes: &[ExecutionProcess],
    now: i64,
    booted: i64,
) -> rusqlite::Result<usize> {
    observe_profiled(conn,processes,now,booted,&crate::storage::sqlite::BehaviorWriteProfile::default())
}
pub(crate) fn observe_profiled(
    conn:&Connection,processes:&[ExecutionProcess],now:i64,booted:i64,
    profile:&crate::storage::sqlite::BehaviorWriteProfile,
)->rusqlite::Result<usize>{
    use crate::storage::sqlite::BehaviorWriteStep as Step;
    if now <= 0 || booted <= 0 || booted > now {
        return Ok(0);
    }
    let tx = profile.measure(Step::Begin,||conn.unchecked_transaction())?;
    let mut stored = profile.measure(Step::Load,||load_cases(&tx, now))?;
    let (mut incoming,ids)=profile.measure(Step::Prepare,||{
    let mut incoming = BTreeMap::new();
    for value in processes.iter().take(MAX_INPUTS) {
        if let Some(item) = from_process(value, now, booted) {
            incoming.entry(item.case_id.clone()).or_insert(item);
        }
    }
    let ids = stored
        .keys()
        .chain(incoming.keys())
        .cloned()
        .collect::<BTreeSet<_>>();
    Ok::<_,rusqlite::Error>((incoming,ids))
    })?;
    let mut changed = 0;
    profile.measure(Step::CaseLoopInclusive,||{
    for id in ids {
        let previous = stored.remove(&id);
        if previous
            .as_ref()
            .is_some_and(|old| now < old.item.last_seen_at_ms || now < old.stage_started_at_ms)
        {
            continue;
        }
        let candidate = incoming.remove(&id);
        let mut item = if let Some(candidate) = candidate.filter(|c| {
            previous.as_ref().is_none_or(|old| {
                old.booted_at_ms == booted && c.source_at_ms >= old.item.source_at_ms
            })
        }) {
            candidate
        } else if let Some(old) = &previous {
            let mut gap = old.item.clone();
            gap.stage = if now > gap.expires_at_ms {
                "expired"
            } else {
                "unknown"
            }
            .into();
            gap.direction = "unknown".into();
            gap.price_validation_status = "not_observed".into();
            gap.reasons = vec![if now > gap.expires_at_ms {
                "fresh_process_observation"
            } else if old.booted_at_ms != booted {
                "case_session_changed_requires_new_process"
            } else {
                "process_not_observed_in_current_scan"
            }
            .into()];
            gap
        } else {
            continue;
        };
        if let Some(old) = &previous {
            item.first_seen_at_ms = old.item.first_seen_at_ms;
        }
        item.transitions.clear();
        // Missing/expired cases keep their immutable chronology. A poll that
        // changes no metadata must not rewrite every historical case and hold
        // the shared writer ahead of independently captured price samples.
        if previous.as_ref().is_some_and(|old| old.item == item) {
            continue;
        }
        let transition = previous
            .as_ref()
            .is_none_or(|old| !same_state(&old.item, &item));
        let seq = if transition {
            previous
                .as_ref()
                .map_or(Some(1), |old| old.seq.checked_add(1))
        } else {
            previous.as_ref().map(|old| old.seq)
        };
        let Some(seq) = seq else {
            continue;
        };
        let phase_started = if transition {
            now
        } else {
            previous.as_ref().map_or(now, |old| old.stage_started_at_ms)
        };
        if transition {
            let row = HunterTransition {
                seq,
                observed_at_ms: now,
                source_at_ms: item.source_at_ms,
                source_event_id: item.source_event_id.clone(),
                from_stage: previous.as_ref().map(|old| old.item.stage.clone()),
                stage: item.stage.clone(),
                direction: item.direction.clone(),
                price_validation_status: item.price_validation_status.clone(),
                previous_residence_ms: previous
                    .as_ref()
                    .map(|old| now.saturating_sub(old.stage_started_at_ms)),
                reasons: item.reasons.clone(),
            };
            let payload=profile.measure(Step::Encode,||json(&row))?;
            profile.measure(Step::Write,||tx.execute("INSERT INTO contract_hunter_case_transitions(case_id,seq,observed_at_ms,payload_json)
              VALUES(?1,?2,?3,?4)", params![id,seq,now,payload]))?;
            changed += 1;
        }
        let payload=profile.measure(Step::Encode,||json(&item))?;
        profile.measure(Step::Write,||tx.execute("INSERT INTO contract_hunter_cases(case_id,first_seen_at_ms,last_seen_at_ms,booted_at_ms,seq,stage_started_at_ms,payload_json)
          VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(case_id) DO UPDATE SET
          last_seen_at_ms=excluded.last_seen_at_ms,seq=excluded.seq,
          stage_started_at_ms=excluded.stage_started_at_ms,payload_json=excluded.payload_json",
            params![id,item.first_seen_at_ms,item.last_seen_at_ms,
                previous.as_ref().map_or(booted,|old| old.booted_at_ms),seq,phase_started,payload]))?;
    }
    Ok::<_,rusqlite::Error>(())
    })?;
    profile.measure(Step::Retention,||{
    // Bounded retention belongs to this writer, never a public GET.
    tx.execute(
        "DELETE FROM contract_hunter_cases WHERE last_seen_at_ms<?1",
        [now.saturating_sub(RETENTION_MS)],
    )?;
    tx.execute("DELETE FROM contract_hunter_cases WHERE case_id IN
      (SELECT case_id FROM contract_hunter_cases ORDER BY last_seen_at_ms DESC,case_id DESC LIMIT -1 OFFSET ?1)", [MAX_CASES as i64])?;
    tx.execute(
        "DELETE FROM contract_hunter_case_transitions WHERE observed_at_ms<?1 OR case_id NOT IN
      (SELECT case_id FROM contract_hunter_cases)",
        [now.saturating_sub(RETENTION_MS)],
    )?;
    tx.execute("DELETE FROM contract_hunter_case_transitions WHERE rowid IN
      (SELECT rowid FROM contract_hunter_case_transitions ORDER BY observed_at_ms DESC,rowid DESC LIMIT -1 OFFSET ?1)", [MAX_TRANSITIONS as i64])?;
    Ok::<_,rusqlite::Error>(())
    })?;
    profile.measure(Step::Commit,||tx.commit())?;
    Ok(changed)
}

fn json(value: &impl Serialize) -> rusqlite::Result<String> {
    serde_json::to_string(value).map_err(|_| rusqlite::Error::InvalidQuery)
}

/// A bounded read projection. Expired display direction is withdrawn without
/// changing durable transition timestamps or creating any observation.
pub fn recent(conn: &Connection, now: i64) -> rusqlite::Result<HunterSnapshot> {
    let mut snapshot = HunterSnapshot {
        version: VERSION,
        available: false,
        as_of_ms: now,
        items: vec![],
        read_only: true,
        analysis_only: true,
        execution_enabled: false,
        forecast_shadow_only: true,
    };
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table'
      AND name IN ('contract_hunter_cases','contract_hunter_case_transitions')",
        [],
        |r| r.get(0),
    )?;
    if count != 2 || now <= 0 {
        return Ok(snapshot);
    }
    snapshot.available = true;
    let mut query = conn.prepare(
        "SELECT case_id,payload_json FROM contract_hunter_cases
      WHERE first_seen_at_ms<=?1 AND last_seen_at_ms>=?2 AND length(payload_json)<=32768
      ORDER BY last_seen_at_ms DESC,case_id DESC LIMIT ?3",
    )?;
    let rows = query.query_map(
        params![now, now.saturating_sub(RETENTION_MS), CASE_LIMIT as i64],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    )?;
    for row in rows {
        let (id, payload) = row?;
        let Ok(mut item) = serde_json::from_str::<HunterCase>(&payload) else {
            continue;
        };
        if item.case_id != id || !safe_case(&item) || item.last_seen_at_ms > now {
            continue;
        }
        item.reasons = bounded_reasons(item.reasons);
        item.price_validation_status = price_status(&item.price_validation_status).into();
        item.transitions.clear();
        let mut transitions = conn.prepare("SELECT payload_json FROM contract_hunter_case_transitions
          WHERE case_id=?1 AND observed_at_ms<=?2 AND length(payload_json)<=8192 ORDER BY seq DESC LIMIT ?3")?;
        for row in transitions.query_map(params![id, now, TRANSITION_LIMIT as i64], |r| {
            r.get::<_, String>(0)
        })? {
            let Ok(mut transition) = serde_json::from_str::<HunterTransition>(&row?) else {
                continue;
            };
            if transition.seq <= 0
                || transition.observed_at_ms > now
                || transition.source_at_ms <= 0
                || transition.source_at_ms > transition.observed_at_ms
                || !token(&transition.source_event_id)
                || !stage(&transition.stage)
                || !matches!(
                    transition.direction.as_str(),
                    "bullish" | "bearish" | "unknown"
                )
                || transition.from_stage.as_ref().is_some_and(|s| !stage(s))
            {
                continue;
            }
            transition.reasons = bounded_reasons(transition.reasons);
            transition.price_validation_status =
                price_status(&transition.price_validation_status).into();
            item.transitions.push(transition);
        }
        item.transitions.reverse();
        if now > item.expires_at_ms {
            item.stage = "expired".into();
            item.direction = "unknown".into();
            item.reasons.push("fresh_process_observation".into());
        } else if matches!(item.stage.as_str(), "confirmed" | "strengthened")
            && (item
                .price_validated_at_ms
                .is_none_or(|at| at > now || now.saturating_sub(at) > PRICE_FRESH_MS)
                || item.price_valid_until_ms.is_none_or(|at| at <= now))
        {
            item.stage = "unknown".into();
            item.direction = "unknown".into();
            item.reasons
                .push("current_price_validation_stale_or_missing".into());
        } else if matches!(item.stage.as_str(), "observed" | "waiting")
            && now.saturating_sub(item.last_seen_at_ms) > PRICE_FRESH_MS
        {
            item.stage = "unknown".into();
            item.direction = "unknown".into();
            item.reasons.push("case_observation_stale".into());
        }
        item.reasons = bounded_reasons(item.reasons);
        snapshot.items.push(item);
    }
    Ok(snapshot)
}
