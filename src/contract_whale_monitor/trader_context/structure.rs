//! UTC-aligned historical composite-mid ranges, frozen before the behavior.
use super::types::*;
fn sampling(path: &[&ClockedPrice], start: i64, end: i64) -> Option<StructureSampling> {
    let expected_slots = usize::try_from(end.checked_sub(start)? / 2500).ok()?;
    if expected_slots == 0 || path.is_empty() { return None; }
    // Every caller uses the ordered canonical path, then only filters it.
    // Equal slots are contiguous: count transitions instead of allocating a
    // tree for every case/window. Keep gap and coverage arithmetic unchanged.
    let mut observed_slots = 0;
    let mut previous_slot = None;
    let mut previous = start;
    let mut max_gap_ms = 0;
    for p in path {
        let slot = (p.source_at_ms-start)/2500;
        if previous_slot != Some(slot) {
            observed_slots += 1;
            previous_slot = Some(slot);
        }
        max_gap_ms=max_gap_ms.max(p.source_at_ms-previous);
        previous=p.source_at_ms;
    }
    max_gap_ms=max_gap_ms.max(end-previous);
    Some(StructureSampling { coverage: observed_slots as f64/expected_slots as f64,
        observed_samples:path.len(),observed_slots,expected_slots,slot_ms:2500,max_gap_ms })
}
pub fn build_structure(i: &ContextInputs) -> StructureContext {
    let mut s = StructureContext {
        zones: vec![],
        v2_boundary_proven: false,
        current_price: Metric::unavailable("USD", "fresh_composite_price_missing"),
        price_validation_status: "unknown".into(),
        vwap: Metric::unavailable("USD", "executed_quantity_and_notional_missing"),
        volume_profile_status: "price_level_history_insufficient".into(),
        missing_reasons: vec!["price_level_history_insufficient".into()],
    };
    if i.validate().is_err() {
        s.missing_reasons
            .push("context_source_or_clock_invalid".into());
        return s;
    }
    // Archive reads are already ordered and unique. Keep the general conflict
    // path for caller-provided or merged observations.
    let path = if i
        .prices
        .iter()
        .all(|p| p.valid_at(i.cutoff_ms) && p.source == "monitor_btc_composite_mid")
        && i.prices
            .windows(2)
            .all(|w| w[0].source_at_ms < w[1].source_at_ms)
    {
        i.prices.iter().collect::<Vec<_>>()
    } else {
        let mut canonical = std::collections::BTreeMap::new();
        for p in i
            .prices
            .iter()
            .filter(|p| p.valid_at(i.cutoff_ms) && p.source == "monitor_btc_composite_mid")
        {
            if let Some(old) = canonical.get(&p.source_at_ms).copied() {
                let old: &ClockedPrice = old;
                if old.price.to_bits() != p.price.to_bits() {
                    s.current_price.status = EvidenceStatus::Conflicting;
                    s.price_validation_status = "conflicting".into();
                    s.missing_reasons
                        .push("same_source_timestamp_price_conflict".into());
                    return s;
                }
                if p.received_at_ms < old.received_at_ms {
                    canonical.insert(p.source_at_ms, p);
                }
            } else {
                canonical.insert(p.source_at_ms, p);
            }
        }
        canonical.values().copied().collect::<Vec<_>>()
    };
    let current = path.last().copied();
    if let Some(p) = current.filter(|p| i.cutoff_ms - p.source_at_ms <= CURRENT_PRICE_MAX_AGE_MS) {
        s.current_price = Metric::observed(
            p.price,
            "USD",
            &p.source,
            p.source_at_ms,
            p.received_at_ms,
            i.cutoff_ms,
        );
        s.price_validation_status = i
            .execution
            .as_ref()
            .map(|p| p.market_validation.status.clone())
            .unwrap_or("unknown".into());
    } else {
        s.price_validation_status = "stale".into();
        s.missing_reasons
            .push("current_composite_price_older_than_10s_or_missing".into());
    }
    s.zones = i
        .frozen_zones
        .iter()
        .filter(|z| {
            z.lower_usd.is_finite()
                && z.upper_usd.is_finite()
                && z.lower_usd > 0.0
                && z.upper_usd >= z.lower_usd
                && z.source_at_ms > 0
                && z.source_at_ms <= z.frozen_at_ms
                && z.frozen_at_ms <= i.first_seen_at_ms
                && z.source_at_ms <= z.known_at_ms
                && z.known_at_ms <= z.frozen_at_ms
        })
        .take(20)
        .cloned()
        .collect();
    if let Some(p) = &i.execution {
        let v = &p.market_validation;
        let proven = v.boundary_frozen_at_ms.is_some_and(|at| {
            at <= i.first_seen_at_ms
                && v.prior_range_input_digest.as_ref().is_some_and(|expected| {
                    let prior = path
                        .iter()
                        .filter(|p| {
                            p.source_at_ms >= at - 60000
                                && p.source_at_ms < at
                                && p.received_at_ms <= at
                        })
                        .map(|p| (p.source_at_ms, p.price));
                    super::super::execution_process::prior_price_input_digest(prior) == *expected
                })
        });
        s.v2_boundary_proven = proven;
        if let Some(at) = v
            .boundary_frozen_at_ms
            .filter(|at| *at <= i.first_seen_at_ms && proven)
        {
            for (kind, price) in [
                ("prior_60s_median_low", v.prior_low_usd),
                ("prior_60s_median_high", v.prior_high_usd),
            ] {
                if let Some(price) = price.filter(|x| x.is_finite() && *x > 0.0) {
                    s.zones.push(StructuralZone {
                        kind: kind.into(),
                        lower_usd: price,
                        upper_usd: price,
                        source: v.price_source.clone(),
                        source_at_ms: at,
                        known_at_ms: at,
                        frozen_at_ms: at,
                        window_sec: 60,
                        sampling: sampling(&path.iter().copied().filter(|p|p.source_at_ms>=at-60000&&p.source_at_ms<at&&p.received_at_ms<=at).collect::<Vec<_>>(),at-60000,at),
                    });
                }
            }
        }
        let freeze = p.process.started_at_ms.min(i.first_seen_at_ms);
        for width in [300_000, 900_000, 3_600_000, 86_400_000] {
            let end = freeze.div_euclid(width) * width;
            let start = end - width;
            let path = path
                .iter()
                .copied()
                .filter(|x| x.valid_at(freeze) && x.source_at_ms >= start && x.source_at_ms < end)
                .collect::<Vec<_>>();
            let quality = sampling(&path,start,end);
            let slots = quality.as_ref().map_or(0,|q|q.observed_slots);
            let complete = start > 0
                && path.first().is_some_and(|p| p.source_at_ms - start <= 5000)
                && path.last().is_some_and(|p| end - p.source_at_ms <= 5000)
                && path
                    .windows(2)
                    .all(|w| w[1].source_at_ms - w[0].source_at_ms <= 10000)
                && (slots as f64 / (width / 2500) as f64) >= 0.95;
            if !complete {
                s.missing_reasons.push(format!(
                    "closed_utc_{}s_composite_path_incomplete",
                    width / 1000
                ));
                continue;
            }
            let low = path.iter().map(|p| p.price).fold(f64::INFINITY, f64::min);
            let high = path
                .iter()
                .map(|p| p.price)
                .fold(f64::NEG_INFINITY, f64::max);
            for (side, price) in [("low", low), ("high", high)] {
                s.zones.push(StructuralZone {
                    kind: format!("closed_utc_{}s_sampled_{}", width / 1000, side),
                    lower_usd: price,
                    upper_usd: price,
                    source: "monitor_btc_composite_mid".into(),
                    source_at_ms: end,
                    known_at_ms: freeze,
                    frozen_at_ms: freeze,
                    window_sec: (width / 1000) as u64,
                    sampling: quality.clone(),
                });
            }
        }
    }
    if let Some(f) = i.flow.as_ref().filter(|f| f.valid_at(i.cutoff_ms)) {
        let q = f.buy_btc + f.sell_btc;
        let pq = f.buy_usd + f.sell_usd;
        if q > 0.0 && pq.is_finite() && pq > 0.0 {
            s.vwap = Metric::observed(
                pq / q,
                "USD",
                &format!("{}_executed_sum_pq_over_sum_q", f.source),
                f.end_ms,
                f.known_at_ms,
                i.cutoff_ms,
            );
        }
    }
    s.zones.truncate(20);
    s
}

