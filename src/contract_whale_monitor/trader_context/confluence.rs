//! Same-window observations. OI is quantity context, never actor identity.
use super::types::*;
fn fact(m: &Metric, cutoff: i64) -> bool {
    m.status == EvidenceStatus::Available
        && m.value.is_some_and(f64::is_finite)
        && m.source_at_ms.is_some_and(|s| s > 0 && s <= cutoff)
        && m.received_at_ms
            .is_some_and(|k| k >= m.source_at_ms.unwrap_or(i64::MAX) && k <= cutoff)
        && !m.source.is_empty()
}

fn oi_window_fact(o: &OiWindowObservation, i: &ContextInputs, sources: &[VenueContext]) -> bool {
    let Some(window) = i.flow.as_ref().filter(|f| f.valid_at(i.cutoff_ms)) else {
        return false;
    };
    matches!(o.venue.as_str(), "binance" | "okx" | "bybit")
        && o.market == "perp"
        && window.market == "perp"
        && o.window_start_at_ms == window.start_ms
        && o.window_end_at_ms == window.end_ms
        && o.start_source_at_ms > 0
        && o.end_source_at_ms > o.start_source_at_ms
        && o.start_source_at_ms <= window.start_ms
        && window.start_ms - o.start_source_at_ms <= 30_000
        && o.end_source_at_ms <= window.end_ms
        && window.end_ms - o.end_source_at_ms <= 30_000
        && o.start_known_at_ms >= o.start_source_at_ms
        && o.start_known_at_ms <= i.cutoff_ms
        && o.end_known_at_ms >= o.end_source_at_ms
        && o.end_known_at_ms <= i.cutoff_ms
        && [o.start_quantity_btc, o.end_quantity_btc]
            .iter()
            .all(|q| q.is_finite() && *q >= 0.0)
        && fact(&o.delta, i.cutoff_ms)
        && o.delta.unit == "BTC"
        && o.delta.source == format!("{}_same_contract_oi_quantity_change", o.venue)
        && o.delta.source_at_ms == Some(o.end_source_at_ms)
        && o.delta.received_at_ms == Some(o.start_known_at_ms.max(o.end_known_at_ms))
        && o.delta.value == Some(o.end_quantity_btc - o.start_quantity_btc)
        && sources.iter().any(|s| {
            s.venue == o.venue
                && s.market == o.market
                && s.window_start_at_ms == o.window_start_at_ms
                && s.window_end_at_ms == o.window_end_at_ms
                && s.status == EvidenceStatus::Available
        })
        && i.oi.iter().any(|m| {
            fact(m, i.cutoff_ms)
                && m.status == o.delta.status
                && m.value == o.delta.value
                && m.unit == o.delta.unit
                && m.source == o.delta.source
                && m.source_at_ms == o.delta.source_at_ms
                && m.received_at_ms == o.delta.received_at_ms
                && m.reason_codes == o.delta.reason_codes
        })
}

