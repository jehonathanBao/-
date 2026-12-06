use std::collections::BTreeMap;

use crate::types::{
    market::{AggressorSide, NormalizedTrade, Venue},
    markout::{
        empty_venue_markout_breakdown, DirectionalMarkoutStats, MarkoutHorizonMs, MarkoutQuality,
        MarkoutSample, MarkoutSampleStatus, MarkoutState, MarkoutWindowSummary,
        VenueMarkoutBreakdown,
    },
};

pub const DEFAULT_MARKOUT_HORIZONS_MS: [u64; 3] = [1000, 5000, 15000];
pub const DEFAULT_MARKOUT_MAX_AGE_MS: i64 = 120_000;
pub const DEFAULT_MARKOUT_EXPIRE_GRACE_MS: i64 = 5_000;

#[derive(Debug)]
pub struct MarkoutEngine {
    horizons_ms: Vec<MarkoutHorizonMs>,
    max_age_ms: i64,
    expire_grace_ms: i64,
    samples: BTreeMap<String, MarkoutSample>,
}

impl MarkoutEngine {
    pub fn new(horizons_ms: Vec<MarkoutHorizonMs>, max_age_ms: i64, expire_grace_ms: i64) -> Self {
        let horizons_ms = if horizons_ms.is_empty() {
            DEFAULT_MARKOUT_HORIZONS_MS.to_vec()
        } else {
            horizons_ms
        };
        Self {
            horizons_ms,
            max_age_ms: max_age_ms.max(1),
            expire_grace_ms: expire_grace_ms.max(0),
            samples: BTreeMap::new(),
        }
    }

    pub fn on_trade(&mut self, trade: &NormalizedTrade) {
        if !trade.price.is_finite()
            || !trade.size_btc.is_finite()
            || trade.price <= 0.0
            || trade.size_btc <= 0.0
        {
            return;
        }

        let symbol = normalized_symbol(&trade.symbol);
        for horizon_ms in &self.horizons_ms {
            let id = sample_id(trade, *horizon_ms);
            self.samples.entry(id.clone()).or_insert(MarkoutSample {
                id,
                venue: trade.venue,
                symbol: symbol.clone(),
                trade_ts: trade.ts,
                horizon_ms: *horizon_ms,
                direction: trade.aggressor_side,
                trade_price: trade.price,
                size_btc: trade.size_btc,
                size_usd: trade.size_usd,
                future_ts: None,
                future_mid: None,
                markout_bps: None,
                status: MarkoutSampleStatus::Pending,
            });
        }
    }

    pub fn resolve_due_samples<F>(&mut self, now_ts: i64, get_mid_at_or_before: F)
    where
        F: Fn(i64) -> Option<f64>,
    {
        self.resolve_due_samples_matching(None, now_ts, get_mid_at_or_before);
    }

    pub fn resolve_due_samples_for_symbol<F>(
        &mut self,
        symbol: &str,
        now_ts: i64,
        get_mid_at_or_before: F,
    ) where
        F: Fn(i64) -> Option<f64>,
    {
        let symbol = normalized_symbol(symbol);
        self.resolve_due_samples_matching(Some(&symbol), now_ts, get_mid_at_or_before);
    }

    fn resolve_due_samples_matching<F>(
        &mut self,
        symbol: Option<&str>,
        now_ts: i64,
        get_mid_at_or_before: F,
    ) where
        F: Fn(i64) -> Option<f64>,
    {
        for sample in self.samples.values_mut() {
            if symbol.is_some_and(|symbol| sample.symbol != symbol) {
                continue;
            }
            if sample.status != MarkoutSampleStatus::Pending {
                continue;
            }
            let due_ts = sample.trade_ts + sample.horizon_ms as i64;
            if now_ts < due_ts {
                continue;
            }
            if let Some(future_mid) = get_mid_at_or_before(due_ts) {
                if future_mid.is_finite() && future_mid > 0.0 {
                    sample.future_ts = Some(due_ts);
                    sample.future_mid = Some(future_mid);
                    sample.markout_bps = Some(calculate_markout_bps(
                        sample.direction,
                        sample.trade_price,
                        future_mid,
                    ));
                    sample.status = MarkoutSampleStatus::Resolved;
                }
            } else if now_ts > due_ts + self.expire_grace_ms {
                sample.status = MarkoutSampleStatus::Expired;
            }
        }
        self.prune(now_ts);
    }

