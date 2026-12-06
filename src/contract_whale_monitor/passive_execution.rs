//! Causal, anonymous Binance execution evidence, not account or hidden-order identity.
use crate::{
    market_data::{
        event_bus::MarketDataBus,
        execution_stream::{ExecutionStreamEvent, VisibleExecutionBook},
    },
    types::market::{AggressorSide, NormalizedBook, NormalizedTrade, Venue},
};
use parking_lot::RwLock;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};

const RETAIN_MS: i64 = 300_000;
// Closed 300s discovery windows are read after their endpoint, including up to
// 90s of scan/worker delay. Keep bounded headroom without changing legacy data.
const DISCOVERY_RETAIN_MS: i64 = 420_000;
const MAX_PAIR_GAP_MS: i64 = 250;
const MIN_MATCHED_USD: f64 = 1_000_000.0;
// Leave room for the unchanged 250ms matching-freshness budget, including a
// 100ms book interval and the 25ms idle-flush cadence.
const REORDER_MS: i64 = 100;
const MAX_REORDER_EVENTS: usize = 8_192;
pub const DISCOVERY_VERSION: &str = "binance_passive_side_v3";
pub const DISCOVERY_SEMANTICS: &str = "side_specific_refill_not_global_taker_dominance";

/// Measured normal-quantity executions in the same admitted T-clock intervals.
/// Global taker-side dominance is diagnostic only under this source contract.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PassiveSideDiscovery {
    pub semantics: String,
    pub paired_side_normal_notional_usd: f64,
    pub paired_total_normal_notional_usd: f64,
    pub taker_side_share: f64,
    pub covered_duration_ms: i64,
    pub first_interval_start_ms: i64,
    pub last_interval_end_ms: i64,
}

fn activity_coverage_semantics() -> String {
    "activity_slot_coverage_not_feed_completeness".into()
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PassiveExecutionEvidence {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discovery: Option<PassiveSideDiscovery>,
    pub version: String,
    pub status: String,
    pub side: String,
    pub window_sec: u64,
    pub assessed_at_ms: i64,
    pub coverage: f64,
    #[serde(default = "activity_coverage_semantics")]
    pub coverage_semantics: String,
    pub independent_bins: usize,
    pub matched_notional_usd: f64,
    pub replenished_notional_usd: f64,
    pub reasons: Vec<String>,
}

#[derive(Default)]
struct SymbolState {
    book: Option<NormalizedBook>,
    pending: Vec<NormalizedTrade>,
    seen: BTreeMap<String, i64>,
    intervals: VecDeque<Interval>,
    pruned_at: i64,
    continuity_reason: Option<String>,
}

struct Interval {
    start: i64,
    end: i64,
    // Index 0 = passive bid / aggressive sell; index 1 = passive ask / aggressive buy.
    total: [f64; 2],
    matched: [f64; 2],
    replenished: [f64; 2],
}

#[derive(Default)]
pub struct PassiveExecutionTracker {
    symbols: BTreeMap<String, SymbolState>,
    reset_reason: Option<String>,
    discovery_history: bool,
}

fn symbol_key(raw: &str) -> Option<&'static str> {
    match raw.to_ascii_uppercase().as_str() {
        "BTC" | "BTCUSDT" | "BTC-PERP" => Some("BTC"),
        "ETH" | "ETHUSDT" | "ETH-PERP" => Some("ETH"),
        _ => None,
    }
}

fn valid_book(book: &NormalizedBook) -> bool {
    book.ts > 0
        && book.best_bid.is_finite()
        && book.best_ask.is_finite()
        && book.best_bid > 0.0
        && book.best_ask > book.best_bid
        && book.bids.first().is_some_and(|row| row.0 == book.best_bid)
        && book.asks.first().is_some_and(|row| row.0 == book.best_ask)
        && book.bids.len() <= 20
        && book.asks.len() <= 20
        && book
            .bids
            .iter()
            .chain(&book.asks)
            .all(|(p, q)| p.is_finite() && *p > 0.0 && q.is_finite() && *q > 0.0)
        && book.bids.windows(2).all(|pair| pair[0].0 > pair[1].0)
        && book.asks.windows(2).all(|pair| pair[0].0 < pair[1].0)
}

impl PassiveExecutionTracker {
    /// Evaluate both passive sides independently. The historical dominant-side
    /// evidence() contract and its 65% threshold remain untouched.
    pub fn discovery_evidence(
        &self,
        symbol: &str,
        at: i64,
        window_sec: u64,
    ) -> Vec<PassiveExecutionEvidence> {
        let state = symbol_key(symbol).and_then(|key| self.symbols.get(key));
        let start = at.saturating_sub((window_sec.min(300) as i64) * 1000);
        let rows: Vec<_> = state
            .into_iter()
            .flat_map(|s| s.intervals.iter())
            .filter(|row| row.start >= start && row.end <= at)
            .collect();
        (0..2)
            .map(|side| {
                let mut value = PassiveExecutionEvidence {
                    version: DISCOVERY_VERSION.into(),
                    status: "insufficient_evidence".into(),
                    side: if side == 0 { "buy" } else { "sell" }.into(),
                    assessed_at_ms: at,
                    window_sec,
                    coverage_semantics: activity_coverage_semantics(),
                    reasons: vec![
                        "visible_normal_quantity_transaction_clock".into(),
                        DISCOVERY_SEMANTICS.into(),
                        "anonymous_replenishment_not_account_identity".into(),
                    ],
                    ..Default::default()
                };
                if let Some(reason) = &self.reset_reason {
                    value.reasons.push(reason.clone());
                }
                if let Some(reason) = state.and_then(|s| s.continuity_reason.as_ref()) {
                    value.reasons.push(reason.clone());
                }
                if !(20..=300).contains(&window_sec) || at <= 0 {
                    value.reasons.push("window_outside_retained_books".into());
                    return value;
                }
                if rows.is_empty() {
                    value.reasons.push("no_admitted_book_intervals".into());
                    return value;
                }
                let total_side = rows.iter().map(|r| r.total[side]).sum::<f64>();
                let total = rows.iter().map(|r| r.total[0] + r.total[1]).sum::<f64>();
                let duration = rows.iter().map(|r| r.end - r.start).sum::<i64>();
                let first = rows[0].start;
                let last = rows.last().expect("nonempty intervals").end;
                value.coverage = (duration as f64 / (window_sec as f64 * 1000.0)).clamp(0.0, 1.0);
                value.matched_notional_usd = rows.iter().map(|r| r.matched[side]).sum();
                value.replenished_notional_usd = rows.iter().map(|r| r.replenished[side]).sum();
                value.independent_bins = rows
                    .iter()
                    .filter(|r| r.replenished[side] > 0.0)
                    .map(|r| (r.end - 1).div_euclid(10_000))
                    .collect::<BTreeSet<_>>()
                    .len();
                value.discovery = Some(PassiveSideDiscovery {
                    semantics: DISCOVERY_SEMANTICS.into(),
                    paired_side_normal_notional_usd: total_side,
                    paired_total_normal_notional_usd: total,
                    taker_side_share: if total > 0.0 { total_side / total } else { 0.0 },
                    covered_duration_ms: duration,
                    first_interval_start_ms: first,
                    last_interval_end_ms: last,
                });
                if at - last > MAX_PAIR_GAP_MS {
                    value.reasons.push("paired_intervals_stale".into());
                }
                if value.coverage < 0.9 {
                    value
                        .reasons
                        .push("paired_activity_coverage_below_0_90".into());
                }
                if value.independent_bins < 3 || last - first < 20_000 {
                    value
                        .reasons
                        .push("independent_refill_bins_or_span_insufficient".into());
                }
                if value.matched_notional_usd < MIN_MATCHED_USD {
                    value
                        .reasons
                        .push("side_matched_execution_below_1000000_usd".into());
                }
                if value.replenished_notional_usd < value.matched_notional_usd * 0.25 {
                    value.reasons.push("side_refill_below_0_25_matched".into());
                }
                if value.discovery_measurement_valid() {
                    value.status = "supported".into();
                }
                value
            })
            .collect()
    }

