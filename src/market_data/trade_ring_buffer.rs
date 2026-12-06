use std::collections::HashSet;

use crate::types::market::NormalizedTrade;

#[derive(Debug)]
pub struct TradeRingBuffer {
    trades: Vec<NormalizedTrade>,
    seen_trade_ids: HashSet<String>,
    max_age_ms: i64,
}

impl TradeRingBuffer {
    pub fn new(max_age_ms: i64) -> Self {
        Self {
            trades: Vec::new(),
            seen_trade_ids: HashSet::new(),
            max_age_ms,
        }
    }

    pub fn add_trade(&mut self, trade: NormalizedTrade) {
        let event_at = trade.ts;
        self.add_trade_at(trade, event_at);
    }

    /// Live ingestion prunes against observation time, not a future source time.
    pub fn add_trade_at(&mut self, trade: NormalizedTrade, observed_at: i64) {
        if let Some(key) = dedupe_key(&trade) {
            if self.seen_trade_ids.contains(&key) {
                return;
            }
            self.seen_trade_ids.insert(key);
        }
        self.trades.push(trade);
        self.prune(observed_at);
    }

    pub fn get_trades_since(&self, ts: i64) -> Vec<NormalizedTrade> {
        self.trades
            .iter()
            .filter(|trade| trade.ts >= ts)
            .cloned()
            .collect()
    }

    pub fn get_trades_since_for_symbol(&self, ts: i64, symbol: &str) -> Vec<NormalizedTrade> {
        let normalized = symbol_prefix(symbol);
        self.trades
            .iter()
            .filter(|trade| trade.ts >= ts && symbol_prefix(&trade.symbol) == normalized)
            .cloned()
            .collect()
    }

    pub fn prune(&mut self, now_ts: i64) {
        let cutoff = now_ts.saturating_sub(self.max_age_ms);
        let mut removed = Vec::new();
        self.trades.retain(|trade| {
            let keep = trade.ts >= cutoff;
            if !keep {
                removed.push(trade.clone());
            }
            keep
        });
        for trade in removed {
            if let Some(key) = dedupe_key(&trade) {
                self.seen_trade_ids.remove(&key);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.trades.len()
    }

    pub fn is_empty(&self) -> bool {
        self.trades.is_empty()
    }
}

fn dedupe_key(trade: &NormalizedTrade) -> Option<String> {
    trade.trade_id.as_ref().map(|trade_id| {
        format!(
            "{}:{}:{trade_id}",
            trade.venue,
            trade.symbol.trim().to_ascii_uppercase()
        )
    })
}

fn symbol_prefix(symbol: &str) -> String {
    symbol
        .trim()
        .split(['-', '_', '/', ':'])
        .next()
        .unwrap_or(symbol)
        .to_ascii_uppercase()
}

#[cfg(test)]
mod retention_clock_tests {
    use super::*;
    use crate::types::market::{AggressorSide, Venue};

    fn trade(ts: i64, id: &str) -> NormalizedTrade {
        NormalizedTrade { venue: Venue::Binance, symbol: "BTCUSDT".into(), ts,
            price: 60_000.0, size_btc: 1.0, size_usd: 60_000.0,
            aggressor_side: AggressorSide::Buy, trade_id: Some(id.into()) }
    }

    #[test]
    fn future_source_time_cannot_expire_retained_history() {
        let now=1_000_000;
        let mut buffer=TradeRingBuffer::new(120_000);
        buffer.add_trade_at(trade(now-60_000,"history"),now);
        buffer.add_trade_at(trade(now+120_000,"future"),now);
        assert_eq!(buffer.len(),2);
    }

    #[test]
    fn expired_late_trade_is_pruned_by_observation_time() {
        let now=1_000_000;
        let mut buffer=TradeRingBuffer::new(120_000);
        buffer.add_trade_at(trade(now-120_001,"expired"),now);
        assert!(buffer.is_empty());
    }
}
