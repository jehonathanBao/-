//! Bounded in-memory market state. No network, disk, notification or execution
//! capability lives here. Effects are consumed by the runtime's single writer.
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{
    collector::{aggregate_five_minutes, now_ms, valid_symbol, MarketMessage, SymbolMeta, Trade},
    engine::{evaluate, meets_display_amount, merge_event},
    types::{Bar, Context, Event, POLICY_VERSION},
};

const MAX_SYMBOLS: usize = 1_200;
const FIFTEEN_CAP: usize = 481;
const MINUTE_CAP: usize = 1_441;
const FIVE_CAP: usize = 289;
const OI_CAP: usize = 1_000;
const RECENT_IDS_CAP: usize = 128;
const QUIET_MS: i64 = 180_000;
const FUTURE_TOLERANCE_MS: i64 = 2_000;
const TICKER_MAX_AGE_MS: i64 = 900_000;
const CLOSE_LATENESS_MS: i64 = 2_000;

#[derive(Default)]
pub struct Effects {
    pub bars: Vec<Bar>,
    pub events: Vec<Event>,
}

#[derive(Clone, Copy)]
struct OiPoint {
    ts: i64,
    amount: f64,
    historical: bool,
}

#[derive(Clone, Copy)]
struct Funding {
    rate: f64,
    interval: Option<f64>,
    ts: i64,
}

struct Partial {
    bar: Bar,
    fully_observed: bool,
}

struct SymbolState {
    meta: SymbolMeta,
    fifteen: Vec<Bar>,
    minutes: Vec<Bar>,
    five: Vec<Bar>,
    oi: Vec<OiPoint>,
    ticker: Option<(f64, i64)>,
    funding: Option<Funding>,
    partial: Option<Partial>,
    sealed_fifteen_until: Option<i64>,
    last_trade: Option<(u64, i64)>,
    recent_ids: VecDeque<u64>,
    observed_since: Option<i64>,
    trade_observed_since: Option<i64>,
    gap_seen: bool,
    bootstrap_done: bool,
    startup_allowed: bool,
    active: Option<Event>,
}

impl SymbolState {
    fn new(meta: SymbolMeta) -> Self {
        Self {
            meta,
            fifteen: Vec::new(),
            minutes: Vec::new(),
            five: Vec::new(),
            oi: Vec::new(),
            ticker: None,
            funding: None,
            partial: None,
            sealed_fifteen_until: None,
            last_trade: None,
            recent_ids: VecDeque::new(),
            observed_since: None,
            trade_observed_since: None,
            gap_seen: false,
            bootstrap_done: false,
            startup_allowed: false,
            active: None,
        }
    }

    fn reset_after_gap(&mut self) {
        self.partial = None;
        self.observed_since = None;
        self.trade_observed_since = None;
        self.gap_seen = true;
        self.startup_allowed = false;
        // Preserve the last ID and recent IDs so a reconnect replay cannot
        // masquerade as newly observed trades or be counted twice.
    }

    fn history(&self, period: u32) -> &[Bar] {
        match period {
            15 => &self.fifteen,
            60 => &self.minutes,
            300 => &self.five,
            _ => &[],
        }
    }

    fn insert_bar(&mut self, bar: Bar) -> bool {
        let (cache, cap) = match bar.period_sec {
            15 => (&mut self.fifteen, FIFTEEN_CAP),
            60 => (&mut self.minutes, MINUTE_CAP),
            300 => (&mut self.five, FIVE_CAP),
            _ => return false,
        };
        match cache.binary_search_by_key(&bar.open_time_ms, |value| value.open_time_ms) {
            Ok(index) => {
                if historical_gap_repair(&cache[index], &bar) {
                    cache[index] = bar;
                    true
                } else {
                    false // Valid closed buckets remain immutable and idempotent.
                }
            }
            Err(index) => {
                if cache.len() == cap && index == 0 {
                    return false;
                }
                cache.insert(index, bar);
                if cache.len() > cap {
                    cache.remove(0);
                }
                true
            }
        }
    }

