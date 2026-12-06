//! Closed exchange candles for the existing hourly structural rules.
//! Never replay a candle closed before this monitoring session started.
use std::{sync::Arc, time::Duration};

use parking_lot::RwLock;
use serde_json::Value;

use crate::types::toxic_flow::{
    ActiveTradeToxicSignal, ActiveTradeToxicSignalType, ToxicConfidence, ToxicSide,
};

pub const HOUR_MS: i64 = 3_600_000;
const MAX_AGE_MS: i64 = 120_000;
const DELTA_THRESHOLD: f64 = 2_000.0;
const URL: &str = "https://fapi.binance.com/fapi/v1/klines";

#[derive(Clone, Debug)]
pub struct ClosedHourEvidence {
    open_ms: i64,
    end_ms: i64,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
    volume: f64,
    quote: f64,
    buy: f64,
    buy_quote: f64,
    count: u64,
}

impl ClosedHourEvidence {
    pub fn parse(row: &Value, symbol: &str, started_ms: i64, now_ms: i64) -> Option<Self> {
        if !symbol.eq_ignore_ascii_case("BTC-PERP") || started_ms <= 0 {
            return None;
        }
        let r = row.as_array()?;
        let open_ms = r.first()?.as_i64()?;
        let end_ms = r.get(6)?.as_i64()?.checked_add(1)?;
        if open_ms < 0
            || open_ms % HOUR_MS != 0
            || open_ms.checked_add(HOUR_MS)? != end_ms
            || end_ms <= started_ms
            || now_ms < end_ms
            || now_ms - end_ms > MAX_AGE_MS
        {
            return None;
        }
        let number = |i: usize| -> Option<f64> {
            let v = r.get(i)?.as_str()?.parse::<f64>().ok()?;
            (v.is_finite() && v >= 0.0).then_some(v)
        };
        let candle = Self {
            open_ms,
            end_ms,
            open: number(1)?,
            high: number(2)?,
            low: number(3)?,
            close: number(4)?,
            volume: number(5)?,
            quote: number(7)?,
            count: r.get(8)?.as_u64()?,
            buy: number(9)?,
            buy_quote: number(10)?,
        };
        if candle.low <= 0.0
            || candle.high < candle.open.max(candle.close)
            || candle.low > candle.open.min(candle.close)
            || candle.count == 0
            || candle.volume <= 0.0
            || candle.quote <= 0.0
            || candle.buy > candle.volume
            || candle.buy_quote > candle.quote
        {
            return None;
        }
        // Quote quantities must be consistent with the reported traded price range.
        for (base, quote) in [
            (candle.volume, candle.quote),
            (candle.buy, candle.buy_quote),
            (candle.volume - candle.buy, candle.quote - candle.buy_quote),
        ] {
            if base == 0.0 {
                if quote != 0.0 {
                    return None;
                }
            } else if quote / base < candle.low * 0.99999 || quote / base > candle.high * 1.00001 {
                return None;
            }
        }
        Some(candle)
    }

