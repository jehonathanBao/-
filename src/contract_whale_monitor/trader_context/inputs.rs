//! Bounded, cutoff-filtered adapters to existing public-market tables.
use super::types::*;
use crate::contract_whale_monitor::{
    behavior_grade::{canonical_grade_version, BTC_BEHAVIOR_GRADE_POLICY},
    execution_process::ExecutionProcess,
};
use crate::storage::trader_context_repo as repo;
use rusqlite::{params, Connection, OptionalExtension};
#[cfg(test)]
#[path = "oi_window_tests.rs"]
mod oi_window_tests;

pub fn nearest_price(points: &[ClockedPrice], at: i64, max_age: i64) -> Option<ClockedPrice> {
    points
        .iter()
        .rev()
        .find(|p| p.valid_at(at) && at - p.source_at_ms <= max_age)
        .cloned()
}
pub fn flow_windows(
    c: &Connection,
    start: i64,
    end: i64,
    cutoff: i64,
) -> anyhow::Result<Vec<WindowFlow>> {
    anyhow::ensure!(
        start > 0 && end > start && end <= cutoff && end - start <= 3600000,
        "context_flow_window_invalid"
    );
    let mut st=c.prepare("SELECT exchange,market_type,SUM(buy_volume_btc),SUM(sell_volume_btc),SUM(buy_notional_usd),SUM(sell_notional_usd),COUNT(DISTINCT ts_bucket/1000),MAX(created_at) FROM contract_flow_1s WHERE symbol='BTC' AND ts_bucket>=?1 AND ts_bucket<?2 AND created_at<=?3 AND ts_bucket+1000<=?3 GROUP BY exchange,market_type ORDER BY exchange,market_type LIMIT 13")?;
    let rows = st.query_map(params![start, end, cutoff], |r| {
        Ok(WindowFlow {
            source: format!(
                "{}_{}_execution",
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?
            ),
            venue: r.get(0)?,
            market: r.get(1)?,
            start_ms: start,
            end_ms: end,
            known_at_ms: r.get::<_, i64>(7)?.max(end),
            buy_btc: r.get(2)?,
            sell_btc: r.get(3)?,
            buy_usd: r.get(4)?,
            sell_usd: r.get(5)?,
            coverage: r.get::<_, i64>(6)? as f64 / ((end - start) / 1000) as f64,
        })
    })?;
    let mut v = Vec::new();
    for row in rows {
        let f = row?;
        anyhow::ensure!(v.len() < 12, "context_venue_limit");
        if matches!(f.venue.as_str(), "binance" | "okx" | "bybit")
            && matches!(f.market.as_str(), "perp" | "spot")
            && f.valid_at(cutoff)
        {
            v.push(f)
        }
    }
    Ok(v)
}
pub fn combined_perp(rows: &[WindowFlow], cutoff: i64) -> Option<WindowFlow> {
    let rows = rows
        .iter()
        .filter(|f| f.market == "perp" && f.valid_at(cutoff))
        .collect::<Vec<_>>();
    let first = rows.first()?;
    if !rows.iter().any(|f| f.venue == "binance") {
        return None;
    }
    let venues = rows
        .iter()
        .map(|f| f.venue.as_str())
        .collect::<Vec<_>>()
        .join("+");
    let f = WindowFlow {
        source: format!("{venues}_perp_execution"),
        venue: venues,
        market: "perp".into(),
        start_ms: first.start_ms,
        end_ms: first.end_ms,
        known_at_ms: rows.iter().map(|f| f.known_at_ms).max()?,
        buy_btc: rows.iter().map(|f| f.buy_btc).sum(),
        sell_btc: rows.iter().map(|f| f.sell_btc).sum(),
        buy_usd: rows.iter().map(|f| f.buy_usd).sum(),
        sell_usd: rows.iter().map(|f| f.sell_usd).sum(),
        coverage: rows.iter().map(|f| f.coverage).fold(1.0, f64::min),
    };
    f.valid_at(cutoff).then_some(f)
}
pub fn canonical_grade(
    c: &Connection,
    id: &str,
    source_at: i64,
    cutoff: i64,
) -> anyhow::Result<Option<GradeAssociation>> {
    let configured = crate::contract_whale_monitor::config::contract_whale_runtime_config().impact_grade_v3.grade_version;
    let version = crate::contract_whale_monitor::volume_grade::canonical_grade_version("BTC",&configured);
    // Presence is authoritative even for UNRATED or malformed evidence. Only
    // an assessment not yet recorded at this cutoff permits legacy fallback.
    // New-policy decisions are immutable. Receipt writes advance updated_at,
    // so only their original created_at and assessment clock own availability.
    let volume_row = c.query_row(
        "SELECT grade,state,assessed_at_ms,CASE WHEN length(CAST(evidence_json AS BLOB))<=262144 THEN evidence_json ELSE NULL END,CASE WHEN length(CAST(reason_codes_json AS BLOB))<=262144 THEN reason_codes_json ELSE NULL END FROM contract_event_impact_grades WHERE event_id=?1 AND symbol='BTC' AND grade_version=?2 AND created_at_ms<=?3",
        params![id, version, cutoff],
        |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?,r.get::<_,Option<String>>(3)?,r.get::<_,Option<String>>(4)?)),
    ).optional()?;
    if let Some((grade,state,assessed_at,Some(json),Some(reasons))) = &volume_row {
        use crate::contract_whale_monitor::impact_grade::{AssessmentStatus, ContractEventImpactAssessment};
        use crate::contract_whale_monitor::types::ContractWhaleSignal;
        let payload = c.query_row(
            "SELECT CASE WHEN length(CAST(payload_json AS BLOB))<=262144 THEN payload_json ELSE NULL END FROM contract_whale_signals_history WHERE signal_id=?1 AND symbol='BTC' AND ts=?2 AND created_at<=?3 LIMIT 1",
            params![id,source_at,cutoff], |r| r.get::<_,Option<String>>(0),
        ).optional()?.flatten();
        let parsed = (|| -> Option<_> {
            let source: ContractWhaleSignal = serde_json::from_str(payload.as_deref()?).ok()?;
            if source.id != id || source.ts != source_at || *assessed_at > cutoff { return None; }
            let reason_codes: Vec<String> = serde_json::from_str(reasons).ok()?;
            let assessment = ContractEventImpactAssessment {
                event_id:id.into(),episode_id:String::new(),symbol:"BTC".into(),grade_version:version.clone(),
                grade:serde_json::from_value(serde_json::Value::String(grade.clone())).ok()?,
                state:serde_json::from_value(serde_json::Value::String(state.clone())).ok()?,
                status:AssessmentStatus::from_parts(state,&reason_codes),reason_codes,
                assessed_at_ms:*assessed_at,evidence:serde_json::from_str(json).ok()?,
            };
            if !crate::contract_whale_monitor::volume_grade::matches_source(&assessment,&source,true)
                || assessment.evidence.volume_rating.as_ref()?.grade.is_none() { return None; }
            let value: serde_json::Value = serde_json::from_str(json).ok()?;
            let rating = &value["behaviorRating"];
            if rating["policyVersion"] != BTC_BEHAVIOR_GRADE_POLICY
                || rating["sourceEventId"] != id
                || rating["causalCutoffMs"].as_i64() != source_at.checked_add(1) { return None; }
            let process = rating["processId"].as_str().filter(|s| !s.is_empty() && s.len()<=512)?;
            Some(GradeAssociation{source_event_id:id.into(),grade_process_id:process.into(),
                causal_cutoff_ms:source_at.checked_add(1)?,grade:grade.clone()})
        })();
        return Ok(parsed);
    }
    if volume_row.is_some() { return Ok(None); }
    let version = canonical_grade_version(
        "BTC",
        &crate::contract_whale_monitor::config::contract_whale_runtime_config()
            .impact_grade_v3
            .grade_version,
    );
    let row=c.query_row("SELECT grade,CASE WHEN length(CAST(evidence_json AS BLOB))<=262144 THEN evidence_json ELSE NULL END FROM contract_event_impact_grades WHERE event_id=?1 AND symbol='BTC' AND grade_version=?2 AND state='confirmed' AND updated_at_ms<=?3",params![id,version,cutoff],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Option<String>>(1)?))).optional()?;
    let Some((grade, Some(json))) = row else {
        return Ok(None);
    };
    let value: serde_json::Value = serde_json::from_str(&json)?;
    let rating = &value["behaviorRating"];
    if rating["policyVersion"] != BTC_BEHAVIOR_GRADE_POLICY
        || rating["sourceEventId"] != id
        || rating["causalCutoffMs"].as_i64() != Some(source_at.saturating_add(1))
        || !matches!(grade.as_str(), "B" | "A" | "S" | "C")
    {
        return Ok(None);
    }
    Ok(rating["processId"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 512)
        .map(|process| GradeAssociation {
            source_event_id: id.into(),
            grade_process_id: process.into(),
            causal_cutoff_ms: source_at + 1,
            grade,
        }))
}
fn check_budget(end: std::time::Instant) -> anyhow::Result<()> {
    anyhow::ensure!(
        std::time::Instant::now() < end,
        "context_input_budget_exceeded"
    );
    Ok(())
}
pub fn attach_background(
    c: &Connection,
    i: &mut ContextInputs,
    end_budget: std::time::Instant,
) -> anyhow::Result<()> {
    let Some(f) = &i.flow else { return Ok(()) };
    let start = f.start_ms;
    let end = f.end_ms;
    let cutoff = i.cutoff_ms;
    for venue in ["binance", "okx", "bybit"] {
        check_budget(end_budget)?;
        let mut st=c.prepare("SELECT ts,oi_btc,ct_val_available,created_at FROM contract_oi_snapshots WHERE symbol='BTC' AND exchange=?1 AND ts>=?2 AND ts<=?3 AND created_at<=?4 ORDER BY ts LIMIT 500")?;
        let rows = st
            .query_map(params![venue, start - 30000, end, cutoff], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, f64>(1)?,
                    r.get::<_, bool>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let before = rows
            .iter()
            .rev()
            .find(|p| p.0 <= start && start - p.0 <= 30000);
        let after = rows.last().filter(|p| end - p.0 <= 30000);
        if let (Some(a), Some(b)) = (before, after) {
            let path = rows.iter().filter(|p| p.0 >= a.0).collect::<Vec<_>>();
            if b.0 > a.0
                && path
                    .iter()
                    .all(|p| p.2 && p.1.is_finite() && p.1 >= 0.0 && p.3 >= p.0)
                && path.windows(2).all(|w| w[1].0 - w[0].0 <= 45000)
            {
                let delta = Metric::observed(
                    b.1 - a.1,
                    "BTC",
                    &format!("{venue}_same_contract_oi_quantity_change"),
                    b.0,
                    a.3.max(b.3),
                    cutoff,
                );
                i.oi.push(delta.clone());
                i.oi_windows.push(OiWindowObservation {
                    venue: venue.into(),
                    market: "perp".into(),
                    window_start_at_ms: start,
                    window_end_at_ms: end,
                    start_source_at_ms: a.0,
                    end_source_at_ms: b.0,
                    start_known_at_ms: a.3,
                    end_known_at_ms: b.3,
                    start_quantity_btc: a.1,
                    end_quantity_btc: b.1,
                    delta,
                });
            }
        }
        check_budget(end_budget)?;
        let funding=c.query_row("SELECT ts,funding_rate,created_at FROM contract_funding_snapshots WHERE symbol='BTC' AND exchange=?1 AND ts<=?2 AND ts>=?3 AND created_at<=?4 ORDER BY ts DESC LIMIT 1",params![venue,end,end-120000,cutoff],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,f64>(1)?,r.get::<_,i64>(2)?))).optional()?;
        if let Some((at, value, known)) = funding {
            let mut metric = Metric::observed(
                value,
                "rate",
                &format!("{venue}_untyped_funding_observation"),
                at,
                known,
                cutoff,
            );
            metric
                .reason_codes
                .push("funding_kind_and_period_not_preserved".into());
            i.funding.push(metric);
        }
    }
    check_budget(end_budget)?;
    let liq=c.query_row("SELECT SUM(long_liq_btc+short_liq_btc),MAX(created_at) FROM contract_liquidation_1s WHERE symbol='BTC' AND ts_bucket>=?1 AND ts_bucket<?2 AND created_at<=?3",params![start,end,cutoff],|r|Ok((r.get::<_,Option<f64>>(0)?,r.get::<_,Option<i64>>(1)?)))?;
    if let (Some(v), Some(k)) = liq {
        i.liquidation = Some(Metric::observed(
            v,
            "BTC",
            "received_exchange_liquidation_samples_not_market_total",
            end,
            k.max(end),
            cutoff,
        ));
    }
    Ok(())
}
pub fn raw_price_copy(c: &Connection, cutoff: i64) -> anyhow::Result<Vec<ClockedPrice>> {
    if !repo::exists(c, "tof_alert_price_observations")? {
        return Ok(vec![]);
    }
    let last = if repo::exists(c, "contract_trader_context_prices")? {
        c.query_row("SELECT MAX(source_at_ms) FROM contract_trader_context_prices WHERE source='monitor_btc_composite_mid'",[],|r|r.get::<_,Option<i64>>(0))?.unwrap_or(cutoff-7200000)
    } else {
        cutoff - 7200000
    };
    let mut st=c.prepare("SELECT source_ts_ms,received_at_ms,price FROM tof_alert_price_observations WHERE reference_source='monitor_btc_composite_mid' AND source_ts_ms>=?1 AND source_ts_ms<=?2 AND received_at_ms<=?2 ORDER BY source_ts_ms LIMIT 4097")?;
    let rows = st.query_map(
        params![last.saturating_sub(10000).max(cutoff - 7200000), cutoff],
        |r| {
            Ok(ClockedPrice {
                source: "monitor_btc_composite_mid".into(),
                source_at_ms: r.get(0)?,
                received_at_ms: r.get(1)?,
                price: r.get(2)?,
            })
        },
    )?;
    let mut v = Vec::new();
    for row in rows {
        let p = row?;
        anyhow::ensure!(
            p.valid_at(cutoff) && v.len() < 4096,
            "context_price_capture_invalid_or_overflow"
        );
        v.push(p)
    }
    Ok(v)
}
pub fn make_input(
    c: &Connection,
    p: &ExecutionProcess,
    key: &str,
    cutoff: i64,
    source_at: i64,
    end_budget: std::time::Instant,
) -> anyhow::Result<Option<ContextInputs>> {
    check_budget(end_budget)?;
    let Some((first, reference, known)) = repo::first_observation(
        c,
        &p.process.process_id,
        &p.process.latest_source_event_id,
        key,
        cutoff,
    )?
    else {
        return Ok(None);
    };
    let mut i = ContextInputs::observation(cutoff, &p.process.latest_source_event_id, source_at)?;
    i.execution = Some(p.clone());
    i.first_seen_at_ms = first;
    i.first_seen_price = reference;
    i.source_known_at_ms = known;
    repo::attach_history(c,&mut i)?;
    i.grade = optional_grade(
        canonical_grade(c, &i.source_event_id, source_at, cutoff),
        &mut i.missing_reasons,
    )?;
    check_budget(end_budget)?;
    let start = p.process.latest_window_start_at_ms;
    let end = source_at + 1;
    i.venues = flow_windows(c, start, end, cutoff)?;
    check_budget(end_budget)?;
    i.flow = combined_perp(&i.venues, cutoff);
    attach_background(c, &mut i, end_budget)?;
    check_budget(end_budget)?;
    Ok(Some(i))
}