    fn insert_oi(&mut self, point: OiPoint) {
        match self.oi.binary_search_by_key(&point.ts, |value| value.ts) {
            Ok(index) => {
                // Keep an already observed amount. Identical history/live
                // endpoints can become live, but conflicting ones are unusable.
                if self.oi[index].amount == point.amount {
                    self.oi[index].historical &= point.historical;
                }
            }
            Err(index) => {
                if self.oi.len() == OI_CAP && index == 0 {
                    return;
                }
                self.oi.insert(index, point);
                if self.oi.len() > OI_CAP {
                    self.oi.remove(0);
                }
            }
        }
    }

    fn reference_volume(&self, end: i64) -> Option<f64> {
        self.active
            .as_ref()
            .filter(|event| !event.closed && end.saturating_sub(event.updated_at_ms) < QUIET_MS)
            .map(|event| event.detection.reference_volume_24h)
            .or_else(|| {
                self.ticker
                    .filter(|(_, ts)| *ts <= end && end - ts <= TICKER_MAX_AGE_MS)
                    .map(|(amount, _)| amount)
            })
    }

    fn context(&self, bar: &Bar) -> Option<Context> {
        let end = bar.end_ms();
        let reference = self.reference_volume(end)?;
        if !meets_display_amount(bar.quote_volume, bar.period_sec, reference) {
            return None;
        }
        let mut context = Context {
            quote_volume_24h: reference,
            startup_baseline: self.bootstrap_done && self.startup_allowed && !self.gap_seen,
            observed_since_ms: self.observed_since,
            ..Context::default()
        };
        if let Some(funding) = self.funding.filter(|value| value.ts <= end) {
            context.funding_rate = Some(funding.rate);
            context.funding_interval_hours = funding.interval;
            context.funding_updated_at_ms = Some(funding.ts);
        }
        // Allow polling jitter around five minutes but report the measured
        // seconds. Never interpolate a slow poll or compare USD OI.
        let pair = self
            .oi
            .iter()
            .rev()
            .filter(|point| !point.historical && point.ts <= end && end - point.ts <= 60_000)
            .find_map(|last| {
                self.oi
                    .iter()
                    .filter(|first| (285_000..=315_000).contains(&(last.ts - first.ts)))
                    .min_by_key(|first| (last.ts - first.ts - 300_000).abs())
                    .map(|first| (*first, *last))
            });
        if let Some((first, last)) = pair {
            let change = (last.amount / first.amount - 1.0) * 100.0;
            if change.is_finite() {
                context.oi_change_pct_5m = Some(change);
                context.oi_span_sec = Some(((last.ts - first.ts + 500) / 1_000) as u32);
                context.oi_updated_at_ms = Some(last.ts);
            }
            // Independent, nonoverlapping prior windows only. Past live
            // observations may replenish the baseline after backfill ages out.
            let mut changes = Vec::new();
            let mut prior: Option<OiPoint> = None;
            for point in self.oi.iter().filter(|point| point.ts <= first.ts) {
                match prior {
                    None => prior = Some(*point),
                    Some(start) if point.ts - start.ts >= 285_000 => {
                        if point.ts - start.ts <= 315_000 {
                            let change = ((point.amount / start.amount - 1.0) * 100.0).abs();
                            if change.is_finite() {
                                changes.push(change);
                            }
                        }
                        prior = Some(*point);
                    }
                    _ => {}
                }
            }
            if changes.len() >= 48 {
                changes.sort_unstable_by(f64::total_cmp);
                let middle = changes.len() / 2;
                context.oi_abs_median_pct_5m = Some(if changes.len().is_multiple_of(2) {
                    changes[middle - 1] / 2.0 + changes[middle] / 2.0
                } else {
                    changes[middle]
                });
            }
        }
        Some(context)
    }

    fn close_if_quiet(&mut self, timestamp: i64, effects: &mut Effects) {
        if let Some(event) = self.active.as_mut().filter(|event| {
            !event.closed && timestamp.saturating_sub(event.updated_at_ms) >= QUIET_MS
        }) {
            event.closed = true;
            effects.events.push(event.clone());
        }
    }