#[cfg(test)]
mod ordered_sampling_tests {
    use super::*;
    #[test]
    fn ordered_slot_count_matches_tree_oracle_with_duplicates_and_gaps() {
        let start = 1_790_000_000_000i64;
        for window in [60_000i64, 300_000, 900_000, 3_600_000, 86_400_000] {
            for stride in [500usize, 1000, 2500, 5000, 11000] {
                let owned = (start..start+window).step_by(stride).enumerate()
                    .filter(|(n,_)| n%17!=0)
                    .flat_map(|(n,at)| std::iter::repeat_n(ClockedPrice {
                        source:"monitor_btc_composite_mid".into(),source_at_ms:at,
                        received_at_ms:at,price:84_000.0,
                    },if n%11==0 {2}else{1})).collect::<Vec<_>>();
                let path=owned.iter().collect::<Vec<_>>();
                let observed=sampling(&path,start,start+window).unwrap();
                let slots=path.iter().map(|p|(p.source_at_ms-start)/2500)
                    .collect::<std::collections::BTreeSet<_>>().len();
                assert_eq!(observed.observed_slots,slots);
                assert_eq!(observed.observed_samples,path.len());
                assert_eq!(observed.expected_slots,(window/2500)as usize);
                assert_eq!(observed.coverage,slots as f64/(window/2500)as f64);
                let oracle_gap=std::iter::once(start).chain(path.iter().map(|p|p.source_at_ms))
                    .zip(path.iter().map(|p|p.source_at_ms).chain(std::iter::once(start+window)))
                    .map(|(a,b)|b-a).max().unwrap();
                assert_eq!(observed.max_gap_ms,oracle_gap);
            }
        }
        assert!(sampling(&[],start,start+60_000).is_none());
    }
}