fn optional_grade(
    value: anyhow::Result<Option<GradeAssociation>>,
    reasons: &mut Vec<String>,
) -> anyhow::Result<Option<GradeAssociation>> {
    match value {
        Ok(g) => Ok(g),
        Err(e) if e.downcast_ref::<serde_json::Error>().is_some() => {
            reasons.push("canonical_grade_metadata_unavailable".into());
            Ok(None)
        }
        Err(e) => Err(e),
    }
}
#[cfg(test)]
mod optional_grade_tests {
    use super::*;
    #[test]
    fn cancellation_cannot_be_downgraded_to_optional_metadata_missing() {
        let mut reasons = vec![];
        assert!(optional_grade(
            Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_INTERRUPT),
                None
            )
            .into()),
            &mut reasons
        )
        .is_err());
    }
}

/// Attach existing same-venue price evidence without network or storage writes.
pub(crate) fn attach_venue_price_paths(c:&Connection,i:&mut ContextInputs,authority:Option<&super::venue_prices::PriceReadAuthority>,end:std::time::Instant,cache:&mut std::collections::HashMap<(i64,i64),VenuePriceResponse>)->anyhow::Result<()> {
    i.venue_price_paths.clear();
    for flow in &i.venues {
        if flow.venue!="binance"||flow.market!="perp"||!flow.valid_at(i.cutoff_ms){continue}
        let key=(flow.start_ms,flow.end_ms);
        let response=if let Some(response)=cache.get(&key){response.clone()}else{
            let response=if let Some(authority)=authority.filter(|a|a.cutoff()==i.cutoff_ms) {
                crate::storage::trader_context_venue_prices::read_response(c,authority,flow.start_ms,flow.end_ms,end)?
            }else{VenuePriceResponse::unavailable(flow.start_ms,flow.end_ms,"venue_price_active_run_not_available")};
            cache.insert(key,response.clone());response
        };
        i.venue_price_paths.push(response);
    }
    Ok(())
}

#[cfg(test)]
#[path = "volume_grade_context_tests.rs"]
mod volume_grade_context_tests;