    fn accept_bar(&mut self, bar: Bar, boot_ms: i64, market: Option<f64>, effects: &mut Effects) {
        if let Ok(index) = self
            .history(bar.period_sec)
            .binary_search_by_key(&bar.open_time_ms, |value| value.open_time_ms)
        {
            if !historical_gap_repair(&self.history(bar.period_sec)[index], &bar) {
                return;
            }
        }
        if !bar.historical && !bar.gap && bar.end_ms() > boot_ms {
            self.close_if_quiet(bar.end_ms(), effects);
            if let Some(mut context) = self.context(&bar) {
                context.market_return_pct = market;
                if let Some(mut detection) = evaluate(&bar, self.history(bar.period_sec), &context)
                {
                    if market.is_none() {
                        detection.missing.push(
                            "同周期同成交额组已收盘样本不足 20 币，市场共振背景不可用".into(),
                        );
                    }
                    let previous = self.active.as_ref();
                    let event = merge_event(previous, detection);
                    let changed = previous.is_none_or(|old| {
                        old.id != event.id
                            || old.updated_at_ms != event.updated_at_ms
                            || old.detection.grade != event.detection.grade
                    });
                    if changed {
                        if let Some(old) = previous.filter(|old| old.id != event.id && !old.closed)
                        {
                            let mut closed = old.clone();
                            closed.closed = true;
                            effects.events.push(closed);
                        }
                        effects.events.push(event.clone());
                        self.active = Some(event);
                    }
                }
            }
        }
        if self.insert_bar(bar.clone()) {
            effects.bars.push(bar);
        }
    }

    fn minute_ready(&self) -> bool {
        if self.minutes.len() < 60 {
            return false;
        }
        let last = &self.minutes[self.minutes.len() - 60..];
        last.iter().enumerate().all(|(index, bar)| {
            bar.complete
                && !bar.gap
                && bar.valid()
                && bar.open_time_ms == last[0].open_time_ms + index as i64 * 60_000
        }) && last.iter().filter(|bar| bar.quote_volume > 0.0).count() > 30
    }
}

pub struct Core {
    boot_ms: i64,
    max_symbols: usize,
    symbols: BTreeMap<String, SymbolState>,
    restored: BTreeMap<String, Event>,
    pending_closed: VecDeque<Event>,
    last_data: Option<i64>,
    clock_ms: i64,
}

impl Core {
    /// Called once per second. Work and outputs are bounded by MAX_SYMBOLS;
    /// there is no synthetic zero-volume bar for a symbol with no trades.
    pub fn tick(&mut self, now: i64) -> Effects {
        let mut effects = Effects::default();
        let wall = now_ms();
        if now < self.clock_ms || now > wall + FUTURE_TOLERANCE_MS {
            return effects;
        }
        self.clock_ms = now;
        let symbols = self.symbols.keys().cloned().collect::<Vec<_>>();
        for symbol in symbols {
            let market = self
                .symbols
                .get(&symbol)
                .and_then(|state| state.partial.as_ref())
                .filter(|partial| {
                    partial.fully_observed && partial.bar.end_ms() <= now - CLOSE_LATENESS_MS
                })
                .and_then(|partial| {
                    self.market_return(&symbol, 15, partial.bar.end_ms(), partial.bar.quote_volume)
                });
            let state = self.symbols.get_mut(&symbol).expect("snapshot symbol");
            if state
                .partial
                .as_ref()
                .is_some_and(|partial| partial.bar.end_ms() <= now - CLOSE_LATENESS_MS)
            {
                let partial = state.partial.take().expect("checked partial");
                state.sealed_fifteen_until = Some(partial.bar.end_ms());
                if partial.fully_observed {
                    let mut bar = partial.bar;
                    bar.complete = true;
                    if valid_complete_bar(&bar, wall) {
                        state.accept_bar(bar, self.boot_ms, market, &mut effects);
                    }
                }
            }
            state.close_if_quiet(now, &mut effects);
        }
        for _ in 0..2 {
            if let Some(event) = self.pending_closed.pop_front() {
                effects.events.push(event);
            }
        }
        debug_assert!(
            effects.bars.len() <= MAX_SYMBOLS && effects.events.len() <= 3 * MAX_SYMBOLS + 2
        );
        effects
    }
    pub fn new(boot_ms: i64, max_symbols: usize) -> Self {
        Self {
            boot_ms: boot_ms.max(0),
            max_symbols: max_symbols.min(MAX_SYMBOLS),
            symbols: BTreeMap::new(),
            restored: BTreeMap::new(),
            pending_closed: VecDeque::new(),
            last_data: None,
            clock_ms: boot_ms.max(0),
        }
    }

