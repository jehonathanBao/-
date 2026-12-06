//! V4.2 automatic directional-alert gate.
//!
//! The gate is deliberately independent from the signal grade.  A rare S
//! event does not need 300 other S events: it may use the same hierarchical
//! outcome evidence as every other event, while the gate only opens when the
//! resulting cohort statistics are reliable enough.  All state is persisted
//! in SQLite so a restart cannot accidentally reopen alerts.

use std::collections::BTreeSet;

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{
    impact_forecast::{
        event_id, independent_calibration_outcomes, valid_calibration_outcome,
        ContractWhaleHorizonOutcome, ContractWhaleMultiHorizonImpactForecast,
        CONTRACT_WHALE_IMPACT_FORECAST_VERSION, OUTCOME_AVAILABILITY_POLICY,
        REFERENCE_AVAILABILITY_POLICY,
    },
    impact_v4_2::{
        effective_sample_size, weighted_quantile, CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
    },
    types::ContractWhaleSignal,
};
use crate::storage::{contract_whale_repo::ContractWhaleRepo, SqliteStore};

pub const GATE_VERSION: &str = "cwm_v4_2_auto_gate_v6_reference_cutoff";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GateState {
    ShadowCollecting,
    Eligible,
    Canary,
    Open,
    Cooldown,
    ForcedClosed,
}