    pub fn get_state(&self, now_ts: i64, has_price_index: bool) -> MarkoutState {
        self.get_state_for_symbol("BTC-PERP", now_ts, has_price_index)
    }

    pub fn get_state_for_symbol(
        &self,
        symbol: &str,
        now_ts: i64,
        has_price_index: bool,
    ) -> MarkoutState {
        let symbol = normalized_symbol(symbol);
        let mut horizons = BTreeMap::new();
        for horizon in &self.horizons_ms {
            horizons
                .entry(*horizon)
                .or_insert_with(HorizonAccumulator::new);
        }
        let mut quality = MarkoutQuality {
            pending_samples: 0,
            resolved_samples: 0,
            expired_samples: 0,
            has_price_index,
        };
        // Preserve each horizon/side/venue's original BTreeMap sample order.
        // Quality includes current samples even when their horizon or result is
        // unavailable to a summary, so count it before the summary filters.
        for sample in self.samples.values() {
            #[cfg(test)]
            r17_state_tests::record_visit();
            if sample.symbol != symbol || !self.sample_is_current(sample, now_ts) {
                continue;
            }
            match sample.status {
                MarkoutSampleStatus::Pending => quality.pending_samples += 1,
                MarkoutSampleStatus::Resolved => quality.resolved_samples += 1,
                MarkoutSampleStatus::Expired => quality.expired_samples += 1,
            }
            if sample.status != MarkoutSampleStatus::Resolved {
                continue;
            }
            let Some(markout_bps) = sample.markout_bps else {
                continue;
            };
            if let Some(horizon) = horizons.get_mut(&sample.horizon_ms) {
                horizon.add(sample, markout_bps);
            }
        }
        let summaries = horizons
            .into_iter()
            .map(|(horizon, accumulator)| (horizon.to_string(), accumulator.finish(horizon)))
            .collect();
        MarkoutState {
            symbol,
            updated_at: now_ts,
            horizons_ms: self.horizons_ms.clone(),
            summaries,
            quality,
        }
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    #[cfg(test)]
    fn summary_for_horizon(
        &self,
        symbol: &str,
        horizon_ms: MarkoutHorizonMs,
        now_ts: i64,
    ) -> MarkoutWindowSummary {
        let mut buy_acc = StatsAccumulator::default();
        let mut sell_acc = StatsAccumulator::default();
        let mut venue_acc: BTreeMap<String, VenueMarkoutAccumulator> = Venue::ALL
            .into_iter()
            .map(|venue| {
                (
                    venue.as_key().to_string(),
                    VenueMarkoutAccumulator::default(),
                )
            })
            .collect();

        for sample in self.samples.values() {
            #[cfg(test)]
            r17_state_tests::record_visit();
            if sample.symbol != symbol
                || !self.sample_is_current(sample, now_ts)
                || sample.horizon_ms != horizon_ms
                || sample.status != MarkoutSampleStatus::Resolved
            {
                continue;
            }
            let Some(markout_bps) = sample.markout_bps else {
                continue;
            };
            match sample.direction {
                AggressorSide::Buy => buy_acc.add(sample, markout_bps),
                AggressorSide::Sell => sell_acc.add(sample, markout_bps),
            }
            #[cfg(test)]
            r17_state_tests::record_sample_key();
            let venue = venue_acc
                .entry(sample.venue.as_key().to_string())
                .or_default();
            match sample.direction {
                AggressorSide::Buy => venue.buy.add(sample, markout_bps),
                AggressorSide::Sell => venue.sell.add(sample, markout_bps),
            }
        }

        MarkoutWindowSummary {
            horizon_ms,
            buy: buy_acc.finish(),
            sell: sell_acc.finish(),
            venue_breakdown: finish_venue_breakdown(venue_acc),
        }
    }

    // Enforce the existing observation window on reads too: the resolver may stop
    // before pruning. A newly generated response must not revive stale samples.
    fn sample_is_current(&self, sample: &MarkoutSample, now_ts: i64) -> bool {
        sample.trade_ts >= now_ts.saturating_sub(self.max_age_ms)
            && sample.trade_ts <= now_ts
            && (sample.status != MarkoutSampleStatus::Resolved
                || sample
                    .future_ts
                    .is_some_and(|ts| ts >= sample.trade_ts && ts <= now_ts))
    }

    fn prune(&mut self, now_ts: i64) {
        let cutoff = now_ts - self.max_age_ms;
        self.samples.retain(|_, sample| sample.trade_ts >= cutoff);
    }
}

pub fn calculate_markout_bps(direction: AggressorSide, trade_price: f64, future_mid: f64) -> f64 {
    match direction {
        AggressorSide::Buy => ((future_mid - trade_price) / trade_price) * 10_000.0,
        AggressorSide::Sell => ((trade_price - future_mid) / trade_price) * 10_000.0,
    }
}

fn sample_id(trade: &NormalizedTrade, horizon_ms: MarkoutHorizonMs) -> String {
    let symbol = normalized_symbol(&trade.symbol);
    if let Some(trade_id) = &trade.trade_id {
        format!("{}:{symbol}:{trade_id}:{horizon_ms}", trade.venue)
    } else {
        format!(
            "{}:{symbol}:{}:{}:{}:{:?}:{}",
            trade.venue, trade.ts, trade.price, trade.size_btc, trade.aggressor_side, horizon_ms
        )
    }
}

fn normalized_symbol(symbol: &str) -> String {
    symbol.trim().to_ascii_uppercase()
}

#[derive(Debug, Default)]
struct StatsAccumulator {
    count: u64,
    volume_btc: f64,
    volume_usd: f64,
    markout_sum: f64,
    weighted_markout_sum: f64,
    positive_count: u64,
    negative_count: u64,
    positive_volume_btc: f64,
    negative_volume_btc: f64,
}

impl StatsAccumulator {
    fn add(&mut self, sample: &MarkoutSample, markout_bps: f64) {
        self.count += 1;
        self.volume_btc += sample.size_btc;
        self.volume_usd += sample.size_usd;
        self.markout_sum += markout_bps;
        self.weighted_markout_sum += markout_bps * sample.size_btc;
        if markout_bps > 0.0 {
            self.positive_count += 1;
            self.positive_volume_btc += sample.size_btc;
        } else if markout_bps < 0.0 {
            self.negative_count += 1;
            self.negative_volume_btc += sample.size_btc;
        }
    }