    fn record_live_data(&mut self, timestamp: i64) {
        self.last_data = Some(self.last_data.unwrap_or(timestamp).max(timestamp));
        self.clock_ms = self.clock_ms.max(timestamp);
    }

    pub fn ingest(&mut self, message: MarketMessage) -> Effects {
        let mut effects = Effects::default();
        let wall_ms = now_ms();
        match message {
            MarketMessage::Universe(metas) => self.set_universe(metas),
            MarketMessage::Ticker { symbol, volume } => {
                if volume.is_finite() && volume >= 0.0 {
                    if let Some(state) = self.symbols.get_mut(&symbol) {
                        state.ticker = Some((volume, self.clock_ms));
                    }
                }
            }
            MarketMessage::Funding {
                symbol,
                rate,
                interval,
                ts,
            } => {
                if ts >= 0 && ts <= wall_ms + FUTURE_TOLERANCE_MS && rate.is_finite() {
                    if let Some(state) = self.symbols.get_mut(&symbol) {
                        if state.funding.is_none_or(|previous| previous.ts <= ts) {
                            state.funding = Some(Funding { rate, interval, ts });
                        }
                    }
                }
            }
            MarketMessage::Oi { symbol, amount, ts } => {
                if valid_oi(amount, ts, wall_ms) {
                    if let Some(state) = self.symbols.get_mut(&symbol) {
                        state.insert_oi(OiPoint {
                            amount,
                            ts,
                            historical: false,
                        });
                    }
                }
            }
            MarketMessage::OiHistory { symbol, values } => {
                if let Some(state) = self.symbols.get_mut(&symbol) {
                    for (ts, amount) in values {
                        if valid_oi(amount, ts, wall_ms) {
                            state.insert_oi(OiPoint {
                                amount,
                                ts,
                                historical: true,
                            });
                        }
                    }
                }
            }
            MarketMessage::BootstrapDone(symbol) => {
                if let Some(state) = self.symbols.get_mut(&symbol) {
                    if !state.bootstrap_done {
                        let new_listing = state.meta.onboard_ms > 0
                            && self.boot_ms >= state.meta.onboard_ms
                            && self.boot_ms - state.meta.onboard_ms <= 4 * 3_600_000;
                        let no_backfill = state.minutes.iter().all(|bar| !bar.historical);
                        state.startup_allowed = !state.gap_seen && (new_listing || no_backfill);
                        state.bootstrap_done = true;
                    }
                }
            }
            MarketMessage::Gap(symbols) => {
                for symbol in symbols.into_iter().take(MAX_SYMBOLS) {
                    if let Some(state) = self.symbols.get_mut(&symbol) {
                        state.reset_after_gap();
                    }
                }
            }
            MarketMessage::Trade(trade) => self.accept_trade(trade, wall_ms, &mut effects),
            MarketMessage::Bar(mut bar) => {
                if bar.period_sec == 60
                    && valid_complete_bar(&bar, wall_ms)
                    && self.symbols.contains_key(&bar.symbol)
                {
                    if !bar.historical && bar.open_time_ms < self.boot_ms {
                        bar.historical = true;
                    }
                    let live_end = (!bar.historical).then(|| bar.end_ms());
                    let bucket = bar.open_time_ms.div_euclid(300_000) * 300_000;
                    let market = (!bar.historical)
                        .then(|| {
                            self.market_return(&bar.symbol, 60, bar.end_ms(), bar.quote_volume)
                        })
                        .flatten();
                    let previous_minutes = self
                        .symbols
                        .get(&bar.symbol)
                        .expect("known symbol")
                        .minutes
                        .as_slice();
                    let previous_start =
                        previous_minutes.partition_point(|minute| minute.open_time_ms < bucket);
                    let five_amount = previous_minutes
                        .get(previous_start..previous_start + 4)
                        .filter(|minutes| {
                            minutes.iter().enumerate().all(|(index, minute)| {
                                minute.open_time_ms == bucket + index as i64 * 60_000
                            })
                        })
                        .map(|minutes| {
                            minutes
                                .iter()
                                .map(|minute| minute.quote_volume)
                                .sum::<f64>()
                                + bar.quote_volume
                        });
                    let five_market = (!bar.historical && bar.end_ms() == bucket + 300_000)
                        .then(|| {
                            five_amount.and_then(|amount| {
                                self.market_return(&bar.symbol, 300, bucket + 300_000, amount)
                            })
                        })
                        .flatten();
                    let state = self.symbols.get_mut(&bar.symbol).expect("known symbol");
                    if !bar.historical {
                        // This is the exchange's complete native minute, with
                        // its own OHLCV/taker totals. An aggTrade interruption
                        // invalidates local 15s aggregation, not this snapshot.
                        state.observed_since.get_or_insert(bar.open_time_ms);
                    }
                    state.accept_bar(bar, self.boot_ms, market, &mut effects);
                    let start = state
                        .minutes
                        .partition_point(|value| value.open_time_ms < bucket);
                    if let Some(minutes) = state.minutes.get(start..start + 5) {
                        if let Some(five) = aggregate_five_minutes(minutes)
                            .filter(|value| value.open_time_ms == bucket)
                        {
                            state.accept_bar(five, self.boot_ms, five_market, &mut effects);
                        }
                    }
                    if let Some(end) = live_end {
                        self.record_live_data(end);
                    }
                }
            }
        }
        for _ in 0..2 {
            if let Some(event) = self.pending_closed.pop_front() {
                effects.events.push(event);
            }
        }
        debug_assert!(effects.bars.len() <= 2 && effects.events.len() <= 8);
        effects
    }