    pub fn signal(&self, symbol: &str, now_ms: i64) -> Option<ActiveTradeToxicSignal> {
        if !symbol.eq_ignore_ascii_case("BTC-PERP")
            || now_ms < self.end_ms
            || now_ms - self.end_ms > MAX_AGE_MS
        {
            return None;
        }
        let sell = self.volume - self.buy;
        let delta = self.buy - sell;
        if delta.abs() < DELTA_THRESHOLD {
            return None;
        }
        let is_buy = delta > 0.0;
        let kind = if is_buy {
            "one_hour_delta_buy_dominant"
        } else {
            "one_hour_delta_sell_dominant"
        };
        let price_change = (self.close - self.open) / self.open * 10_000.0;
        if !price_change.is_finite() {
            return None;
        }
        let span = self.high - self.low;
        let upper = if span > 0.0 {
            (self.high - self.open.max(self.close)) / span
        } else {
            0.0
        };
        let lower = if span > 0.0 {
            (self.open.min(self.close) - self.low) / span
        } else {
            0.0
        };
        Some(ActiveTradeToxicSignal {
            signal_id: format!("active-trade-{kind}-btc-perp-{}", self.end_ms),
            symbol: "BTC-PERP".into(),
            ts_ms: self.end_ms as u64,
            signal_type: if is_buy {
                ActiveTradeToxicSignalType::OneHourDeltaBuyDominant
            } else {
                ActiveTradeToxicSignalType::OneHourDeltaSellDominant
            },
            side: if is_buy {
                ToxicSide::Buy
            } else {
                ToxicSide::Sell
            },
            timeframe: Some("1h".into()),
            candle_open_ms: Some(self.open_ms as u64),
            candle_close_ms: Some(self.end_ms as u64),
            window_ms: HOUR_MS as u64,
            delta: Some(delta),
            abs_delta: Some(delta.abs()),
            threshold: Some(DELTA_THRESHOLD),
            aggressive_volume: delta.abs(),
            notional_usd: self.quote,
            trade_count: self.count,
            cvd_delta: delta,
            buy_volume: self.buy_quote,
            sell_volume: self.quote - self.buy_quote,
            imbalance_ratio: ((self.buy_quote - (self.quote - self.buy_quote)) / self.quote)
                .abs()
                .clamp(0.0, 1.0),
            open: Some(self.open),
            high: Some(self.high),
            low: Some(self.low),
            close: Some(self.close),
            price_impact_bps: Some(price_change),
            price_change_bps: Some(price_change),
            upper_wick_ratio: Some(upper),
            lower_wick_ratio: Some(lower),
            markout_5s: None,
            markout_15s: None,
            markout_60s: None,
            toxicity_score: ((delta.abs() / DELTA_THRESHOLD * 45.0).clamp(25.0, 95.0)).round()
                as u8,
            confidence: if delta.abs() >= DELTA_THRESHOLD * 2.0 || price_change.abs() >= 12.0 {
                ToxicConfidence::High
            } else if delta.abs() >= DELTA_THRESHOLD * 1.25 {
                ToxicConfidence::Medium
            } else {
                ToxicConfidence::Low
            },
            reason: vec![
                format!(
                    "Binance closed 1h absolute delta {:.1} BTC >= {:.1} BTC",
                    delta.abs(),
                    DELTA_THRESHOLD
                ),
                "OHLC and taker quantities observed from the closed exchange candle".into(),
            ],
            read_only: true,
        })
    }

    pub fn matches(&self, signal: &ActiveTradeToxicSignal, now_ms: i64) -> bool {
        self.signal(&signal.symbol, now_ms).is_some_and(|expected| {
            // Compare the complete source projection, not only its ID or timestamp.
            serde_json::to_value(expected).ok() == serde_json::to_value(signal).ok()
        })
    }
}

#[derive(Clone)]
pub struct ClosedHourEvidenceService {
    enabled: bool,
    latest: Arc<RwLock<HourCache>>,
    task: Arc<RwLock<Option<tokio::task::JoinHandle<()>>>>,
}

#[derive(Default)]
struct HourCache {
    generation: u64,
    candle: Option<ClosedHourEvidence>,
}

impl HourCache {
    fn accept(&mut self, generation: u64, candle: ClosedHourEvidence, now: i64) -> bool {
        if self.generation != generation || now < candle.end_ms || now - candle.end_ms > MAX_AGE_MS
        {
            return false;
        }
        self.candle = Some(candle);
        true
    }
}

impl ClosedHourEvidenceService {
    pub fn new(symbol: &str, binance_enabled: bool) -> Self {
        Self {
            enabled: binance_enabled && symbol.eq_ignore_ascii_case("BTC-PERP"),
            latest: Arc::new(RwLock::new(HourCache::default())),
            task: Arc::new(RwLock::new(None)),
        }
    }