    fn finish(self) -> DirectionalMarkoutStats {
        DirectionalMarkoutStats {
            count: self.count,
            volume_btc: self.volume_btc,
            volume_usd: self.volume_usd,
            avg_markout_bps: (self.count > 0).then_some(self.markout_sum / self.count as f64),
            volume_weighted_markout_bps: (self.volume_btc > 0.0)
                .then_some(self.weighted_markout_sum / self.volume_btc),
            positive_count: self.positive_count,
            negative_count: self.negative_count,
            positive_volume_btc: self.positive_volume_btc,
            negative_volume_btc: self.negative_volume_btc,
        }
    }
}

#[derive(Debug, Default)]
struct VenueMarkoutAccumulator {
    buy: StatsAccumulator,
    sell: StatsAccumulator,
}

impl VenueMarkoutAccumulator {
    fn add(&mut self, sample: &MarkoutSample, markout_bps: f64) {
        match sample.direction {
            AggressorSide::Buy => self.buy.add(sample, markout_bps),
            AggressorSide::Sell => self.sell.add(sample, markout_bps),
        }
    }
}

struct HorizonAccumulator {
    total: VenueMarkoutAccumulator,
    venues: BTreeMap<String, VenueMarkoutAccumulator>,
}

impl HorizonAccumulator {
    fn new() -> Self {
        Self {
            total: VenueMarkoutAccumulator::default(),
            venues: Venue::ALL
                .into_iter()
                .map(|venue| {
                    (
                        venue.as_key().to_string(),
                        VenueMarkoutAccumulator::default(),
                    )
                })
                .collect(),
        }
    }

