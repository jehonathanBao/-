//! Bounded passive discovery observations. No formal history, ratings or outbox writes.
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::{
    passive_execution::{PassiveExecutionEvidence, DISCOVERY_SEMANTICS, DISCOVERY_VERSION},
    types::{ContractWhaleMarketType, ContractWhaleSignal},
};

pub const VERSION: &str = "passive_discovery_observer_v1";
const RETENTION_MS: i64 = 7 * 24 * 3_600_000;
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS contract_execution_passive_scans (
 window_end_ms INTEGER PRIMARY KEY, observed_at_ms INTEGER NOT NULL,
 warming INTEGER NOT NULL, payload_json TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS contract_execution_passive_source_observations (
 source_event_id TEXT PRIMARY KEY, source_at_ms INTEGER NOT NULL,
 first_observed_at_ms INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS idx_passive_source_time
 ON contract_execution_passive_source_observations(source_at_ms);
CREATE TABLE IF NOT EXISTS contract_execution_shadow_sources (
 source_event_id TEXT PRIMARY KEY, ts INTEGER NOT NULL, payload_json TEXT NOT NULL);
";

#[derive(Default)]
pub struct HunterDiscoveryBatch {
    pub sources: Vec<ContractWhaleSignal>,
    pub measurements: Vec<PassiveExecutionEvidence>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PassiveDiscoverySnapshot {
    pub version: &'static str,
    pub available: bool,
    pub observed_at_ms: Option<i64>,
    pub closed_window_end_ms: Option<i64>,
    pub status: String,
    pub items: Vec<PassiveExecutionEvidence>,
}

pub fn initialize(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(SCHEMA)
}

fn measurement_valid(value: &PassiveExecutionEvidence, end: i64) -> bool {
    let within = |lower: f64, upper: f64| lower <= upper + 0.01_f64.max(upper.abs() * 1e-9);
    if value.version != DISCOVERY_VERSION
        || value.assessed_at_ms != end - 1
        || !matches!(value.window_sec, 60 | 300)
        || !matches!(value.side.as_str(), "buy" | "sell")
        || !matches!(value.status.as_str(), "supported" | "insufficient_evidence")
        || !value.coverage.is_finite()
        || !(0.0..=1.0).contains(&value.coverage)
        || value.coverage_semantics != "activity_slot_coverage_not_feed_completeness"
        || !value.matched_notional_usd.is_finite()
        || !value.replenished_notional_usd.is_finite()
        || value.matched_notional_usd < 0.0
        || value.replenished_notional_usd < 0.0
        || !within(value.replenished_notional_usd, value.matched_notional_usd)
        || value.independent_bins > value.window_sec as usize / 10 + 1
        || value.reasons.len() > 24
        || value.reasons.iter().any(|r| r.len() > 160)
    {
        return false;
    }
    let Some(d) = &value.discovery else {
        return value.status != "supported"
            && value.coverage == 0.0
            && value.matched_notional_usd == 0.0
            && value.replenished_notional_usd == 0.0
            && value.independent_bins == 0;
    };
    let duration = value.window_sec as i64 * 1_000;
    let measured = d.semantics == DISCOVERY_SEMANTICS
        && [
            d.paired_side_normal_notional_usd,
            d.paired_total_normal_notional_usd,
            d.taker_side_share,
        ]
        .iter()
        .all(|n| n.is_finite() && *n >= 0.0)
        && d.taker_side_share <= 1.0
        && within(
            value.matched_notional_usd,
            d.paired_side_normal_notional_usd,
        )
        && within(
            d.paired_side_normal_notional_usd,
            d.paired_total_normal_notional_usd,
        )
        && d.covered_duration_ms > 0
        && d.covered_duration_ms <= duration
        && d.first_interval_start_ms >= value.assessed_at_ms - duration
        && d.first_interval_start_ms > 0
        && d.last_interval_end_ms >= d.first_interval_start_ms
        && d.last_interval_end_ms <= value.assessed_at_ms
        && d.last_interval_end_ms - d.first_interval_start_ms >= d.covered_duration_ms
        && (value.coverage - d.covered_duration_ms as f64 / duration as f64).abs() < 0.000_001
        && (d.taker_side_share
            - if d.paired_total_normal_notional_usd > 0.0 {
                d.paired_side_normal_notional_usd / d.paired_total_normal_notional_usd
            } else {
                0.0
            })
        .abs()
            < 0.000_001
        && value
            .reasons
            .iter()
            .any(|s| s == "visible_normal_quantity_transaction_clock")
        && value.reasons.iter().any(|s| s == DISCOVERY_SEMANTICS);
    measured
        && (value.status != "supported"
            || (value.coverage >= 0.9
                && value.independent_bins >= 3
                && d.last_interval_end_ms - d.first_interval_start_ms >= 20_000
                && value.assessed_at_ms - d.last_interval_end_ms <= 250
                && value.matched_notional_usd >= 1_000_000.0
                && value.replenished_notional_usd >= value.matched_notional_usd * 0.25))
}

pub fn record_scan(
    conn: &Connection,
    end: i64,
    observed: i64,
    booted: i64,
    batch: &HunterDiscoveryBatch,
) -> rusqlite::Result<bool> {
    if end <= 0
        || end.rem_euclid(60_000) != 0
        || booted < 0
        || booted > observed
        || observed < end
        || observed.saturating_sub(end) > 180_000
        || batch.sources.len() > 2
        || batch.measurements.len() > 4
        || batch
            .measurements
            .iter()
            .any(|p| !measurement_valid(p, end))
        || batch.sources.iter().any(|s| {
            s.symbol != "BTC"
                || s.market_type != ContractWhaleMarketType::Perp
                || s.ts != end - 1
                || !matches!(s.window_sec, 60 | 300)
                || end.saturating_sub(s.window_sec as i64 * 1000) < booted
                || !s.read_only
                || !s.analysis_only
                || s.execution_enabled
                || s.discord_eligible
                || s.discord_would_send
                || s.discord_sent
                || !s.passive_execution.as_ref().is_some_and(|p| {
                    s.id == format!("cwm-raw-passive:BTC:{}:{end}:{}", s.window_sec, p.side)
                        && p.supports_discovery(s)
                        // The source must own exactly one measurement from this
                        // scan, never a cached or fabricated support snapshot.
                        && serde_json::to_value(p).ok().is_some_and(|value| {
                            batch.measurements.iter().any(|measured| {
                                serde_json::to_value(measured).ok().as_ref() == Some(&value)
                            })
                        })
                })
        })
    {
        return Ok(false);
    }
    let mut keys = std::collections::BTreeSet::new();
    if batch
        .measurements
        .iter()
        .any(|p| !keys.insert((p.window_sec, &p.side)))
    {
        return Ok(false);
    }
    conn.execute_batch("SAVEPOINT hunter_passive_scan")?;
    let result = (|| {
        for source in &batch.sources {
            let payload =
                serde_json::to_string(source).map_err(|_| rusqlite::Error::InvalidQuery)?;
            conn.execute("INSERT OR IGNORE INTO contract_execution_shadow_sources(source_event_id,ts,payload_json) VALUES(?1,?2,?3)",
                params![source.id, source.ts, payload])?;
            conn.execute("INSERT OR IGNORE INTO contract_execution_passive_source_observations(source_event_id,source_at_ms,first_observed_at_ms) VALUES(?1,?2,?3)",
                params![source.id, source.ts, observed])?;
        }
        let payload = serde_json::to_string(&batch.measurements)
            .map_err(|_| rusqlite::Error::InvalidQuery)?;
        if payload.len() > 32_768 {
            return Err(rusqlite::Error::InvalidQuery);
        }
        conn.execute("INSERT INTO contract_execution_passive_scans(window_end_ms,observed_at_ms,warming,payload_json) VALUES(?1,?2,?3,?4)
          ON CONFLICT(window_end_ms) DO UPDATE SET observed_at_ms=excluded.observed_at_ms,warming=excluded.warming,payload_json=excluded.payload_json
          WHERE excluded.observed_at_ms>=observed_at_ms", params![end,observed,i64::from(end-60_000 < booted),payload])?;
        let before = observed.saturating_sub(RETENTION_MS);
        conn.execute("DELETE FROM contract_execution_passive_scans WHERE window_end_ms IN (SELECT window_end_ms FROM contract_execution_passive_scans WHERE window_end_ms<?1 ORDER BY window_end_ms LIMIT 512)", [before])?;
        conn.execute("DELETE FROM contract_execution_passive_source_observations WHERE source_event_id IN (SELECT source_event_id FROM contract_execution_passive_source_observations WHERE source_at_ms<?1 LIMIT 512)", [before])?;
        conn.execute("DELETE FROM contract_execution_shadow_sources WHERE source_event_id IN (SELECT source_event_id FROM contract_execution_shadow_sources WHERE ts<?1 AND source_event_id LIKE 'cwm-raw-passive:BTC:%' ORDER BY ts LIMIT 512)", [before])?;
        Ok(true)
    })();
    match result {
        Ok(value) => {
            conn.execute_batch("RELEASE hunter_passive_scan")?;
            Ok(value)
        }
        Err(error) => {
            conn.execute_batch("ROLLBACK TO hunter_passive_scan; RELEASE hunter_passive_scan")?;
            Err(error)
        }
    }
}

/// Query-only: absence never creates a table or advances an observation clock.
pub fn recent(conn: &Connection, now: i64) -> rusqlite::Result<PassiveDiscoverySnapshot> {
    let mut snapshot = PassiveDiscoverySnapshot {
        version: VERSION,
        available: false,
        observed_at_ms: None,
        closed_window_end_ms: None,
        status: "unavailable".into(),
        items: vec![],
    };
    let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='contract_execution_passive_scans')", [], |r| r.get(0))?;
    if !exists {
        return Ok(snapshot);
    }
    snapshot.available = true;
    snapshot.status = "warming_up".into();
    let row: Option<(i64, i64, bool, String)> = conn.query_row(
        "SELECT window_end_ms,observed_at_ms,warming,payload_json FROM contract_execution_passive_scans
         WHERE observed_at_ms<=?1 AND length(payload_json)<=32768 ORDER BY window_end_ms DESC LIMIT 1",
        [now], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
    let Some((end, at, warming, payload)) = row else {
        return Ok(snapshot);
    };
    let items: Vec<PassiveExecutionEvidence> =
        serde_json::from_str(&payload).map_err(|_| rusqlite::Error::InvalidQuery)?;
    if end <= 0
        || end.rem_euclid(60_000) != 0
        || at < end
        || at - end > 180_000
        || items.len() > 4
        || items.iter().any(|p| !measurement_valid(p, end))
    {
        return Err(rusqlite::Error::InvalidQuery);
    }
    snapshot.observed_at_ms = Some(at);
    snapshot.closed_window_end_ms = Some(end);
    snapshot.status = if now.saturating_sub(at) > 90_000 {
        "stale"
    } else if warming {
        "warming_up"
    } else {
        "fresh"
    }
    .into();
    snapshot.items = items;
    Ok(snapshot)
}
