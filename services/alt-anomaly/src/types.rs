use serde::{Deserialize, Serialize};

pub const POLICY_VERSION: &str = "bacm-anomaly-v1";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Bar {
    pub symbol: String,
    pub open_time_ms: i64,
    pub period_sec: u32,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub quote_volume: f64,
    pub taker_buy_quote: f64,
    pub trades: u64,
    pub complete: bool,
    pub historical: bool,
    pub gap: bool,
}

impl Bar {
    pub fn end_ms(&self) -> i64 {
        self.open_time_ms
            .saturating_add(i64::from(self.period_sec) * 1000)
    }
    pub fn valid(&self) -> bool {
        !self.symbol.is_empty()
            && self.symbol.len() <= 32
            && self
                .symbol
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            && matches!(self.period_sec, 15 | 60 | 300)
            && self.open_time_ms >= 0
            && self
                .open_time_ms
                .checked_add(i64::from(self.period_sec) * 1000)
                .is_some()
            && [self.open, self.high, self.low, self.close]
                .iter()
                .all(|v| v.is_finite() && *v > 0.0)
            && self.high >= self.open.max(self.close)
            && self.low <= self.open.min(self.close)
            && self.quote_volume.is_finite()
            && self.quote_volume >= 0.0
            && self.taker_buy_quote.is_finite()
            && self.taker_buy_quote >= 0.0
            && self.taker_buy_quote <= self.quote_volume + 0.01
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Context {
    pub quote_volume_24h: f64,
    #[serde(default)]
    pub startup_baseline: bool,
    #[serde(default)]
    pub observed_since_ms: Option<i64>,
    pub oi_change_pct_5m: Option<f64>,
    pub oi_abs_median_pct_5m: Option<f64>,
    pub oi_span_sec: Option<u32>,
    pub oi_updated_at_ms: Option<i64>,
    pub funding_rate: Option<f64>,
    pub funding_interval_hours: Option<f64>,
    pub funding_updated_at_ms: Option<i64>,
    pub market_return_pct: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Grade {
    C,
    B,
    A,
    S,
}
impl Grade {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::C => "C",
            Self::B => "B",
            Self::A => "A",
            Self::S => "S",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Detection {
    pub symbol: String,
    pub timestamp_ms: i64,
    pub window_sec: u32,
    pub grade: Grade,
    pub kind: String,
    pub direction: String,
    pub notional_usd: f64,
    pub reference_volume_24h: f64,
    pub volume_multiple: Option<f64>,
    pub price_change_pct: f64,
    pub net_taker_ratio: f64,
    pub oi_change_pct: Option<f64>,
    pub oi_span_sec: Option<u32>,
    pub funding_rate_8h: Option<f64>,
    pub baseline_samples: usize,
    pub baseline_required: usize,
    pub baseline_state: String,
    pub evidence: Vec<String>,
    pub missing: Vec<String>,
    pub market_wide: bool,
    pub notification_eligible: bool,
    #[serde(rename = "qualificationReason")]
    pub notification_reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: String,
    pub opened_at_ms: i64,
    pub updated_at_ms: i64,
    pub peak_grade: Grade,
    pub closed: bool,
    pub notification_state: String,
    pub notification_reason: String,
    pub message_id: Option<String>,
    pub policy_version: String,
    #[serde(flatten)]
    pub detection: Detection,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceSnapshot {
    pub disk_used_bytes: u64,
    pub disk_reserved_bytes: u64,
    pub disk_limit_bytes: u64,
    pub filesystem_free_bytes: u64,
    pub memory_rss_bytes: Option<u64>,
    pub memory_limit_bytes: u64,
    pub pressure: String,
    pub backfill_paused: bool,
    pub writes_paused: bool,
    pub reclaimed_bytes: u64,
    pub last_cleanup_ms: Option<i64>,
}