    fn accept_trade(&mut self, trade: Trade, wall_ms: i64, effects: &mut Effects) {
        let market = self
            .symbols
            .get(&trade.symbol)
            .and_then(|state| state.partial.as_ref())
            .filter(|partial| {
                partial.fully_observed
                    && trade.ts.div_euclid(15_000) * 15_000 > partial.bar.open_time_ms
            })
            .and_then(|partial| {
                self.market_return(
                    &trade.symbol,
                    15,
                    partial.bar.end_ms(),
                    partial.bar.quote_volume,
                )
            });
        let Some(state) = self.symbols.get_mut(&trade.symbol) else {
            return;
        };
        if !trade.price.is_finite()
            || trade.price <= 0.0
            || !trade.quote.is_finite()
            || trade.quote <= 0.0
            || trade.ts < self.boot_ms
            || trade.ts > wall_ms + FUTURE_TOLERANCE_MS
        {
            state.reset_after_gap();
            return;
        }
        if state.recent_ids.contains(&trade.id) {
            return;
        }
        if state.sealed_fifteen_until.is_some_and(|end| trade.ts < end) {
            state.reset_after_gap();
            return;
        }
        if let Some((last_id, last_ts)) = state.last_trade {
            if trade.id <= last_id || trade.ts < last_ts {
                state.reset_after_gap();
                return;
            }
            if last_id.checked_add(1) != Some(trade.id) {
                state.reset_after_gap();
            }
        }
        state.observed_since.get_or_insert(trade.ts);
        let since = *state.trade_observed_since.get_or_insert(trade.ts);
        let open = trade.ts.div_euclid(15_000) * 15_000;
        if let Some(partial) = state.partial.take() {
            if partial.bar.open_time_ms == open {
                let mut partial = partial;
                partial.bar.high = partial.bar.high.max(trade.price);
                partial.bar.low = partial.bar.low.min(trade.price);
                partial.bar.close = trade.price;
                partial.bar.quote_volume += trade.quote;
                if trade.buy {
                    partial.bar.taker_buy_quote += trade.quote;
                }
                partial.bar.trades = partial.bar.trades.saturating_add(1);
                state.partial = Some(partial);
            } else if partial.bar.open_time_ms < open && partial.fully_observed {
                let mut closed = partial.bar;
                closed.complete = true;
                state.sealed_fifteen_until = Some(closed.end_ms());
                if valid_complete_bar(&closed, wall_ms) {
                    state.accept_bar(closed, self.boot_ms, market, effects);
                }
            }
        }
        if state.partial.is_none() {
            state.partial = Some(Partial {
                bar: Bar {
                    symbol: trade.symbol.clone(),
                    open_time_ms: open,
                    period_sec: 15,
                    open: trade.price,
                    high: trade.price,
                    low: trade.price,
                    close: trade.price,
                    quote_volume: trade.quote,
                    taker_buy_quote: if trade.buy { trade.quote } else { 0.0 },
                    trades: 1,
                    complete: false,
                    historical: false,
                    gap: false,
                },
                // The first observed trade starts coverage; it cannot prove
                // completeness of the bucket in which observation started.
                fully_observed: open > since,
            });
        }
        state.last_trade = Some((trade.id, trade.ts));
        state.recent_ids.push_back(trade.id);
        if state.recent_ids.len() > RECENT_IDS_CAP {
            state.recent_ids.pop_front();
        }
        state.close_if_quiet(trade.ts, effects);
        self.record_live_data(trade.ts);
    }