    pub fn start(&self) {
        if !self.enabled || self.task.read().is_some() {
            return;
        }
        let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .build()
        else {
            return;
        };
        let latest = self.latest.clone();
        let generation = {
            let mut cache = latest.write();
            cache.generation += 1;
            cache.candle = None;
            cache.generation
        };
        let started = crate::normalizers::trade::now_ms();
        let handle = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(10));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                let now = crate::normalizers::trade::now_ms();
                let boundary = now.div_euclid(HOUR_MS) * HOUR_MS;
                if boundary <= started || now - boundary > MAX_AGE_MS {
                    continue;
                }
                if latest
                    .read()
                    .candle
                    .as_ref()
                    .is_some_and(|c| c.end_ms == boundary)
                {
                    continue;
                }
                match fetch(&client, started).await {
                    Some(candle) => {
                        let mut cache = latest.write();
                        if !cache.accept(generation, candle, crate::normalizers::trade::now_ms()) {
                            continue;
                        }
                        tracing::info!(
                            closed_at_ms = boundary,
                            "fusion closed hourly evidence observed"
                        );
                    }
                    None => tracing::debug!("fusion closed hourly evidence unavailable"),
                }
            }
        });
        *self.task.write() = Some(handle);
    }

    pub fn stop(&self) {
        {
            let mut cache = self.latest.write();
            cache.generation += 1;
            cache.candle = None;
        }
        if let Some(task) = self.task.write().take() {
            task.abort();
        }
    }

    pub fn latest(&self, symbol: &str, now_ms: i64) -> Option<ClosedHourEvidence> {
        let candle = self.latest.read().candle.clone()?;
        (symbol.eq_ignore_ascii_case("BTC-PERP")
            && now_ms >= candle.end_ms
            && now_ms - candle.end_ms <= MAX_AGE_MS)
            .then_some(candle)
    }

    pub fn diagnostic(&self, symbol: &str, now_ms: i64) -> &'static str {
        if !symbol.eq_ignore_ascii_case("BTC-PERP") {
            return "unsupported_symbol";
        }
        if !self.enabled {
            return "source_disabled";
        }
        let cache = self.latest.read();
        let Some(candle) = cache.candle.as_ref() else {
            return "not_yet_observed";
        };
        if now_ms < candle.end_ms || now_ms - candle.end_ms > MAX_AGE_MS {
            return "expired";
        }
        if candle.signal(symbol, now_ms).is_none() {
            return "below_delta";
        }
        "available"
    }
}

