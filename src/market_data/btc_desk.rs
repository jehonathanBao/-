//! Bounded, read-only BTCUSDT display projection of the independent desk source bus.
//! All quantities here are aggregate total `q`, including RPI. The upstream
//! normalized execution trade uses `nq`; it is never used for these sums.
use super::{
    desk_stream::{
        DeskChannel, DeskClockDiagnostic, DeskReason, DeskStreamEvent, DeskSymbol, DeskTrade,
        MAX_SOURCE_LEAD_MS,
    },
    event_bus::MarketDataBus,
    execution_stream::VisibleExecutionBook,
};
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
};

const RETAIN_MS: i64 = 3_600_000;
const FRESH_MS: i64 = 10_000;
const MAX_SECONDS: usize = 3_602;
const MAX_TAPE: usize = 64;
const MAX_PENDING_PER_CHANNEL: usize = 1_024;

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskFlow {
    pub buy_btc: f64,
    pub sell_btc: f64,
    pub net_btc: f64,
}
impl DeskFlow {
    fn add(&mut self, other: &Self) -> bool {
        let buy = self.buy_btc + other.buy_btc;
        let sell = self.sell_btc + other.sell_btc;
        if !buy.is_finite() || !sell.is_finite() {
            return false;
        }
        self.buy_btc = buy;
        self.sell_btc = sell;
        self.net_btc = self.buy_btc - self.sell_btc;
        true
    }
}
#[derive(Default)]
struct Second {
    bands: [DeskFlow; 3],
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskBand {
    key: &'static str,
    #[serde(flatten)]
    flow: DeskFlow,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskWindow {
    window_sec: i64,
    start_at_ms: i64,
    end_at_ms: i64,
    status: &'static str,
    observed_duration_ms: i64,
    pub all: DeskFlow,
    buckets: Vec<DeskBand>,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskPrint {
    id: String,
    event_at_ms: i64,
    received_at_ms: i64,
    side: &'static str,
    price: f64,
    quantity_btc: f64,
    notional_usd: f64,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskQuote {
    mid: Option<f64>,
    source_at_ms: Option<i64>,
    received_at_ms: Option<i64>,
    status: &'static str,
    source: &'static str,
}
impl Default for DeskQuote {
    fn default() -> Self {
        Self {
            mid: None,
            source_at_ms: None,
            received_at_ms: None,
            status: "unavailable",
            source: "binance_public_book_mid",
        }
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskCvdPoint {
    at_ms: i64,
    all_btc: f64,
    large_btc: f64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskCvd {
    start_at_ms: Option<i64>,
    end_at_ms: i64,
    points: Vec<DeskCvdPoint>,
    basis: &'static str,
    status: &'static str,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeskThresholds {
    small_below_usd: f64,
    large_from_usd: f64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeskClockPolicy {
    version: u8,
    time_basis: &'static str,
    max_source_lead_ms: i64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskSnapshot {
    version: &'static str,
    symbol: &'static str,
    venue: &'static str,
    market: &'static str,
    quantity_basis: &'static str,
    threshold_version: &'static str,
    clock_policy: DeskClockPolicy,
    thresholds: DeskThresholds,
    read_only: bool,
    analysis_only: bool,
    execution_enabled: bool,
    pub enabled: bool,
    server_time_ms: i64,
    as_of_ms: i64,
    pub session_started_at_ms: Option<i64>,
    pub gap_count: u64,
    last_gap_at_ms: Option<i64>,
    pub diagnostics: DeskDiagnostics,
    pub windows: Vec<DeskWindow>,
    quote: DeskQuote,
    tape: Vec<DeskPrint>,
    cvd: DeskCvd,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskDiagnostics {
    trade_gap_count: u64,
    quote_invalid_count: u64,
    duplicate_count: u64,
    clock_lead_deferred_count: u64,
    pending_count: usize,
    reasons: Vec<DeskReasonCount>,
    last_trade_gap_reason: Option<DeskReason>,
    last_quote_invalid_reason: Option<DeskReason>,
    last_invalid_clock: Option<DeskClockDiagnostic>,
}
#[derive(Clone, Serialize)]
struct DeskReasonCount {
    reason: DeskReason,
    count: u64,
}

#[derive(Default)]
pub struct DeskState {
    seconds: BTreeMap<i64, Second>,
    tape: VecDeque<DeskPrint>,
    quote: DeskQuote,
    quote_valid: bool,
    epoch: Option<u64>,
    quote_epoch: Option<u64>,
    last_trade: Option<DeskTrade>,
    reason_counts: [u64; 12],
    pending_trades: VecDeque<DeskTrade>,
    pending_quotes: VecDeque<VisibleExecutionBook>,
    clock_lead_deferred_count: u64,
    quote_invalid_count: u64,
    duplicate_count: u64,
    last_trade_gap_reason: Option<DeskReason>,
    last_quote_invalid_reason: Option<DeskReason>,
    last_invalid_clock: Option<DeskClockDiagnostic>,
    last_id: Option<u64>,
    last_trade_at_ms: Option<i64>,
    last_trade_received_at_ms: Option<i64>,
    session_started_at_ms: Option<i64>,
    gap_count: u64,
    last_gap_at_ms: Option<i64>,
    generation: u64,
}

impl DeskState {
    fn record_reason(&mut self, reason: DeskReason) {
        self.reason_counts[reason as usize] = self.reason_counts[reason as usize].saturating_add(1);
    }
    fn invalidate_quote(&mut self, reason: DeskReason) {
        self.pending_quotes.clear();
        self.quote_valid = false;
        self.quote_invalid_count = self.quote_invalid_count.saturating_add(1);
        self.last_quote_invalid_reason = Some(reason);
        self.record_reason(reason);
    }
    fn gap(&mut self, at: i64, reason: DeskReason) {
        self.pending_trades.clear();
        self.seconds.clear();
        self.tape.clear();
        self.session_started_at_ms = None;
        self.last_trade_received_at_ms = None;
        self.last_trade_gap_reason = Some(reason);
        self.record_reason(reason);
        self.gap_count = self.gap_count.saturating_add(1);
        self.last_gap_at_ms = Some(at);
    }
    fn adopt_epoch(&mut self, epoch: u64, at: i64) -> bool {
        if epoch == 0 || self.epoch.is_some_and(|current| epoch < current) {
            return false;
        }
        if self.epoch.is_some_and(|current| epoch > current) {
            self.gap(at, DeskReason::ChannelReset);
            self.last_id = None;
            self.last_trade_at_ms = None;
        }
        self.epoch = Some(epoch);
        true
    }
    pub fn ingest(&mut self, event: impl Into<DeskStreamEvent>, now: i64) {
        match event.into() {
            DeskStreamEvent::Invalidate {
                channel,
                symbol,
                epoch,
                received_at_ms,
                reason,
            } => {
                if symbol.is_some_and(|symbol| symbol != DeskSymbol::Btc)
                    || epoch == 0
                    || received_at_ms <= 0
                    || received_at_ms > now
                {
                    return;
                }
                match channel {
                    DeskChannel::Trades if self.epoch.is_none_or(|old| epoch >= old) => {
                        self.gap(received_at_ms, reason);
                        self.epoch = Some(epoch);
                        self.last_id = None;
                        self.last_trade_at_ms = None;
                        self.last_trade = None;
                    }
                    DeskChannel::Quotes if self.quote_epoch.is_none_or(|old| epoch >= old) => {
                        self.invalidate_quote(reason);
                        self.quote_epoch = Some(epoch);
                    }
                    _ => {}
                }
            }
            DeskStreamEvent::ClockRejected {
                channel,
                symbol,
                epoch,
                event_at_ms,
                transaction_at_ms,
                received_at_ms,
            } => {
                let current = match channel {
                    DeskChannel::Trades => self.epoch,
                    DeskChannel::Quotes => self.quote_epoch,
                };
                if symbol.is_some_and(|symbol| symbol != DeskSymbol::Btc)
                    || epoch == 0
                    || current.is_some_and(|old| epoch < old)
                {
                    return;
                }
                self.last_invalid_clock = Some(DeskClockDiagnostic::new(
                    channel,
                    event_at_ms,
                    transaction_at_ms,
                    received_at_ms,
                    now,
                ));
                match channel {
                    DeskChannel::Trades => {
                        self.gap(now, DeskReason::InvalidClock);
                        self.epoch = Some(epoch);
                        self.last_id = None;
                        self.last_trade_at_ms = None;
                        self.last_trade = None;
                    }
                    DeskChannel::Quotes => {
                        self.invalidate_quote(DeskReason::InvalidClock);
                        self.quote_epoch = Some(epoch);
                    }
                }
            }
            DeskStreamEvent::Trade(t) => self.trade(t, now),
            DeskStreamEvent::Quote(b) => self.book(b, now),
        }
    }
    fn trade(&mut self, t: DeskTrade, now: i64) {
        if t.trade.symbol != "BTC-PERP" && t.provenance.provider_symbol != "BTCUSDT" {
            return;
        }
        if self.epoch.is_some_and(|epoch| t.provenance.epoch < epoch) {
            return;
        }
        let notional = t.total_quantity * t.trade.price;
        if !t.valid(now)
            || !notional.is_finite()
            || notional <= 0.0
            || t.trade.symbol != "BTC-PERP"
            || t.provenance.provider_symbol != "BTCUSDT"
        {
            let clock_invalid =
                !t.provenance
                    .valid_for(t.trade.venue, &t.trade.symbol, t.trade.ts, now);
            if clock_invalid {
                self.last_invalid_clock = Some(DeskClockDiagnostic::new(
                    DeskChannel::Trades,
                    Some(t.provenance.event_time_ms),
                    Some(t.provenance.transaction_time_ms),
                    t.provenance.received_at_ms,
                    now,
                ));
            }
            self.gap(
                now,
                if clock_invalid {
                    DeskReason::InvalidClock
                } else {
                    DeskReason::InvalidSource
                },
            );
            return;
        }
        if !self.adopt_epoch(t.provenance.epoch, now) {
            return;
        }
        self.drain_trades(now);
        if t.trade.ts > now || !self.pending_trades.is_empty() {
            if self.pending_trades.len() == MAX_PENDING_PER_CHANNEL {
                self.gap(now, DeskReason::PendingOverflow);
                return;
            }
            if t.trade.ts > now {
                self.clock_lead_deferred_count = self.clock_lead_deferred_count.saturating_add(1);
            }
            self.pending_trades.push_back(t);
            return;
        }
        self.publish_trade(t, now);
    }
    fn publish_trade(&mut self, t: DeskTrade, now: i64) {
        let notional = t.total_quantity * t.trade.price;
        let id = t
            .trade
            .trade_id
            .as_deref()
            .and_then(|id| id.parse::<u64>().ok())
            .expect("validated aggregate ID");
        if self.last_id == Some(id) {
            if self
                .last_trade
                .as_ref()
                .is_some_and(|old| old.same_identity(&t))
            {
                self.duplicate_count = self.duplicate_count.saturating_add(1);
            } else {
                self.gap(now, DeskReason::ConflictingDuplicate);
            }
            return;
        }
        if self.last_id.is_some_and(|last| id < last)
            || self.last_trade_at_ms.is_some_and(|last| t.trade.ts < last)
            || self
                .last_trade_received_at_ms
                .is_some_and(|last| t.provenance.received_at_ms < last)
        {
            self.gap(now, DeskReason::OutOfOrder);
            return;
        }
        if self
            .last_id
            .is_some_and(|last| last.checked_add(1) != Some(id))
        {
            self.gap(now, DeskReason::IdGap);
        }
        self.last_trade = Some(t.clone());
        self.last_id = Some(id);
        self.last_trade_at_ms = Some(t.trade.ts);
        self.last_trade_received_at_ms = Some(t.provenance.received_at_ms);
        self.session_started_at_ms.get_or_insert(t.trade.ts);
        let second = t.trade.ts.div_euclid(1_000) * 1_000;
        let band = if notional < 25_000.0 {
            0
        } else if notional < 150_000.0 {
            1
        } else {
            2
        };
        let flow = &mut self.seconds.entry(second).or_default().bands[band];
        match t.trade.aggressor_side {
            crate::types::market::AggressorSide::Buy => flow.buy_btc += t.total_quantity,
            crate::types::market::AggressorSide::Sell => flow.sell_btc += t.total_quantity,
        }
        flow.net_btc = flow.buy_btc - flow.sell_btc;
        // Fail closed on numeric overflow rather than serializing non-finite sums.
        if !flow.buy_btc.is_finite() || !flow.sell_btc.is_finite() {
            self.gap(now, DeskReason::NumericOverflow);
            return;
        }
        if band == 2 {
            self.tape.push_front(DeskPrint {
                id: id.to_string(),
                event_at_ms: t.trade.ts,
                received_at_ms: t.provenance.received_at_ms,
                side: match t.trade.aggressor_side {
                    crate::types::market::AggressorSide::Buy => "buy",
                    crate::types::market::AggressorSide::Sell => "sell",
                },
                price: t.trade.price,
                quantity_btc: t.total_quantity,
                notional_usd: notional,
            });
            self.tape.truncate(MAX_TAPE);
        }
        let retain_from = second - RETAIN_MS - 1_000;
        while self
            .seconds
            .first_key_value()
            .is_some_and(|(at, _)| *at < retain_from)
            || self.seconds.len() > MAX_SECONDS
        {
            self.seconds.pop_first();
        }
    }
    fn book(&mut self, b: VisibleExecutionBook, now: i64) {
        if b.book.symbol != "BTC-PERP" && b.provenance.provider_symbol != "BTCUSDT" {
            return;
        }
        if self
            .quote_epoch
            .is_some_and(|epoch| b.provenance.epoch < epoch)
        {
            return;
        }
        let mid = b.book.best_bid / 2.0 + b.book.best_ask / 2.0;
        let clock_valid = b
            .provenance
            .valid_for(b.book.venue, &b.book.symbol, b.book.ts, now);
        let valid = b.valid(now)
            && b.book.symbol == "BTC-PERP"
            && b.provenance.provider_symbol == "BTCUSDT"
            && b.book.best_bid.is_finite()
            && b.book.best_bid > 0.0
            && b.book.best_ask.is_finite()
            && b.book.best_ask > b.book.best_bid
            && mid.is_finite()
            && b.book.mid.is_finite()
            && (b.book.mid - mid).abs() <= mid * 1e-9;
        if !valid {
            if !clock_valid {
                self.last_invalid_clock = Some(DeskClockDiagnostic::new(
                    DeskChannel::Quotes,
                    Some(b.provenance.event_time_ms),
                    Some(b.provenance.transaction_time_ms),
                    b.provenance.received_at_ms,
                    now,
                ));
            }
            self.invalidate_quote(if clock_valid {
                DeskReason::InvalidSource
            } else {
                DeskReason::InvalidClock
            });
            return;
        }
        if self
            .quote_epoch
            .is_some_and(|epoch| b.provenance.epoch > epoch)
        {
            self.invalidate_quote(DeskReason::ChannelReset);
        }
        self.quote_epoch = Some(b.provenance.epoch);
        self.drain_quotes(now);
        if b.book.ts > now || !self.pending_quotes.is_empty() {
            if self.pending_quotes.len() == MAX_PENDING_PER_CHANNEL {
                self.invalidate_quote(DeskReason::PendingOverflow);
                return;
            }
            if b.book.ts > now {
                self.clock_lead_deferred_count = self.clock_lead_deferred_count.saturating_add(1);
            }
            self.pending_quotes.push_back(b);
            return;
        }
        self.publish_quote(b);
    }
    fn publish_quote(&mut self, b: VisibleExecutionBook) {
        if self.quote.source_at_ms.is_some_and(|old| b.book.ts <= old)
            || self
                .quote
                .received_at_ms
                .is_some_and(|old| b.provenance.received_at_ms < old)
        {
            self.invalidate_quote(DeskReason::InvalidSource);
            return;
        }
        let mid = b.book.best_bid / 2.0 + b.book.best_ask / 2.0;
        self.quote = DeskQuote {
            mid: Some(mid),
            source_at_ms: Some(b.book.ts),
            received_at_ms: Some(b.provenance.received_at_ms),
            status: "fresh",
            source: "binance_public_book_mid",
        };
        self.quote_valid = true;
    }
    fn drain_trades(&mut self, now: i64) {
        while self
            .pending_trades
            .front()
            .is_some_and(|t| t.trade.ts <= now)
        {
            let trade = self.pending_trades.pop_front().expect("pending trade");
            // A paused consumer must not renew stale coverage when it wakes.
            if !trade.valid(now) {
                self.last_invalid_clock = Some(DeskClockDiagnostic::new(
                    DeskChannel::Trades,
                    Some(trade.provenance.event_time_ms),
                    Some(trade.provenance.transaction_time_ms),
                    trade.provenance.received_at_ms,
                    now,
                ));
                self.gap(now, DeskReason::InvalidClock);
                break;
            }
            self.publish_trade(trade, now);
        }
    }
    fn drain_quotes(&mut self, now: i64) {
        while self
            .pending_quotes
            .front()
            .is_some_and(|b| b.book.ts <= now)
        {
            let book = self.pending_quotes.pop_front().expect("pending quote");
            if !book.valid(now) {
                self.last_invalid_clock = Some(DeskClockDiagnostic::new(
                    DeskChannel::Quotes,
                    Some(book.provenance.event_time_ms),
                    Some(book.provenance.transaction_time_ms),
                    book.provenance.received_at_ms,
                    now,
                ));
                self.invalidate_quote(DeskReason::InvalidClock);
                break;
            }
            self.publish_quote(book);
        }
    }
    /// Explicit local-clock advance; snapshots themselves stay deterministic and read-only.
    pub fn drain_pending(&mut self, now: i64) {
        self.drain_trades(now);
        self.drain_quotes(now);
    }
    fn status(&self, now: i64, enabled: bool, observed: i64, required: i64) -> &'static str {
        if !enabled || self.session_started_at_ms.is_none() {
            "unavailable"
        } else if self
            .last_trade_received_at_ms
            .is_none_or(|at| now < at || now - at > FRESH_MS)
            || self
                .last_trade_at_ms
                .is_none_or(|at| now < at || now - at > FRESH_MS)
        {
            "stale"
        } else if observed < required {
            "warming_up"
        } else {
            "fresh"
        }
    }
    pub fn snapshot(&self, now: i64, enabled: bool) -> DeskSnapshot {
        let end = now.div_euclid(1_000) * 1_000;
        let session = enabled
            .then_some(self.session_started_at_ms)
            .flatten()
            .filter(|at| *at <= now);
        let windows = [60, 300, 3_600]
            .into_iter()
            .map(|sec| {
                let start = end - sec * 1_000;
                let observed = session.map_or(0, |at| (end - at.max(start)).clamp(0, sec * 1_000));
                let mut bands: [DeskFlow; 3] = Default::default();
                let mut numeric_valid = true;
                if enabled {
                    for (_, second) in self.seconds.range(start..end) {
                        for (sum, flow) in bands.iter_mut().zip(&second.bands) {
                            numeric_valid &= sum.add(flow);
                        }
                    }
                }
                let mut all = DeskFlow::default();
                for flow in &bands {
                    numeric_valid &= all.add(flow);
                }
                if !numeric_valid {
                    bands = Default::default();
                    all = Default::default();
                }
                DeskWindow {
                    window_sec: sec,
                    start_at_ms: start,
                    end_at_ms: end,
                    status: if numeric_valid {
                        self.status(now, enabled, observed, sec * 1_000)
                    } else {
                        "unavailable"
                    },
                    observed_duration_ms: observed,
                    all,
                    buckets: ["small", "medium", "large"]
                        .into_iter()
                        .zip(bands)
                        .map(|(key, flow)| DeskBand { key, flow })
                        .collect(),
                }
            })
            .collect();
        let mut quote = self.quote.clone();
        if quote.source_at_ms.is_some_and(|at| at > now) {
            quote = DeskQuote::default();
        }
        quote.status = if quote.mid.is_none() {
            "unavailable"
        } else if enabled
            && self.quote_valid
            && quote
                .source_at_ms
                .is_some_and(|at| at <= now && now - at <= FRESH_MS)
            && quote
                .received_at_ms
                .is_some_and(|at| at <= now && now - at <= FRESH_MS)
        {
            "fresh"
        } else {
            "stale"
        };
        let cvd_start = session
            .filter(|at| *at < end)
            .map(|at| at.max(end - RETAIN_MS));
        let mut points = Vec::new();
        let mut all = DeskFlow::default();
        let mut large = DeskFlow::default();
        let mut cvd_numeric_valid = true;
        if let Some(start) = cvd_start {
            // Display at most 62 points: actual retained origin (zero), UTC
            // minute boundaries, and the final complete-second cutoff. Every
            // admitted second still contributes to both cumulative sums.
            points.push(DeskCvdPoint {
                at_ms: start,
                all_btc: 0.0,
                large_btc: 0.0,
            });
            let mut cursor = start.div_euclid(1_000) * 1_000;
            let mut boundary = (start.div_euclid(60_000) + 1) * 60_000;
            loop {
                let target = boundary.min(end);
                for (_, second) in self.seconds.range(cursor..target) {
                    for flow in &second.bands {
                        cvd_numeric_valid &= all.add(flow);
                    }
                    cvd_numeric_valid &= large.add(&second.bands[2]);
                }
                if !cvd_numeric_valid {
                    points.clear();
                    break;
                }
                points.push(DeskCvdPoint {
                    at_ms: target,
                    all_btc: all.net_btc,
                    large_btc: large.net_btc,
                });
                if target == end {
                    break;
                }
                cursor = target;
                boundary += 60_000;
            }
        }
        let cvd_observed = cvd_start.map_or(0, |at| end - at);
        DeskSnapshot {
            version: "btc_desk_v1",
            symbol: "BTCUSDT",
            venue: "binance",
            market: "usd_m_perpetual",
            quantity_basis: "aggregate_total_q_including_rpi",
            threshold_version: "usd_notional_25k_150k_v1",
            clock_policy: DeskClockPolicy {
                version: 1,
                time_basis: "native_transaction_time",
                max_source_lead_ms: MAX_SOURCE_LEAD_MS,
            },
            thresholds: DeskThresholds {
                small_below_usd: 25_000.0,
                large_from_usd: 150_000.0,
            },
            read_only: true,
            analysis_only: true,
            execution_enabled: false,
            enabled,
            server_time_ms: now,
            as_of_ms: end,
            session_started_at_ms: session,
            gap_count: self.gap_count,
            last_gap_at_ms: self.last_gap_at_ms,
            diagnostics: DeskDiagnostics {
                trade_gap_count: self.gap_count,
                quote_invalid_count: self.quote_invalid_count,
                duplicate_count: self.duplicate_count,
                clock_lead_deferred_count: self.clock_lead_deferred_count,
                pending_count: self.pending_trades.len() + self.pending_quotes.len(),
                reasons: DeskReason::ALL
                    .iter()
                    .map(|reason| DeskReasonCount {
                        reason: *reason,
                        count: self.reason_counts[*reason as usize],
                    })
                    .collect(),
                last_trade_gap_reason: self.last_trade_gap_reason,
                last_quote_invalid_reason: self.last_quote_invalid_reason,
                last_invalid_clock: self.last_invalid_clock.clone(),
            },
            windows,
            quote,
            tape: if enabled {
                self.tape
                    .iter()
                    .filter(|t| t.event_at_ms >= end - RETAIN_MS && t.event_at_ms < end)
                    .cloned()
                    .collect()
            } else {
                Vec::new()
            },
            cvd: DeskCvd {
                start_at_ms: cvd_start,
                end_at_ms: end,
                points,
                basis: "retained_session_up_to_1h",
                status: if cvd_numeric_valid {
                    self.status(now, enabled, cvd_observed, 60_000)
                } else {
                    "unavailable"
                },
            },
        }
    }
}

#[derive(Clone)]
pub struct BtcDeskService {
    bus: MarketDataBus,
    configured: bool,
    state: Arc<RwLock<DeskState>>,
    task: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
}
impl BtcDeskService {
    pub fn new(bus: MarketDataBus, configured: bool) -> Self {
        Self {
            bus,
            configured,
            state: Default::default(),
            task: Default::default(),
        }
    }
    pub fn start(&self) {
        let mut task = self.task.lock();
        if !self.configured || task.is_some() {
            return;
        }
        let mut rx = self.bus.subscribe_desk();
        let state = self.state.clone();
        let generation = {
            let mut s = state.write();
            s.generation = s.generation.wrapping_add(1);
            s.epoch = Some(self.bus.desk_epoch(DeskChannel::Trades));
            s.quote_epoch = Some(self.bus.desk_epoch(DeskChannel::Quotes));
            s.last_trade = None;
            s.last_id = None;
            s.last_trade_at_ms = None;
            s.seconds.clear();
            s.tape.clear();
            s.session_started_at_ms = None;
            s.last_trade_received_at_ms = None;
            s.quote_valid = false;
            s.pending_trades.clear();
            s.pending_quotes.clear();
            s.generation
        };
        *task = Some(tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_millis(5));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                let received = tokio::select! {
                    // Apply already queued resets/lag before a timer release.
                    biased;
                    event = rx.recv() => event,
                    _ = tick.tick() => {
                        let mut s = state.write();
                        if s.generation != generation {
                            break;
                        }
                        s.drain_pending(crate::normalizers::trade::now_ms());
                        continue;
                    }
                };
                match received {
                    Ok(event) => {
                        let mut s = state.write();
                        if s.generation != generation {
                            break;
                        }
                        let now = crate::normalizers::trade::now_ms();
                        s.ingest(event, now);
                        // Ready ETH or opposite-channel traffic must also advance
                        // deferred BTC data, even while the timer branch is busy.
                        s.drain_pending(now);
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        let mut s = state.write();
                        if s.generation != generation {
                            break;
                        }
                        s.gap(crate::normalizers::trade::now_ms(), DeskReason::ReceiverLag);
                        s.invalidate_quote(DeskReason::ReceiverLag);
                        s.last_id = None;
                        s.last_trade_at_ms = None;
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        let mut s = state.write();
                        if s.generation == generation {
                            s.gap(
                                crate::normalizers::trade::now_ms(),
                                DeskReason::StreamClosed,
                            );
                            s.invalidate_quote(DeskReason::StreamClosed);
                        }
                        break;
                    }
                }
            }
        }));
    }
    pub fn stop(&self) {
        let mut task = self.task.lock();
        if let Some(handle) = task.take() {
            handle.abort();
            let mut s = self.state.write();
            s.generation = s.generation.wrapping_add(1);
            s.gap(crate::normalizers::trade::now_ms(), DeskReason::ServiceStop);
            s.invalidate_quote(DeskReason::ServiceStop);
            s.last_id = None;
            s.last_trade_at_ms = None;
        }
    }
    pub fn snapshot(&self, _now: i64) -> DeskSnapshot {
        let running = self.configured
            && self
                .task
                .lock()
                .as_ref()
                .is_some_and(|task| !task.is_finished());
        let state = self.state.read();
        // Capture the wall clock only after the state lock: a concurrent release
        // can never appear in a snapshot carrying an earlier server timestamp.
        state.snapshot(crate::normalizers::trade::now_ms(), running)
    }
}

#[cfg(test)]
impl From<super::execution_stream::ExecutionStreamEvent> for DeskStreamEvent {
    fn from(event: super::execution_stream::ExecutionStreamEvent) -> Self {
        use super::execution_stream::ExecutionStreamEvent;
        match event {
            ExecutionStreamEvent::Trade(t) => {
                let mut trade = t.trade;
                trade.size_btc = t.total_quantity;
                trade.size_usd = t.total_quantity * trade.price;
                Self::Trade(DeskTrade {
                    trade,
                    provenance: t.provenance,
                    total_quantity: t.total_quantity,
                })
            }
            ExecutionStreamEvent::Book(b) => Self::Quote(b),
            ExecutionStreamEvent::Reset {
                epoch,
                received_at_ms,
                ..
            } => Self::Invalidate {
                channel: DeskChannel::Trades,
                symbol: None,
                epoch,
                received_at_ms,
                reason: DeskReason::ChannelReset,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market_data::execution_stream::{
        ExecutionMarket, ExecutionProvenance, ExecutionStreamEvent, VisibleExecutionTrade,
    };
    use crate::types::market::{AggressorSide, NormalizedBook, NormalizedTrade, Venue};

    fn provenance(at: i64) -> ExecutionProvenance {
        ExecutionProvenance {
            market: ExecutionMarket::BinanceUsdsPerpetual,
            provider_symbol: "BTCUSDT".into(),
            epoch: 1,
            received_at_ms: at,
            event_time_ms: at,
            transaction_time_ms: at,
        }
    }
    fn trade(id: u64, at: i64, q: f64, nq: f64, side: AggressorSide) -> ExecutionStreamEvent {
        ExecutionStreamEvent::Trade(VisibleExecutionTrade {
            trade: NormalizedTrade {
                venue: Venue::Binance,
                symbol: "BTC-PERP".into(),
                ts: at,
                price: 100_000.0,
                size_btc: nq,
                size_usd: nq * 100_000.0,
                aggressor_side: side,
                trade_id: Some(id.to_string()),
            },
            provenance: provenance(at),
            total_quantity: q,
            normal_quantity: nq,
        })
    }
    fn book(at: i64) -> ExecutionStreamEvent {
        ExecutionStreamEvent::Book(VisibleExecutionBook {
            book: NormalizedBook {
                venue: Venue::Binance,
                symbol: "BTC-PERP".into(),
                ts: at,
                best_bid: 99_999.0,
                best_ask: 100_001.0,
                bids: vec![(99_999.0, 1.0)],
                asks: vec![(100_001.0, 1.0)],
                mid: 100_000.0,
                spread_bps: 0.2,
                bid_depth_btc_10bps: 1.0,
                ask_depth_btc_10bps: 1.0,
                bid_depth_usd_10bps: 100_000.0,
                ask_depth_usd_10bps: 100_000.0,
                imbalance_10bps: 0.0,
            },
            provenance: provenance(at),
            first_update_id: 1,
            final_update_id: 2,
            previous_final_update_id: 1,
        })
    }
    fn value(state: &DeskState, now: i64) -> serde_json::Value {
        serde_json::to_value(state.snapshot(now, true)).unwrap()
    }

    fn lead_trade(id: u64, received: i64, lead: i64) -> DeskStreamEvent {
        let mut event =
            DeskStreamEvent::from(trade(id, received + lead, 2.0, 0.1, AggressorSide::Buy));
        if let DeskStreamEvent::Trade(row) = &mut event {
            row.provenance.received_at_ms = received;
            row.provenance.event_time_ms = received + lead;
        }
        event
    }

    fn lead_quote(received: i64, lead: i64) -> DeskStreamEvent {
        let mut event = DeskStreamEvent::from(book(received + lead));
        if let DeskStreamEvent::Quote(row) = &mut event {
            row.provenance.received_at_ms = received;
            row.provenance.event_time_ms = received + 1_000;
        }
        event
    }

    #[test]
    fn btc_desk_clock_policy_drain_preserves_native_clocks_and_arrival_order() {
        let mut state = DeskState::default();
        state.ingest(lead_trade(1, 100_000, 1_000), 100_000);
        state.ingest(lead_trade(2, 100_000, 1_000), 100_000);
        state.ingest(lead_quote(100_000, 1_000), 100_000);
        assert_eq!(value(&state, 100_000)["diagnostics"]["pendingCount"], 3);
        state.drain_pending(100_999);
        assert!(state.session_started_at_ms.is_none());
        assert!(state.quote.mid.is_none());
        state.drain_pending(101_000);
        assert_eq!(state.last_id, Some(2));
        let last = state.last_trade.as_ref().unwrap();
        assert_eq!(last.provenance.received_at_ms, 100_000);
        assert_eq!(last.provenance.transaction_time_ms, 101_000);
        assert_eq!(last.provenance.event_time_ms, 101_000);
        let v = value(&state, 102_000);
        assert_eq!(v["gapCount"], 0);
        assert_eq!(v["windows"][0]["all"]["buyBtc"], 4.0);
        assert_eq!(v["quote"]["sourceAtMs"], 101_000);
        assert_eq!(v["quote"]["receivedAtMs"], 100_000);
        assert_eq!(v["tape"][0]["id"], "2");
        assert_eq!(v["tape"][0]["eventAtMs"], 101_000);
        assert_eq!(v["tape"][0]["receivedAtMs"], 100_000);
        assert_eq!(v["diagnostics"]["clockLeadDeferredCount"], 3);
        assert_eq!(v["diagnostics"]["pendingCount"], 0);
        assert!(v["diagnostics"]["lastInvalidClock"].is_null());
        assert_eq!(value(&state, 100_999)["quote"]["status"], "unavailable");
        assert!(value(&state, 100_999)["sessionStartedAtMs"].is_null());
    }

    #[test]
    fn btc_desk_clock_policy_resets_clear_only_matching_btc_channel_pending() {
        for channel in [DeskChannel::Trades, DeskChannel::Quotes] {
            let mut state = DeskState::default();
            state.ingest(lead_trade(1, 100_000, 1_000), 100_000);
            state.ingest(lead_quote(100_000, 1_000), 100_000);
            let reset = |symbol| DeskStreamEvent::Invalidate {
                channel,
                symbol,
                epoch: 1,
                received_at_ms: 100_000,
                reason: DeskReason::ChannelReset,
            };
            state.ingest(reset(Some(DeskSymbol::Eth)), 100_000);
            assert_eq!(value(&state, 100_000)["diagnostics"]["pendingCount"], 2);
            state.ingest(reset(Some(DeskSymbol::Btc)), 100_000);
            assert_eq!(value(&state, 100_000)["diagnostics"]["pendingCount"], 1);
            state.drain_pending(101_000);
            match channel {
                DeskChannel::Trades => {
                    assert!(state.session_started_at_ms.is_none());
                    assert_eq!(state.quote.source_at_ms, Some(101_000));
                }
                DeskChannel::Quotes => {
                    assert!(state.quote.mid.is_none());
                    assert_eq!(state.session_started_at_ms, Some(101_000));
                }
            }
        }
    }

    #[test]
    fn btc_desk_clock_policy_real_gap_and_stalled_consumer_discard_pending() {
        let mut state = DeskState::default();
        for id in [1, 3, 4] {
            state.ingest(lead_trade(id, 100_000, 1_000), 100_000);
        }
        state.drain_pending(101_000);
        assert_eq!(state.last_id, Some(3));
        assert!(state.pending_trades.is_empty());
        assert_eq!(state.gap_count, 1);
        assert_eq!(value(&state, 102_000)["windows"][0]["all"]["buyBtc"], 2.0);
        let mut state = DeskState::default();
        state.ingest(lead_trade(1, 100_000, 1), 100_000);
        state.ingest(lead_quote(100_000, 1), 100_000);
        state.drain_pending(105_001);
        let v = value(&state, 105_001);
        assert_eq!(v["diagnostics"]["pendingCount"], 0);
        assert!(v["sessionStartedAtMs"].is_null());
        assert!(v["quote"]["mid"].is_null());
        assert_eq!(v["diagnostics"]["lastInvalidClock"]["receiveAgeMs"], 5_001);
    }

    #[test]
    fn btc_desk_clock_policy_defers_actual_one_ms_lead_without_a_gap() {
        let mut state = DeskState::default();
        let mut event = lead_trade(1, 1_792_945_570_461, 1);
        if let DeskStreamEvent::Trade(row) = &mut event {
            row.provenance.event_time_ms += 1;
        }
        state.ingest(event, 1_792_945_570_461);
        let v = value(&state, 1_792_945_570_461);
        assert_eq!(v["gapCount"], 0);
        assert!(v["sessionStartedAtMs"].is_null());
        assert_eq!(v["diagnostics"]["clockLeadDeferredCount"], 1);
        assert_eq!(v["diagnostics"]["pendingCount"], 1);
        assert_eq!(
            v["clockPolicy"],
            serde_json::json!({
                "version": 1, "timeBasis": "native_transaction_time", "maxSourceLeadMs": 1000
            })
        );
    }

    #[test]
    fn btc_desk_clock_policy_accepts_bound_and_rejects_excess_native_lead() {
        for (lead, gaps, pending) in [(1, 0, 1), (1_000, 0, 1), (1_001, 1, 0)] {
            let mut state = DeskState::default();
            state.ingest(lead_trade(1, 100_000, lead), 100_000);
            let v = value(&state, 100_000);
            assert_eq!(v["gapCount"], gaps, "lead {lead}");
            assert_eq!(v["diagnostics"]["pendingCount"], pending, "lead {lead}");
            assert_eq!(
                v["diagnostics"]["lastInvalidClock"].is_null(),
                lead <= 1_000
            );
        }
    }

    #[test]
    fn btc_desk_clock_policy_pending_capacity_is_bounded_and_fails_closed() {
        let mut state = DeskState::default();
        for id in 1..=1_024 {
            state.ingest(lead_trade(id, 100_000, 1_000), 100_000);
        }
        assert_eq!(value(&state, 100_000)["diagnostics"]["pendingCount"], 1_024);
        state.ingest(lead_trade(1_025, 100_000, 1_000), 100_000);
        let v = value(&state, 102_000);
        assert_eq!(v["diagnostics"]["pendingCount"], 0);
        assert_eq!(v["gapCount"], 1);
        assert_eq!(v["diagnostics"]["lastTradeGapReason"], "pending_overflow");
        assert!(v["sessionStartedAtMs"].is_null());
    }

    #[test]
    fn btc_desk_clock_policy_quote_overflow_preserves_trade_pending() {
        let mut state = DeskState::default();
        state.ingest(lead_trade(1, 100_000, 1_000), 100_000);
        for _ in 0..1_024 {
            state.ingest(lead_quote(100_000, 1_000), 100_000);
        }
        assert_eq!(value(&state, 100_000)["diagnostics"]["pendingCount"], 1_025);
        state.ingest(lead_quote(100_000, 1_000), 100_000);
        let v = value(&state, 100_000);
        assert_eq!(v["diagnostics"]["pendingCount"], 1);
        assert_eq!(v["gapCount"], 0);
        assert_eq!(
            v["diagnostics"]["lastQuoteInvalidReason"],
            "pending_overflow"
        );
        state.drain_pending(101_000);
        assert_eq!(state.session_started_at_ms, Some(101_000));
        assert!(state.quote.mid.is_none());
    }

    #[tokio::test]
    async fn btc_desk_clock_policy_eth_backlog_cannot_starve_pending_btc_quote() {
        let bus = MarketDataBus::new(4_096);
        let service = BtcDeskService::new(bus.clone(), true);
        service.start();
        let received = crate::normalizers::trade::now_ms();
        // Seed a genuinely deferred quote before making the receiver continuously ready.
        service
            .state
            .write()
            .ingest(lead_quote(received, 1), received);
        assert_eq!(service.state.read().pending_quotes.len(), 1);
        for _ in 0..2_048 {
            let mut event = lead_trade(1, received, 0);
            if let DeskStreamEvent::Trade(row) = &mut event {
                row.trade.symbol = "ETH-PERP".into();
                row.provenance.provider_symbol = "ETHUSDT".into();
            }
            bus.publish_desk(event);
        }
        // A final revocation proves publication happened during the backlog,
        // rather than a timer releasing it only after the receiver became idle.
        bus.publish_desk(DeskStreamEvent::ClockRejected {
            channel: DeskChannel::Quotes,
            symbol: Some(DeskSymbol::Btc),
            epoch: 1,
            event_at_ms: Some(received + 1_001),
            transaction_at_ms: Some(received),
            received_at_ms: received,
        });
        while crate::normalizers::trade::now_ms() <= received {
            std::thread::yield_now();
        }
        tokio::time::timeout(std::time::Duration::from_secs(1), async {
            while service.state.read().quote_invalid_count == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(service.state.read().quote.source_at_ms, Some(received + 1));
        assert_eq!(service.state.read().gap_count, 0);
        service.stop();
    }

    #[tokio::test]
    async fn btc_desk_clock_policy_receiver_lag_and_stop_clear_both_pending_channels() {
        for stop in [false, true] {
            let bus = MarketDataBus::new(2);
            let service = BtcDeskService::new(bus.clone(), true);
            service.start();
            let now = crate::normalizers::trade::now_ms();
            bus.publish_desk(lead_trade(1, now, 1_000));
            bus.publish_desk(lead_quote(now, 1_000));
            tokio::time::timeout(std::time::Duration::from_secs(1), async {
                loop {
                    if service.state.read().pending_trades.len() == 1
                        && service.state.read().pending_quotes.len() == 1
                    {
                        break;
                    }
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            if stop {
                service.stop();
                service.start();
            } else {
                for _ in 0..16 {
                    let mut event = lead_trade(1, now, 1_000);
                    if let DeskStreamEvent::Trade(row) = &mut event {
                        row.trade.symbol = "ETH-PERP".into();
                        row.provenance.provider_symbol = "ETHUSDT".into();
                    }
                    bus.publish_desk(event);
                }
                tokio::time::timeout(std::time::Duration::from_secs(1), async {
                    while service.state.read().gap_count == 0 {
                        tokio::task::yield_now().await;
                    }
                })
                .await
                .unwrap();
            }
            let snapshot = service.snapshot(now - 10_000);
            assert!(snapshot.server_time_ms >= now);
            assert!(snapshot.session_started_at_ms.is_none());
            assert_eq!(snapshot.diagnostics.pending_count, 0);
            assert!(snapshot.quote.mid.is_none());
            service.stop();
        }
    }

    #[tokio::test]
    async fn btc_desk_clock_policy_timer_releases_lone_future_trade_without_new_input() {
        let bus = MarketDataBus::new(16);
        let service = BtcDeskService::new(bus.clone(), true);
        service.start();
        let received = crate::normalizers::trade::now_ms();
        bus.publish_desk(lead_trade(1, received, 40));
        bus.publish_desk(lead_quote(received, 40));
        tokio::time::timeout(std::time::Duration::from_secs(1), async {
            loop {
                let snapshot = service.snapshot(crate::normalizers::trade::now_ms());
                if snapshot.session_started_at_ms == Some(received + 40)
                    && snapshot.quote.source_at_ms == Some(received + 40)
                {
                    assert!(snapshot.server_time_ms >= received + 40);
                    assert_eq!(snapshot.gap_count, 0);
                    assert_eq!(snapshot.diagnostics.pending_count, 0);
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        service.stop();
    }

    #[test]
    fn btc_desk_reliability_event_clock_lead_preserves_raw_clocks() {
        let mut s = DeskState::default();
        let mut t = trade(1, 100_000, 2.0, 0.1, AggressorSide::Buy);
        if let ExecutionStreamEvent::Trade(row) = &mut t {
            row.provenance.event_time_ms += 1;
        }
        s.ingest(t, 100_000);
        let v = value(&s, 101_000);
        assert_eq!(v["windows"][0]["all"]["buyBtc"], 2.0);
        assert_eq!(v["tape"][0]["receivedAtMs"], 100_000);
        assert_eq!(v["gapCount"], 0);
    }

    #[test]
    fn btc_desk_reliability_trade_gap_cannot_invalidate_fresh_quote() {
        let mut s = DeskState::default();
        s.ingest(book(100_000), 100_000);
        s.ingest(trade(1, 100_000, 2.0, 0.1, AggressorSide::Buy), 100_000);
        s.ingest(trade(3, 100_100, 2.0, 0.1, AggressorSide::Buy), 100_100);
        let v = value(&s, 101_000);
        assert_eq!(v["quote"]["status"], "fresh");
        assert_eq!(v["gapCount"], 1);
    }

    #[test]
    fn btc_desk_reliability_q_does_not_require_nq_qualification() {
        let mut s = DeskState::default();
        s.ingest(
            trade(1, 100_000, 2.0, f64::NAN, AggressorSide::Buy),
            100_000,
        );
        assert_eq!(value(&s, 101_000)["windows"][0]["all"]["buyBtc"], 2.0);
    }

    #[test]
    fn btc_desk_reliability_conflicting_duplicate_revokes_coverage() {
        let mut s = DeskState::default();
        s.ingest(trade(1, 100_000, 2.0, 0.1, AggressorSide::Buy), 100_000);
        s.ingest(trade(1, 100_000, 3.0, 0.1, AggressorSide::Buy), 100_000);
        assert_eq!(value(&s, 101_000)["gapCount"], 1);
    }

    #[test]
    fn btc_desk_reliability_clock_diagnostic_exposes_original_receive_age() {
        for observed in [105_001, 99_999] {
            let mut state = DeskState::default();
            state.ingest(trade(1, 100_000, 2.0, 0.1, AggressorSide::Buy), observed);
            let v = value(&state, observed);
            let clock = &v["diagnostics"]["lastInvalidClock"];
            assert_eq!(clock["channel"], "trades");
            assert_eq!(clock["eventAtMs"], 100_000);
            assert_eq!(clock["transactionAtMs"], 100_000);
            assert_eq!(clock["receivedAtMs"], 100_000);
            assert_eq!(clock["observedAtMs"], observed);
            assert_eq!(clock["receiveAgeMs"], observed - 100_000);
            assert_eq!(clock["eventLeadMs"], 0);
            assert_eq!(clock["transactionLeadMs"], 0);
        }
    }

    #[test]
    fn btc_desk_reliability_clock_rejections_obey_channel_epochs_and_recover() {
        for channel in [DeskChannel::Trades, DeskChannel::Quotes] {
            let mut state = DeskState::default();
            let mut initial_trade = trade(1, 100_000, 2.0, 0.1, AggressorSide::Buy);
            if let ExecutionStreamEvent::Trade(row) = &mut initial_trade {
                row.provenance.epoch = 2;
            }
            let mut initial_book = book(100_000);
            if let ExecutionStreamEvent::Book(row) = &mut initial_book {
                row.provenance.epoch = 2;
            }
            state.ingest(initial_trade, 100_000);
            state.ingest(initial_book, 100_000);
            let rejected = |epoch, at| DeskStreamEvent::ClockRejected {
                channel,
                symbol: Some(DeskSymbol::Btc),
                epoch,
                event_at_ms: Some(at + 1_001),
                transaction_at_ms: Some(at),
                received_at_ms: at,
            };
            state.ingest(rejected(1, 100_100), 100_100);
            let before = value(&state, 100_100);
            assert_eq!(before["gapCount"], 0);
            assert!(before["diagnostics"]["lastInvalidClock"].is_null());
            assert_eq!(before["quote"]["status"], "fresh");
            state.ingest(rejected(2, 100_200), 100_200);
            let invalid = value(&state, 100_200);
            assert_eq!(
                invalid["diagnostics"]["lastInvalidClock"]["eventLeadMs"],
                1_001
            );
            assert_eq!(
                invalid["diagnostics"]["lastInvalidClock"]["receivedAtMs"],
                100_200
            );
            match channel {
                DeskChannel::Trades => {
                    assert_eq!(invalid["gapCount"], 1);
                    assert!(invalid["sessionStartedAtMs"].is_null());
                    assert_eq!(invalid["quote"]["status"], "fresh");
                }
                DeskChannel::Quotes => {
                    assert_eq!(invalid["gapCount"], 0);
                    assert_eq!(invalid["quote"]["status"], "stale");
                    assert!(invalid["sessionStartedAtMs"].is_number());
                }
            }
            let mut next = trade(2, 100_300, 2.0, 0.1, AggressorSide::Buy);
            if let ExecutionStreamEvent::Trade(row) = &mut next {
                row.provenance.epoch = 2;
            }
            state.ingest(next, 100_300);
            let mut next_book = book(100_300);
            if let ExecutionStreamEvent::Book(row) = &mut next_book {
                row.provenance.epoch = 2;
            }
            state.ingest(next_book, 100_300);
            let recovered = value(&state, 101_000);
            assert_eq!(recovered["quote"]["status"], "fresh");
            assert!(recovered["sessionStartedAtMs"].is_number());
            assert_eq!(recovered["gapCount"], invalid["gapCount"]);
            assert_eq!(
                recovered["diagnostics"]["lastInvalidClock"],
                invalid["diagnostics"]["lastInvalidClock"]
            );
        }
    }

    #[test]
    fn aggregate_total_q_including_rpi_drives_every_bucket_tape_and_cvd() {
        let mut s = DeskState::default();
        s.ingest(trade(1, 100_000, 2.0, 0.1, AggressorSide::Buy), 100_000);
        s.ingest(trade(2, 100_100, 0.5, 0.2, AggressorSide::Sell), 100_100);
        let v = value(&s, 101_000);
        assert_eq!(v["windows"][0]["all"]["netBtc"], 1.5);
        assert_eq!(v["windows"][0]["buckets"][2]["netBtc"], 2.0);
        assert_eq!(v["tape"][0]["quantityBtc"], 2.0);
        assert_eq!(v["tape"][0]["notionalUsd"], 200_000.0);
        assert_eq!(
            v["tape"].as_array().unwrap().len(),
            1,
            "one qualifying aggregate print must be visible"
        );
        assert_eq!(v["cvd"]["points"][0]["allBtc"], 0.0);
        let final_point = v["cvd"]["points"].as_array().unwrap().last().unwrap();
        assert_eq!(final_point["allBtc"], 1.5);
        assert_eq!(final_point["largeBtc"], 2.0);
    }
    #[test]
    fn fixed_notional_band_boundaries_are_display_only() {
        let mut s = DeskState::default();
        for (id, q) in [(1, 0.24999), (2, 0.25), (3, 1.5)] {
            s.ingest(trade(id, 100_000, q, 0.0, AggressorSide::Buy), 100_000);
        }
        let v = value(&s, 101_000);
        assert_eq!(v["windows"][0]["buckets"][0]["buyBtc"], 0.24999);
        assert_eq!(v["windows"][0]["buckets"][1]["buyBtc"], 0.25);
        assert_eq!(v["windows"][0]["buckets"][2]["buyBtc"], 1.5);
    }
    #[test]
    fn duplicate_aggregate_ids_never_double_count() {
        let mut s = DeskState::default();
        for _ in 0..3 {
            s.ingest(trade(100, 100_000, 2.0, 0.1, AggressorSide::Buy), 100_000);
        }
        let v = value(&s, 101_000);
        assert_eq!(v["gapCount"], 0);
        assert_eq!(v["windows"][0]["all"]["buyBtc"], 2.0);
        assert_eq!(v["tape"].as_array().unwrap().len(), 1);
    }
    #[test]
    fn skipped_ids_restart_coverage_at_the_admitted_trade() {
        let mut s = DeskState::default();
        s.ingest(trade(100, 100_000, 2.0, 0.1, AggressorSide::Buy), 100_000);
        s.ingest(trade(102, 101_000, 0.5, 0.1, AggressorSide::Sell), 101_000);
        let v = value(&s, 102_000);
        assert_eq!(v["gapCount"], 1);
        assert_eq!(v["lastGapAtMs"], 101_000);
        assert_eq!(v["sessionStartedAtMs"], 101_000);
        assert_eq!(v["windows"][0]["status"], "warming_up");
        assert_eq!(v["windows"][0]["all"]["netBtc"], -0.5);
    }
    #[test]
    fn future_late_and_out_of_order_native_timestamps_break_coverage() {
        for mode in ["future", "late", "out_of_order", "old_id"] {
            let mut s = DeskState::default();
            s.ingest(trade(100, 100_000, 2.0, 0.1, AggressorSide::Buy), 100_000);
            let (id, at, now) = match mode {
                "future" => (101, 100_002, 100_001),
                "late" => (101, 100_001, 106_002),
                "old_id" => (99, 100_001, 100_001),
                _ => (101, 99_999, 100_001),
            };
            let mut event = DeskStreamEvent::from(trade(id, at, 2.0, 0.1, AggressorSide::Sell));
            if mode == "future" {
                if let DeskStreamEvent::Trade(row) = &mut event {
                    row.provenance.transaction_time_ms = now + 1_001;
                    row.trade.ts = now + 1_001;
                    row.provenance.received_at_ms = now;
                }
            }
            s.ingest(event, now);
            let v = value(&s, now + 1_000);
            assert_eq!(v["windows"][0]["status"], "unavailable", "{mode}");
            assert_eq!(v["gapCount"], 1, "{mode}");
            assert!(v["tape"].as_array().unwrap().is_empty(), "{mode}");
        }
    }
    #[test]
    fn wrong_source_is_ignored_and_invalid_btc_quantity_fails_closed() {
        let mut s = DeskState::default();
        let mut other = trade(1, 100_000, 2.0, 0.1, AggressorSide::Buy);
        if let ExecutionStreamEvent::Trade(t) = &mut other {
            t.provenance.provider_symbol = "ETHUSDT".into();
            t.trade.symbol = "ETH-PERP".into();
        }
        s.ingest(other, 100_000);
        assert!(value(&s, 101_000)["sessionStartedAtMs"].is_null());
        for q in [f64::NAN, f64::INFINITY, 0.0, -1.0, f64::MAX] {
            s.ingest(trade(2, 101_000, q, 0.1, AggressorSide::Buy), 101_000);
            assert!(value(&s, 102_000)["sessionStartedAtMs"].is_null());
        }
    }
    #[test]
    fn btc_desk_finite_input_that_overflows_cross_second_totals_is_unavailable() {
        let mut s = DeskState::default();
        for n in 0..4 {
            let at = 100_000 + n * 1_000;
            let mut event = trade(n as u64 + 1, at, 1e308, 0.1, AggressorSide::Buy);
            if let ExecutionStreamEvent::Trade(t) = &mut event {
                t.trade.price = 1.0;
                t.trade.size_usd = 0.1;
            }
            s.ingest(event, at);
        }
        let v = value(&s, 104_000);
        assert_eq!(v["windows"][0]["status"], "unavailable");
        assert!(v["windows"][0]["all"]["buyBtc"].is_number());
        assert_eq!(v["cvd"]["status"], "unavailable");
        assert!(v["cvd"]["points"].as_array().unwrap().is_empty());
    }
    #[test]
    fn exact_complete_second_window_boundaries_and_independent_warmup() {
        let mut s = DeskState::default();
        for n in 0..=61 {
            let at = 119_000 + n * 1_000;
            s.ingest(trade(n as u64 + 1, at, 1.0, 0.1, AggressorSide::Buy), at);
        }
        let v = value(&s, 180_999);
        assert_eq!(v["asOfMs"], 180_000);
        assert_eq!(v["windows"][0]["startAtMs"], 120_000);
        assert_eq!(v["windows"][0]["endAtMs"], 180_000);
        assert_eq!(v["windows"][0]["all"]["buyBtc"], 60.0);
        assert_eq!(v["windows"][0]["status"], "fresh");
        assert_eq!(v["windows"][0]["observedDurationMs"], 60_000);
        assert_eq!(v["windows"][1]["status"], "warming_up");
        assert_eq!(v["windows"][2]["status"], "warming_up");
    }
    #[test]
    fn partial_first_second_never_claims_a_full_window() {
        let mut s = DeskState::default();
        s.ingest(trade(1, 120_500, 1.0, 0.1, AggressorSide::Buy), 120_500);
        s.ingest(trade(2, 179_999, 1.0, 0.1, AggressorSide::Buy), 179_999);
        let v = value(&s, 180_000);
        assert_eq!(v["windows"][0]["observedDurationMs"], 59_500);
        assert_eq!(v["windows"][0]["status"], "warming_up");
    }
    #[test]
    fn stale_or_reset_quote_keeps_original_clocks_and_fresh_trades_cannot_renew_it() {
        let mut s = DeskState::default();
        s.ingest(book(100_000), 100_000);
        assert_eq!(value(&s, 101_000)["quote"]["status"], "fresh");
        assert_eq!(value(&s, 110_001)["quote"]["status"], "stale");
        s.ingest(
            DeskStreamEvent::Invalidate {
                channel: DeskChannel::Quotes,
                symbol: None,
                epoch: 2,
                received_at_ms: 101_000,
                reason: DeskReason::ChannelReset,
            },
            101_000,
        );
        let mut next = trade(1, 102_000, 2.0, 0.1, AggressorSide::Buy);
        if let ExecutionStreamEvent::Trade(t) = &mut next {
            t.provenance.epoch = 2;
        }
        s.ingest(next, 102_000);
        let v = value(&s, 103_000);
        assert_eq!(v["quote"]["status"], "stale");
        assert_eq!(v["quote"]["mid"], 100_000.0);
        assert_eq!(v["quote"]["sourceAtMs"], 100_000);
        assert_eq!(v["quote"]["receivedAtMs"], 100_000);
    }
    #[test]
    fn invalid_or_out_of_order_book_does_not_replace_or_refresh_last_good_mid() {
        let mut s = DeskState::default();
        s.ingest(book(100_000), 100_000);
        let mut invalid = book(101_000);
        if let ExecutionStreamEvent::Book(b) = &mut invalid {
            b.book.best_ask = b.book.best_bid - 1.0;
        }
        s.ingest(invalid, 101_000);
        assert_eq!(value(&s, 102_000)["quote"]["sourceAtMs"], 100_000);
        assert_eq!(value(&s, 102_000)["quote"]["status"], "stale");
        s.ingest(book(99_999), 102_000);
        assert_eq!(value(&s, 102_000)["quote"]["status"], "stale");
    }
    #[test]
    fn fresh_quote_cannot_renew_stale_flow_coverage() {
        let mut s = DeskState::default();
        s.ingest(trade(1, 100_000, 2.0, 0.1, AggressorSide::Buy), 100_000);
        s.ingest(book(111_000), 111_000);
        let v = value(&s, 111_000);
        assert_eq!(v["quote"]["status"], "fresh");
        assert_eq!(v["windows"][0]["status"], "stale");
    }
    #[test]
    fn epoch_change_and_old_epoch_replay_cannot_reuse_prior_coverage() {
        let mut s = DeskState::default();
        s.ingest(trade(100, 100_000, 2.0, 0.1, AggressorSide::Buy), 100_000);
        let mut next = trade(1, 101_000, 0.5, 0.1, AggressorSide::Sell);
        if let ExecutionStreamEvent::Trade(t) = &mut next {
            t.provenance.epoch = 2;
        }
        s.ingest(next, 101_000);
        s.ingest(trade(101, 101_500, 2.0, 0.1, AggressorSide::Buy), 101_500);
        let v = value(&s, 102_000);
        assert_eq!(v["gapCount"], 1);
        assert_eq!(v["sessionStartedAtMs"], 101_000);
        assert_eq!(v["windows"][0]["all"]["netBtc"], -0.5);
    }
    #[test]
    fn retained_memory_and_cvd_are_bounded_to_one_hour() {
        let mut s = DeskState::default();
        for n in 0..4_000 {
            let at = 100_000 + n * 1_000;
            s.ingest(trade(n as u64 + 1, at, 2.0, 0.1, AggressorSide::Buy), at);
        }
        assert!(s.seconds.len() <= 3_602);
        assert!(s.tape.len() <= 64);
        let v = value(&s, 4_100_000);
        assert!(v["cvd"]["points"].as_array().unwrap().len() <= 3_600);
        assert_eq!(
            v["cvd"]["points"].as_array().unwrap().last().unwrap()["allBtc"],
            7_200.0
        );
        assert_eq!(v["cvd"]["startAtMs"], 500_000);
    }
    #[test]
    fn btc_desk_cvd_minute_sampling_keeps_full_second_totals_bounded_for_long_sessions() {
        for count in [134, 3_700] {
            let mut s = DeskState::default();
            for n in 0..count {
                let at = 100_000 + n * 1_000;
                let (q, side) = if n % 2 == 0 {
                    (2.0, AggressorSide::Buy)
                } else {
                    (0.5, AggressorSide::Sell)
                };
                s.ingest(trade(n as u64 + 1, at, q, 0.1, side), at);
            }
            let end = 100_000 + count * 1_000;
            let start = 100_000.max(end - 3_600_000);
            let v = value(&s, end);
            let points = v["cvd"]["points"].as_array().unwrap();
            assert!(
                points.len() <= 62,
                "minute display must stay bounded: {}",
                points.len()
            );
            assert_eq!(points[0]["atMs"], start);
            assert_eq!(points[0]["allBtc"], 0.0);
            assert_eq!(points[0]["largeBtc"], 0.0);
            assert_eq!(points.last().unwrap()["atMs"], end);
            let observations = count.min(3_600) as f64;
            assert_eq!(points.last().unwrap()["allBtc"], observations / 2.0 * 1.5);
            assert_eq!(points.last().unwrap()["largeBtc"], observations);
            assert!(points[1..points.len() - 1]
                .iter()
                .all(|p| p["atMs"].as_i64().unwrap() % 60_000 == 0));
        }
    }
    #[test]
    fn btc_desk_optional_synthetic_dto_export_uses_actual_serialization() {
        let Some(path) = std::env::var_os("BTC_DESK_EXPORT_PATH") else {
            return;
        };
        let path = std::path::PathBuf::from(path);
        assert!(
            path.is_absolute(),
            "fixture export requires an absolute local path"
        );
        let mut full = DeskState::default();
        for n in 0..3_700 {
            let at = 100_000 + n * 1_000;
            let (q, side) = if n % 2 == 0 {
                (2.0, AggressorSide::Buy)
            } else {
                (0.5, AggressorSide::Sell)
            };
            full.ingest(trade(n as u64 + 1, at, q, 0.1, side), at);
        }
        let end = 3_800_000;
        full.ingest(book(end), end);
        let mut warming = DeskState::default();
        warming.ingest(
            trade(1, end - 1_500, 2.0, 0.1, AggressorSide::Buy),
            end - 1_500,
        );
        warming.ingest(book(end - 1_000), end - 1_000);
        let mut output = serde_json::json!({
            "fullHour": full.snapshot(end, true),
            "warmingUp": warming.snapshot(end, true),
            "disabled": full.snapshot(end, false),
        });
        for snapshot in output.as_object_mut().unwrap().values_mut() {
            snapshot["toxicGate"] = serde_json::to_value(
                crate::api::discord_notification_routes::short_toxic_alert_gate_metadata(),
            )
            .unwrap();
        }
        std::fs::write(&path, serde_json::to_vec_pretty(&output).unwrap()).unwrap();
        println!("BTC_DESK_SYNTHETIC_DTO_EXPORT={}", path.display());
    }
    #[tokio::test]
    async fn existing_desk_bus_subscriber_starts_stops_and_restarts_without_a_feed() {
        let bus = MarketDataBus::new(16);
        let service = BtcDeskService::new(bus.clone(), true);
        assert!(
            !service
                .snapshot(crate::normalizers::trade::now_ms())
                .enabled
        );
        service.start();
        let now = crate::normalizers::trade::now_ms();
        bus.publish_desk(DeskStreamEvent::from(trade(
            1,
            now,
            2.0,
            0.1,
            AggressorSide::Buy,
        )));
        tokio::time::timeout(std::time::Duration::from_secs(1), async {
            while service.snapshot(now).session_started_at_ms.is_none() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        service.stop();
        assert!(!service.snapshot(now).enabled);
        assert!(service.snapshot(now).session_started_at_ms.is_none());
        service.start();
        assert!(service.snapshot(now).session_started_at_ms.is_none());
        service.stop();
        let disabled = BtcDeskService::new(bus, false);
        disabled.start();
        assert!(!disabled.snapshot(now).enabled);
    }
    #[tokio::test]
    async fn desk_bus_lag_is_an_explicit_coverage_gap() {
        let bus = MarketDataBus::new(1);
        let service = BtcDeskService::new(bus.clone(), true);
        service.start();
        let now = crate::normalizers::trade::now_ms();
        for id in 1..=16 {
            bus.publish_desk(DeskStreamEvent::from(trade(
                id,
                now,
                2.0,
                0.1,
                AggressorSide::Buy,
            )));
        }
        tokio::time::timeout(std::time::Duration::from_secs(1), async {
            while service.snapshot(now).session_started_at_ms.is_none() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(service.snapshot(now).gap_count >= 1);
        assert_eq!(
            service.state.read().snapshot(now + 1_000, true).windows[0]
                .all
                .buy_btc,
            2.0
        );
        service.stop();
    }
}
