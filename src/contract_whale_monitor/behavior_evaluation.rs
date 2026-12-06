//! Immutable, observation-time evaluation of anonymous behavior hypotheses.
//! Never sends notifications, changes grades, or treats sampled excursions as fills.
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use crate::toxicity::tof_alert_outcome::COMPOSITE_REFERENCE_SOURCE;

pub const EVALUATION_VERSION: &str = "cwm_observation_path_v2";
pub const HORIZONS_SEC: [i64; 3] = [60, 300, 900];
pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS contract_behavior_anchors (
 process_id TEXT NOT NULL, phase TEXT NOT NULL, behavior_version TEXT NOT NULL,
 source_event_id TEXT NOT NULL, behavior TEXT NOT NULL, direction TEXT NOT NULL,
 anchor_at_ms INTEGER NOT NULL, source_at_ms INTEGER NOT NULL,
 reference_price REAL, reference_source_ts_ms INTEGER,
 suppression_reason TEXT, features_json TEXT NOT NULL, message_id TEXT,
 PRIMARY KEY(process_id, phase, behavior_version)
);
CREATE INDEX IF NOT EXISTS idx_behavior_anchor_time ON contract_behavior_anchors(anchor_at_ms);
CREATE TABLE IF NOT EXISTS contract_behavior_phase_outcomes (
 process_id TEXT NOT NULL, phase TEXT NOT NULL, behavior_version TEXT NOT NULL,
 evaluation_version TEXT NOT NULL, horizon_sec INTEGER NOT NULL,
 anchor_at_ms INTEGER NOT NULL, status TEXT NOT NULL, payload_json TEXT NOT NULL,
 PRIMARY KEY(process_id, phase, behavior_version, evaluation_version, horizon_sec)
);
CREATE INDEX IF NOT EXISTS idx_behavior_outcome_pending
 ON contract_behavior_phase_outcomes(status,anchor_at_ms);