    fn set_universe(&mut self, metas: Vec<SymbolMeta>) {
        let mut keep = BTreeSet::new();
        for meta in metas.into_iter().filter(|meta| {
            valid_symbol(&meta.symbol) && !matches!(meta.symbol.as_str(), "BTCUSDT" | "ETHUSDT")
        }) {
            if keep.len() == self.max_symbols {
                break;
            }
            if !keep.insert(meta.symbol.clone()) {
                continue;
            }
            if let Some(state) = self.symbols.get_mut(&meta.symbol) {
                state.meta = meta;
            } else {
                let mut state = SymbolState::new(meta.clone());
                state.active = self.restored.remove(&meta.symbol);
                self.symbols.insert(meta.symbol.clone(), state);
            }
        }
        let removed = self
            .symbols
            .keys()
            .filter(|symbol| !keep.contains(*symbol))
            .cloned()
            .collect::<Vec<_>>();
        for symbol in removed {
            if let Some(mut event) = self
                .symbols
                .remove(&symbol)
                .and_then(|state| state.active)
                .filter(|event| !event.closed)
            {
                event.closed = true;
                if self.pending_closed.len() < MAX_SYMBOLS {
                    self.pending_closed.push_back(event);
                }
            }
        }
        self.restored.retain(|symbol, _| keep.contains(symbol));
    }

    fn market_return(&self, symbol: &str, period: u32, end: i64, amount: f64) -> Option<f64> {
        let target = self.symbols.get(symbol)?;
        let reference = target.reference_volume(end)?;
        if !meets_display_amount(amount, period, reference) {
            return None;
        }
        let group = liquidity_group(reference);
        let open = end - i64::from(period) * 1_000;
        let mut returns = self
            .symbols
            .iter()
            .filter(|(peer, _)| peer.as_str() != symbol)
            .filter_map(|(_, state)| {
                let (volume, timestamp) = state.ticker?;
                if timestamp > end
                    || end - timestamp > TICKER_MAX_AGE_MS
                    || liquidity_group(volume) != group
                {
                    return None;
                }
                let history = state.history(period);
                let bar = &history[history
                    .binary_search_by_key(&open, |bar| bar.open_time_ms)
                    .ok()?];
                if !bar.complete || bar.gap || !bar.valid() {
                    return None;
                }
                let change = (bar.close / bar.open - 1.0) * 100.0;
                change.is_finite().then_some(change)
            })
            .collect::<Vec<_>>();
        if returns.len() < 20 {
            return None;
        }
        returns.sort_unstable_by(f64::total_cmp);
        let middle = returns.len() / 2;
        Some(if returns.len().is_multiple_of(2) {
            returns[middle - 1] / 2.0 + returns[middle] / 2.0
        } else {
            returns[middle]
        })
    }

    pub fn universe_count(&self) -> usize {
        self.symbols.len()
    }
    pub fn baseline_ready_symbols(&self) -> usize {
        self.symbols
            .values()
            .filter(|state| state.minute_ready())
            .count()
    }
    pub fn last_data_at_ms(&self) -> Option<i64> {
        self.last_data
    }

    pub fn hot_symbols(&self, limit: usize) -> Vec<String> {
        let mut events = self
            .symbols
            .values()
            .filter_map(|state| state.active.as_ref())
            .filter(|event| {
                !event.closed && self.clock_ms.saturating_sub(event.updated_at_ms) < QUIET_MS
            })
            .collect::<Vec<_>>();
        events.sort_by(|a, b| {
            b.detection
                .grade
                .cmp(&a.detection.grade)
                .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
                .then_with(|| a.detection.symbol.cmp(&b.detection.symbol))
        });
        events
            .into_iter()
            .take(limit.min(30))
            .map(|event| event.detection.symbol.clone())
            .collect()
    }

