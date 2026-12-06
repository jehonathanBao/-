use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
use tokio::sync::broadcast;

use super::{
    desk_stream::{DeskChannel, DeskReason, DeskStreamEvent, DeskSymbol},
    execution_stream::ExecutionStreamEvent,
};
use crate::{
    market_data::quality::MarketDataQualityTracker,
    types::market::{NormalizedBook, NormalizedTrade, Venue, VenueConnectionStatus, VenueHealth},
};

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum MarketDataEvent {
    Trade(NormalizedTrade),
    Book(NormalizedBook),
    VenueHealth(VenueHealth),
}

#[derive(Clone)]
pub struct MarketDataBus {
    tx: broadcast::Sender<MarketDataEvent>,
    quality: MarketDataQualityTracker,
    execution_tx: broadcast::Sender<ExecutionStreamEvent>,
    execution_epoch: Arc<AtomicU64>,
    desk_tx: broadcast::Sender<DeskStreamEvent>,
    desk_epochs: Arc<[AtomicU64; 2]>,
}

impl MarketDataBus {
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity);
        let (execution_tx, _) = broadcast::channel(capacity);
        let (desk_tx, _) = broadcast::channel(capacity);
        Self {
            tx,
            desk_tx,
            desk_epochs: Arc::new([AtomicU64::new(1), AtomicU64::new(1)]),
            quality: MarketDataQualityTracker::default(),
            execution_tx,
            execution_epoch: Arc::new(AtomicU64::new(1)),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<MarketDataEvent> {
        self.tx.subscribe()
    }

    pub fn publish(&self, event: MarketDataEvent) {
        if matches!(&event, MarketDataEvent::VenueHealth(health)
            if health.venue == Venue::Binance && health.status != VenueConnectionStatus::Connected)
        {
            self.reset_execution("venue_connection_reset");
        }
        if self.tx.send(event).is_err() {
            self.quality.record_send_error();
        }
    }

    pub fn subscribe_execution(&self) -> broadcast::Receiver<ExecutionStreamEvent> {
        self.execution_tx.subscribe()
    }

    pub fn execution_epoch(&self) -> u64 {
        self.execution_epoch.load(Ordering::Acquire)
    }

    pub fn publish_execution(&self, event: ExecutionStreamEvent) {
        // This independent observer must not alter general-feed quality counters.
        let _ = self.execution_tx.send(event);
    }

    pub fn reset_execution(&self, reason: &'static str) {
        let epoch = self
            .execution_epoch
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        self.publish_execution(ExecutionStreamEvent::Reset {
            epoch,
            received_at_ms: crate::normalizers::trade::now_ms(),
            reason,
        });
    }

    pub fn subscribe_desk(&self) -> broadcast::Receiver<DeskStreamEvent> {
        self.desk_tx.subscribe()
    }
    pub fn publish_desk(&self, event: DeskStreamEvent) {
        let _ = self.desk_tx.send(event);
    }
    pub fn desk_epoch(&self, channel: DeskChannel) -> u64 {
        self.desk_epochs[match channel {
            DeskChannel::Trades => 0,
            DeskChannel::Quotes => 1,
        }]
        .load(Ordering::Acquire)
    }
    /// Called by the actual socket lifecycle, never by aggregate VenueHealth snapshots.
    pub fn reset_desk_channel(&self, channel: DeskChannel) {
        let index = match channel {
            DeskChannel::Trades => 0,
            DeskChannel::Quotes => 1,
        };
        let epoch = self.desk_epochs[index]
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        self.publish_desk(DeskStreamEvent::Invalidate {
            channel,
            symbol: None,
            epoch,
            received_at_ms: crate::normalizers::trade::now_ms(),
            reason: DeskReason::ChannelReset,
        });
    }
    pub fn invalidate_desk(
        &self,
        channel: DeskChannel,
        symbol: Option<DeskSymbol>,
        received_at_ms: i64,
        reason: DeskReason,
    ) {
        self.publish_desk(DeskStreamEvent::Invalidate {
            channel,
            symbol,
            epoch: self.desk_epoch(channel),
            received_at_ms,
            reason,
        });
    }

    pub fn quality_tracker(&self) -> MarketDataQualityTracker {
        self.quality.clone()
    }
}