async fn fetch(client: &reqwest::Client, started: i64) -> Option<ClosedHourEvidence> {
    let mut response = client
        .get(URL)
        .query(&[("symbol", "BTCUSDT"), ("interval", "1h"), ("limit", "2")])
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    if response.content_length().is_some_and(|n| n > 65_536) {
        return None;
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if body.len() + chunk.len() > 65_536 {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    let rows: Value = serde_json::from_slice(&body).ok()?;
    let now = crate::normalizers::trade::now_ms();
    rows.as_array()?
        .iter()
        .filter_map(|r| ClosedHourEvidence::parse(r, "BTC-PERP", started, now))
        .max_by_key(|c| c.end_ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row() -> Value {
        serde_json::json!([
            3600000,
            "85000",
            "86000",
            "84000",
            "84900",
            "5100",
            7199999,
            "433500000",
            21000,
            "3700",
            "314500000",
            "0"
        ])
    }
    #[test]
    fn complete_closed_candle_preserves_real_ohlc_and_flow() {
        let candle = ClosedHourEvidence::parse(&row(), "BTC-PERP", 3600100, 7201000).unwrap();
        let signal = candle.signal("BTC-PERP", 7201000).unwrap();
        assert_eq!(
            signal.signal_type,
            ActiveTradeToxicSignalType::OneHourDeltaBuyDominant
        );
        assert_eq!(signal.ts_ms, 7200000);
        assert_eq!(signal.delta, Some(2300.0));
        assert_eq!(signal.high, Some(86000.0));
        assert_eq!(signal.low, Some(84000.0));
        assert_eq!(signal.trade_count, 21000);
        assert_eq!(signal.buy_volume, 314500000.0);
        assert_eq!(signal.upper_wick_ratio, Some(0.5));
        assert_eq!(signal.lower_wick_ratio, Some(0.45));
        assert!(signal.markout_5s.is_none());
        assert!(candle.signal("BTC-PERP", 7320001).is_none());
    }
    #[test]
    fn incomplete_stale_future_boot_and_foreign_candles_are_rejected() {
        for (symbol, started, now) in [
            ("ETH-PERP", 3600100, 7201000),
            ("BTC-PERP", 7200000, 7201000),
            ("BTC-PERP", 3600100, 7199999),
            ("BTC-PERP", 3600100, 7320001),
        ] {
            assert!(ClosedHourEvidence::parse(&row(), symbol, started, now).is_none());
        }
        for (index, value) in [
            (0, serde_json::json!(3600001)),
            (6, serde_json::json!(7200000)),
            (8, serde_json::json!(0)),
            (2, serde_json::json!("83000")),
            (9, serde_json::json!("6000")),
            (10, serde_json::json!("500000000")),
            (5, serde_json::json!("NaN")),
        ] {
            let mut invalid = row();
            invalid[index] = value;
            assert!(ClosedHourEvidence::parse(&invalid, "BTC-PERP", 3600100, 7201000).is_none());
        }
    }

    #[test]
    fn complete_source_projection_is_stable_and_cannot_be_tampered() {
        let candle = ClosedHourEvidence::parse(&row(), "BTC-PERP", 3600100, 7201000).unwrap();
        let signal = candle.signal("BTC-PERP", 7201000).unwrap();
        assert!(candle.matches(&signal, 7205000));
        assert_eq!(
            signal.signal_id,
            candle.signal("BTC-PERP", 7205000).unwrap().signal_id
        );
        let mut bad = signal.clone();
        bad.high = Some(87000.0);
        assert!(!candle.matches(&bad, 7205000));
        bad = signal.clone();
        bad.trade_count += 1;
        assert!(!candle.matches(&bad, 7205000));
        bad = signal.clone();
        bad.buy_volume += 1.0;
        assert!(!candle.matches(&bad, 7205000));
        bad = signal.clone();
        bad.ts_ms += 1;
        assert!(!candle.matches(&bad, 7205000));
        assert!(!candle.matches(&signal, 7320001));
        let mut low = row();
        low[9] = serde_json::json!("3000");
        low[10] = serde_json::json!("255000000");
        assert!(
            ClosedHourEvidence::parse(&low, "BTC-PERP", 3600100, 7201000)
                .unwrap()
                .signal("BTC-PERP", 7201000)
                .is_none()
        );
    }

    #[test]
    fn stopped_generation_and_expired_completions_cannot_repopulate_cache() {
        let service = ClosedHourEvidenceService::new("BTC-PERP", true);
        let candle = ClosedHourEvidence::parse(&row(), "BTC-PERP", 3600100, 7201000).unwrap();
        assert!(service.latest.write().accept(0, candle.clone(), 7201000));
        assert!(service.latest("BTC-PERP", 7201000).is_some());
        assert!(service.latest("ETH-PERP", 7201000).is_none());
        assert!(service.latest("BTC-PERP", 7320001).is_none());
        service.stop();
        assert!(!service.latest.write().accept(0, candle.clone(), 7201000));
        assert!(!service.latest.write().accept(1, candle, 7320001));
        assert!(service.latest("BTC-PERP", 7201000).is_none());
    }

    #[test]
    fn diagnostic_distinguishes_hour_context_from_feed_failure() {
        let service = ClosedHourEvidenceService::new("BTC-PERP", true);
        assert_eq!(
            service.diagnostic("ETH-PERP", 7201000),
            "unsupported_symbol"
        );
        assert_eq!(
            ClosedHourEvidenceService::new("BTC-PERP", false).diagnostic("BTC-PERP", 7201000),
            "source_disabled"
        );
        assert_eq!(service.diagnostic("BTC-PERP", 7201000), "not_yet_observed");
        let candle = ClosedHourEvidence::parse(&row(), "BTC-PERP", 3600100, 7201000).unwrap();
        assert!(service.latest.write().accept(0, candle, 7201000));
        assert_eq!(service.diagnostic("BTC-PERP", 7201000), "available");
        assert_eq!(service.diagnostic("BTC-PERP", 7320001), "expired");
        let mut low = row();
        low[9] = serde_json::json!("3000");
        low[10] = serde_json::json!("255000000");
        let low_candle = ClosedHourEvidence::parse(&low, "BTC-PERP", 3600100, 7201000).unwrap();
        assert!(service.latest.write().accept(0, low_candle, 7201000));
        assert_eq!(service.diagnostic("BTC-PERP", 7201000), "below_delta");
    }
}