    fn add(&mut self, sample: &MarkoutSample, markout_bps: f64) {
        self.total.add(sample, markout_bps);
        let key = sample.venue.as_key();
        if let Some(venue) = self.venues.get_mut(key) {
            venue.add(sample, markout_bps);
        } else {
            // Bitfinex is supported but is intentionally outside Venue::ALL.
            // Allocate its key once, then use the same borrowed lookup above.
            #[cfg(test)]
            r17_state_tests::record_sample_key();
            let mut venue = VenueMarkoutAccumulator::default();
            venue.add(sample, markout_bps);
            self.venues.insert(key.to_string(), venue);
        }
    }

    fn finish(self, horizon_ms: MarkoutHorizonMs) -> MarkoutWindowSummary {
        MarkoutWindowSummary {
            horizon_ms,
            buy: self.total.buy.finish(),
            sell: self.total.sell.finish(),
            venue_breakdown: finish_venue_breakdown(self.venues),
        }
    }
}

fn finish_venue_breakdown(
    accumulators: BTreeMap<String, VenueMarkoutAccumulator>,
) -> BTreeMap<String, VenueMarkoutBreakdown> {
    let mut output = empty_venue_markout_breakdown();
    for (venue, accumulator) in accumulators {
        output.insert(
            venue,
            VenueMarkoutBreakdown {
                buy: accumulator.buy.finish(),
                sell: accumulator.sell.finish(),
            },
        );
    }
    output
}

#[cfg(test)]
mod r17_state_tests {
    use super::*;
    use std::cell::Cell;

    thread_local! { static COST: Cell<(usize, usize)> = const { Cell::new((0, 0)) }; }
    pub(super) fn record_visit() {
        COST.with(|c| {
            let (n, a) = c.get();
            c.set((n + 1, a));
        });
    }
    pub(super) fn record_sample_key() {
        COST.with(|c| {
            let (n, a) = c.get();
            c.set((n, a + 1));
        });
    }
    fn reset_cost() {
        COST.with(|c| c.set((0, 0)));
    }
    fn cost() -> (usize, usize) {
        COST.with(Cell::get)
    }

    // Frozen pre-R17 getter. It must not call the new aggregation path.
    fn legacy_state(
        engine: &MarkoutEngine,
        symbol: &str,
        now_ts: i64,
        has_price_index: bool,
    ) -> MarkoutState {
        let symbol = normalized_symbol(symbol);
        let mut summaries = BTreeMap::new();
        for horizon_ms in &engine.horizons_ms {
            summaries.insert(
                horizon_ms.to_string(),
                engine.summary_for_horizon(&symbol, *horizon_ms, now_ts),
            );
        }

        MarkoutState {
            symbol: symbol.clone(),
            updated_at: now_ts,
            horizons_ms: engine.horizons_ms.clone(),
            summaries,
            quality: MarkoutQuality {
                pending_samples: engine
                    .samples
                    .values()
                    .filter(|sample| {
                        sample.symbol == symbol
                            && engine.sample_is_current(sample, now_ts)
                            && sample.status == MarkoutSampleStatus::Pending
                    })
                    .count(),
                resolved_samples: engine
                    .samples
                    .values()
                    .filter(|sample| {
                        sample.symbol == symbol
                            && engine.sample_is_current(sample, now_ts)
                            && sample.status == MarkoutSampleStatus::Resolved
                    })
                    .count(),
                expired_samples: engine
                    .samples
                    .values()
                    .filter(|sample| {
                        sample.symbol == symbol
                            && engine.sample_is_current(sample, now_ts)
                            && sample.status == MarkoutSampleStatus::Expired
                    })
                    .count(),
                has_price_index,
            },
        }
    }