    pub fn on_book(&mut self, book: &NormalizedBook) {
        if book.venue != Venue::Binance {
            return;
        }
        let Some(key) = symbol_key(&book.symbol) else {
            return;
        };
        let state = self.symbols.entry(key.into()).or_default();
        if state
            .book
            .as_ref()
            .is_some_and(|previous| book.ts <= previous.ts)
        {
            return;
        }
        if !valid_book(book) {
            *state = SymbolState::default();
            return;
        }
        if let Some(previous) = state
            .book
            .as_ref()
            .filter(|previous| book.ts - previous.ts <= MAX_PAIR_GAP_MS)
        {
            let mut interval = Interval {
                start: previous.ts,
                end: book.ts,
                total: [0.0; 2],
                matched: [0.0; 2],
                replenished: [0.0; 2],
            };
            for trade in state
                .pending
                .iter()
                .filter(|trade| trade.ts > previous.ts && trade.ts <= book.ts)
            {
                let side = usize::from(trade.aggressor_side == AggressorSide::Buy);
                interval.total[side] += trade.size_usd;
            }
            for side in 0..2 {
                let (old_levels, new_levels, held) = if side == 0 {
                    (
                        &previous.bids,
                        &book.bids,
                        book.best_bid >= previous.best_bid,
                    )
                } else {
                    (
                        &previous.asks,
                        &book.asks,
                        book.best_ask <= previous.best_ask,
                    )
                };
                if !held {
                    continue;
                }
                // Only a price visible on both snapshots can support replenishment.
                // Missing top-20 levels are unknown, never classified as cancelled.
                for &(price, old_qty) in old_levels {
                    let Some(&(_, new_qty)) = new_levels.iter().find(|row| row.0 == price) else {
                        continue;
                    };
                    let executed = state
                        .pending
                        .iter()
                        .filter(|trade| {
                            trade.ts > previous.ts
                                && trade.ts <= book.ts
                                && trade.price == price
                                && usize::from(trade.aggressor_side == AggressorSide::Buy) == side
                        })
                        .map(|trade| trade.size_btc)
                        .sum::<f64>();
                    if executed <= 0.0 {
                        continue;
                    }
                    interval.matched[side] += executed * price;
                    // Net visible replenishment after observed executions. This is
                    // anonymous market-level support, not a hidden-order identity.
                    interval.replenished[side] +=
                        (new_qty - old_qty + executed).max(0.0).min(executed) * price;
                }
            }
            state.intervals.push_back(interval);
        }
        state
            .pending
            .retain(|trade| trade.ts > book.ts && trade.ts <= book.ts + 1_000);
        state.book = Some(book.clone());
        let (retained_ms, max_intervals) = if self.discovery_history {
            (DISCOVERY_RETAIN_MS, 5_000)
        } else {
            (RETAIN_MS, 3_500)
        };
        while state
            .intervals
            .front()
            .is_some_and(|row| row.end < book.ts - retained_ms)
            || state.intervals.len() > max_intervals
        {
            state.intervals.pop_front();
        }
        if book.ts - state.pruned_at >= 1000 {
            // Older event timestamps are already rejected against the latest
            // book. Keep only the short reorder horizon, not every fill for 5m.
            state.seen.retain(|_, ts| *ts >= book.ts - 2_000);
            state.pruned_at = book.ts;
        }
    }

    pub fn on_trade(&mut self, trade: &NormalizedTrade) {
        if trade.venue != Venue::Binance
            || trade.ts <= 0
            || !trade.price.is_finite()
            || trade.price <= 0.0
            || !trade.size_btc.is_finite()
            || trade.size_btc <= 0.0
            || !trade.size_usd.is_finite()
            || (trade.size_usd - trade.price * trade.size_btc).abs() > trade.size_usd.abs() * 0.001
        {
            return;
        }
        let Some(key) = symbol_key(&trade.symbol) else {
            return;
        };
        let Some(id) = trade
            .trade_id
            .as_ref()
            .filter(|id| !id.is_empty() && id.len() <= 96)
        else {
            return;
        };
        let state = self.symbols.entry(key.into()).or_default();
        if state
            .book
            .as_ref()
            .is_none_or(|book| trade.ts <= book.ts || trade.ts > book.ts + 1_000)
            || state.seen.contains_key(id)
        {
            return;
        }
        if state.pending.len() >= 4096 || state.seen.len() >= 20_000 {
            // Overload invalidates continuity, instead of dropping fills and
            // later presenting the remaining observations as a complete window.
            *state = SymbolState::default();
            return;
        }
        state.seen.insert(id.clone(), trade.ts);
        state.pending.push(trade.clone());
    }

    pub fn reset(&mut self) {
        self.symbols.clear();
        self.reset_reason = None;
    }

    fn reset_symbol(&mut self, symbol: &str, reason: &str) {
        self.symbols.insert(
            symbol.into(),
            SymbolState {
                continuity_reason: Some(format!("continuity_reset:{reason}")),
                ..Default::default()
            },
        );
    }

    fn reset_continuity(&mut self, reason: &str) {
        self.reset();
        self.reset_reason = Some(format!("continuity_reset:{reason}"));
    }

    pub fn evidence(&self, symbol: &str, at: i64, window_sec: u64) -> PassiveExecutionEvidence {
        let mut value = PassiveExecutionEvidence {
            version: "binance_passive_v1".into(),
            status: "insufficient_evidence".into(),
            side: "unknown".into(),
            assessed_at_ms: at,
            window_sec,
            coverage_semantics: activity_coverage_semantics(),
            reasons: vec!["anonymous_top20_execution_evidence_not_account_identity".into()],
            ..Default::default()
        };
        if let Some(reason) = &self.reset_reason {
            value.reasons.push(reason.clone());
        }
        if window_sec == 0 || window_sec > 300 {
            value.reasons.push("window_outside_retained_books".into());
            return value;
        }
        let Some(state) = symbol_key(symbol).and_then(|key| self.symbols.get(key)) else {
            return value;
        };
        if let Some(reason) = &state.continuity_reason {
            value.reasons.push(reason.clone());
        }
        let start = at.saturating_sub(window_sec as i64 * 1000);
        let rows = state
            .intervals
            .iter()
            .filter(|row| row.start >= start && row.end <= at)
            .collect::<Vec<_>>();
        let mut total = [0.0; 2];
        let mut matched = [0.0; 2];
        let mut refill = [0.0; 2];
        for row in &rows {
            for side in 0..2 {
                total[side] += row.total[side];
                matched[side] += row.matched[side];
                refill[side] += row.replenished[side];
            }
        }
        value.coverage = (rows.iter().map(|row| row.end - row.start).sum::<i64>() as f64
            / (window_sec as f64 * 1000.0))
            .clamp(0.0, 1.0);
        let side = usize::from(total[1] > total[0]);
        value.matched_notional_usd = matched[side];
        value.replenished_notional_usd = refill[side];
        value.independent_bins = rows
            .iter()
            .filter(|row| row.replenished[side] > 0.0)
            .map(|row| (row.end - 1).div_euclid(10_000))
            .collect::<BTreeSet<_>>()
            .len();
        let fresh = rows
            .last()
            .is_some_and(|row| at - row.end <= MAX_PAIR_GAP_MS);
        let supported = fresh
            && value.coverage >= 0.9
            && value.independent_bins >= 3
            && rows
                .first()
                .zip(rows.last())
                .is_some_and(|(first, last)| last.end - first.start >= 20_000)
            && total[side] / (total[0] + total[1]).max(1.0) >= 0.65
            && matched[side] >= MIN_MATCHED_USD
            && refill[side] >= matched[side] * 0.25;
        if supported {
            value.status = "supported".into();
            value.side = if side == 0 { "buy" } else { "sell" }.into();
            value.reasons.push("matched_execution_replenishment".into());
        } else {
            value
                .reasons
                .push("continuity_direction_or_matched_execution_insufficient".into());
        }
        value
    }
}

