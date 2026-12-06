//! Observation-time metadata and bounded public projection for raw shadow sources.
//! Never writes formal events, grades, receipts, or notification queues.
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::{
    behavior_process::BehaviorProcessState,
    execution_process::{evaluate_source_admission, ExecutionProcess},
    types::ContractWhaleSignal,
};

pub const VERSION: &str = "raw_execution_observer_v1";
const PREFIX: &str = "cwm-raw-sustained:BTC:";
const FRESH_MS: i64 = 180_000;
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS contract_execution_raw_scans (
 window_end_ms INTEGER PRIMARY KEY, first_observed_at_ms INTEGER NOT NULL,
 last_observed_at_ms INTEGER NOT NULL, input_buckets INTEGER NOT NULL,
 source_count INTEGER NOT NULL, status TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS contract_execution_raw_source_observations (
 source_event_id TEXT PRIMARY KEY, source_at_ms INTEGER NOT NULL,
 first_observed_at_ms INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS idx_raw_execution_observed
 ON contract_execution_raw_source_observations(first_observed_at_ms DESC);
";

pub fn initialize(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(SCHEMA)
}

pub fn record_scan(
    conn: &Connection,
    end: i64,
    observed: i64,
    booted: i64,
    bucket_count: usize,
    sources: &[ContractWhaleSignal],
) -> rusqlite::Result<bool> {
    if end <= 0
        || observed < end
        || observed - end > FRESH_MS
        || end.rem_euclid(60_000) != 0
        || bucket_count > 60
        || sources.len() > 4
        || sources.iter().any(|s| {
            !s.id.starts_with(PREFIX)
                || s.symbol != "BTC"
                || s.ts != end - 1
                || s.execution_enabled
                || s.discord_eligible
                || s.discord_would_send
                || s.discord_sent
        })
    {
        return Ok(false);
    }
    let status = if end.saturating_sub(60_000) < booted {
        "warming_up"
    } else if bucket_count == 0 {
        "no_raw_flow"
    } else if bucket_count < 54 {
        "partial_raw_flow"
    } else if sources.is_empty() {
        "no_candidate"
    } else {
        "observed"
    };
    conn.execute_batch("SAVEPOINT raw_execution_scan")?;
    let write = (|| {
        // First positive source and first observation are immutable. A later
        // retry cannot upgrade it with evidence that arrived after discovery.
        for source in sources {
            conn.execute("INSERT OR IGNORE INTO contract_execution_shadow_sources(source_event_id,ts,payload_json) VALUES(?1,?2,?3)",
                params![source.id,source.ts,serde_json::to_string(source).map_err(|_|rusqlite::Error::InvalidQuery)?])?;
            conn.execute("INSERT OR IGNORE INTO contract_execution_raw_source_observations(source_event_id,source_at_ms,first_observed_at_ms) VALUES(?1,?2,?3)",
                params![source.id,source.ts,observed])?;
        }
        conn.execute("INSERT INTO contract_execution_raw_scans(window_end_ms,first_observed_at_ms,last_observed_at_ms,input_buckets,source_count,status)
          VALUES(?1,?2,?2,?3,?4,?5) ON CONFLICT(window_end_ms) DO UPDATE SET
          last_observed_at_ms=excluded.last_observed_at_ms,input_buckets=excluded.input_buckets,
          source_count=MAX(source_count,excluded.source_count),
          status=CASE WHEN source_count>0 AND excluded.status='no_candidate' THEN 'observed' ELSE excluded.status END",
            params![end,observed,bucket_count as i64,sources.len() as i64,status])?;
        Ok(true)
    })();
    match write {
        Ok(value) => {
            conn.execute_batch("RELEASE raw_execution_scan")?;
            Ok(value)
        }
        Err(error) => {
            conn.execute_batch("ROLLBACK TO raw_execution_scan; RELEASE raw_execution_scan")?;
            Err(error)
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawExecutionObserver {
    pub version: &'static str,
    pub available: bool,
    pub last_scan_at_ms: Option<i64>,
    pub closed_window_end_ms: Option<i64>,
    pub status: String,
    pub input_buckets: usize,
    pub source_count: usize,
    pub items: Vec<RawExecutionObservation>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawExecutionObservation {
    pub source_event_id: String,
    pub observed_at_ms: i64,
    pub source_at_ms: i64,
    pub window_sec: u64,
    pub total_volume_btc: f64,
    pub net_volume_btc: f64,
    pub net_participation: f64,
    pub aligned_bin_fraction: f64,
    /// Public UI fraction [0,1]; underlying source percentile is [0,100].
    pub anomaly_percentile: f64,
    pub coverage: f64,
    pub baseline_bins: usize,
    pub pressure_side: String,
    pub price_move_pct: Option<f64>,
    pub source_admitted: bool,
    pub source_qualified: bool,
    pub price_accepted: bool,
    pub stage: String,
    pub validated_direction: String,
    pub expires_at_ms: i64,
    pub price_validated_at_ms: Option<i64>,
    pub price_valid_until_ms: Option<i64>,
    pub reasons: Vec<String>,
    pub passive_side: String,
    pub passive_status: String,
    pub matched_notional_usd: Option<f64>,
    pub replenished_notional_usd: Option<f64>,
    pub passive_source_basis: String,
}

pub fn recent(
    conn: &Connection,
    now: i64,
    processes: &[ExecutionProcess],
) -> rusqlite::Result<RawExecutionObserver> {
    let mut result = RawExecutionObserver {
        version: VERSION,
        available: false,
        last_scan_at_ms: None,
        closed_window_end_ms: None,
        status: "unavailable".into(),
        input_buckets: 0,
        source_count: 0,
        items: vec![],
    };
    let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='contract_execution_raw_scans')",[],|r|r.get(0))?;
    if !exists {
        return Ok(result);
    }
    result.available = true;
    let scan: Option<(i64,i64,i64,i64,String)> = conn.query_row(
        "SELECT window_end_ms,last_observed_at_ms,input_buckets,source_count,status FROM contract_execution_raw_scans WHERE last_observed_at_ms<=?1 ORDER BY window_end_ms DESC LIMIT 1",
        [now], |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional()?;
    let Some((end, at, rows, count, status)) = scan else {
        result.status = "warming_up".into();
        return Ok(result);
    };
    result.last_scan_at_ms = Some(at);
    result.closed_window_end_ms = Some(end);
    result.input_buckets = rows.clamp(0, 60) as usize;
    result.source_count = count.clamp(0, 4) as usize;
    result.status = if now.saturating_sub(at) > 90_000 {
        "stale".into()
    } else {
        status
    };
    let mut query=conn.prepare("SELECT m.first_observed_at_ms,s.payload_json FROM contract_execution_raw_source_observations m
      JOIN contract_execution_shadow_sources s ON s.source_event_id=m.source_event_id
      WHERE m.first_observed_at_ms<=?1 AND m.first_observed_at_ms>=?2 AND length(s.payload_json)<=262144
      ORDER BY m.first_observed_at_ms DESC,m.source_event_id DESC LIMIT 6")?;
    for row in query.query_map(params![now, now.saturating_sub(14_400_000)], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })? {
        let (observed, payload) = row?;
        let Ok(source) = serde_json::from_str::<ContractWhaleSignal>(&payload) else {
            continue;
        };
        if let Some(value) = project(&source, observed, now, processes) {
            result.items.push(value);
        }
    }
    Ok(result)
}

fn project(
    s: &ContractWhaleSignal,
    observed: i64,
    now: i64,
    processes: &[ExecutionProcess],
) -> Option<RawExecutionObservation> {
    let flow = s.sustained_flow.as_ref()?;
    if !s.id.starts_with(PREFIX)
        || s.id.len() > 512
        || s.symbol != "BTC"
        || s.ts <= 0
        || s.ts > observed
        || observed > now
        || s.execution_enabled
        || ![60, 300, 900, 3600].contains(&s.window_sec)
        || !s.total_volume_btc.is_finite()
        || s.total_volume_btc <= 0.0
        || !s.net_volume_btc.is_finite()
        || s.net_volume_btc.abs() > s.total_volume_btc
        || [
            flow.net_participation,
            flow.aligned_bin_fraction,
            flow.coverage,
        ]
        .iter()
        .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        || !flow.anomaly_percentile.is_finite()
        || !(0.0..=100.0).contains(&flow.anomaly_percentile)
    {
        return None;
    }
    let diagnostic = evaluate_source_admission(s);
    // A process's latest verdict must never be attached to an older source.
    let process = processes
        .iter()
        .find(|p| p.process.latest_source_event_id == s.id);
    let expires = s.ts.saturating_add(FRESH_MS);
    let active = now <= expires;
    let confirmed = process.is_some_and(|p| {
        active
            && diagnostic.source_admitted
            && diagnostic.source_qualified
            && diagnostic.price_accepted
            && matches!(
                p.process.state,
                BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened
            )
            && p.market_validation.status == "accepted"
            && p.market_validation.validated_at_ms > 0
            && p.market_validation.validated_at_ms <= now
            && now.saturating_sub(p.market_validation.validated_at_ms) <= 30_000
            && p.market_validation
                .valid_until_ms
                .is_some_and(|at| at > now && at > p.market_validation.validated_at_ms)
            && matches!(
                p.market_validation.current_direction.as_str(),
                "bullish" | "bearish"
            )
    });
    let stage = if !active {
        "expired"
    } else if let Some(p) = process {
        match p.process.state {
            BehaviorProcessState::Confirmed if confirmed => "confirmed",
            BehaviorProcessState::Strengthened if confirmed => "strengthened",
            BehaviorProcessState::Invalidated => "invalidated",
            BehaviorProcessState::Expired => "expired",
            _ => "waiting",
        }
    } else {
        "observed"
    };
    let visible = s.passive_execution.as_ref().filter(|p| {
        p.version == "binance_passive_visible_v2"
            && p.assessed_at_ms == s.ts
            && p.window_sec == s.window_sec
    });
    // A selected protocol/version is not evidence that any book interval was
    // observed. Positive activity coverage keeps genuine partial measurements;
    // the empty/reset tracker must not manufacture known zero quantities.
    let measured = visible.filter(|p| {
        p.coverage.is_finite()
            && p.coverage > 0.0
            && p.coverage <= 1.0
            && p.coverage_semantics == "activity_slot_coverage_not_feed_completeness"
            && p.reasons
                .iter()
                .any(|r| r == "visible_normal_quantity_transaction_clock")
            && p.matched_notional_usd.is_finite()
            && p.replenished_notional_usd.is_finite()
            && p.matched_notional_usd >= 0.0
            && (0.0..=p.matched_notional_usd).contains(&p.replenished_notional_usd)
    });
    let supported = measured.is_some_and(|p| p.supports_visible(s));
    let quantity = |v: f64| (v.is_finite() && v >= 0.0).then_some(v);
    let mut reasons = diagnostic.reasons.into_iter().take(7).collect::<Vec<_>>();
    if measured.is_none() {
        reasons.push("passive_execution_unavailable".into());
    } else if !supported {
        reasons.push("passive_execution_partial_measurement".into());
    }
    Some(RawExecutionObservation {
        source_event_id: s.id.clone(),
        observed_at_ms: observed,
        source_at_ms: s.ts,
        window_sec: s.window_sec,
        total_volume_btc: s.total_volume_btc,
        net_volume_btc: s.net_volume_btc,
        net_participation: flow.net_participation,
        aligned_bin_fraction: flow.aligned_bin_fraction,
        anomaly_percentile: flow.anomaly_percentile / 100.0,
        coverage: flow.coverage,
        baseline_bins: flow.baseline_bins,
        pressure_side: if s.net_volume_btc > 0.0 {
            "buy"
        } else if s.net_volume_btc < 0.0 {
            "sell"
        } else {
            "unknown"
        }
        .into(),
        price_move_pct: s.price_move_pct.filter(|v| v.is_finite()),
        source_admitted: diagnostic.source_admitted,
        source_qualified: diagnostic.source_qualified,
        price_accepted: diagnostic.price_accepted,
        stage: stage.into(),
        validated_direction: if confirmed {
            process.unwrap().market_validation.current_direction.clone()
        } else {
            "unknown".into()
        },
        expires_at_ms: expires,
        price_validated_at_ms: process.map(|p| p.market_validation.validated_at_ms),
        price_valid_until_ms: process.and_then(|p| p.market_validation.valid_until_ms),
        reasons,
        passive_side: if supported {
            visible.unwrap().side.clone()
        } else {
            "unknown".into()
        },
        passive_status: if supported {
            "supported"
        } else {
            "insufficient_evidence"
        }
        .into(),
        matched_notional_usd: measured.and_then(|p| quantity(p.matched_notional_usd)),
        replenished_notional_usd: measured.and_then(|p| quantity(p.replenished_notional_usd)),
        passive_source_basis: if measured.is_some() {
            "visible_normal_quantity_transaction_clock"
        } else {
            "unavailable"
        }
        .into(),
    })
}