    fn sample(
        id: &str,
        venue: Venue,
        horizon: u64,
        direction: AggressorSide,
        size: f64,
        markout: Option<f64>,
    ) -> MarkoutSample {
        MarkoutSample {
            id: id.into(),
            venue,
            symbol: "BTC-PERP".into(),
            trade_ts: 99_500,
            horizon_ms: horizon,
            direction,
            trade_price: 100.0,
            size_btc: size,
            size_usd: size * 100.0,
            future_ts: Some(100_000),
            future_mid: None,
            markout_bps: markout,
            status: MarkoutSampleStatus::Resolved,
        }
    }

    fn fixture(horizons: Vec<u64>, count: usize, extra_venue: bool) -> MarkoutEngine {
        let mut e = MarkoutEngine::new(horizons, 1000, 5000);
        let venues = [Venue::Binance, Venue::Bybit, Venue::Okx, Venue::Bitfinex];
        for i in 0..count {
            let id = format!("sample-{i:05}");
            let mut v = sample(
                &id,
                venues[i % if extra_venue { 4 } else { 3 }],
                [1000, 5000, 15000, 0, u64::MAX, 444][i % 6],
                if i % 2 == 0 {
                    AggressorSide::Buy
                } else {
                    AggressorSide::Sell
                },
                [1.0, 3.0, 1e-12, 1e12][(i / 3) % 4],
                [
                    Some(100.0),
                    Some(-50.0),
                    Some(0.0),
                    Some(-0.0),
                    None,
                    Some(f64::NAN),
                    Some(f64::INFINITY),
                    Some(f64::NEG_INFINITY),
                ][(i / 11) % 8],
            );
            v.symbol = ["BTC-PERP", "ETH-PERP", " btc-perp ", "", "BTC-PERP"][i % 5].into();
            v.trade_ts = [98_999, 99_000, 99_500, 100_000, 100_001][(i / 5) % 5];
            v.status = [
                MarkoutSampleStatus::Pending,
                MarkoutSampleStatus::Resolved,
                MarkoutSampleStatus::Expired,
            ][(i / 25) % 3];
            v.future_ts = [
                None,
                Some(v.trade_ts.saturating_sub(1)),
                Some(v.trade_ts),
                Some(100_000),
                Some(100_001),
            ][(i / 7) % 5];
            e.samples.insert(id, v);
        }
        e
    }

    fn assert_stats(actual: &DirectionalMarkoutStats, expected: &DirectionalMarkoutStats) {
        assert_eq!(
            serde_json::to_value(actual).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
        for (a, b) in [
            (Some(actual.volume_btc), Some(expected.volume_btc)),
            (Some(actual.volume_usd), Some(expected.volume_usd)),
            (actual.avg_markout_bps, expected.avg_markout_bps),
            (
                actual.volume_weighted_markout_bps,
                expected.volume_weighted_markout_bps,
            ),
            (
                Some(actual.positive_volume_btc),
                Some(expected.positive_volume_btc),
            ),
            (
                Some(actual.negative_volume_btc),
                Some(expected.negative_volume_btc),
            ),
        ] {
            assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits));
        }
    }

