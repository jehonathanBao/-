//! Independent, bounded in-memory source contract for the read-only desk.
//! This channel reuses the existing sockets; passive execution keeps its own qualification.
use super::execution_stream::ExecutionProvenance;
use crate::types::market::{NormalizedTrade, Venue};
use serde::Serialize;

/// Matches the existing ExecutionProvenance source-clock allowance.
pub const MAX_SOURCE_LEAD_MS: i64 = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeskChannel {
    Trades,
    Quotes,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeskSymbol {
    Btc,
    Eth,
}
impl DeskSymbol {
    pub fn provider(self) -> &'static str {
        match self {
            Self::Btc => "BTCUSDT",
            Self::Eth => "ETHUSDT",
        }
    }
    pub fn normalized(self) -> &'static str {
        match self {
            Self::Btc => "BTC-PERP",
            Self::Eth => "ETH-PERP",
        }
    }
    pub fn from_provider(value: &str) -> Option<Self> {
        match value {
            "BTCUSDT" => Some(Self::Btc),
            "ETHUSDT" => Some(Self::Eth),
            _ => None,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(usize)]
pub enum DeskReason {
    ChannelReset,
    MalformedSource,
    InvalidSource,
    InvalidClock,
    IdGap,
    OutOfOrder,
    ConflictingDuplicate,
    NumericOverflow,
    ReceiverLag,
    StreamClosed,
    ServiceStop,
    PendingOverflow,
}
impl DeskReason {
    pub const ALL: [Self; 12] = [
        Self::ChannelReset,
        Self::MalformedSource,
        Self::InvalidSource,
        Self::InvalidClock,
        Self::IdGap,
        Self::OutOfOrder,
        Self::ConflictingDuplicate,
        Self::NumericOverflow,
        Self::ReceiverLag,
        Self::StreamClosed,
        Self::ServiceStop,
        Self::PendingOverflow,
    ];
}
#[derive(Debug, Clone)]
pub struct DeskTrade {
    /// Native total q, including RPI; no nq requirement is permitted on this channel.
    pub trade: NormalizedTrade,
    pub provenance: ExecutionProvenance,
    pub total_quantity: f64,
}
impl DeskTrade {
    pub fn valid(&self, now: i64) -> bool {
        self.provenance
            .valid_for(self.trade.venue, &self.trade.symbol, self.trade.ts, now)
            && self.trade.venue == Venue::Binance
            && self.total_quantity.is_finite()
            && self.total_quantity > 0.0
            && self.trade.size_btc == self.total_quantity
            && self.trade.price.is_finite()
            && self.trade.price > 0.0
            && self.trade.size_usd.is_finite()
            && self.trade.size_usd > 0.0
            && (self.trade.size_usd - self.total_quantity * self.trade.price).abs()
                <= self.trade.size_usd * 0.001
            && self
                .trade
                .trade_id
                .as_deref()
                .is_some_and(|id| id.len() <= 20 && id.parse::<u64>().is_ok_and(|id| id > 0))
    }
    pub fn same_identity(&self, other: &Self) -> bool {
        self.trade.trade_id == other.trade.trade_id
            && self.trade.ts == other.trade.ts
            && self.trade.price == other.trade.price
            && self.total_quantity == other.total_quantity
            && self.trade.aggressor_side == other.trade.aggressor_side
            && self.provenance.event_time_ms == other.provenance.event_time_ms
    }
}
/// One optional last rejection; differences are signed and clocks are never rebased.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskClockDiagnostic {
    channel: DeskChannel,
    event_at_ms: Option<i64>,
    transaction_at_ms: Option<i64>,
    received_at_ms: i64,
    observed_at_ms: i64,
    receive_age_ms: i64,
    event_lead_ms: Option<i64>,
    transaction_lead_ms: Option<i64>,
}
impl DeskClockDiagnostic {
    pub fn new(
        channel: DeskChannel,
        event: Option<i64>,
        transaction: Option<i64>,
        received: i64,
        observed: i64,
    ) -> Self {
        Self {
            channel,
            event_at_ms: event,
            transaction_at_ms: transaction,
            received_at_ms: received,
            observed_at_ms: observed,
            receive_age_ms: observed.saturating_sub(received),
            event_lead_ms: event.map(|stamp| stamp.saturating_sub(received)),
            transaction_lead_ms: transaction.map(|stamp| stamp.saturating_sub(received)),
        }
    }
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum DeskStreamEvent {
    Trade(DeskTrade),
    ClockRejected {
        channel: DeskChannel,
        symbol: Option<DeskSymbol>,
        epoch: u64,
        event_at_ms: Option<i64>,
        transaction_at_ms: Option<i64>,
        received_at_ms: i64,
    },
    Quote(super::execution_stream::VisibleExecutionBook),
    Invalidate {
        channel: DeskChannel,
        symbol: Option<DeskSymbol>,
        epoch: u64,
        received_at_ms: i64,
        reason: DeskReason,
    },
}