impl PassiveExecutionEvidence {
    fn discovery_measurement_valid(&self) -> bool {
        let Some(d) = &self.discovery else {
            return false;
        };
        let Some(start) = self
            .assessed_at_ms
            .checked_sub(self.window_sec.min(300) as i64 * 1000)
        else {
            return false;
        };
        self.version == DISCOVERY_VERSION
            && d.semantics == DISCOVERY_SEMANTICS
            && self
                .reasons
                .iter()
                .any(|r| r == "visible_normal_quantity_transaction_clock")
            && self.reasons.iter().any(|r| r == DISCOVERY_SEMANTICS)
            && (20..=300).contains(&self.window_sec)
            && self.assessed_at_ms > 0
            && matches!(self.side.as_str(), "buy" | "sell")
            && self.coverage_semantics == activity_coverage_semantics()
            && self.coverage.is_finite()
            && (0.9..=1.0).contains(&self.coverage)
            && self.independent_bins >= 3
            && self.independent_bins <= (self.window_sec as usize / 10 + 1)
            && d.first_interval_start_ms >= start
            && d.last_interval_end_ms <= self.assessed_at_ms
            && d.last_interval_end_ms
                .saturating_sub(d.first_interval_start_ms)
                >= 20_000
            && self.assessed_at_ms.saturating_sub(d.last_interval_end_ms) <= MAX_PAIR_GAP_MS
            && d.covered_duration_ms > 0
            && d.covered_duration_ms
                <= d.last_interval_end_ms
                    .saturating_sub(d.first_interval_start_ms)
            && (d.covered_duration_ms as f64 / (self.window_sec as f64 * 1000.0) - self.coverage)
                .abs()
                <= 1e-9
            && [
                self.matched_notional_usd,
                self.replenished_notional_usd,
                d.paired_side_normal_notional_usd,
                d.paired_total_normal_notional_usd,
                d.taker_side_share,
            ]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0)
            && self.matched_notional_usd >= MIN_MATCHED_USD
            && self.replenished_notional_usd >= self.matched_notional_usd * 0.25
            && self.replenished_notional_usd <= self.matched_notional_usd + 1e-6
            && self.matched_notional_usd <= d.paired_side_normal_notional_usd + 1e-6
            && d.paired_side_normal_notional_usd <= d.paired_total_normal_notional_usd
            && d.paired_total_normal_notional_usd > 0.0
            && (0.0..=1.0).contains(&d.taker_side_share)
            && (d.paired_side_normal_notional_usd / d.paired_total_normal_notional_usd
                - d.taker_side_share)
                .abs()
                <= 1e-9
    }

    pub fn supports_discovery(&self, signal: &super::types::ContractWhaleSignal) -> bool {
        use super::types::{
            ContractWhaleMarketType, ContractWhaleSourceRole,
            ContractWhaleStructureInterpretation as Structure,
        };
        if self.status != "supported"
            || !self.discovery_measurement_valid()
            || self.assessed_at_ms != signal.ts
            || self.window_sec != signal.window_sec
            || signal.market_type != ContractWhaleMarketType::Perp
            || signal.source_role != ContractWhaleSourceRole::Primary
            || !signal.symbol.eq_ignore_ascii_case("BTC")
            || signal.exchanges.len() != 1
            || !signal.exchanges[0].exchange.eq_ignore_ascii_case("binance")
            || !matches!(
                (
                    signal.classification_v2.structure_interpretation,
                    self.side.as_str()
                ),
                (Structure::DownsideAbsorption, "buy") | (Structure::UpsideSuppression, "sell")
            )
        {
            return false;
        }
        let source = &signal.exchanges[0];
        let side_source = if self.side == "buy" {
            source.sell_notional_usd
        } else {
            source.buy_notional_usd
        };
        let total_source = source.buy_notional_usd + source.sell_notional_usd;
        let d = self.discovery.as_ref().expect("validated discovery");
        // The raw source uses q/E while paired executions use nq/T. This is a
        // conservative bound, not feed-completeness or clock-reconciliation proof.
        let tolerance = |v: f64| 0.01_f64.max(v.abs() * 1e-9);
        [
            source.buy_notional_usd,
            source.sell_notional_usd,
            total_source,
            signal.total_notional_usd,
        ]
        .iter()
        .all(|v| v.is_finite() && *v >= 0.0)
            && total_source > 0.0
            && (total_source - signal.total_notional_usd).abs() <= tolerance(total_source)
            && d.paired_side_normal_notional_usd <= side_source + tolerance(side_source)
            && d.paired_total_normal_notional_usd <= total_source + tolerance(total_source)
    }

    pub fn supports(&self, signal: &super::types::ContractWhaleSignal) -> bool {
        self.version == "binance_passive_v1" && self.supports_contract(signal)
    }

    /// The new source contract is admitted only by the independent shadow V2 chain.
    pub fn supports_visible(&self, signal: &super::types::ContractWhaleSignal) -> bool {
        self.version == "binance_passive_visible_v2"
            && self
                .reasons
                .iter()
                .any(|reason| reason == "visible_normal_quantity_transaction_clock")
            && self.supports_contract(signal)
    }

    fn supports_contract(&self, signal: &super::types::ContractWhaleSignal) -> bool {
        self.status == "supported"
            && (20..=300).contains(&self.window_sec)
            && self.assessed_at_ms == signal.ts
            && self.window_sec == signal.window_sec
            && self.coverage.is_finite()
            && (0.9..=1.0).contains(&self.coverage)
            && self.coverage_semantics == activity_coverage_semantics()
            && self.independent_bins >= 3
            && self.matched_notional_usd.is_finite()
            && self.matched_notional_usd >= MIN_MATCHED_USD
            && self.replenished_notional_usd.is_finite()
            && self.replenished_notional_usd >= self.matched_notional_usd * 0.25
            && self.replenished_notional_usd <= self.matched_notional_usd
            && matches!(
                (
                    signal.classification_v2.structure_interpretation,
                    self.side.as_str()
                ),
                (
                    super::types::ContractWhaleStructureInterpretation::DownsideAbsorption,
                    "buy"
                ) | (
                    super::types::ContractWhaleStructureInterpretation::UpsideSuppression,
                    "sell"
                )
            )
    }
}

#[derive(Clone, Debug)]
enum BufferedExecutionEvent {
    Trade(NormalizedTrade),
    Book(NormalizedBook),
}

impl BufferedExecutionEvent {
    fn source(&self) -> (Venue, &str, i64, u8, String) {
        match self {
            Self::Trade(t) => (
                t.venue,
                &t.symbol,
                t.ts,
                0,
                format!("trade:{}", t.trade_id.as_deref().unwrap_or("")),
            ),
            Self::Book(b) => (b.venue, &b.symbol, b.ts, 1, format!("book:{}", b.ts)),
        }
    }

