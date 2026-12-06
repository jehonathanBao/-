//! Durable, receipt-anchored TOF evaluation. This ledger never sends alerts or changes gates.
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

pub const HORIZON_MS: i64 = 900_000;
pub const TARGET_QUOTE: f64 = 500.0;
pub const EVALUATION_VERSION: &str = "tof_receipt_15m_500_sampled_v1";
pub const REFERENCE_SOURCE: &str = "binance_btcusdt_perpetual";
pub const P0_MAX_AGE_MS: i64 = 10_000;
pub const PATH_MAX_GAP_MS: i64 = 30_000;
pub const SAMPLE_INTERVAL_MS: i64 = 5_000;
pub const PRICE_RETENTION_MS: i64 = 7_200_000;

/// Explicit public numeric inputs only. Eligibility/freshness is checked by the
/// producer; the ledger bounds values again and never stores arbitrary payloads.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerFeatures {
    pub raw_vpin: Option<f64>,
    pub relative_vpin: Option<f64>,
    pub tof_score: Option<f64>,
    pub trade_imbalance: Option<f64>,
    pub bid_drop_pct: Option<f64>,
    pub ask_drop_pct: Option<f64>,
    pub spread_bps: Option<f64>,
    pub bucket_count: Option<usize>,
    /// Fraction of input families available, never a prediction probability.
    pub completeness: Option<f64>,
}