CREATE TABLE IF NOT EXISTS contract_execution_shadow_sources (
 source_event_id TEXT PRIMARY KEY, ts INTEGER NOT NULL, payload_json TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_execution_shadow_time ON contract_execution_shadow_sources(ts);
CREATE INDEX IF NOT EXISTS idx_execution_shadow_time_id
 ON contract_execution_shadow_sources(ts DESC,source_event_id DESC);
CREATE TABLE IF NOT EXISTS contract_behavior_invalidations (
 process_id TEXT NOT NULL, behavior_version TEXT NOT NULL, observed_at_ms INTEGER NOT NULL,
 PRIMARY KEY(process_id,behavior_version)
);
CREATE TABLE IF NOT EXISTS contract_behavior_context_samples (
 observed_at_ms INTEGER PRIMARY KEY, source_at_ms INTEGER NOT NULL,
 features_json TEXT NOT NULL
);
"#;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationFeatures {
    pub volume_btc: Option<f64>,
    pub net_participation: Option<f64>,
    pub preceding_move_bps: Option<f64>,
    #[serde(default)]
    pub lookback_sec: Option<u64>,
    #[serde(default)]
    pub as_of_ms: Option<i64>,
}
impl EvaluationFeatures {
    fn sanitized(&self) -> Self {
        let bounded =
            |v: Option<f64>, low, high| v.filter(|v| v.is_finite() && (low..=high).contains(v));
        Self {
            volume_btc: bounded(self.volume_btc, 0.0, 10_000_000.0),
            net_participation: bounded(self.net_participation, -1.0, 1.0),
            preceding_move_bps: bounded(self.preceding_move_bps, -10_000.0, 100_000.0),
            lookback_sec: self.lookback_sec.filter(|v| *v == 60),
            as_of_ms: self.as_of_ms.filter(|v| *v > 0),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorAnchor {
    pub process_id: String,
    pub source_event_id: String,
    pub behavior_version: String,
    pub behavior: String,
    pub direction: String,
    pub phase: String,
    pub observed_at_ms: i64,
    pub source_at_ms: i64,
    pub suppression_reason: Option<String>,
    pub features: EvaluationFeatures,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhaseOutcome {
    pub process_id: String,
    pub phase: String,
    pub behavior_version: String,
    pub behavior: String,
    pub direction: String,
    pub anchor_at_ms: i64,
    pub source_at_ms: i64,
    pub reference_source: String,
    pub quote_currency: String,
    pub reference_price: Option<f64>,
    pub reference_source_ts_ms: Option<i64>,
    pub evaluation_version: String,
    pub horizon_sec: i64,
    pub status: String,
    pub reason: Option<String>,
    pub evaluated_at_ms: Option<i64>,
    #[serde(default)]
    pub invalidated_at_ms: Option<i64>,
    pub sample_count: usize,
    pub coverage: f64,
    pub max_gap_ms: Option<i64>,
    pub upward_excursion: Option<f64>,
    pub downward_excursion: Option<f64>,
    pub endpoint_change: Option<f64>,
    pub signed_return_bps: Option<f64>,
    pub directional_applicable: bool,
    pub directional_mfe: Option<f64>,
    pub directional_mae: Option<f64>,
    pub one_sided_500: Option<bool>,
    pub observed_first_touch: Option<String>,
    pub observed_first_touch_after_ms: Option<i64>,
    pub suppression_reason: Option<String>,
    pub features: EvaluationFeatures,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationGroup {
    pub behavior_version: String,
    pub phase: String,
    pub horizon_sec: i64,
    pub total: usize,
    pub complete: usize,
    pub pending: usize,
    pub unknown: usize,
    pub directional_evaluable: usize,
    pub observed_500: usize,
    #[serde(default)]
    pub directional_500: usize,
    #[serde(default)]
    pub adverse_500: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationSummary {
    pub anchors: usize,
    pub groups: Vec<EvaluationGroup>,
    pub evaluation_version: String,
    pub reference_source: String,
    pub calibration_status: String,
    pub read_only: bool,
    pub execution_enabled: bool,
}

pub fn initialize(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(SCHEMA)
}
fn token(value: &str, limit: usize) -> bool {
    !value.is_empty()
        && value.len() <= limit
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_: .".contains(&b))
        && !value.contains(' ')
}
fn valid(anchor: &BehaviorAnchor, now: i64) -> bool {
    token(&anchor.process_id, 512)
        && token(&anchor.source_event_id, 512)
        && token(&anchor.behavior_version, 100)
        && token(&anchor.behavior, 100)
        && matches!(
            anchor.direction.as_str(),
            "bullish" | "bearish" | "unknown" | "neutral"
        )
        && matches!(
            anchor.phase.as_str(),
            "detected" | "confirmed" | "delivered" | "control"
        )
        && anchor.observed_at_ms > 0
        && anchor.observed_at_ms <= now
        && now.saturating_sub(anchor.observed_at_ms) <= 10_000
        && anchor.source_at_ms > 0
        && anchor.source_at_ms <= anchor.observed_at_ms
        && anchor.observed_at_ms.saturating_sub(anchor.source_at_ms) <= 180_000
        && anchor
            .suppression_reason
            .as_ref()
            .is_none_or(|s| token(s, 120))
}

/// Only the producer may record observation anchors; a dashboard read never calls it.
pub fn record_anchor(
    conn: &Connection,
    anchor: &BehaviorAnchor,
    now: i64,
) -> rusqlite::Result<bool> {
    if anchor.phase == "delivered" {
        return Ok(false);
    }
    insert_anchor(conn, anchor, None, now)
}

/// Call only with a parsed, successful real Discord receipt. No historical replay.
pub fn record_delivery(
    conn: &Connection,
    anchor: &BehaviorAnchor,
    message_id: &str,
    now: i64,
) -> rusqlite::Result<bool> {
    if anchor.phase != "delivered"
        || !(17..=22).contains(&message_id.len())
        || !message_id.bytes().all(|b| b.is_ascii_digit())
    {
        return Ok(false);
    }
    let mut frozen = anchor.clone();
    if frozen.features.lookback_sec.is_none() {
        frozen.features = receipt_context(conn, frozen.observed_at_ms)?.unwrap_or_default();
    }
    insert_anchor(conn, &frozen, Some(message_id), now)
}

/// Causal market background observed by the worker before any future receipt.
/// This is never reconstructed from source-time buckets read after delivery.
pub fn record_context_sample(
    conn: &Connection,
    features: &EvaluationFeatures,
    observed_at: i64,
) -> rusqlite::Result<bool> {
    let f = features.sanitized();
    let Some(source) = f.as_of_ms else {
        return Ok(false);
    };
    if observed_at <= 0
        || source > observed_at
        || observed_at - source > 10_000
        || f.lookback_sec != Some(60)
        || f.volume_btc.is_none_or(|v| v <= 0.0)
        || f.net_participation.is_none()
    {
        return Ok(false);
    }
    let count = conn.execute("INSERT OR IGNORE INTO contract_behavior_context_samples(observed_at_ms,source_at_ms,features_json) VALUES(?1,?2,?3)",params![observed_at,source,serde_json::to_string(&f).unwrap()])?;
    conn.execute(
        "DELETE FROM contract_behavior_context_samples WHERE observed_at_ms<?1",
        [observed_at.saturating_sub(7_200_000)],
    )?;
    Ok(count > 0)
}

fn receipt_context(conn: &Connection, ack: i64) -> rusqlite::Result<Option<EvaluationFeatures>> {
    let row:Option<(i64,String)> = conn.query_row("SELECT source_at_ms,features_json FROM contract_behavior_context_samples WHERE observed_at_ms<=?1 AND observed_at_ms>=?2 AND source_at_ms<=?1 AND source_at_ms>=?2 ORDER BY observed_at_ms DESC LIMIT 1",params![ack,ack.saturating_sub(10_000)],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
    let Some((source, value)) = row else {
        return Ok(None);
    };
    let Ok(features) = serde_json::from_str::<EvaluationFeatures>(&value) else {
        return Ok(None);
    };
    let features = features.sanitized();
    Ok((features.as_of_ms == Some(source)
        && features.lookback_sec == Some(60)
        && features.volume_btc.is_some_and(|v| v > 0.0)
        && features.net_participation.is_some())
    .then_some(features))
}

/// First time the shadow worker actually observed invalidation, never an
/// inferred intrabar crossing time or a retrospectively reconstructed signal.
pub fn record_invalidation(
    conn: &Connection,
    process_id: &str,
    version: &str,
    at: i64,
) -> rusqlite::Result<bool> {
    if at <= 0 || !token(process_id, 512) || !token(version, 100) {
        return Ok(false);
    }
    Ok(conn.execute("INSERT OR IGNORE INTO contract_behavior_invalidations(process_id,behavior_version,observed_at_ms) VALUES(?1,?2,?3)",params![process_id,version,at])?>0)
}

fn insert_anchor(
    conn: &Connection,
    anchor: &BehaviorAnchor,
    receipt: Option<&str>,
    now: i64,
) -> rusqlite::Result<bool> {
    if !valid(anchor, now) {
        return Ok(false);
    }
    let price_table: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='tof_alert_price_observations')", [], |r| r.get(0))?;
    let price: Option<(f64, i64)> = if price_table {
        conn.query_row(
            "SELECT price,source_ts_ms FROM tof_alert_price_observations
         WHERE reference_source=?1 AND source_ts_ms<=?2 AND received_at_ms<=?2
           AND source_ts_ms>=?3 AND price>0 ORDER BY source_ts_ms DESC LIMIT 1",
            params![
                COMPOSITE_REFERENCE_SOURCE,
                anchor.observed_at_ms,
                anchor.observed_at_ms.saturating_sub(10_000)
            ],
            |r| Ok((r.get::<_, f64>(0)?, r.get::<_, i64>(1)?)),
        )
        .optional()?
    } else {
        None
    };
    let price = price.filter(|p| p.0.is_finite() && p.0 > 0.0);
    // A savepoint keeps anchor and all horizons atomic, including nested writer transactions.
    conn.execute_batch("SAVEPOINT behavior_anchor_write")?;
    let result = (|| {
        let changed=conn.execute("INSERT OR IGNORE INTO contract_behavior_anchors
         (process_id,phase,behavior_version,source_event_id,behavior,direction,anchor_at_ms,
          source_at_ms,reference_price,reference_source_ts_ms,suppression_reason,features_json,message_id)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",params![anchor.process_id,anchor.phase,anchor.behavior_version,
          anchor.source_event_id,anchor.behavior,anchor.direction,anchor.observed_at_ms,anchor.source_at_ms,
          price.map(|p|p.0),price.map(|p|p.1),anchor.suppression_reason,
          serde_json::to_string(&anchor.features.sanitized()).unwrap_or_else(|_|"{}".into()),receipt])?;
        if changed == 0 {
            return Ok(false);
        }
        for horizon_sec in HORIZONS_SEC {
            let row = PhaseOutcome {
                process_id: anchor.process_id.clone(),
                phase: anchor.phase.clone(),
                behavior_version: anchor.behavior_version.clone(),
                behavior: anchor.behavior.clone(),
                direction: anchor.direction.clone(),
                anchor_at_ms: anchor.observed_at_ms,
                source_at_ms: anchor.source_at_ms,
                reference_source: COMPOSITE_REFERENCE_SOURCE.into(),
                quote_currency: "mixed_usd_usdt".into(),
                reference_price: price.map(|p| p.0),
                reference_source_ts_ms: price.map(|p| p.1),
                evaluation_version: EVALUATION_VERSION.into(),
                horizon_sec,
                status: "pending".into(),
                reason: None,
                evaluated_at_ms: None,
                invalidated_at_ms: None,
                sample_count: 0,
                coverage: 0.0,
                max_gap_ms: None,
                upward_excursion: None,
                downward_excursion: None,
                endpoint_change: None,
                signed_return_bps: None,
                directional_applicable: false,
                directional_mfe: None,
                directional_mae: None,
                one_sided_500: None,
                observed_first_touch: None,
                observed_first_touch_after_ms: None,
                suppression_reason: anchor.suppression_reason.clone(),
                features: anchor.features.sanitized(),
            };
            conn.execute("INSERT INTO contract_behavior_phase_outcomes
             (process_id,phase,behavior_version,evaluation_version,horizon_sec,anchor_at_ms,status,payload_json)
             VALUES(?1,?2,?3,?4,?5,?6,'pending',?7)", params![row.process_id,row.phase,row.behavior_version,
             EVALUATION_VERSION,horizon_sec,row.anchor_at_ms,serde_json::to_string(&row).unwrap()])?;
        }
        Ok(true)
    })();
    if result.is_ok() {
        conn.execute_batch("RELEASE behavior_anchor_write")?;
    } else {
        conn.execute_batch("ROLLBACK TO behavior_anchor_write; RELEASE behavior_anchor_write")?;
    }
    result
}

pub fn evaluate_pending(conn: &Connection, now: i64) -> rusqlite::Result<usize> {
    let mut statement = conn.prepare(
        "SELECT payload_json FROM contract_behavior_phase_outcomes
     WHERE evaluation_version=?1 AND status='pending' AND anchor_at_ms+horizon_sec*1000<=?2
     ORDER BY anchor_at_ms,horizon_sec LIMIT 128",
    )?;
    let mut rows = statement
        .query_map(params![EVALUATION_VERSION, now], |r| r.get::<_, String>(0))?
        .map(|v| {
            v.and_then(|s| {
                serde_json::from_str::<PhaseOutcome>(&s).map_err(|_| rusqlite::Error::InvalidQuery)
            })
        })
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if rows.is_empty() {
        return Ok(0);
    }
    let start = rows.iter().map(|r| r.anchor_at_ms).min().unwrap();
    let exists:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='tof_alert_price_observations')",[],|r|r.get(0))?;
    let prices = if exists {
        let mut prices = conn.prepare(
            "SELECT source_ts_ms,price,received_at_ms FROM tof_alert_price_observations
          WHERE reference_source=?1 AND source_ts_ms>?2 AND source_ts_ms<=?3 AND received_at_ms<=?3
          ORDER BY source_ts_ms LIMIT 50000",
        )?;
        let values = prices
            .query_map(params![COMPOSITE_REFERENCE_SOURCE, start, now], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, f64>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        values
    } else {
        Vec::new()
    };
    let transaction = conn.unchecked_transaction()?;
    for row in &mut rows {
        row.invalidated_at_ms=transaction.query_row("SELECT observed_at_ms FROM contract_behavior_invalidations WHERE process_id=?1 AND behavior_version=?2 AND observed_at_ms>=?3 AND observed_at_ms<=?4",params![row.process_id,row.behavior_version,row.anchor_at_ms,row.anchor_at_ms.saturating_add(row.horizon_sec*1000)],|r|r.get(0)).optional()?;
        calculate(row, &prices, now);
        transaction.execute("UPDATE contract_behavior_phase_outcomes SET status=?1,payload_json=?2
          WHERE process_id=?3 AND phase=?4 AND behavior_version=?5 AND evaluation_version=?6 AND horizon_sec=?7 AND status='pending'",
          params![row.status,serde_json::to_string(row).unwrap(),row.process_id,row.phase,row.behavior_version,EVALUATION_VERSION,row.horizon_sec])?;
    }
    transaction.commit()?;
    Ok(rows.len())
}

fn calculate(row: &mut PhaseOutcome, all: &[(i64, f64, i64)], now: i64) {
    let end = row.anchor_at_ms.saturating_add(row.horizon_sec * 1000);
    let path = all
        .iter()
        .copied()
        .filter(|(ts, p, received)| {
            *ts > row.anchor_at_ms
                && *ts <= end
                && *received >= *ts
                && *received <= end
                && p.is_finite()
                && *p > 0.0
        })
        .map(|(ts, p, _)| (ts, p))
        .collect::<Vec<_>>();
    row.evaluated_at_ms = Some(now);
    row.status = "unknown".into();
    row.sample_count = path.len();
    let slots = path
        .iter()
        .map(|(ts, _)| (ts - row.anchor_at_ms - 1) / 5000)
        .collect::<BTreeSet<_>>();
    row.coverage = slots.len() as f64 / (row.horizon_sec as f64 / 5.0);
    let mut previous = row.anchor_at_ms;
    let mut gap = 0;
    for (ts, _) in &path {
        gap = gap.max(ts - previous);
        previous = *ts;
    }
    gap = gap.max(end - previous);
    row.max_gap_ms = Some(gap);
    let Some(p0) = row.reference_price else {
        row.reason = Some("anchor_price_unavailable_no_backfill".into());
        return;
    };
    if row.coverage < 0.95 || gap > 30_000 || path.last().is_none_or(|(ts, _)| end - ts > 10_000) {
        row.reason = Some("sampled_path_incomplete".into());
        return;
    }
    let up = path.iter().map(|(_, p)| p - p0).fold(0.0, f64::max);
    let down = path.iter().map(|(_, p)| p0 - p).fold(0.0, f64::max);
    let endpoint = path.last().map(|(_, p)| p - p0).unwrap();
    let signed = endpoint / p0 * 10_000.0;
    if ![up, down, endpoint, signed].iter().all(|v| v.is_finite()) {
        row.reason = Some("numeric_range_invalid".into());
        return;
    }
    row.status = "complete".into();
    row.reason = None;
    row.upward_excursion = Some(up);
    row.downward_excursion = Some(down);
    row.endpoint_change = Some(endpoint);
    row.one_sided_500 = Some(up.max(down) >= 500.0);
    let sign = match row.direction.as_str() {
        "bullish" => 1.0,
        "bearish" => -1.0,
        _ => 0.0,
    };
    row.directional_applicable = sign != 0.0;
    if sign != 0.0 {
        row.signed_return_bps = Some(sign * signed);
        row.directional_mfe = Some(if sign > 0.0 { up } else { down });
        row.directional_mae = Some(if sign > 0.0 { down } else { up });
    }
    if let Some((ts, p)) = path.iter().find(|(_, p)| (p - p0).abs() >= 500.0) {
        row.observed_first_touch = Some(if *p > p0 { "up" } else { "down" }.into());
        row.observed_first_touch_after_ms = Some(ts - row.anchor_at_ms);
    }
}

pub fn recent(conn: &Connection, limit: usize) -> rusqlite::Result<Vec<PhaseOutcome>> {
    let mut statement = conn.prepare(
        "SELECT payload_json FROM contract_behavior_phase_outcomes
     WHERE evaluation_version=?1 ORDER BY anchor_at_ms DESC,phase,horizon_sec LIMIT ?2",
    )?;
    let rows = statement
        .query_map(
            params![EVALUATION_VERSION, limit.clamp(1, 1000) as i64],
            |r| r.get::<_, String>(0),
        )?
        .map(|s| {
            s.and_then(|s| serde_json::from_str(&s).map_err(|_| rusqlite::Error::InvalidQuery))
        })
        .collect();
    rows
}
pub fn summary(conn: &Connection) -> rusqlite::Result<EvaluationSummary> {
    let anchors = conn.query_row("SELECT COUNT(*) FROM contract_behavior_anchors a WHERE EXISTS(SELECT 1 FROM contract_behavior_phase_outcomes o WHERE o.process_id=a.process_id AND o.phase=a.phase AND o.behavior_version=a.behavior_version AND o.evaluation_version=?1)", [EVALUATION_VERSION], |r| {
        r.get::<_, usize>(0)
    })?;
    let mut statement=conn.prepare("SELECT behavior_version,phase,horizon_sec,COUNT(*),
     SUM(status='complete'),SUM(status='pending'),SUM(status='unknown'),
     SUM(status='complete' AND json_extract(payload_json,'$.directionalApplicable')=1),
     SUM(status='complete' AND json_extract(payload_json,'$.oneSided500')=1),
     SUM(status='complete' AND json_extract(payload_json,'$.directionalApplicable')=1
         AND json_extract(payload_json,'$.directionalMfe')>=500),
     SUM(status='complete' AND json_extract(payload_json,'$.directionalApplicable')=1
         AND json_extract(payload_json,'$.directionalMae')>=500)
     FROM contract_behavior_phase_outcomes WHERE evaluation_version=?1 GROUP BY behavior_version,phase,horizon_sec ORDER BY behavior_version,phase,horizon_sec")?;
    let groups = statement
        .query_map([EVALUATION_VERSION], |r| {
            Ok(EvaluationGroup {
                behavior_version: r.get(0)?,
                phase: r.get(1)?,
                horizon_sec: r.get(2)?,
                total: r.get(3)?,
                complete: r.get(4)?,
                pending: r.get(5)?,
                unknown: r.get(6)?,
                directional_evaluable: r.get(7)?,
                observed_500: r.get(8)?,
                directional_500: r.get(9)?,
                adverse_500: r.get(10)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(EvaluationSummary {
        anchors,
        groups,
        evaluation_version: EVALUATION_VERSION.into(),
        reference_source: COMPOSITE_REFERENCE_SOURCE.into(),
        calibration_status: "unvalidated".into(),
        read_only: true,
        execution_enabled: false,
    })
}