    fn valid(&self) -> bool {
        match self {
            Self::Book(b) => valid_book(b),
            Self::Trade(t) => {
                t.ts > 0
                    && t.price.is_finite()
                    && t.price > 0.0
                    && t.size_btc.is_finite()
                    && t.size_btc >= 0.0
                    && t.size_usd.is_finite()
                    && t.size_usd >= 0.0
                    && (t.size_usd - t.price * t.size_btc).abs() <= t.size_usd * 0.001
                    && t.trade_id
                        .as_ref()
                        .is_some_and(|id| !id.is_empty() && id.len() <= 96)
            }
        }
    }
}

#[derive(Default)]
struct ReorderSymbol {
    queue: BTreeMap<(i64, u8, u64), BufferedExecutionEvent>,
    seen: BTreeMap<String, (i64, String)>,
    max_seen_source_ms: i64,
    last_distinct_arrival_ms: i64,
    committed_through_ms: i64,
    next_sequence: u64,
    pruned_seen_at_source_ms: i64,
    trade_frontier_ms: Option<i64>,
    book_frontier_ms: Option<i64>,
}

/// Bounded event-time admission ahead of the original matching tracker. A
/// watermark admits delayed trades before same-time book snapshots. It never
/// certifies trade-feed completeness or changes matching/freshness thresholds.
#[derive(Default)]
struct ExecutionEventReorder {
    symbols: BTreeMap<String, ReorderSymbol>,
    /// Discovery alone uses both independently published streams. Default keeps
    /// the historical visible engine's merged100ms/idle policy unchanged.
    joint_frontier: bool,
}

impl ExecutionEventReorder {
    fn fail(&mut self, engine: &mut PassiveExecutionTracker, symbol: &str, reason: &str) {
        self.symbols.remove(symbol);
        engine.reset_symbol(symbol, reason);
    }

    fn push(
        &mut self,
        event: BufferedExecutionEvent,
        now: i64,
        engine: &mut PassiveExecutionTracker,
    ) {
        let (venue, symbol, ts, priority, id) = event.source();
        if venue != Venue::Binance {
            return;
        }
        let Some(symbol) = symbol_key(symbol) else {
            return;
        };
        if !event.valid() || ts > now.saturating_add(1_000) || ts < now.saturating_sub(5_000) {
            self.fail(engine, symbol, "invalid_or_out_of_bounds_event");
            return;
        }
        let fingerprint = format!("{event:?}");
        let state = self.symbols.entry(symbol.into()).or_default();
        if let Some((_, old)) = state.seen.get(&id) {
            if *old != fingerprint {
                self.fail(engine, symbol, "conflicting_duplicate_event");
            }
            return;
        }
        // Reordering is measured against source progress, not transport age.
        // A uniformly delayed but ordered stream remains admissible inside the
        // unchanged 5s ingress bound. Never process ahead of wall-clock time.
        let next_source_ms = state.max_seen_source_ms.max(ts);
        let next_trade = if priority == 0 {
            Some(state.trade_frontier_ms.unwrap_or(ts).max(ts))
        } else {
            state.trade_frontier_ms
        };
        let next_book = if priority == 1 {
            Some(state.book_frontier_ms.unwrap_or(ts).max(ts))
        } else {
            state.book_frontier_ms
        };
        let cutoff = if self.joint_frontier {
            next_trade
                .zip(next_book)
                .map(|(trade, book)| trade.min(book).saturating_sub(REORDER_MS).min(now))
        } else {
            Some(next_source_ms.saturating_sub(REORDER_MS).min(now))
        };
        // A fast book connection cannot close the lagging aggregate-trade
        // stream's prefix. A distinct event behind an already sealed prefix
        // still invalidates all support; uncommitted events remain sortable.
        if ts <= state.committed_through_ms
            || (!self.joint_frontier && cutoff.is_some_and(|cutoff| ts < cutoff))
        {
            let reason = if self.joint_frontier {
                "joint_late_after_sealed_prefix"
            } else {
                "late_beyond_reorder_watermark"
            };
            self.fail(engine, symbol, reason);
            return;
        }
        if state.queue.len() >= MAX_REORDER_EVENTS
            || state.seen.len() >= 20_000
            || state.next_sequence == u64::MAX
        {
            let reason = if self.joint_frontier {
                "joint_reorder_buffer_overflow"
            } else {
                "reorder_buffer_overflow"
            };
            self.fail(engine, symbol, reason);
            return;
        }
        state.max_seen_source_ms = next_source_ms;
        state.trade_frontier_ms = next_trade;
        state.book_frontier_ms = next_book;
        state.last_distinct_arrival_ms = now;
        state.seen.insert(id, (ts, fingerprint));
        state
            .queue
            .insert((ts, priority, state.next_sequence), event);
        state.next_sequence += 1;
        if let Some(cutoff) = cutoff {
            Self::flush_symbol(state, cutoff, engine);
        }
    }

    fn flush_symbol(state: &mut ReorderSymbol, cutoff: i64, engine: &mut PassiveExecutionTracker) {
        // Strictly before cutoff leaves all events exactly at the watermark
        // available for trade-before-book ordering until the watermark moves.
        while state
            .queue
            .first_key_value()
            .is_some_and(|(key, _)| key.0 < cutoff)
        {
            let (_, event) = state.queue.pop_first().expect("nonempty buffered event");
            match event {
                BufferedExecutionEvent::Trade(t) => engine.on_trade(&t),
                BufferedExecutionEvent::Book(b) => engine.on_book(&b),
            }
        }
        state.committed_through_ms = state.committed_through_ms.max(cutoff.saturating_sub(1));
        // Bound scan work by source-time progress, while both hard resource
        // limits continue to fail closed before another event is admitted.
        if cutoff.saturating_sub(state.pruned_seen_at_source_ms) >= 1_000 {
            state
                .seen
                .retain(|_, (ts, _)| *ts >= cutoff.saturating_sub(2_000));
            state.pruned_seen_at_source_ms = cutoff;
        }
    }

    fn flush_idle(&mut self, now: i64, engine: &mut PassiveExecutionTracker) {
        for state in self.symbols.values_mut() {
            if self.joint_frontier {
                // Wall-clock idle is never evidence that the other stream has
                // published its final aggregate. Missing/stalled streams wait
                // within the same hard queue bounds instead of minting progress.
                if let Some((trade, book)) = state.trade_frontier_ms.zip(state.book_frontier_ms) {
                    Self::flush_symbol(
                        state,
                        trade.min(book).saturating_sub(REORDER_MS).min(now),
                        engine,
                    );
                }
                continue;
            }
            let cutoff = if now.saturating_sub(state.last_distinct_arrival_ms) >= REORDER_MS {
                // Close only the known final source batch after an arrival-idle
                // interval. Wall-clock advance alone cannot mint source-time
                // progress or discard a valid uniformly delayed feed.
                state
                    .max_seen_source_ms
                    .saturating_add(1)
                    .min(now.saturating_add(1))
            } else {
                state.max_seen_source_ms.saturating_sub(REORDER_MS).min(now)
            };
            Self::flush_symbol(state, cutoff, engine);
        }
    }

    fn reset(&mut self, engine: &mut PassiveExecutionTracker, reason: &str) {
        self.symbols.clear();
        engine.reset_continuity(reason);
    }
}