impl TriggerFeatures {
    fn sanitized(&self) -> Self {
        let bounded = |value: Option<f64>, low: f64, high: f64| {
            value.filter(|v| v.is_finite() && (low..=high).contains(v))
        };
        Self {
            raw_vpin: bounded(self.raw_vpin, 0.0, 100.0),
            relative_vpin: bounded(self.relative_vpin, 0.0, 100.0),
            tof_score: bounded(self.tof_score, 0.0, 100.0),
            trade_imbalance: bounded(self.trade_imbalance, -1.0, 1.0),
            bid_drop_pct: bounded(self.bid_drop_pct, 0.0, 100.0),
            ask_drop_pct: bounded(self.ask_drop_pct, 0.0, 100.0),
            spread_bps: bounded(self.spread_bps, 0.0, 20_000.0),
            bucket_count: self.bucket_count.filter(|count| *count <= 1_000_000),
            completeness: bounded(self.completeness, 0.0, 1.0),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceTimestamps {
    pub vpin_bucket_end_ms: Option<i64>,
    pub vpin_last_trade_ms: Option<i64>,
    pub vpin_window_started_ms: Option<i64>,
    pub liquidity_computed_ms: Option<i64>,
    pub trade_ms: Option<i64>,
    pub book_ms: Option<i64>,
    pub computed_ms: Option<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferencePrice {
    pub price: f64,
    pub source_ts_ms: i64,
    pub received_at_ms: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceObservation {
    pub reference_source: String,
    pub price: f64,
    pub source_ts_ms: i64,
    pub received_at_ms: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryReceipt {
    pub signal_id: String,
    pub rule_version: String,
    pub direction: String,
    pub source_timestamps: SourceTimestamps,
    pub detected_at_ms: i64,
    pub send_started_at_ms: i64,
    pub ack_at_ms: i64,
    pub message_id: String,
    pub reference_source: String,
    pub reference_price: Option<ReferencePrice>,
    #[serde(default)]
    pub trigger_features: Option<TriggerFeatures>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuppressedCandidate {
    pub signal_id: String,
    pub rule_version: String,
    pub observed_at_ms: i64,
    pub reason_code: String,
    #[serde(default)]
    pub trigger_features: Option<TriggerFeatures>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    #[serde(default = "legacy_evaluation_version")]
    pub evaluation_version: String,
    #[serde(default)]
    pub target_horizon_ms: Option<i64>,
    #[serde(default)]
    pub target_quote: Option<f64>,
    pub signal_id: String,
    pub rule_version: String,
    pub direction: String,
    pub source_timestamps: SourceTimestamps,
    pub detected_at_ms: i64,
    pub send_started_at_ms: i64,
    pub ack_at_ms: i64,
    pub message_id: String,
    pub reference_source: String,
    pub quote_currency: String,
    pub p0: Option<f64>,
    pub p0_source_ts_ms: Option<i64>,
    #[serde(default)]
    pub trigger_features: Option<TriggerFeatures>,
    pub status: String,
    pub reason_code: Option<String>,
    pub evaluated_at_ms: Option<i64>,
    pub path_sample_count: usize,
    pub path_coverage_ratio: f64,
    pub path_max_gap_ms: Option<i64>,
    pub one_sided_500: Option<bool>,
    pub range_500: Option<bool>,
    pub observed_up_touch_at_ms: Option<i64>,
    pub observed_down_touch_at_ms: Option<i64>,
    pub first_touch: Option<String>,
    pub first_touch_after_ms: Option<i64>,
    pub upward_excursion: Option<f64>,
    pub downward_excursion: Option<f64>,
    pub directional_mfe: Option<f64>,
    pub directional_mae: Option<f64>,
    pub path_range: Option<f64>,
    pub endpoint_change: Option<f64>,
    pub endpoint_source_ts_ms: Option<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutcomePage {
    pub evaluation_version: String,
    pub target_horizon_ms: i64,
    pub target_quote: f64,
    pub items: Vec<Outcome>,
    pub total: usize,
    pub limit: usize,
    pub offset: usize,
    pub read_only: bool,
    pub evaluation_basis: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutcomeSummary {
    pub evaluation_version: String,
    pub target_horizon_ms: i64,
    pub target_quote: f64,
    pub delivered: usize,
    pub pending: usize,
    pub matured_evaluable: usize,
    pub observed_target_hits: usize,
    pub observed_target_not_reached: usize,
    pub unknown: usize,
    pub suppressed: usize,
    pub read_only: bool,
    pub prediction_validated: bool,
    pub evaluation_basis: String,
}

use rusqlite::{params, types::Type};
use std::collections::BTreeSet;

pub const COMPOSITE_REFERENCE_SOURCE: &str = "monitor_btc_composite_mid";
const EVALUATION_BASIS: &str = "sampled_reference_price";
const EXPECTED_SLOTS: usize = (HORIZON_MS / SAMPLE_INTERVAL_MS) as usize;
const MIN_COVERAGE_RATIO: f64 = 0.95;
const ENDPOINT_MAX_AGE_MS: i64 = 10_000;
const RECEIPT_RETENTION_MS: i64 = 180 * 86_400_000;
const SUPPRESSION_RETENTION_MS: i64 = 14 * 86_400_000;
const MAX_PRICE_ROWS: usize = 80_000;
const MAX_RECEIPT_ROWS: usize = 20_000;
const MAX_SUPPRESSION_ROWS: usize = 50_000;
const EVALUATE_BATCH: usize = 1_000;

fn legacy_evaluation_version() -> String {
    "unspecified_legacy".into()
}

/// Idempotent, additive tables only. Call from the application's normal startup migration.
pub fn initialize(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS tof_alert_receipt_outcomes (
            message_id TEXT PRIMARY KEY NOT NULL,
            signal_id TEXT NOT NULL,
            rule_version TEXT NOT NULL,
            ack_at_ms INTEGER NOT NULL,
            status TEXT NOT NULL CHECK(status IN ('pending','hit','not_observed','unknown')),
            evaluated_at_ms INTEGER,
            result_json TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS tof_alert_receipt_recent
            ON tof_alert_receipt_outcomes(ack_at_ms DESC,message_id);
        CREATE INDEX IF NOT EXISTS tof_alert_receipt_pending
            ON tof_alert_receipt_outcomes(status,ack_at_ms);
        CREATE TABLE IF NOT EXISTS tof_alert_price_observations (
            reference_source TEXT NOT NULL,
            source_ts_ms INTEGER NOT NULL,
            received_at_ms INTEGER NOT NULL,
            price REAL NOT NULL,
            PRIMARY KEY(reference_source,source_ts_ms)
        );
        CREATE INDEX IF NOT EXISTS tof_alert_price_retention ON tof_alert_price_observations(source_ts_ms);
        CREATE TABLE IF NOT EXISTS tof_alert_suppressed_candidates (
            signal_id TEXT NOT NULL,
            rule_version TEXT NOT NULL,
            observed_at_ms INTEGER NOT NULL,
            reason_code TEXT NOT NULL,
            features_json TEXT,
            PRIMARY KEY(signal_id,rule_version,reason_code)
        );
        CREATE INDEX IF NOT EXISTS tof_alert_suppression_recent
            ON tof_alert_suppressed_candidates(observed_at_ms DESC);"
    )?;
    let mut columns = conn.prepare("PRAGMA table_info(tof_alert_suppressed_candidates)")?;
    let has_features = columns
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .iter()
        .any(|name| name == "features_json");
    drop(columns);
    if !has_features {
        conn.execute(
            "ALTER TABLE tof_alert_suppressed_candidates ADD COLUMN features_json TEXT",
            [],
        )?;
    }
    Ok(())
}

fn source_quote(source: &str) -> Option<&'static str> {
    match source {
        REFERENCE_SOURCE => Some("USDT"),
        COMPOSITE_REFERENCE_SOURCE => Some("mixed_usd_usdt"),
        _ => None,
    }
}
fn token(value: &str, max_len: usize) -> bool {
    !value.is_empty()
        && value.len() <= max_len
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_: .".contains(&b))
        && !value.contains(' ')
}
fn direction_valid(direction: &str) -> bool {
    matches!(direction, "bullish" | "bearish" | "unconfirmed")
}
fn price_valid(price: f64, source_ts: i64, received_ts: i64, now_ms: i64) -> bool {
    price.is_finite()
        && price > 0.0
        && source_ts > 0
        && source_ts <= received_ts
        && received_ts <= now_ms
        && now_ms.saturating_sub(source_ts) <= P0_MAX_AGE_MS
}
fn json_error(error: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(error))
}
fn to_json(value: &impl Serialize) -> rusqlite::Result<String> {
    serde_json::to_string(value).map_err(json_error)
}
fn from_json(value: &str) -> rusqlite::Result<Outcome> {
    serde_json::from_str(value).map_err(json_error)
}

/// A source timestamp is never refreshed by re-reading a stale snapshot. Existing
/// observations are immutable; conflicting prices at the same timestamp are ignored.
pub fn observe_price(
    conn: &Connection,
    price: &PriceObservation,
    now_ms: i64,
) -> rusqlite::Result<bool> {
    if source_quote(&price.reference_source).is_none()
        || !price_valid(
            price.price,
            price.source_ts_ms,
            price.received_at_ms,
            now_ms,
        )
    {
        return Ok(false);
    }
    Ok(conn.execute(
        "INSERT INTO tof_alert_price_observations(reference_source,source_ts_ms,received_at_ms,price)
         VALUES (?1,?2,?3,?4) ON CONFLICT(reference_source,source_ts_ms) DO NOTHING",
        params![price.reference_source,price.source_ts_ms,price.received_at_ms,price.price],
    )? == 1)
}

/// Call only after a real successful Discord receipt. The acknowledgement is a
/// delivery proxy, not the user's read time. No later retry or price can reset p0.
pub fn record_delivery(conn: &Connection, receipt: &DeliveryReceipt) -> rusqlite::Result<bool> {
    if !token(&receipt.signal_id, 180)
        || !token(&receipt.rule_version, 80)
        || !direction_valid(&receipt.direction)
        || receipt.message_id.is_empty()
        || receipt.message_id.len() > 32
        || !receipt.message_id.bytes().all(|b| b.is_ascii_digit())
        || receipt.detected_at_ms <= 0
        || receipt.detected_at_ms > receipt.send_started_at_ms
        || receipt.send_started_at_ms > receipt.ack_at_ms
    {
        return Ok(false);
    }
    let Some(quote) = source_quote(&receipt.reference_source) else {
        return Ok(false);
    };
    let p0 = receipt
        .reference_price
        .as_ref()
        .filter(|p| price_valid(p.price, p.source_ts_ms, p.received_at_ms, receipt.ack_at_ms));
    let outcome = Outcome {
        evaluation_version: EVALUATION_VERSION.into(),
        target_horizon_ms: Some(HORIZON_MS),
        target_quote: Some(TARGET_QUOTE),
        signal_id: receipt.signal_id.clone(),
        rule_version: receipt.rule_version.clone(),
        direction: receipt.direction.clone(),
        source_timestamps: receipt.source_timestamps.clone(),
        detected_at_ms: receipt.detected_at_ms,
        send_started_at_ms: receipt.send_started_at_ms,
        ack_at_ms: receipt.ack_at_ms,
        message_id: receipt.message_id.clone(),
        reference_source: receipt.reference_source.clone(),
        quote_currency: quote.into(),
        p0: p0.map(|p| p.price),
        p0_source_ts_ms: p0.map(|p| p.source_ts_ms),
        trigger_features: receipt
            .trigger_features
            .as_ref()
            .map(TriggerFeatures::sanitized),
        status: "pending".into(),
        reason_code: p0
            .is_none()
            .then(|| "missing_or_invalid_reference_price".into()),
        evaluated_at_ms: None,
        path_sample_count: 0,
        path_coverage_ratio: 0.0,
        path_max_gap_ms: None,
        one_sided_500: None,
        range_500: None,
        observed_up_touch_at_ms: None,
        observed_down_touch_at_ms: None,
        first_touch: None,
        first_touch_after_ms: None,
        upward_excursion: None,
        downward_excursion: None,
        directional_mfe: None,
        directional_mae: None,
        path_range: None,
        endpoint_change: None,
        endpoint_source_ts_ms: None,
    };
    Ok(conn.execute(
        "INSERT INTO tof_alert_receipt_outcomes(message_id,signal_id,rule_version,ack_at_ms,status,result_json)
         VALUES (?1,?2,?3,?4,'pending',?5) ON CONFLICT(message_id) DO NOTHING",
        params![receipt.message_id,receipt.signal_id,receipt.rule_version,receipt.ack_at_ms,to_json(&outcome)?],
    )? == 1)
}

fn suppression_reason(reason: &str) -> bool {
    matches!(
        reason,
        "no_candidate"
            | "stale_source"
            | "source_misaligned"
            | "insufficient_quality"
            | "cooldown"
            | "duplicate"
            | "disabled"
            | "suppressed"
            | "gate_rejected"
            | "delivery_failed"
            | "delivery_unconfirmed"
            | "startup_guard"
            | "non_btc"
            | "threshold_not_met"
            | "invalid_reference"
            | "candidate_not_confirmed"
    )
}
/// Reasons are stable public codes, not transport errors or arbitrary payloads.
pub fn record_suppressed(
    conn: &Connection,
    candidate: &SuppressedCandidate,
) -> rusqlite::Result<bool> {
    if !token(&candidate.signal_id, 180)
        || !token(&candidate.rule_version, 80)
        || candidate.observed_at_ms <= 0
        || !suppression_reason(&candidate.reason_code)
    {
        return Ok(false);
    }
    Ok(conn.execute(
        "INSERT INTO tof_alert_suppressed_candidates(signal_id,rule_version,observed_at_ms,reason_code,features_json)
         VALUES (?1,?2,?3,?4,?5) ON CONFLICT(signal_id,rule_version,reason_code) DO NOTHING",
        params![candidate.signal_id,candidate.rule_version,candidate.observed_at_ms,candidate.reason_code,
            candidate.trigger_features.as_ref().map(TriggerFeatures::sanitized).as_ref().map(to_json).transpose()?],
    )? == 1)
}

/// Resolve at most 1,000 matured receipts per call. Only source-time samples in
/// (ack, ack+900s] count; neither pre-ack bar extrema nor a later current price enter.
/// First touch is first *observed sample*, never an interpolated trade-time claim.
pub fn evaluate_pending(conn: &Connection, now_ms: i64) -> rusqlite::Result<usize> {
    if now_ms <= HORIZON_MS {
        return Ok(0);
    }
    let mut statement = conn.prepare(
        "SELECT result_json FROM tof_alert_receipt_outcomes
         WHERE status='pending' AND ack_at_ms<=?1 ORDER BY ack_at_ms,message_id LIMIT ?2",
    )?;
    let rows = statement
        .query_map(params![now_ms - HORIZON_MS, EVALUATE_BATCH as i64], |r| {
            r.get::<_, String>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(statement);
    let mut changed = 0;
    for row in rows {
        let mut outcome = from_json(&row)?;
        evaluate_one(conn, &mut outcome, now_ms)?;
        changed += conn.execute(
            "UPDATE tof_alert_receipt_outcomes SET status=?1,evaluated_at_ms=?2,result_json=?3
             WHERE message_id=?4 AND status='pending'",
            params![
                outcome.status,
                now_ms,
                to_json(&outcome)?,
                outcome.message_id
            ],
        )?;
    }
    Ok(changed)
}

fn evaluate_one(conn: &Connection, result: &mut Outcome, now_ms: i64) -> rusqlite::Result<()> {
    result.evaluated_at_ms = Some(now_ms);
    result.status = "unknown".into();
    let Some(p0) = result.p0 else {
        result.reason_code = Some("missing_or_invalid_reference_price".into());
        return Ok(());
    };
    let end = result.ack_at_ms.saturating_add(HORIZON_MS);
    let mut statement = conn.prepare(
        "SELECT source_ts_ms,price FROM tof_alert_price_observations
         WHERE reference_source=?1 AND source_ts_ms>?2 AND source_ts_ms<=?3 AND received_at_ms<=?4
         ORDER BY source_ts_ms LIMIT 80001",
    )?;
    let points = statement
        .query_map(
            params![result.reference_source, result.ack_at_ms, end, now_ms],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?)),
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    result.path_sample_count = points.len();
    if points.is_empty() {
        result.path_max_gap_ms = Some(HORIZON_MS);
        result.reason_code = Some("incomplete_price_path".into());
        return Ok(());
    }
    let mut slots = BTreeSet::new();
    let mut previous = result.ack_at_ms;
    let mut max_gap = 0;
    let mut high = p0;
    let mut low = p0;
    for &(ts, price) in &points {
        slots.insert((ts - result.ack_at_ms - 1) / SAMPLE_INTERVAL_MS);
        max_gap = max_gap.max(ts.saturating_sub(previous));
        previous = ts;
        high = high.max(price);
        low = low.min(price);
        if price - p0 >= TARGET_QUOTE && result.observed_up_touch_at_ms.is_none() {
            result.observed_up_touch_at_ms = Some(ts);
        }
        if p0 - price >= TARGET_QUOTE && result.observed_down_touch_at_ms.is_none() {
            result.observed_down_touch_at_ms = Some(ts);
        }
    }
    max_gap = max_gap.max(end.saturating_sub(previous));
    result.path_coverage_ratio = slots.len() as f64 / EXPECTED_SLOTS as f64;
    result.path_max_gap_ms = Some(max_gap);
    let up = high - p0;
    let down = p0 - low;
    result.upward_excursion = Some(up);
    result.downward_excursion = Some(down);
    result.path_range = Some(high - low);
    match result.direction.as_str() {
        "bullish" => {
            result.directional_mfe = Some(up);
            result.directional_mae = Some(down);
        }
        "bearish" => {
            result.directional_mfe = Some(down);
            result.directional_mae = Some(up);
        }
        _ => {}
    }
    let first = match (
        result.observed_up_touch_at_ms,
        result.observed_down_touch_at_ms,
    ) {
        (Some(up), Some(down)) if up == down => Some(("same_observation", up)),
        (Some(up), Some(down)) if up < down => Some(("up", up)),
        (Some(_), Some(down)) => Some(("down", down)),
        (Some(up), None) => Some(("up", up)),
        (None, Some(down)) => Some(("down", down)),
        _ => None,
    };
    if let Some((side, ts)) = first {
        result.first_touch = Some(side.into());
        result.first_touch_after_ms = Some(ts - result.ack_at_ms);
    }
    if let Some(&(ts, price)) = points.last() {
        result.endpoint_change = Some(price - p0);
        result.endpoint_source_ts_ms = Some(ts);
    }
    let covered = !points.is_empty()
        && points.len() <= MAX_PRICE_ROWS
        && result.path_coverage_ratio >= MIN_COVERAGE_RATIO
        && max_gap <= PATH_MAX_GAP_MS
        && result
            .endpoint_source_ts_ms
            .is_some_and(|ts| end - ts <= ENDPOINT_MAX_AGE_MS);
    if !covered {
        result.reason_code = Some("incomplete_price_path".into());
        return Ok(());
    }
    let hit = up >= TARGET_QUOTE || down >= TARGET_QUOTE;
    result.status = if hit { "hit" } else { "not_observed" }.into();
    result.reason_code = None;
    result.one_sided_500 = Some(hit);
    result.range_500 = Some(high - low >= TARGET_QUOTE);
    Ok(())
}

/// Safe typed projection. Counts are raw delivered messages, not independent episodes.
pub fn recent(conn: &Connection, limit: usize, offset: usize) -> rusqlite::Result<OutcomePage> {
    let limit = limit.clamp(1, 100);
    let offset = offset.min(1_000_000);
    let total = conn.query_row("SELECT COUNT(*) FROM tof_alert_receipt_outcomes", [], |r| {
        r.get::<_, i64>(0)
    })? as usize;
    let mut statement = conn.prepare("SELECT result_json FROM tof_alert_receipt_outcomes ORDER BY ack_at_ms DESC,message_id LIMIT ?1 OFFSET ?2")?;
    let items = statement
        .query_map(params![limit as i64, offset as i64], |r| {
            r.get::<_, String>(0)
        })?
        .map(|r| from_json(&r?))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(OutcomePage {
        evaluation_version: EVALUATION_VERSION.into(),
        target_horizon_ms: HORIZON_MS,
        target_quote: TARGET_QUOTE,
        items,
        total,
        limit,
        offset,
        read_only: true,
        evaluation_basis: EVALUATION_BASIS.into(),
    })
}
pub fn summary(conn: &Connection) -> rusqlite::Result<OutcomeSummary> {
    let (delivered,pending,hits,not_observed,unknown) = conn.query_row(
        "SELECT COUNT(*),COALESCE(SUM(status='pending'),0),COALESCE(SUM(status='hit'),0),
         COALESCE(SUM(status='not_observed'),0),COALESCE(SUM(status='unknown'),0) FROM tof_alert_receipt_outcomes", [],
        |r| Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?,r.get::<_,i64>(4)?))
    )?;
    let suppressed = conn.query_row(
        "SELECT COUNT(*) FROM tof_alert_suppressed_candidates",
        [],
        |r| r.get::<_, i64>(0),
    )?;
    Ok(OutcomeSummary {
        evaluation_version: EVALUATION_VERSION.into(),
        target_horizon_ms: HORIZON_MS,
        target_quote: TARGET_QUOTE,
        delivered: delivered as usize,
        pending: pending as usize,
        matured_evaluable: (hits + not_observed) as usize,
        observed_target_hits: hits as usize,
        observed_target_not_reached: not_observed as usize,
        unknown: unknown as usize,
        suppressed: suppressed as usize,
        read_only: true,
        prediction_validated: false,
        evaluation_basis: EVALUATION_BASIS.into(),
    })
}

/// Only this module's tables are touched. Call after evaluation; price retention
/// exceeds the 15m horizon. Receipt outcomes survive price cleanup for 180 days.
pub fn cleanup(conn: &Connection, now_ms: i64) -> rusqlite::Result<usize> {
    if now_ms <= 0 {
        return Ok(0);
    }
    let mut removed = 0;
    for (sql, cutoff) in [
        (
            "DELETE FROM tof_alert_price_observations WHERE source_ts_ms<?1",
            now_ms.saturating_sub(PRICE_RETENTION_MS),
        ),
        (
            "DELETE FROM tof_alert_receipt_outcomes WHERE ack_at_ms<?1",
            now_ms.saturating_sub(RECEIPT_RETENTION_MS),
        ),
        (
            "DELETE FROM tof_alert_suppressed_candidates WHERE observed_at_ms<?1",
            now_ms.saturating_sub(SUPPRESSION_RETENTION_MS),
        ),
    ] {
        removed += conn.execute(sql, [cutoff])?;
    }
    removed += conn.execute("DELETE FROM tof_alert_price_observations WHERE rowid IN (SELECT rowid FROM tof_alert_price_observations ORDER BY source_ts_ms DESC LIMIT -1 OFFSET ?1)",[MAX_PRICE_ROWS as i64])?;
    removed += conn.execute("DELETE FROM tof_alert_receipt_outcomes WHERE rowid IN (SELECT rowid FROM tof_alert_receipt_outcomes ORDER BY ack_at_ms DESC LIMIT -1 OFFSET ?1)",[MAX_RECEIPT_ROWS as i64])?;
    removed += conn.execute("DELETE FROM tof_alert_suppressed_candidates WHERE rowid IN (SELECT rowid FROM tof_alert_suppressed_candidates ORDER BY observed_at_ms DESC LIMIT -1 OFFSET ?1)",[MAX_SUPPRESSION_ROWS as i64])?;
    Ok(removed)
}
