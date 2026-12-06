use std::sync::{
    atomic::{AtomicI64, AtomicU64, Ordering},
    Arc,
};

use crate::normalizers::trade::now_ms;

#[derive(Debug, Clone, Default)]
pub struct MarketDataQualityTracker {
    inner: Arc<MarketDataQualityCounters>,
}

#[derive(Debug, Default)]
struct MarketDataQualityCounters {
    event_bus_dropped_events: AtomicU64,
    event_bus_send_errors: AtomicU64,
    flow_window_lagged_events: AtomicU64,
    flow_window_last_lagged_at_ms: AtomicI64,
    markout_lagged_events: AtomicU64,
    vpin_lagged_events: AtomicU64,
    last_lagged_at_ms: AtomicI64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MarketDataQualitySnapshot {
    pub event_bus_dropped_events: u64,
    pub event_bus_send_errors: u64,
    pub flow_window_lagged_events: u64,
    /// Consumer-wide detection wall time, not a missing-trade interval.
    pub flow_window_last_lagged_at_ms: Option<i64>,
    pub markout_lagged_events: u64,
    pub vpin_lagged_events: u64,
    pub last_lagged_at_ms: Option<i64>,
}

impl MarketDataQualityTracker {
    pub fn record_send_error(&self) {
        self.inner
            .event_bus_send_errors
            .fetch_add(1, Ordering::Relaxed);
        self.inner
            .event_bus_dropped_events
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_flow_window_lagged(&self, skipped: u64) {
        let detected_at = now_ms();
        self.record_lagged_at(&self.inner.flow_window_lagged_events, skipped, detected_at);
        self.inner.flow_window_last_lagged_at_ms.store(detected_at, Ordering::Relaxed);
    }

    pub fn record_markout_lagged(&self, skipped: u64) {
        self.record_lagged(&self.inner.markout_lagged_events, skipped);
    }

    pub fn record_vpin_lagged(&self, skipped: u64) {
        self.record_lagged(&self.inner.vpin_lagged_events, skipped);
    }

    pub fn snapshot(&self) -> MarketDataQualitySnapshot {
        let last_lagged_at_ms = self.inner.last_lagged_at_ms.load(Ordering::Relaxed);
        let flow_last = self.inner.flow_window_last_lagged_at_ms.load(Ordering::Relaxed);
        MarketDataQualitySnapshot {
            event_bus_dropped_events: self.inner.event_bus_dropped_events.load(Ordering::Relaxed),
            event_bus_send_errors: self.inner.event_bus_send_errors.load(Ordering::Relaxed),
            flow_window_lagged_events: self.inner.flow_window_lagged_events.load(Ordering::Relaxed),
            flow_window_last_lagged_at_ms: (flow_last > 0).then_some(flow_last),
            markout_lagged_events: self.inner.markout_lagged_events.load(Ordering::Relaxed),
            vpin_lagged_events: self.inner.vpin_lagged_events.load(Ordering::Relaxed),
            last_lagged_at_ms: (last_lagged_at_ms > 0).then_some(last_lagged_at_ms),
        }
    }

    fn record_lagged(&self, counter: &AtomicU64, skipped: u64) {
        self.record_lagged_at(counter, skipped, now_ms());
    }

    fn record_lagged_at(&self, counter: &AtomicU64, skipped: u64, detected_at: i64) {
        counter.fetch_add(skipped.max(1), Ordering::Relaxed);
        self.inner.last_lagged_at_ms.store(detected_at, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod flow_lag_detection_tests {
    use super::MarketDataQualityTracker;

    #[test]
    fn flow_lag_detection_is_not_borrowed_from_other_consumers() {
        let tracker = MarketDataQualityTracker::default();
        assert_eq!(tracker.snapshot().flow_window_last_lagged_at_ms, None);
        tracker.record_markout_lagged(5);
        let markout = tracker.snapshot();
        assert_eq!(markout.flow_window_last_lagged_at_ms, None);
        assert_eq!(markout.flow_window_lagged_events, 0);
        assert_eq!(markout.markout_lagged_events, 5);
        assert!(markout.last_lagged_at_ms.is_some());
        tracker.record_flow_window_lagged(3);
        let recorded = tracker.snapshot();
        let detected = recorded.flow_window_last_lagged_at_ms.expect("flow lag detection time");
        assert!(detected > 0);
        assert_eq!(recorded.flow_window_lagged_events, 3);
        tracker.record_vpin_lagged(2);
        let later = tracker.snapshot();
        assert_eq!(later.flow_window_last_lagged_at_ms, Some(detected));
        assert_eq!(later.flow_window_lagged_events, 3);
        assert_eq!(later.vpin_lagged_events, 2);
        assert!(later.last_lagged_at_ms.is_some());
    }
}