impl GateState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ShadowCollecting => "SHADOW_COLLECTING",
            Self::Eligible => "ELIGIBLE",
            Self::Canary => "CANARY",
            Self::Open => "OPEN",
            Self::Cooldown => "COOLDOWN",
            Self::ForcedClosed => "FORCED_CLOSED",
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GateDecision {
    pub allowed: bool,
    pub state: String,
    pub reason: String,
    pub cohort_key: String,
    pub raw_sample_count: usize,
    pub effective_sample_count: f64,
    pub unique_episode_count: usize,
    pub accuracy: f64,
    pub coverage: f64,
    #[serde(default)]
    pub transaction_cost_bps: Option<f64>,
    #[serde(default)]
    pub net_mean_bps: Option<f64>,
    #[serde(default)]
    pub net_median_bps: Option<f64>,
    #[serde(default)]
    pub net_edge_basis: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct GateCohortStatus {
    pub cohort_key: String,
    pub symbol: String,
    pub horizon: String,
    pub direction: String,
    pub state: String,
    pub raw_sample_count: usize,
    pub effective_sample_count: f64,
    pub unique_episode_count: usize,
    pub accuracy: f64,
    pub coverage: f64,
    pub quality_mean: f64,
    pub consecutive_passes: usize,
    pub last_evaluated_at_ms: i64,
    pub opened_at_ms: Option<i64>,
    pub reason: String,
    pub transaction_cost_bps: Option<f64>,
    pub net_mean_bps: Option<f64>,
    pub net_median_bps: Option<f64>,
    pub net_edge_basis: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GateHealth {
    pub version: &'static str,
    pub enabled: bool,
    pub armed: bool,
    pub force_closed: bool,
    pub external_alerts_enabled: bool,
    pub cohorts: Vec<GateCohortStatus>,
}

fn cohort_key(forecast: &ContractWhaleMultiHorizonImpactForecast, horizon: &str) -> String {
    format!(
        "{}:{}:{}",
        forecast.symbol.to_ascii_uppercase(),
        horizon,
        forecast.direction.to_ascii_lowercase()
    )
}

fn aligned_success(direction: &str, markout: f64) -> bool {
    markout.is_finite()
        && markout > 0.0
        && matches!(
            direction.to_ascii_lowercase().as_str(),
            "bullish" | "bearish" | "buy" | "sell"
        )
}

struct GateEvidence {
    expected_episodes: BTreeSet<String>,
    outcomes: Vec<ContractWhaleHorizonOutcome>,
}

fn gate_outcomes(
    store: &SqliteStore,
    forecast: &ContractWhaleMultiHorizonImpactForecast,
    horizon_sec: u64,
) -> anyhow::Result<GateEvidence> {
    let duration_ms = i64::try_from(horizon_sec)?
        .checked_mul(1_000)
        .ok_or_else(|| anyhow::anyhow!("invalid gate horizon"))?;
    let latest_mature_event = forecast.event_ts.saturating_sub(duration_ms);
    store.with_connection(|conn| {
        // The bounded population is selected from immutable forecast candidates,
        // including candidates with absent, closed, malformed or degraded outcomes.
        // Limit independent episodes, not outcome rows or repeated event versions.
        let mut candidates = conn.prepare(
            "SELECT f.episode_id FROM contract_whale_impact_forecasts f
              WHERE f.symbol = ?1 AND f.event_ts <= ?2 AND f.event_ts < ?3
                AND f.forecast_version IN (?4, ?5)
                AND json_extract(f.payload_json, '$.outcomeAvailabilityPolicy') = ?10
                AND json_extract(f.payload_json, '$.referenceAvailabilityPolicy') = ?11
                AND lower(json_extract(f.payload_json, '$.direction')) = lower(?6)
                AND f.episode_id != ?7 AND f.event_id != ?8 AND trim(f.episode_id) != ''
                AND EXISTS (SELECT 1 FROM json_each(f.payload_json, '$.horizons') h
                             WHERE json_extract(h.value, '$.horizonSec') = ?9)
              GROUP BY f.episode_id
              ORDER BY MAX(f.event_ts) DESC, f.episode_id LIMIT 5000",
        )?;
        let expected_episodes = candidates
            .query_map(
                rusqlite::params![
                    forecast.symbol,
                    latest_mature_event,
                    forecast.event_ts,
                    CONTRACT_WHALE_IMPACT_FORECAST_VERSION,
                    CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
                    forecast.direction,
                    forecast.episode_id,
                    forecast.event_id,
                    horizon_sec as i64,
                    OUTCOME_AVAILABILITY_POLICY,
                    REFERENCE_AVAILABILITY_POLICY
                ],
                |row| row.get::<_, String>(0),
            )?
            .collect::<Result<BTreeSet<_>, _>>()?;
        let mut stmt = conn.prepare(
            "SELECT payload_json FROM contract_whale_behavior_horizon_outcomes
              WHERE symbol = ?1 AND horizon_sec = ?2 AND event_ts <= ?3
                AND outcome_version IN (?4, ?5)
                AND episode_id IN (SELECT value FROM json_each(?6))
              ORDER BY event_ts, event_id, outcome_version",
        )?;
        let rows = stmt.query_map(
            rusqlite::params![
                forecast.symbol,
                horizon_sec as i64,
                latest_mature_event,
                CONTRACT_WHALE_IMPACT_FORECAST_VERSION,
                CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
                serde_json::to_string(&expected_episodes)?,
            ],
            |row| row.get::<_, String>(0),
        )?;
        let mut outcomes = Vec::new();
        for row in rows {
            // Bad payloads remain uncovered candidates; do not drop them from
            // the denominator or let a bad row manufacture a successful sample.
            if let Ok(outcome) = serde_json::from_str::<ContractWhaleHorizonOutcome>(&row?) {
                outcomes.push(outcome);
            }
        }
        Ok(GateEvidence {
            expected_episodes,
            outcomes,
        })
    })
}

fn calculate(
    forecast: &ContractWhaleMultiHorizonImpactForecast,
    evidence: &GateEvidence,
    config: &super::config::ContractWhaleImpactV4HybridConfig,
    now: i64,
    horizon: &str,
    horizon_sec: u64,
) -> (GateDecision, GateCohortStatus) {
    let key = cohort_key(forecast, horizon);
    let mut raw = 0usize;
    let mut weights = Vec::new();
    let mut wins = 0.0;
    let mut quality = 0.0;
    let cost = forecast.transaction_cost_bps;
    let valid_cost = cost.is_finite() && cost >= 0.0;
    let mut weighted_net = Vec::new();
    let mut invalid_net = false;
    let priors = independent_calibration_outcomes(evidence.outcomes.iter().filter(|item| {
        item.horizon_sec == horizon_sec
            && evidence.expected_episodes.contains(&item.episode_id)
            && valid_calibration_outcome(
                item,
                &forecast.symbol,
                forecast.event_ts,
                &forecast.episode_id,
                &forecast.event_id,
            )
            && item.direction.eq_ignore_ascii_case(&forecast.direction)
    }));
    for outcome in priors {
        raw += 1;
        let weight = if outcome.behavior == forecast.behavior
            && outcome.market_regime == forecast.market_regime
        {
            1.0
        } else if outcome.behavior == forecast.behavior {
            0.82
        } else {
            0.60
        };
        weights.push(weight);
        let markout = outcome.signed_markout_bps.unwrap_or(0.0);
        if valid_cost {
            let net = markout - cost;
            if net.is_finite() {
                weighted_net.push((net, weight));
            } else {
                invalid_net = true;
            }
        }
        if aligned_success(&forecast.direction, markout) {
            wins += weight;
        }
        quality += outcome.data_quality as f64 * weight;
    }
    let unique = raw;
    let effective = effective_sample_size(&weights);
    let total_weight = weights.iter().sum::<f64>();
    let accuracy = if total_weight == 0.0 {
        0.0
    } else {
        wins / total_weight
    };
    let quality_mean = if total_weight == 0.0 {
        0.0
    } else {
        quality / total_weight
    };
    let expected = evidence.expected_episodes.len();
    let coverage = if expected == 0 {
        0.0
    } else {
        raw as f64 / expected as f64
    };
    let net_mean = if valid_cost && !invalid_net && total_weight > 0.0 {
        let sum = weighted_net
            .iter()
            .map(|(net, weight)| net * weight)
            .sum::<f64>();
        (sum / total_weight)
            .is_finite()
            .then_some(sum / total_weight)
    } else {
        None
    };
    let net_median = if valid_cost && !invalid_net && weighted_net.len() == raw {
        weighted_quantile(&weighted_net, 0.50)
    } else {
        None
    };
    let positive_net_edge =
        net_mean.is_some_and(|value| value > 0.0) && net_median.is_some_and(|value| value > 0.0);
    let canary_pass = raw >= config.auto_gate_min_canary_samples
        && effective >= config.auto_gate_min_canary_effective_samples
        && accuracy >= config.auto_gate_min_accuracy - 0.03
        && coverage >= 0.85
        && quality_mean >= 70.0
        && positive_net_edge;
    let open_pass = raw >= config.auto_gate_min_open_samples
        && effective >= config.auto_gate_min_open_effective_samples
        && unique >= config.auto_gate_min_open_samples.saturating_sub(50)
        && accuracy >= config.auto_gate_min_accuracy
        && coverage >= config.auto_gate_min_coverage
        && quality_mean >= 75.0
        && positive_net_edge;
    let (state, allowed, reason) = if !config.auto_gate_enabled {
        (GateState::ForcedClosed, false, "auto_gate_disabled")
    } else if config.shadow_mode || !config.external_directional_alerts_enabled {
        (
            GateState::ForcedClosed,
            false,
            "external_directional_alerts_disabled",
        )
    } else if config.auto_gate_force_closed || !config.auto_gate_armed {
        // These are explicit emergency controls. Normal operation starts
        // armed and reaches OPEN from sample evidence alone.
        (GateState::ForcedClosed, false, "operator_emergency_close")
    } else if !valid_cost {
        (
            GateState::ForcedClosed,
            false,
            "invalid_transaction_cost_bps",
        )
    } else if invalid_net || (raw > 0 && net_mean.is_none()) {
        (GateState::ForcedClosed, false, "invalid_net_edge")
    } else if expected == 0 {
        (
            GateState::ShadowCollecting,
            false,
            "expected_candidates_unavailable",
        )
    } else if raw == expected && raw > 0 && !positive_net_edge {
        (
            GateState::ShadowCollecting,
            false,
            "net_edge_not_established",
        )
    } else if open_pass {
        (GateState::Open, true, "open_thresholds_passed")
    } else if config.auto_gate_canary_enabled && canary_pass {
        (GateState::Canary, false, "canary_thresholds_passed")
    } else {
        (
            GateState::ShadowCollecting,
            false,
            if raw < expected {
                "missing_or_invalid_outcomes"
            } else {
                "insufficient_calibration_evidence"
            },
        )
    };
    let status = GateCohortStatus {
        cohort_key: key.clone(),
        symbol: forecast.symbol.clone(),
        horizon: horizon.to_string(),
        direction: forecast.direction.clone(),
        state: state.as_str().to_string(),
        raw_sample_count: raw,
        effective_sample_count: effective,
        unique_episode_count: unique,
        accuracy,
        coverage,
        quality_mean,
        consecutive_passes: if open_pass || canary_pass { 1 } else { 0 },
        last_evaluated_at_ms: now,
        opened_at_ms: (state == GateState::Open).then_some(now),
        reason: reason.to_string(),
        transaction_cost_bps: valid_cost.then_some(cost),
        net_mean_bps: net_mean,
        net_median_bps: net_median,
        net_edge_basis: "observed_signed_markout_minus_declared_cost_bps".to_string(),
    };
    (
        GateDecision {
            allowed,
            state: state.as_str().to_string(),
            reason: reason.to_string(),
            cohort_key: key,
            raw_sample_count: raw,
            effective_sample_count: effective,
            unique_episode_count: unique,
            accuracy,
            coverage,
            transaction_cost_bps: valid_cost.then_some(cost),
            net_mean_bps: net_mean,
            net_median_bps: net_median,
            net_edge_basis: "observed_signed_markout_minus_declared_cost_bps".to_string(),
        },
        status,
    )
}

fn persist_status(
    conn: &rusqlite::Connection,
    status: &GateCohortStatus,
    allowed: bool,
    now: i64,
) -> anyhow::Result<i64> {
    conn.execute(
            "INSERT INTO contract_whale_v42_gate_states
             (gate_version, cohort_key, symbol, horizon, direction, state,
              raw_sample_count, effective_sample_count, unique_episode_count,
              accuracy, coverage, quality_mean, consecutive_passes,
              last_evaluated_at_ms, opened_at_ms, reason, updated_at_ms)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
             ON CONFLICT(gate_version, cohort_key) DO UPDATE SET
              state=excluded.state, raw_sample_count=excluded.raw_sample_count,
              effective_sample_count=excluded.effective_sample_count,
              unique_episode_count=excluded.unique_episode_count,
              accuracy=excluded.accuracy, coverage=excluded.coverage,
              quality_mean=excluded.quality_mean,
              consecutive_passes=excluded.consecutive_passes,
              last_evaluated_at_ms=excluded.last_evaluated_at_ms,
              opened_at_ms=COALESCE(contract_whale_v42_gate_states.opened_at_ms, excluded.opened_at_ms),
              reason=excluded.reason, updated_at_ms=excluded.updated_at_ms",
            rusqlite::params![
                GATE_VERSION, status.cohort_key, status.symbol, status.horizon,
                status.direction, status.state, status.raw_sample_count as i64,
                status.effective_sample_count, status.unique_episode_count as i64,
                status.accuracy, status.coverage, status.quality_mean,
                status.consecutive_passes as i64, status.last_evaluated_at_ms,
                status.opened_at_ms, status.reason, now
            ],
        )?;
    conn.execute(
        "INSERT INTO contract_whale_v42_gate_evaluations
             (gate_version, cohort_key, evaluated_at_ms, state, allowed,
              reason, raw_sample_count, effective_sample_count, accuracy, coverage, payload_json)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        rusqlite::params![
            GATE_VERSION,
            status.cohort_key,
            now,
            status.state,
            allowed,
            status.reason,
            status.raw_sample_count as i64,
            status.effective_sample_count,
            status.accuracy,
            status.coverage,
            serde_json::to_string(status)?
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

#[derive(Clone, Copy)]
enum BudgetReservation {
    New,
    Reused,
    Exhausted,
    Expired,
    InvalidEvent,
}

fn reserve_selected_budget(
    conn: &rusqlite::Connection,
    event_id: &str,
    cohort_key: &str,
    config: &super::config::ContractWhaleImpactV4HybridConfig,
    now: i64,
) -> anyhow::Result<BudgetReservation> {
    if event_id.trim().is_empty() {
        return Ok(BudgetReservation::InvalidEvent);
    }
    let since = now.saturating_sub(86_400_000);
    let prior: Option<i64> = conn
        .query_row(
            "SELECT reserved_at_ms FROM contract_whale_v42_gate_budget_reservations WHERE event_id = ?1",
            [event_id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(reserved_at) = prior {
        return Ok(if reserved_at >= since && reserved_at <= now {
            BudgetReservation::Reused
        } else {
            BudgetReservation::Expired
        });
    }
    // Rows written before the reservation ledger have no event key. Count
    // every such allowance conservatively; linked evaluations are counted by
    // their reservation once, even after a future namespace change.
    let legacy_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM contract_whale_v42_gate_evaluations e
         WHERE e.evaluated_at_ms >= ?1 AND e.evaluated_at_ms <= ?2 AND e.allowed = 1
           AND NOT EXISTS (SELECT 1 FROM contract_whale_v42_gate_budget_reservations r
                           WHERE r.selected_evaluation_id = e.id)",
        rusqlite::params![since, now],
        |row| row.get(0),
    )?;
    let reserved_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM contract_whale_v42_gate_budget_reservations
         WHERE reserved_at_ms >= ?1 AND reserved_at_ms <= ?2",
        rusqlite::params![since, now],
        |row| row.get(0),
    )?;
    let limit = i64::try_from(config.auto_gate_max_alerts_per_day).unwrap_or(i64::MAX);
    if legacy_count.saturating_add(reserved_count) >= limit {
        return Ok(BudgetReservation::Exhausted);
    }
    conn.execute(
        "INSERT INTO contract_whale_v42_gate_budget_reservations
         (event_id, gate_version, cohort_key, reserved_at_ms) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![event_id, GATE_VERSION, cohort_key, now],
    )?;
    Ok(BudgetReservation::New)
}

fn deterministic_canary_slot(event_id: &str) -> bool {
    let digest = Sha256::digest(event_id.as_bytes());
    digest[0] < 26 // approximately 10% and stable across retries/restarts
}

pub fn evaluate_forecast_gate(
    store: &SqliteStore,
    forecast: &ContractWhaleMultiHorizonImpactForecast,
    config: &super::config::ContractWhaleImpactV4HybridConfig,
    now: i64,
) -> anyhow::Result<GateDecision> {
    let selected = forecast
        .horizons
        .iter()
        .find(|item| item.horizon == forecast.dominant_horizon)
        .or_else(|| forecast.horizons.first())
        .ok_or_else(|| anyhow::anyhow!("forecast has no horizon"))?;
    if forecast.forecast_version != CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION {
        return Ok(GateDecision {
            allowed: false,
            state: GateState::ForcedClosed.as_str().to_string(),
            reason: "forecast_version_ineligible".to_string(),
            cohort_key: cohort_key(forecast, &selected.horizon),
            ..Default::default()
        });
    }
    if forecast.outcome_availability_policy != OUTCOME_AVAILABILITY_POLICY {
        return Ok(GateDecision {
            allowed: false,
            state: GateState::ForcedClosed.as_str().to_string(),
            reason: "outcome_availability_policy_ineligible".to_string(),
            cohort_key: cohort_key(forecast, &selected.horizon),
            ..Default::default()
        });
    }
    if forecast.reference_availability_policy != REFERENCE_AVAILABILITY_POLICY {
        return Ok(GateDecision {
            allowed: false,
            state: GateState::ForcedClosed.as_str().to_string(),
            reason: "reference_availability_policy_ineligible".to_string(),
            cohort_key: cohort_key(forecast, &selected.horizon),
            ..Default::default()
        });
    }
    if !forecast.source_policy.eq_ignore_ascii_case("binance_only")
        || !forecast.binance_evidence_complete
    {
        return Ok(GateDecision {
            allowed: false,
            state: GateState::ForcedClosed.as_str().to_string(),
            reason: "binance_evidence_incomplete".to_string(),
            cohort_key: cohort_key(forecast, &selected.horizon),
            ..Default::default()
        });
    }
    let selected_index = forecast
        .horizons
        .iter()
        .position(|horizon| std::ptr::eq(horizon, selected))
        .ok_or_else(|| anyhow::anyhow!("selected horizon gate was not evaluated"))?;
    let mut evaluations = Vec::with_capacity(forecast.horizons.len());
    for horizon in &forecast.horizons {
        let outcomes = gate_outcomes(store, forecast, horizon.horizon_sec)?;
        evaluations.push(calculate(
            forecast,
            &outcomes,
            config,
            now,
            &horizon.horizon,
            horizon.horizon_sec,
        ));
    }
    // SQLite's immediate write lock serializes the cap check and reservation
    // across processes. One selected event, rather than every horizon, can
    // spend a slot. A failed persistence step rolls the reservation back.
    store.with_write_connection(|conn| {
        conn.execute_batch("BEGIN IMMEDIATE")?;
        let result = (|| -> anyhow::Result<GateDecision> {
            let (selected_decision, selected_status) = &mut evaluations[selected_index];
            let candidate = selected_decision.state == GateState::Open.as_str()
                || (selected_decision.state == GateState::Canary.as_str()
                    && deterministic_canary_slot(&forecast.event_id));
            let mut reservation = None;
            selected_decision.allowed = false;
            if candidate {
                let outcome = reserve_selected_budget(
                    conn,
                    &forecast.event_id,
                    &selected_decision.cohort_key,
                    config,
                    now,
                )?;
                match outcome {
                    BudgetReservation::New | BudgetReservation::Reused => {
                        selected_decision.allowed = true;
                        if selected_decision.state == GateState::Canary.as_str() {
                            selected_decision.reason = "canary_sampled".to_string();
                        }
                    }
                    BudgetReservation::Exhausted => {
                        selected_decision.state = GateState::Cooldown.as_str().to_string();
                        selected_decision.reason = "daily_alert_budget_exhausted".to_string();
                    }
                    BudgetReservation::Expired => {
                        selected_decision.state = GateState::ForcedClosed.as_str().to_string();
                        selected_decision.reason = "budget_reservation_expired".to_string();
                    }
                    BudgetReservation::InvalidEvent => {
                        selected_decision.state = GateState::ForcedClosed.as_str().to_string();
                        selected_decision.reason = "invalid_gate_event_id".to_string();
                    }
                }
                reservation = Some(outcome);
            }
            selected_status.state = selected_decision.state.clone();
            selected_status.reason = selected_decision.reason.clone();
            if selected_status.state != GateState::Open.as_str() {
                selected_status.opened_at_ms = None;
            }
            for (index, (_, status)) in evaluations.iter().enumerate() {
                let selected = index == selected_index;
                let newly_allowed = selected && matches!(reservation, Some(BudgetReservation::New));
                // A reused reservation is audited without another budget charge.
                // Health reads its diagnostics from this latest evaluation.
                let evaluation_id = persist_status(conn, status, newly_allowed, now)?;
                if newly_allowed {
                    conn.execute(
                        "UPDATE contract_whale_v42_gate_budget_reservations
                         SET selected_evaluation_id = ?2 WHERE event_id = ?1",
                        rusqlite::params![forecast.event_id, evaluation_id],
                    )?;
                }
            }
            Ok(evaluations[selected_index].0.clone())
        })();
        match result {
            Ok(decision) => {
                conn.execute_batch("COMMIT")?;
                Ok(decision)
            }
            Err(error) => {
                let _ = conn.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    })
}

pub fn evaluate_signal_gate(
    store: &SqliteStore,
    signal: &ContractWhaleSignal,
    config: &super::config::ContractWhaleImpactV4HybridConfig,
    now: i64,
) -> anyhow::Result<GateDecision> {
    let event_id = event_id(signal);
    let ids = [event_id.as_str()];
    let forecasts = store.load_contract_whale_impact_forecasts(
        &ids,
        super::impact_v4_2::CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
    )?;
    let Some(forecast) = forecasts.get(&event_id) else {
        return Ok(GateDecision {
            allowed: false,
            state: GateState::ShadowCollecting.as_str().to_string(),
            reason: "v4_2_forecast_unavailable".to_string(),
            cohort_key: format!("{}:unknown:unknown", signal.symbol),
            ..Default::default()
        });
    };
    evaluate_forecast_gate(store, forecast, config, now)
}

pub fn health(
    store: &SqliteStore,
    config: &super::config::ContractWhaleImpactV4HybridConfig,
) -> anyhow::Result<GateHealth> {
    let cohorts = store.with_connection(|conn| {
        let mut stmt = conn.prepare(
            "SELECT cohort_key,symbol,horizon,direction,state,raw_sample_count,
                    effective_sample_count,unique_episode_count,accuracy,coverage,
                    quality_mean,consecutive_passes,last_evaluated_at_ms,opened_at_ms,reason,
                    (SELECT e.payload_json FROM contract_whale_v42_gate_evaluations e
                     WHERE e.gate_version = s.gate_version AND e.cohort_key = s.cohort_key
                     ORDER BY e.id DESC LIMIT 1)
               FROM contract_whale_v42_gate_states s WHERE gate_version = ?1
              ORDER BY symbol,horizon,direction",
        )?;
        let rows = stmt.query_map([GATE_VERSION], |row| {
            let diagnostics = row
                .get::<_, Option<String>>(15)?
                .and_then(|payload| serde_json::from_str::<GateCohortStatus>(&payload).ok());
            Ok(GateCohortStatus {
                cohort_key: row.get(0)?,
                symbol: row.get(1)?,
                horizon: row.get(2)?,
                direction: row.get(3)?,
                state: row.get(4)?,
                raw_sample_count: row.get::<_, i64>(5)?.max(0) as usize,
                effective_sample_count: row.get(6)?,
                unique_episode_count: row.get::<_, i64>(7)?.max(0) as usize,
                accuracy: row.get(8)?,
                coverage: row.get(9)?,
                quality_mean: row.get(10)?,
                consecutive_passes: row.get::<_, i64>(11)?.max(0) as usize,
                last_evaluated_at_ms: row.get(12)?,
                opened_at_ms: row.get(13)?,
                reason: row.get(14)?,
                transaction_cost_bps: diagnostics
                    .as_ref()
                    .and_then(|value| value.transaction_cost_bps),
                net_mean_bps: diagnostics.as_ref().and_then(|value| value.net_mean_bps),
                net_median_bps: diagnostics.as_ref().and_then(|value| value.net_median_bps),
                net_edge_basis: diagnostics
                    .as_ref()
                    .map(|value| value.net_edge_basis.clone())
                    .unwrap_or_default(),
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    })?;
    Ok(GateHealth {
        version: GATE_VERSION,
        enabled: config.auto_gate_enabled,
        armed: config.auto_gate_armed,
        force_closed: config.auto_gate_force_closed,
        external_alerts_enabled: config.external_directional_alerts_enabled,
        cohorts,
    })
}

#[cfg(test)]
#[path = "impact_gate_calibration_tests.rs"]
mod calibration_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_gate_is_sample_driven_and_not_manually_locked() {
        let config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
        assert!(config.auto_gate_enabled);
        assert!(config.auto_gate_armed);
        assert!(!config.auto_gate_force_closed);
        assert!(!config.shadow_mode);
        assert!(config.external_directional_alerts_enabled);
    }

    #[test]
    fn directional_markout_is_aligned() {
        assert!(aligned_success("bullish", 1.0));
        assert!(aligned_success("bearish", 1.0));
        assert!(!aligned_success("bullish", -1.0));
    }
}