/// Source admission for visible normal quantity and transaction-time top-20 pairs.
/// The pu chain is necessary continuity evidence, never proof of a complete feed.
pub struct VisiblePassiveExecutionTracker {
    engine: PassiveExecutionTracker,
    reorder: ExecutionEventReorder,
    discovery_engine: PassiveExecutionTracker,
    discovery_reorder: ExecutionEventReorder,
    epoch: Option<u64>,
    books: BTreeMap<String, VisibleExecutionBook>,
    seen: BTreeMap<String, (i64, String)>,
    pruned_at: i64,
}

impl Default for VisiblePassiveExecutionTracker {
    fn default() -> Self {
        Self {
            engine: Default::default(),
            reorder: Default::default(),
            discovery_engine: PassiveExecutionTracker {
                discovery_history: true,
                ..Default::default()
            },
            discovery_reorder: ExecutionEventReorder {
                joint_frontier: true,
                ..Default::default()
            },
            epoch: None,
            books: Default::default(),
            seen: Default::default(),
            pruned_at: 0,
        }
    }
}

impl VisiblePassiveExecutionTracker {
    pub fn discovery_evidence(
        &self,
        symbol: &str,
        at: i64,
        window_sec: u64,
    ) -> Vec<PassiveExecutionEvidence> {
        let mut evidence = self
            .discovery_engine
            .discovery_evidence(symbol, at, window_sec);
        let state = symbol_key(symbol).and_then(|key| self.discovery_reorder.symbols.get(key));
        let needed_frontier = at
            .saturating_sub(MAX_PAIR_GAP_MS)
            .saturating_add(REORDER_MS);
        for value in &mut evidence {
            value
                .reasons
                .insert(0, "joint_trade_book_frontier_v1".into());
            let fresh = value
                .discovery
                .as_ref()
                .is_some_and(|d| at.saturating_sub(d.last_interval_end_ms) <= MAX_PAIR_GAP_MS);
            if !fresh {
                let waiting_trade = state
                    .and_then(|s| s.trade_frontier_ms)
                    .is_none_or(|ts| ts <= needed_frontier);
                let waiting_book = state
                    .and_then(|s| s.book_frontier_ms)
                    .is_none_or(|ts| ts <= needed_frontier);
                if waiting_trade {
                    value
                        .reasons
                        .push("joint_frontier_waiting_for_trade".into());
                }
                if waiting_book {
                    value.reasons.push("joint_frontier_waiting_for_book".into());
                }
                if !waiting_trade
                    && !waiting_book
                    && state.is_some_and(|s| s.committed_through_ms < at && !s.queue.is_empty())
                {
                    value
                        .reasons
                        .push("joint_frontier_awaiting_source_progress".into());
                }
            }
        }
        evidence
    }
    fn reset_with_epoch(&mut self, epoch: Option<u64>, reason: &str) {
        self.reorder.reset(&mut self.engine, reason);
        self.discovery_reorder
            .reset(&mut self.discovery_engine, reason);
        self.books.clear();
        self.seen.clear();
        self.pruned_at = 0;
        if let Some(epoch) = epoch.filter(|value| *value > 0) {
            self.epoch = Some(self.epoch.unwrap_or(0).max(epoch));
        }
    }

    pub fn reset(&mut self, reason: &str) {
        self.reset_with_epoch(None, reason);
    }

    pub fn on_event(&mut self, event: ExecutionStreamEvent, now: i64) {
        let (epoch, ts, id, fingerprint, valid) = match &event {
            ExecutionStreamEvent::Reset { epoch, reason, .. } => {
                if self.epoch.is_none_or(|current| *epoch >= current) {
                    self.reset_with_epoch(Some(*epoch), reason);
                }
                return;
            }
            ExecutionStreamEvent::Trade(row) => {
                let mut semantic = row.clone();
                semantic.provenance.received_at_ms = 0;
                (
                    row.provenance.epoch,
                    row.trade.ts,
                    format!(
                        "{}:trade:{}",
                        row.trade.symbol,
                        row.trade.trade_id.as_deref().unwrap_or("")
                    ),
                    format!("{semantic:?}"),
                    row.valid(now),
                )
            }
            ExecutionStreamEvent::Book(row) => {
                let mut semantic = row.clone();
                semantic.provenance.received_at_ms = 0;
                (
                    row.provenance.epoch,
                    row.book.ts,
                    format!("{}:book:{}", row.book.symbol, row.final_update_id),
                    format!("{semantic:?}"),
                    row.valid(now) && valid_book(&row.book),
                )
            }
        };
        if !valid {
            self.reset_with_epoch(None, "invalid_execution_source");
            return;
        }
        if self.epoch.is_some_and(|current| epoch < current) {
            return;
        }
        if self.epoch.is_some_and(|current| epoch > current) {
            self.reset_with_epoch(Some(epoch), "execution_epoch_changed");
        }
        self.epoch = Some(epoch);
        if let Some((_, previous)) = self.seen.get(&id) {
            if previous != &fingerprint {
                self.reset_with_epoch(None, "conflicting_duplicate_execution_event");
            }
            return;
        }
        if self.seen.len() >= 20_000 {
            self.reset_with_epoch(None, "execution_source_buffer_overflow");
            return;
        }
        if let ExecutionStreamEvent::Book(row) = &event {
            if self.books.get(&row.book.symbol).is_some_and(|previous| {
                row.previous_final_update_id != previous.final_update_id
                    || row.final_update_id <= previous.final_update_id
                    || row.book.ts <= previous.book.ts
            }) {
                // The current partial snapshot may become a fresh anchor after
                // invalidation; no volume or support survives across the break.
                self.reset_with_epoch(None, "book_sequence_gap");
            }
            self.books.insert(row.book.symbol.clone(), row.clone());
        }
        self.seen.insert(id, (ts, fingerprint));
        if ts.saturating_sub(self.pruned_at) >= 1_000 {
            self.seen
                .retain(|_, (stamp, _)| *stamp >= ts.saturating_sub(2_000));
            self.pruned_at = ts;
        }
        let buffered = match event {
            ExecutionStreamEvent::Trade(row) => BufferedExecutionEvent::Trade(row.trade),
            ExecutionStreamEvent::Book(row) => BufferedExecutionEvent::Book(row.book),
            ExecutionStreamEvent::Reset { .. } => unreachable!("handled source reset"),
        };
        self.reorder.push(buffered.clone(), now, &mut self.engine);
        self.discovery_reorder
            .push(buffered, now, &mut self.discovery_engine);
    }

    pub fn flush_idle(&mut self, now: i64) {
        self.reorder.flush_idle(now, &mut self.engine);
        self.discovery_reorder
            .flush_idle(now, &mut self.discovery_engine);
    }

    pub fn evidence(&self, symbol: &str, at: i64, window_sec: u64) -> PassiveExecutionEvidence {
        let mut evidence = self.engine.evidence(symbol, at, window_sec);
        evidence.version = "binance_passive_visible_v2".into();
        evidence
            .reasons
            .push("visible_normal_quantity_transaction_clock".into());
        evidence
    }
}

#[derive(Clone)]
pub struct PassiveExecutionService {
    bus: MarketDataBus,
    engine: Arc<RwLock<VisiblePassiveExecutionTracker>>,
    task: Arc<RwLock<Option<tokio::task::JoinHandle<()>>>>,
}

