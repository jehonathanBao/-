//! Source-owned volume-rating persistence, separate from old episode diagnostics.
use super::{
    config::contract_whale_runtime_config,
    impact_grade::{
        AssessmentStatus, ContractEventImpactAssessment, ContractEventImpactGrade,
        ImpactGradeEvidence, ImpactGradeState,
    },
    types::{
        ContractFlowBucket, ContractWhaleMarketType, ContractWhaleSignal, ContractWhaleSourceRole,
    },
    volume_grade,
};
use crate::storage::{contract_event_grade_repo::ContractEventGradeRepo, SqliteStore};
use std::time::{Duration, Instant};

pub fn materialize_volume_grades(
    store: &SqliteStore,
    sources: &[ContractWhaleSignal],
    diagnostics: &[ContractEventImpactAssessment],
    now_ms: i64,
    realtime: bool,
) -> anyhow::Result<Vec<ContractEventImpactAssessment>> {
    // Historical maintenance must not invent a decision available in the past.
    if !realtime {
        return Ok(Vec::new());
    }
    let config = contract_whale_runtime_config();
    let repo = ContractEventGradeRepo::new(store.clone());
    let budget = Instant::now() + Duration::from_millis(300);
    let mut result = Vec::new();
    let mut seen = std::collections::HashSet::new();
    // One retained source read, never one 900-row clone for every event.
    let mut cached: Option<(String, i64, Vec<ContractFlowBucket>, Option<&'static str>)> = None;
    for source in sources.iter().take(256) {
        if !matches!(source.symbol.to_ascii_uppercase().as_str(), "BTC" | "ETH")
            || source.id.is_empty()
            || !seen.insert(source.id.as_str())
        {
            continue;
        }
        let version = volume_grade::canonical_grade_version(
            &source.symbol,
            &config.impact_grade_v3.grade_version,
        );
        if let Some(previous) = repo.get_assessment_for_source_signal(source, &version)? {
            result.push(previous);
            continue;
        }
        if source.ts <= 0 || source.ts >= now_ms || now_ms.saturating_sub(source.ts) > 180000 {
            continue;
        }
        let diagnostic = diagnostics
            .iter()
            .rev()
            .find(|value| value.event_id == source.id && value.symbol == source.symbol)
            .cloned()
            .unwrap_or_else(|| ContractEventImpactAssessment {
                event_id: source.id.clone(),
                episode_id: source.id.clone(),
                symbol: source.symbol.clone(),
                grade_version: config.impact_grade_v3.grade_version.clone(),
                grade: ContractEventImpactGrade::C,
                state: ImpactGradeState::EvidenceInsufficient,
                status: AssessmentStatus::EvidenceMissing,
                reason_codes: vec![],
                assessed_at_ms: now_ms,
                evidence: ImpactGradeEvidence::default(),
            });
        let cutoff = source
            .ts
            .saturating_add(1)
            .div_euclid(1000)
            .saturating_mul(1000);
        if cached
            .as_ref()
            .is_none_or(|(symbol, end, _, _)| symbol != &source.symbol || *end != cutoff)
        {
            if Instant::now() >= budget {
                cached = Some((source.symbol.clone(), cutoff, Vec::new(), Some("volume_read_budget_exceeded")));
            } else {
                match read_volume_buckets(store, &source.symbol, cutoff, now_ms, budget) {
                    Ok(rows) => cached = Some((source.symbol.clone(), cutoff, rows, None)),
                    Err(_) => {
                        cached = Some((source.symbol.clone(), cutoff, Vec::new(), Some("volume_read_unavailable")));
                    }
                }
            }
        }
        let mut assessment = volume_grade::apply_volume_grade(
            &diagnostic,
            source,
            &cached.as_ref().expect("bounded source read").2,
            now_ms,
        );
        // Preserve the diagnostic's actual policy identity inside its frozen
        // proof, while callers cannot rename this runtime's active namespace.
        assessment.grade_version = version;
        if let Some(reason) = cached.as_ref().expect("bounded source read").3 {
            assessment.reason_codes.insert(0, reason.into());
            if let Some(rating) = assessment.evidence.volume_rating.as_mut() {
                rating.reason_codes.insert(0, reason.into());
            }
        }
        result.push(repo.freeze_volume_assessment(source, &assessment, now_ms)?);
    }
    Ok(result)
}

fn read_volume_buckets(
    store: &SqliteStore,
    symbol: &str,
    end: i64,
    read_at: i64,
    budget: Instant,
) -> anyhow::Result<Vec<ContractFlowBucket>> {
    store.with_connection(|conn| {
        // Realtime materialization owns a fresh connection. Never install an
        // interrupt on a shared/reused maintenance reader or writer.
        conn.busy_timeout(Duration::from_millis(20))?;
        conn.progress_handler(1000, Some(move || Instant::now() >= budget));
        let mut statement = conn.prepare(
            "SELECT ts_bucket,buy_volume_btc,sell_volume_btc,
            buy_notional_usd,sell_notional_usd,trade_count,max_single_trade_btc,vwap
            FROM contract_flow_1s WHERE symbol=?1 AND exchange='binance' AND market_type='perp'
              AND source_role='primary' AND ts_bucket>=?2 AND ts_bucket<?3 AND created_at<=?4
            ORDER BY ts_bucket LIMIT 901",
        )?;
        let mut rows = statement.query(rusqlite::params![
            symbol,
            end.saturating_sub(900000),
            end,
            read_at
        ])?;
        let mut buckets = Vec::with_capacity(900);
        while let Some(row) = rows.next()? {
            anyhow::ensure!(Instant::now() < budget, "volume_read_budget_exceeded");
            anyhow::ensure!(buckets.len() < 900, "volume_read_row_cap");
            let count = row.get::<_, i64>(5)?;
            anyhow::ensure!(count >= 0, "volume_negative_trade_count");
            buckets.push(ContractFlowBucket {
                ts_bucket: row.get(0)?,
                exchange: "binance".into(),
                symbol: symbol.into(),
                market_type: ContractWhaleMarketType::Perp,
                source_role: ContractWhaleSourceRole::Primary,
                buy_volume_btc: row.get(1)?,
                sell_volume_btc: row.get(2)?,
                buy_notional_usd: row.get(3)?,
                sell_notional_usd: row.get(4)?,
                trade_count: count as u64,
                max_single_trade_btc: row.get::<_, Option<f64>>(6)?.unwrap_or(0.0),
                vwap: row.get(7)?,
                ..Default::default()
            });
        }
        anyhow::ensure!(Instant::now() < budget, "volume_read_budget_exceeded");
        Ok(buckets)
    })
}

/// Validate the compatibility signal's letter against its own frozen proof.
/// This is metadata validation, not a second grading path.
pub fn volume_signal_is_valid(signal: &ContractWhaleSignal, exact_cutoff: bool) -> bool {
    let Some(evidence) = signal.impact_evidence.as_ref() else {
        return false;
    };
    let Some(volume) = evidence.volume_rating.as_ref() else {
        return false;
    };
    let Some(grade) = volume.grade else {
        return false;
    };
    if signal.impact_level.as_deref() != Some(grade.as_str())
        || signal.impact_grade_state.as_deref() != Some("confirmed")
    {
        return false;
    }
    let Some(version) = signal.impact_grade_version.as_ref() else {
        return false;
    };
    let assessment = ContractEventImpactAssessment {
        event_id: signal.id.clone(),
        episode_id: format!("volume-timeframe:{}", signal.id),
        symbol: signal.symbol.clone(),
        grade_version: version.clone(),
        grade,
        state: ImpactGradeState::Confirmed,
        status: AssessmentStatus::Graded,
        reason_codes: signal.impact_reason_codes.clone(),
        assessed_at_ms: volume.assessed_at_ms,
        evidence: evidence.clone(),
    };
    volume_grade::matches_source(&assessment, signal, exact_cutoff)
}
