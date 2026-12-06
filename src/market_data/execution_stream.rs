//! Separate source contract for anonymous, visible-liquidity execution evidence.
//! General market data retains total quantity q and its existing timestamp basis.
use crate::types::market::{NormalizedBook, NormalizedTrade, Venue};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionMarket {
    BinanceUsdsPerpetual,
    Spot,
}

#[derive(Debug, Clone)]
pub struct ExecutionProvenance {
    pub market: ExecutionMarket,
    pub provider_symbol: String,
    pub epoch: u64,
    pub received_at_ms: i64,
    pub event_time_ms: i64,
    pub transaction_time_ms: i64,
}

impl ExecutionProvenance {
    pub fn valid_for(&self, venue: Venue, symbol: &str, ts: i64, now: i64) -> bool {
        let expected = match symbol {
            "BTC-PERP" => "BTCUSDT",
            "ETH-PERP" => "ETHUSDT",
            _ => return false,
        };
        venue == Venue::Binance
            && self.market == ExecutionMarket::BinanceUsdsPerpetual
            && self.provider_symbol == expected
            && self.epoch > 0
            && self.transaction_time_ms == ts
            && ts > 0
            && self.event_time_ms > 0
            && self.received_at_ms > 0
            && self.received_at_ms <= now
            && now.saturating_sub(self.received_at_ms) <= 5_000
            && [self.transaction_time_ms, self.event_time_ms]
                .iter()
                .all(|stamp| {
                    *stamp <= self.received_at_ms.saturating_add(1_000)
                        && *stamp >= self.received_at_ms.saturating_sub(5_000)
                })
    }
}

#[derive(Debug, Clone)]
pub struct VisibleExecutionTrade {
    /// Quantity and notional here are nq, never the general feed's q.
    pub trade: NormalizedTrade,
    pub provenance: ExecutionProvenance,
    pub total_quantity: f64,
    pub normal_quantity: f64,
}

impl VisibleExecutionTrade {
    pub fn valid(&self, now: i64) -> bool {
        self.provenance
            .valid_for(self.trade.venue, &self.trade.symbol, self.trade.ts, now)
            && self.total_quantity.is_finite()
            && self.total_quantity > 0.0
            && self.normal_quantity.is_finite()
            && self.normal_quantity >= 0.0
            && self.normal_quantity <= self.total_quantity
            && self.trade.size_btc == self.normal_quantity
            && self.trade.price.is_finite()
            && self.trade.price > 0.0
            && self.trade.size_usd.is_finite()
            && (self.trade.size_usd - self.normal_quantity * self.trade.price).abs()
                <= self.trade.size_usd.abs() * 0.001
            && self
                .trade
                .trade_id
                .as_deref()
                .is_some_and(|id| id.len() <= 20 && id.parse::<u64>().is_ok_and(|value| value > 0))
    }
}

#[derive(Debug, Clone)]
pub struct VisibleExecutionBook {
    /// A top-20 snapshot with ts=T; this is not a reconstructed full order book.
    pub book: NormalizedBook,
    pub provenance: ExecutionProvenance,
    pub first_update_id: u64,
    pub final_update_id: u64,
    pub previous_final_update_id: u64,
}

impl VisibleExecutionBook {
    pub fn valid(&self, now: i64) -> bool {
        self.provenance
            .valid_for(self.book.venue, &self.book.symbol, self.book.ts, now)
            && self.first_update_id > 0
            && self.final_update_id >= self.first_update_id
            && self.previous_final_update_id > 0
    }
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum ExecutionStreamEvent {
    Trade(VisibleExecutionTrade),
    Book(VisibleExecutionBook),
    Reset {
        epoch: u64,
        received_at_ms: i64,
        reason: &'static str,
    },
}