impl PassiveExecutionService {
    pub fn new(bus: MarketDataBus) -> Self {
        Self {
            bus,
            engine: Arc::new(RwLock::new(VisiblePassiveExecutionTracker::default())),
            task: Arc::new(RwLock::new(None)),
        }
    }
    pub fn start(&self) {
        let mut task = self.task.write();
        if task.is_some() {
            return;
        }
        *self.engine.write() = VisiblePassiveExecutionTracker::default();
        let mut rx = self.bus.subscribe_execution();
        let engine = self.engine.clone();
        *task = Some(tokio::spawn(async move {
            let mut flush = tokio::time::interval(std::time::Duration::from_millis(25));
            flush.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = flush.tick() => engine.write().flush_idle(crate::normalizers::trade::now_ms()),
                    event = rx.recv() => match event {
                    Ok(event) => engine.write().on_event(event, crate::normalizers::trade::now_ms()),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        engine.write().reset("broadcast_lag_reset")
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        }));
    }
    pub fn stop(&self) {
        if let Some(task) = self.task.write().take() {
            task.abort();
        }
        *self.engine.write() = VisiblePassiveExecutionTracker::default();
    }
    pub fn evidence(&self, symbol: &str, at: i64, window_sec: u64) -> PassiveExecutionEvidence {
        self.engine.read().evidence(symbol, at, window_sec)
    }
    pub fn discovery_evidence(
        &self,
        symbol: &str,
        at: i64,
        window_sec: u64,
    ) -> Vec<PassiveExecutionEvidence> {
        self.engine
            .read()
            .discovery_evidence(symbol, at, window_sec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        market_data::{
            event_bus::MarketDataEvent,
            execution_stream::{ExecutionMarket, ExecutionProvenance, VisibleExecutionTrade},
        },
        types::market::{AggressorSide, Venue},
    };

    fn execution_provenance(ts: i64, epoch: u64) -> ExecutionProvenance {
        ExecutionProvenance {
            market: ExecutionMarket::BinanceUsdsPerpetual,
            provider_symbol: "BTCUSDT".into(),
            epoch,
            received_at_ms: crate::normalizers::trade::now_ms(),
            event_time_ms: ts,
            transaction_time_ms: ts,
        }
    }

    fn publish_execution_book(bus: &MarketDataBus, book: NormalizedBook) {
        let ts = book.ts;
        bus.publish_execution(ExecutionStreamEvent::Book(VisibleExecutionBook {
            book,
            provenance: execution_provenance(ts, bus.execution_epoch()),
            first_update_id: ts as u64,
            final_update_id: ts as u64,
            previous_final_update_id: ts.saturating_sub(100).max(1) as u64,
        }));
    }

    fn publish_execution_trade(bus: &MarketDataBus, mut trade: NormalizedTrade) {
        trade.trade_id = Some(format!("{}", trade.ts.max(1)));
        bus.publish_execution(ExecutionStreamEvent::Trade(VisibleExecutionTrade {
            provenance: execution_provenance(trade.ts, bus.execution_epoch()),
            total_quantity: trade.size_btc,
            normal_quantity: trade.size_btc,
            trade,
        }));
    }

    fn book(ts: i64, quantity: f64) -> NormalizedBook {
        NormalizedBook {
            venue: Venue::Binance,
            symbol: "BTC-PERP".into(),
            ts,
            best_bid: 60_000.0,
            best_ask: 60_001.0,
            mid: 60_000.5,
            spread_bps: 0.17,
            bids: vec![(60_000.0, quantity)],
            asks: vec![(60_001.0, quantity)],
            bid_depth_btc_10bps: quantity,
            ask_depth_btc_10bps: quantity,
            bid_depth_usd_10bps: quantity * 60_000.0,
            ask_depth_usd_10bps: quantity * 60_001.0,
            imbalance_10bps: 0.0,
        }
    }

    fn trade(ts: i64, side: AggressorSide) -> NormalizedTrade {
        let price = if side == AggressorSide::Sell {
            60_000.0
        } else {
            60_001.0
        };
        NormalizedTrade {
            venue: Venue::Binance,
            symbol: "BTC-PERP".into(),
            ts,
            price,
            size_btc: 1.0,
            size_usd: price,
            aggressor_side: side,
            trade_id: Some(format!("{ts}:{side:?}")),
        }
    }

    fn feed(side: AggressorSide, duplicate: bool, balanced: bool) -> PassiveExecutionTracker {
        let mut engine = PassiveExecutionTracker::default();
        engine.on_book(&book(1_000_000, 10.0));
        for tick in 1..=600 {
            let at = 1_000_000 + tick * 100;
            let fill = trade(at - 10, side);
            engine.on_trade(&fill);
            if duplicate {
                engine.on_trade(&fill);
            }
            if balanced {
                engine.on_trade(&trade(
                    at - 10,
                    if side == AggressorSide::Sell {
                        AggressorSide::Buy
                    } else {
                        AggressorSide::Sell
                    },
                ));
            }
            engine.on_book(&book(at, 10.0));
        }
        engine
    }

    fn recent_feed(end: i64, count: i64) -> PassiveExecutionTracker {
        let mut engine = PassiveExecutionTracker::default();
        let start = end - 60_000;
        engine.on_book(&book(start, 10.0));
        for tick in 1..=count {
            let at = start + tick * 100;
            engine.on_trade(&trade(at - 10, AggressorSide::Sell));
            engine.on_book(&book(at, 10.0));
        }
        engine
    }

    #[tokio::test]
    async fn passive_execution_reorders_book_before_delayed_trade_and_same_timestamp_ties() {
        for same_time in [false, true] {
            let bus = MarketDataBus::new(128);
            let service = PassiveExecutionService::new(bus.clone());
            service.start();
            let end = crate::normalizers::trade::now_ms();
            service.engine.write().engine = recent_feed(end, 599);
            for tick in 600..=600 {
                let at = end - 60_000 + tick * 100;
                publish_execution_book(&bus, book(at, 10.0));
                publish_execution_trade(
                    &bus,
                    trade(if same_time { at } else { at - 10 }, AggressorSide::Sell),
                );
            }
            // No new event advances the watermark: the periodic idle flush must
            // finish the final matching intervals without dropping the fills.
            // Arrival-idle starts when the actor actually receives the batch,
            // not when this test publishes it. CPU scheduling is not a watermark.
            let wait_end = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
            let mut completed = false;
            while tokio::time::Instant::now() < wait_end {
                completed = service.engine.read().reorder.symbols.get("BTC").is_some_and(|state|
                    state.committed_through_ms >= end && state.queue.is_empty());
                if completed { break; }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            let completion = service.engine.read().reorder.symbols.get("BTC")
                .map(|state| (state.committed_through_ms, state.queue.len()));
            let observed = service.evidence("BTC", end, 60);
            let at_boundary = service.evidence("BTC", end + 250, 60);
            let past_boundary = service.evidence("BTC", end + 251, 60);
            service.stop();
            assert!(completed, "final source batch not committed: {completion:?}, same_time={same_time}");
            assert_eq!(
                observed.matched_notional_usd,
                600.0 * 60_000.0,
                "same_time={same_time}"
            );
            assert_eq!(observed.status, "supported");
            // Test the production source-age boundary, independently of how
            // long this async test was descheduled by a CPU-limited builder.
            assert_eq!(at_boundary.status, "supported",
                "the unchanged freshness boundary includes 250ms");
            assert_ne!(past_boundary.status, "supported",
                "evidence older than 250ms must be withdrawn");
        }
    }

    #[tokio::test]
    async fn passive_execution_late_trade_revokes_continuity_instead_of_silently_preserving_support(
    ) {
        let bus = MarketDataBus::new(128);
        let service = PassiveExecutionService::new(bus.clone());
        service.start();
        let end = crate::normalizers::trade::now_ms();
        service.engine.write().engine = recent_feed(end, 600);
        // Establish a real observed source watermark before injecting an old
        // event. Transport age alone is not proof of source-time disorder.
        publish_execution_book(&bus, book(end, 10.0));
        publish_execution_trade(&bus, trade(end - 150, AggressorSide::Sell));
        tokio::task::yield_now().await;
        let observed = service.evidence("BTC", end, 60);
        assert_ne!(observed.status, "supported");
        assert!(observed
            .reasons
            .iter()
            .any(|r| r.contains("late_beyond_reorder_watermark")));
        service.stop();
    }

    #[test]
    fn passive_execution_reorder_overflow_invalidates_existing_support() {
        let end = 1_060_000;
        let mut engine = recent_feed(end, 600);
        let mut reorder = ExecutionEventReorder::default();
        for id in 0..MAX_REORDER_EVENTS + 2 {
            let mut fill = trade(end, AggressorSide::Sell);
            fill.trade_id = Some(format!("overflow-{id}"));
            reorder.push(BufferedExecutionEvent::Trade(fill), end, &mut engine);
        }
        let observed = engine.evidence("BTC", end, 60);
        assert_ne!(observed.status, "supported");
        assert!(observed
            .reasons
            .iter()
            .any(|r| r.contains("reorder_buffer_overflow")));
    }

    #[test]
    fn passive_execution_full_stream_within_100ms_reordering_matches_original_order() {
        for same_time in [false, true] {
            let mut engine = PassiveExecutionTracker::default();
            let mut reorder = ExecutionEventReorder::default();
            reorder.push(
                BufferedExecutionEvent::Book(book(1_000_000, 10.0)),
                1_000_000,
                &mut engine,
            );
            for tick in 1..=600 {
                let at = 1_000_000 + tick * 100;
                reorder.push(
                    BufferedExecutionEvent::Book(book(at, 10.0)),
                    at + 20,
                    &mut engine,
                );
                reorder.push(
                    BufferedExecutionEvent::Trade(trade(
                        if same_time { at } else { at - 10 },
                        AggressorSide::Sell,
                    )),
                    at + 40,
                    &mut engine,
                );
            }
            reorder.flush_idle(1_060_150, &mut engine);
            let actual = engine.evidence("BTC", 1_060_000, 60);
            let original = feed(AggressorSide::Sell, false, false).evidence("BTC", 1_060_000, 60);
            assert_eq!(actual.status, "supported");
            assert_eq!(actual.matched_notional_usd, original.matched_notional_usd);
            assert_eq!(
                actual.replenished_notional_usd,
                original.replenished_notional_usd
            );
            assert_eq!(actual.coverage, original.coverage);
            assert_eq!(actual.independent_bins, original.independent_bins);
        }
    }

    #[test]
    fn passive_execution_activity_coverage_semantics_survive_historical_json() {
        let observed = feed(AggressorSide::Sell, false, false).evidence("BTC", 1_060_000, 60);
        let mut encoded = serde_json::to_value(observed).unwrap();
        assert_eq!(
            encoded["coverageSemantics"],
            "activity_slot_coverage_not_feed_completeness"
        );
        encoded.as_object_mut().unwrap().remove("coverageSemantics");
        let historical: PassiveExecutionEvidence = serde_json::from_value(encoded).unwrap();
        assert_eq!(
            serde_json::to_value(historical).unwrap()["coverageSemantics"],
            "activity_slot_coverage_not_feed_completeness"
        );
    }

    #[test]
    fn passive_uniform_500ms_transport_latency_preserves_ordered_source_time_evidence() {
        let replay = |latency: i64| {
            let mut engine = PassiveExecutionTracker::default();
            let mut reorder = ExecutionEventReorder::default();
            reorder.push(
                BufferedExecutionEvent::Book(book(1_000_000, 10.0)),
                1_000_000 + latency,
                &mut engine,
            );
            for tick in 1..=600 {
                let at = 1_000_000 + tick * 100;
                reorder.push(
                    BufferedExecutionEvent::Trade(trade(at - 10, AggressorSide::Sell)),
                    at - 10 + latency,
                    &mut engine,
                );
                reorder.flush_idle(at - 10 + latency, &mut engine);
                reorder.push(
                    BufferedExecutionEvent::Book(book(at, 10.0)),
                    at + latency,
                    &mut engine,
                );
                reorder.flush_idle(at + 25 + latency, &mut engine);
            }
            reorder.flush_idle(1_060_125 + latency, &mut engine);
            (
                engine.evidence("BTC", 1_060_000, 60),
                engine.evidence("BTC", 1_060_125 + latency, 60),
            )
        };
        let (original, _) = replay(0);
        let (delayed, at_wall_now) = replay(500);
        assert_eq!(original.status, "supported");
        assert_eq!(delayed.status, original.status);
        assert_eq!(delayed.assessed_at_ms, 1_060_000);
        assert_eq!(delayed.matched_notional_usd, original.matched_notional_usd);
        assert_eq!(
            delayed.replenished_notional_usd,
            original.replenished_notional_usd
        );
        assert_eq!(delayed.coverage, original.coverage);
        assert_eq!(delayed.independent_bins, original.independent_bins);
        assert_ne!(
            at_wall_now.status, "supported",
            "500ms transport age must not become fresh current-wall-clock evidence"
        );
    }

    #[test]
    fn passive_execution_source_watermark_rejects_true_lateness_despite_acceptable_transport_age() {
        let end = 1_060_000;
        let mut engine = recent_feed(end, 600);
        let mut reorder = ExecutionEventReorder::default();
        reorder.push(
            BufferedExecutionEvent::Book(book(end, 10.0)),
            end + 500,
            &mut engine,
        );
        reorder.push(
            BufferedExecutionEvent::Trade(trade(end - 150, AggressorSide::Sell)),
            end + 500,
            &mut engine,
        );
        let evidence = engine.evidence("BTC", end, 60);
        assert_ne!(evidence.status, "supported");
        assert!(evidence
            .reasons
            .iter()
            .any(|r| r.contains("late_beyond_reorder_watermark")));
    }

    #[test]
    fn passive_execution_idle_closes_only_the_known_source_batch_after_100ms() {
        let mut engine = PassiveExecutionTracker::default();
        let mut reorder = ExecutionEventReorder::default();
        reorder.push(
            BufferedExecutionEvent::Book(book(1_000_000, 10.0)),
            1_000_500,
            &mut engine,
        );
        reorder.push(
            BufferedExecutionEvent::Trade(trade(1_000_090, AggressorSide::Sell)),
            1_000_590,
            &mut engine,
        );
        reorder.push(
            BufferedExecutionEvent::Book(book(1_000_100, 10.0)),
            1_000_600,
            &mut engine,
        );
        reorder.flush_idle(1_000_699, &mut engine);
        assert!(engine
            .symbols
            .get("BTC")
            .is_none_or(|state| state.book.is_none()));
        reorder.flush_idle(1_000_700, &mut engine);
        assert_eq!(engine.symbols["BTC"].book.as_ref().unwrap().ts, 1_000_100);
        assert_eq!(
            engine.evidence("BTC", 1_000_100, 60).matched_notional_usd,
            60_000.0
        );
        reorder.flush_idle(1_005_000, &mut engine);
        assert_eq!(reorder.symbols["BTC"].committed_through_ms, 1_000_100);
    }

    #[test]
    fn passive_execution_future_source_never_processes_ahead_of_wall_clock() {
        let mut engine = PassiveExecutionTracker::default();
        let mut reorder = ExecutionEventReorder::default();
        reorder.push(
            BufferedExecutionEvent::Book(book(1_000_200, 10.0)),
            1_000_000,
            &mut engine,
        );
        reorder.push(
            BufferedExecutionEvent::Trade(trade(1_000_250, AggressorSide::Sell)),
            1_000_000,
            &mut engine,
        );
        reorder.push(
            BufferedExecutionEvent::Book(book(1_000_300, 10.0)),
            1_000_000,
            &mut engine,
        );
        reorder.flush_idle(1_000_150, &mut engine);
        assert!(engine
            .symbols
            .get("BTC")
            .is_none_or(|state| state.book.is_none()));
        assert!(reorder.symbols["BTC"].committed_through_ms <= 1_000_150);
        reorder.flush_idle(1_000_300, &mut engine);
        assert_eq!(engine.symbols["BTC"].book.as_ref().unwrap().ts, 1_000_300);
        assert_eq!(
            engine.evidence("BTC", 1_000_300, 60).matched_notional_usd,
            60_000.0
        );
    }

    #[test]
    fn passive_execution_reset_discards_overlapping_queued_windows_and_old_support() {
        let end = 1_060_000;
        let mut engine = recent_feed(end, 600);
        let mut reorder = ExecutionEventReorder::default();
        reorder.push(
            BufferedExecutionEvent::Book(book(end + 100, 10.0)),
            end + 100,
            &mut engine,
        );
        reorder.push(
            BufferedExecutionEvent::Trade(trade(end + 90, AggressorSide::Sell)),
            end + 110,
            &mut engine,
        );
        assert!(!reorder.symbols["BTC"].queue.is_empty());
        reorder.reset(&mut engine, "overlap_reset");
        assert!(reorder.symbols.is_empty());
        assert!(engine.symbols.is_empty());
        reorder.push(
            BufferedExecutionEvent::Book(book(end + 200, 10.0)),
            end + 200,
            &mut engine,
        );
        reorder.push(
            BufferedExecutionEvent::Trade(trade(end + 290, AggressorSide::Sell)),
            end + 290,
            &mut engine,
        );
        reorder.push(
            BufferedExecutionEvent::Book(book(end + 300, 10.0)),
            end + 300,
            &mut engine,
        );
        reorder.flush_idle(end + 450, &mut engine);
        let evidence = engine.evidence("BTC", end + 300, 60);
        assert_ne!(evidence.status, "supported");
        assert_eq!(evidence.matched_notional_usd, 60_000.0);
        assert_eq!(engine.symbols["BTC"].intervals.len(), 1);
        assert!(evidence.reasons.iter().any(|r| r.contains("overlap_reset")));
    }

    #[test]
    fn passive_execution_seen_cleanup_is_throttled_by_1000ms_source_progress() {
        let mut engine = PassiveExecutionTracker::default();
        let mut reorder = ExecutionEventReorder::default();
        reorder.push(
            BufferedExecutionEvent::Book(book(1_000_000, 10.0)),
            1_000_000,
            &mut engine,
        );
        let first_pruned = reorder.symbols["BTC"].pruned_seen_at_source_ms;
        for offset in 1..=900 {
            reorder.push(
                BufferedExecutionEvent::Trade(trade(1_000_000 + offset, AggressorSide::Sell)),
                1_000_000 + offset,
                &mut engine,
            );
        }
        assert_eq!(
            reorder.symbols["BTC"].pruned_seen_at_source_ms,
            first_pruned
        );
        reorder.push(
            BufferedExecutionEvent::Trade(trade(1_001_000, AggressorSide::Sell)),
            1_001_000,
            &mut engine,
        );
        assert_eq!(
            reorder.symbols["BTC"].pruned_seen_at_source_ms - first_pruned,
            1_000
        );
        assert!(reorder.symbols["BTC"].queue.len() <= MAX_REORDER_EVENTS);
        assert!(reorder.symbols["BTC"].seen.len() <= 20_000);
    }

    #[test]
    fn main_force_passive_replenishment_requires_matched_directional_executions() {
        for (side, passive) in [(AggressorSide::Sell, "buy"), (AggressorSide::Buy, "sell")] {
            let engine = feed(side, false, false);
            let value = engine.evidence("BTC", 1_060_000, 60);
            assert_eq!(value.status, "supported");
            assert_eq!(value.side, passive);
            assert!(value.independent_bins >= 3 && value.coverage >= 0.9);
            assert_eq!(
                value.matched_notional_usd,
                600.0 * if passive == "buy" { 60_000.0 } else { 60_001.0 }
            );
        }
        assert_ne!(
            feed(AggressorSide::Sell, false, true)
                .evidence("BTC", 1_060_000, 60)
                .status,
            "supported"
        );
    }

    #[test]
    fn main_force_passive_duplicates_future_and_reset_cannot_invent_evidence() {
        let mut engine = feed(AggressorSide::Sell, true, false);
        let plain = feed(AggressorSide::Sell, false, false);
        assert_eq!(
            engine.evidence("BTC", 1_060_000, 60).matched_notional_usd,
            plain.evidence("BTC", 1_060_000, 60).matched_notional_usd
        );
        assert_ne!(engine.evidence("BTC", 999_000, 60).status, "supported");
        assert_ne!(engine.evidence("ETH", 1_060_000, 60).status, "supported");
        assert_ne!(engine.evidence("BTC", 1_060_000, 900).status, "supported");
        engine.reset();
        assert_ne!(engine.evidence("BTC", 1_060_000, 60).status, "supported");
    }

    #[test]
    fn main_force_invalid_book_invalidates_prior_support_immediately() {
        let mut engine = feed(AggressorSide::Sell, false, false);
        let mut invalid = book(1_060_010, 10.0);
        invalid.bids.clear();
        engine.on_book(&invalid);
        assert_ne!(engine.evidence("BTC", 1_060_010, 60).status, "supported");
    }

    #[tokio::test]
    async fn main_force_passive_service_disconnect_and_lag_clear_evidence() {
        let bus = MarketDataBus::new(1);
        let service = PassiveExecutionService::new(bus.clone());
        service.start();
        service.engine.write().engine = feed(AggressorSide::Sell, false, false);
        bus.publish(MarketDataEvent::VenueHealth(
            crate::types::market::VenueHealth::disconnected(Venue::Binance, true),
        ));
        tokio::task::yield_now().await;
        assert!(service.engine.read().engine.symbols.is_empty());
        service.engine.write().engine = feed(AggressorSide::Sell, false, false);
        // Two records before the receiver runs exceed the capacity: loss must reset.
        let now = crate::normalizers::trade::now_ms();
        publish_execution_trade(&bus, trade(now, AggressorSide::Sell));
        publish_execution_trade(&bus, trade(now + 1, AggressorSide::Sell));
        tokio::task::yield_now().await;
        let evidence = service.evidence("BTC", 1_060_000, 60);
        assert_ne!(evidence.status, "supported");
        assert!(evidence
            .reasons
            .iter()
            .any(|r| r.contains("broadcast_lag_reset")));
        service.stop();
        assert!(service.task.read().is_none());
    }

    #[test]
    fn main_force_passive_cancel_missing_level_and_feed_gaps_are_not_refills() {
        for case in 0..3 {
            let mut engine = PassiveExecutionTracker::default();
            engine.on_book(&book(1_000_000, 10.0));
            for tick in 1..=600 {
                let at = 1_000_000 + tick * 100;
                if case != 0 {
                    engine.on_trade(&trade(at - 10, AggressorSide::Sell));
                }
                let mut next = book(at, if tick % 2 == 0 { 10.0 } else { 5.0 });
                if case == 1 {
                    next.bids.clear();
                }
                if case != 2 || tick % 30 == 0 {
                    engine.on_book(&next);
                }
            }
            assert_ne!(
                engine.evidence("BTC", 1_060_000, 60).status,
                "supported",
                "case={case}"
            );
        }
    }
}