    pub fn restore_events(&mut self, events: Vec<Event>) {
        for mut event in events {
            if !valid_symbol(&event.detection.symbol)
                || matches!(event.detection.symbol.as_str(), "BTCUSDT" | "ETHUSDT")
                || event.policy_version != POLICY_VERSION
                || event.updated_at_ms < 0
                || event.updated_at_ms > self.clock_ms + FUTURE_TOLERANCE_MS
            {
                continue;
            }
            if !event.closed && self.clock_ms.saturating_sub(event.updated_at_ms) >= QUIET_MS {
                event.closed = true;
                if self.pending_closed.len() < MAX_SYMBOLS {
                    self.pending_closed.push_back(event.clone());
                }
            }
            if event.closed {
                continue;
            }
            if let Some(state) = self.symbols.get_mut(&event.detection.symbol) {
                if state
                    .active
                    .as_ref()
                    .is_none_or(|previous| previous.updated_at_ms <= event.updated_at_ms)
                {
                    state.active = Some(event);
                }
            } else if self.restored.len() < self.max_symbols
                || self.restored.contains_key(&event.detection.symbol)
            {
                let key = event.detection.symbol.clone();
                if self
                    .restored
                    .get(&key)
                    .is_none_or(|previous| previous.updated_at_ms <= event.updated_at_ms)
                {
                    self.restored.insert(key, event);
                }
            }
        }
    }

    pub fn shed_optional(&mut self) {
        for state in self.symbols.values_mut() {
            state.fifteen = Vec::new();
            state.partial = None;
            // A restart boundary for optional 15-second aggregation only. It
            // cannot turn a fully warmed symbol back into the startup path.
            state.observed_since = None;
            state.trade_observed_since = None;
            state.startup_allowed = false;
            state.gap_seen = true;
        }
    }
}

fn valid_complete_bar(bar: &Bar, wall_ms: i64) -> bool {
    bar.valid()
        && bar.complete
        && bar.open_time_ms % (i64::from(bar.period_sec) * 1_000) == 0
        && bar
            .open_time_ms
            .checked_add(i64::from(bar.period_sec) * 1_000)
            .is_some_and(|end| end <= wall_ms + FUTURE_TOLERANCE_MS)
}

fn historical_gap_repair(existing: &Bar, incoming: &Bar) -> bool {
    existing.gap && incoming.historical && incoming.complete && !incoming.gap && incoming.valid()
}

fn valid_oi(amount: f64, ts: i64, wall_ms: i64) -> bool {
    amount.is_finite() && amount > 0.0 && ts >= 0 && ts <= wall_ms + FUTURE_TOLERANCE_MS
}

fn liquidity_group(volume: f64) -> u8 {
    if volume >= 100_000_000.0 {
        4
    } else if volume >= 20_000_000.0 {
        3
    } else if volume >= 5_000_000.0 {
        2
    } else if volume >= 1_000_000.0 {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_caches_remain_bounded_after_large_backfill() {
        let mut state = SymbolState::new(SymbolMeta {
            symbol: "XYZUSDT".into(),
            onboard_ms: 0,
        });
        for period in [15, 60, 300] {
            for i in 0..2_000 {
                state.insert_bar(Bar {
                    symbol: "XYZUSDT".into(),
                    open_time_ms: i * i64::from(period) * 1_000,
                    period_sec: period,
                    open: 100.0,
                    high: 101.0,
                    low: 99.0,
                    close: 100.0,
                    quote_volume: 1_000.0,
                    taker_buy_quote: 500.0,
                    trades: 10,
                    complete: true,
                    historical: true,
                    gap: false,
                });
            }
        }
        for i in 0..5_000 {
            state.insert_oi(OiPoint {
                ts: i * 300_000,
                amount: 1_000.0,
                historical: true,
            });
        }
        assert_eq!(
            (
                state.fifteen.len(),
                state.minutes.len(),
                state.five.len(),
                state.oi.len()
            ),
            (FIFTEEN_CAP, MINUTE_CAP, FIVE_CAP, OI_CAP)
        );
        assert_eq!(state.oi[0].ts, 4_000 * 300_000);
    }
}