    fn assert_state(actual: &MarkoutState, expected: &MarkoutState) {
        assert_eq!(
            serde_json::to_value(actual).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
        for (key, a) in &actual.summaries {
            let b = &expected.summaries[key];
            assert_stats(&a.buy, &b.buy);
            assert_stats(&a.sell, &b.sell);
            assert_eq!(
                a.venue_breakdown.keys().collect::<Vec<_>>(),
                b.venue_breakdown.keys().collect::<Vec<_>>()
            );
            for (venue, v) in &a.venue_breakdown {
                let w = &b.venue_breakdown[venue];
                assert_stats(&v.buy, &w.buy);
                assert_stats(&v.sell, &w.sell);
            }
        }
    }

    #[test]
    fn r17_actual_getter_visits_each_sample_once() {
        let e = fixture(vec![1000, 5000, 15000], 1024, false);
        reset_cost();
        let _ = e.get_state_for_symbol("BTC-PERP", 100_000, true);
        assert_eq!(
            cost().0,
            e.sample_count(),
            "actual getter must make one sample traversal"
        );
    }

    #[test]
    fn r17_known_venues_do_not_allocate_sample_keys() {
        let mut e = MarkoutEngine::new(vec![1000, 5000, 15000], 1000, 5000);
        for i in 0..300 {
            let id = format!("k{i:04}");
            e.samples.insert(
                id.clone(),
                sample(
                    &id,
                    Venue::ALL[i % 3],
                    [1000, 5000, 15000][i % 3],
                    AggressorSide::Buy,
                    1.0,
                    Some(5.0),
                ),
            );
        }
        reset_cost();
        let _ = e.get_state_for_symbol("BTC-PERP", 100_000, true);
        assert_eq!(
            cost().1,
            0,
            "known venue lookup must not create a String per sample"
        );
    }

    #[test]
    fn r17_mixed_matrix_matches_frozen_getter_including_float_bits() {
        for horizons in [
            vec![],
            vec![15000, 1000, 5000],
            vec![1000, 1000, 5000],
            vec![0, u64::MAX, 444, 0],
            vec![444],
        ] {
            let e = fixture(horizons, 240, true);
            assert!(
                e.get_state_for_symbol("BTC-PERP", 100_000, true)
                    .quality
                    .resolved_samples
                    > 0
            );
            for now in [98_999, 99_000, 99_500, 100_000, 100_001, 101_000, 101_001] {
                for symbol in ["BTC-PERP", " btc-perp ", "ETH-PERP", "BTC", "UNKNOWN", ""] {
                    for has_index in [true, false] {
                        assert_state(
                            &e.get_state_for_symbol(symbol, now, has_index),
                            &legacy_state(&e, symbol, now, has_index),
                        );
                    }
                }
            }
        }
        let mut empty = fixture(vec![1000], 0, false);
        empty.horizons_ms.clear();
        assert_state(
            &empty.get_state(100_000, false),
            &legacy_state(&empty, "BTC-PERP", 100_000, false),
        );
    }

    #[test]
    fn r17_bitfinex_fallback_is_retained_and_reused_per_horizon() {
        let mut e = MarkoutEngine::new(vec![1000, 5000, 1000], 1000, 5000);
        for i in 0..80 {
            let id = format!("x{i:04}");
            e.samples.insert(
                id.clone(),
                sample(
                    &id,
                    Venue::Bitfinex,
                    if i % 3 == 0 { 5000 } else { 1000 },
                    if i % 2 == 0 {
                        AggressorSide::Buy
                    } else {
                        AggressorSide::Sell
                    },
                    1.0,
                    Some(10.0),
                ),
            );
        }
        reset_cost();
        let actual = e.get_state(100_000, true);
        let hot_allocations = cost().1;
        assert_state(&actual, &legacy_state(&e, "BTC-PERP", 100_000, true));
        assert!(
            actual.summaries["1000"].venue_breakdown["bitfinex"]
                .buy
                .count
                > 1
        );
        assert!(
            actual.summaries["1000"].venue_breakdown["bitfinex"]
                .sell
                .count
                > 1
        );
        assert_eq!(
            hot_allocations, 2,
            "fallback allocates once per unique horizon, not per sample"
        );
    }

    #[test]
    fn r17_manual_weighted_statistics_and_quality_keep_distinct_admission() {
        let mut e = MarkoutEngine::new(vec![1000], 1000, 5000);
        for v in [
            sample(
                "a",
                Venue::Binance,
                1000,
                AggressorSide::Buy,
                1.0,
                Some(100.0),
            ),
            sample(
                "b",
                Venue::Binance,
                1000,
                AggressorSide::Buy,
                3.0,
                Some(-50.0),
            ),
            sample("c", Venue::Binance, 444, AggressorSide::Buy, 2.0, None),
        ] {
            e.samples.insert(v.id.clone(), v);
        }
        let mut pending = sample("p", Venue::Bybit, 999, AggressorSide::Sell, 1.0, None);
        pending.status = MarkoutSampleStatus::Pending;
        pending.future_ts = None;
        e.samples.insert(pending.id.clone(), pending);
        let s = e.get_state(100_000, false);
        let b = &s.summaries["1000"].buy;
        assert_eq!(b.count, 2);
        assert_eq!(b.volume_btc, 4.0);
        assert_eq!(b.volume_usd, 400.0);
        assert_eq!(b.avg_markout_bps, Some(25.0));
        assert_eq!(b.volume_weighted_markout_bps, Some(-12.5));
        assert_eq!((b.positive_count, b.negative_count), (1, 1));
        assert_eq!((b.positive_volume_btc, b.negative_volume_btc), (1.0, 3.0));
        assert_eq!(s.quality.resolved_samples, 3);
        assert_eq!(s.quality.pending_samples, 1);
        assert!(!s.quality.has_price_index);
        assert_eq!(s.horizons_ms, vec![1000]);
        assert!(!s.summaries.contains_key("444"));
    }

    #[test]
    fn r17_finite_cancellation_and_nonfinite_results_have_explicit_current_btc_coverage() {
        let mut e = MarkoutEngine::new(vec![1000], 1000, 5000);
        // Insert out of order: iteration must remain a,b,c. Grouping by venue
        // first would produce 1 instead of the original total of 0.
        for v in [
            sample(
                "c",
                Venue::Binance,
                1000,
                AggressorSide::Buy,
                1.0,
                Some(-1e16),
            ),
            sample("b", Venue::Bybit, 1000, AggressorSide::Buy, 1.0, Some(1.0)),
            sample(
                "a",
                Venue::Binance,
                1000,
                AggressorSide::Buy,
                1.0,
                Some(1e16),
            ),
        ] {
            e.samples.insert(v.id.clone(), v);
        }
        let actual = e.get_state(100_000, true);
        assert_state(&actual, &legacy_state(&e, "BTC-PERP", 100_000, true));
        let b = &actual.summaries["1000"].buy;
        assert_eq!(b.count, 3);
        assert_eq!(b.volume_btc, 3.0);
        assert_eq!(b.avg_markout_bps.map(f64::to_bits), Some(0.0_f64.to_bits()));
        assert_eq!(
            b.volume_weighted_markout_bps.map(f64::to_bits),
            Some(0.0_f64.to_bits())
        );
        assert_eq!((b.positive_count, b.negative_count), (2, 1));
        assert_eq!(
            actual.summaries["1000"].venue_breakdown["bybit"]
                .buy
                .avg_markout_bps,
            Some(1.0)
        );

        let mut nonfinite = MarkoutEngine::new(vec![0, 1000, 5000, 15000, 444], 1000, 5000);
        for v in [
            sample(
                "nan",
                Venue::Binance,
                1000,
                AggressorSide::Buy,
                1.0,
                Some(f64::NAN),
            ),
            sample(
                "inf",
                Venue::Bybit,
                5000,
                AggressorSide::Sell,
                2.0,
                Some(f64::INFINITY),
            ),
            sample(
                "neg-inf",
                Venue::Bitfinex,
                15000,
                AggressorSide::Buy,
                3.0,
                Some(f64::NEG_INFINITY),
            ),
            sample("none", Venue::Okx, 0, AggressorSide::Buy, 4.0, None),
            sample(
                "huge-a",
                Venue::Binance,
                444,
                AggressorSide::Buy,
                f64::MAX,
                Some(10.0),
            ),
            sample(
                "huge-b",
                Venue::Bybit,
                444,
                AggressorSide::Buy,
                f64::MAX,
                Some(10.0),
            ),
        ] {
            nonfinite.samples.insert(v.id.clone(), v);
        }
        let actual = nonfinite.get_state(100_000, false);
        assert_state(
            &actual,
            &legacy_state(&nonfinite, "BTC-PERP", 100_000, false),
        );
        assert_eq!(actual.quality.resolved_samples, 6);
        assert!(actual.summaries["1000"]
            .buy
            .avg_markout_bps
            .unwrap()
            .is_nan());
        assert_eq!(
            actual.summaries["5000"].sell.avg_markout_bps,
            Some(f64::INFINITY)
        );
        assert_eq!(
            actual.summaries["15000"].buy.avg_markout_bps,
            Some(f64::NEG_INFINITY)
        );
        assert_eq!(actual.summaries["0"].buy.count, 0);
        assert_eq!(actual.summaries["444"].buy.volume_btc, f64::INFINITY);
    }
}