pub fn build_confluence(i: &ContextInputs) -> ConfluenceContext {
    let mut c = ConfluenceContext {
        status: EvidenceStatus::Unavailable,
        sources: vec![],
        oi: Metric::unavailable(
            "BTC",
            "per_source_oi_units_or_contract_conversion_not_comparable",
        ),
        oi_sources: vec![],
        oi_details: vec![],
        funding_sources: vec![],
        funding_details: vec![],
        lead_lag_status: "unknown".into(),
        coverage_semantics: "observed_sources_not_total_market_coverage".into(),
        funding: Metric::unavailable("rate", "funding_kind_and_period_not_preserved"),
        liquidation_sample_btc: Metric::unavailable(
            "BTC",
            "sampled_liquidation_scope_not_observed",
        ),
        supporting_evidence: vec![],
        contradicting_evidence: vec![],
        missing_reasons: vec![
            "source_clock_offset_and_network_latency_not_estimated".into(),
            "oi_does_not_identify_actor_or_open_long_short".into(),
        ],
    };
    if i.validate().is_err() {
        return c;
    }
    let expected = i.flow.as_ref();
    let mut has_spot = false;
    let mut has_perp = false;
    let mut directional_spot = false;
    let mut directional_perp = false;
    let mut signs = std::collections::BTreeSet::new();
    for f in &i.venues {
        if !f.valid_at(i.cutoff_ms)
            || expected.is_none_or(|w| w.start_ms != f.start_ms || w.end_ms != f.end_ms)
            || !matches!(f.market.as_str(), "spot" | "perp")
        {
            continue;
        }
        let total = f.buy_usd + f.sell_usd;
        let net = f.buy_usd - f.sell_usd;
        if !total.is_finite() || total <= 0.0 || !net.is_finite() {
            continue;
        }
        let direction = if net / total >= 0.05 {
            Direction::Bullish
        } else if net / total <= -0.05 {
            Direction::Bearish
        } else {
            Direction::Unknown
        };
        if direction == Direction::Bullish {
            signs.insert(1);
        } else if direction == Direction::Bearish {
            signs.insert(-1);
        }
        has_spot |= f.market == "spot";
        has_perp |= f.market == "perp";
        directional_spot |= f.market == "spot" && direction != Direction::Unknown;
        directional_perp |= f.market == "perp" && direction != Direction::Unknown;
        let path=i.venue_price_paths.iter().find(|path|path.venue==f.venue&&path.market==f.market
            &&path.window_start_at_ms==f.start_ms&&path.window_end_at_ms==f.end_ms);
        c.sources.push(VenueContext {
            venue: f.venue.clone(),
            market: f.market.clone(),
            direction,
            status: EvidenceStatus::Available,
            source_at_ms: Some(f.end_ms),
            known_at_ms: Some(f.known_at_ms),
            net_notional_usd: Some(net),
            window_start_at_ms: f.start_ms,
            window_end_at_ms: f.end_ms,
            activity_coverage: f.coverage,
            price_path:path.cloned(),
            price_response_bps: path.map(|p|p.metric_at(i.cutoff_ms)).or_else(||i
                .venue_price_responses
                .iter()
                .find(|(venue, market, m)| {
                    venue == &f.venue
                        && market == &f.market
                        && fact(m, i.cutoff_ms)
                        && m.unit == "bps"
                        && m.source_at_ms == Some(f.end_ms)
                        && m.source == format!("{}_{}_last_price_basis_not_mid", f.venue, f.market)
                })
                .map(|(_, _, m)| m.clone()))
                .unwrap_or_else(|| {
                    Metric::unavailable("bps", "venue_specific_comparable_price_path_missing")
                }),
            reason_codes: vec![
                "stored_version_known_time_not_original_network_receipt".into(),
                "activity_slot_coverage_not_feed_completeness".into(),
            ],
        });
    }
    if !has_spot {
        c.missing_reasons.push("aligned_spot_flow_missing".into());
    }
    if !has_perp {
        c.missing_reasons.push("aligned_perp_flow_missing".into());
    }
    c.status = if signs.len() > 1 {
        c.contradicting_evidence
            .push("same_window_observed_sources_have_opposing_pressure".into());
        EvidenceStatus::Conflicting
    } else if directional_spot && directional_perp && !signs.is_empty() {
        c.supporting_evidence
            .push("same_window_spot_perp_pressure_agrees_not_causal_leadership".into());
        EvidenceStatus::Available
    } else {
        EvidenceStatus::Unavailable
    };
    c.oi_sources =
        i.oi.iter()
            .filter(|m| fact(m, i.cutoff_ms))
            .take(12)
            .cloned()
            .collect();
    if c.oi_sources.len() == 1 && c.oi_sources[0].unit == "BTC" {
        c.oi = c.oi_sources[0].clone();
    }
    c.oi_details = i
        .oi_windows
        .iter()
        .filter(|o| oi_window_fact(o, i, &c.sources))
        .take(12)
        .cloned()
        .collect();
    c.funding_sources = i
        .funding
        .iter()
        .filter(|m| fact(m, i.cutoff_ms))
        .take(12)
        .cloned()
        .collect();
    // Read only naturally collected snapshots. Aggregate observed_at is a
    // conservative knowledge clock, not a reconstruction of network receipt.
    if let Some(window) = expected {
        if let Some(point) = i
            .funding_observations
            .iter()
            .filter(|p| {
                p.observed_at_ms > 0
                    && p.observed_at_ms <= window.end_ms
                    && p.observed_at_ms <= i.cutoff_ms
            })
            .max_by_key(|p| p.observed_at_ms)
        {
            for v in point
                .venues
                .iter()
                .filter(|v| {
                    matches!(v.exchange.as_str(), "binance" | "okx" | "bybit")
                        && v.status == "healthy"
                })
                .take(3)
            {
                if let (Some(rate), Some(period), Some(source), Some(next)) = (
                    v.rate,
                    v.interval_hours,
                    v.source_time_ms,
                    v.next_funding_time_ms,
                ) {
                    if !rate.is_finite()
                        || !period.is_finite()
                        || period <= 0.0
                        || period > 24.0
                        || source <= 0
                        || source > point.observed_at_ms
                        || window.end_ms - source > 180000
                        || next <= window.end_ms
                    {
                        continue;
                    }
                    let name = format!("{}_current_funding_observation", v.exchange);
                    c.funding_details.push(FundingContext {
                        venue: v.exchange.clone(),
                        rate: Metric::observed(
                            rate,
                            "ratio_per_actual_interval",
                            &name,
                            source,
                            point.observed_at_ms,
                            i.cutoff_ms,
                        ),
                        interval_hours: Metric::observed(
                            period,
                            "hours",
                            &name,
                            source,
                            point.observed_at_ms,
                            i.cutoff_ms,
                        ),
                        next_funding_time_ms: Some(next),
                        kind: "current_observation_settlement_unverified".into(),
                    });
                }
            }
        }
    }
    // Existing storage discards estimated/settled kind and period. Expose the
    // individual raw rates with that limitation; never relabel as an 8h settlement.
    if let Some(m) = i
        .liquidation
        .as_ref()
        .filter(|m| m.unit == "BTC" && fact(m, i.cutoff_ms))
    {
        c.liquidation_sample_btc = m.clone();
        c.supporting_evidence
            .push("received_liquidation_sample_not_full_market_total".into());
    }
    c
}
