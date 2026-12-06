use serde::{Deserialize, Serialize};

pub const FRESHNESS_MS: i64 = 180_000;
pub const VENUES: [&str; 3] = ["binance", "okx", "bybit"];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VenueSnapshot {
    pub exchange: String,
    pub rate: f64,
    pub interval_hours: f64,
    pub oi_notional_usd: f64,
    pub source_time_ms: i64,
    pub received_at_ms: i64,
    pub oi_time_ms: i64,
    pub next_funding_time_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FundingVenue {
    pub exchange: String,
    pub rate: Option<f64>,
    pub rate8h: Option<f64>,
    pub interval_hours: Option<f64>,
    pub oi_notional_usd: Option<f64>,
    pub weight: Option<f64>,
    pub source_time_ms: Option<i64>,
    pub oi_time_ms: Option<i64>,
    pub next_funding_time_ms: Option<i64>,
    pub status: String,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FundingPoint {
    pub time: i64,
    pub observed_at_ms: i64,
    pub close: Option<f64>,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub source_count: usize,
    pub coverage_key: String,
    pub coverage_changed: bool,
    pub closed: bool,
    pub venues: Vec<FundingVenue>,
}

pub fn aggregate(snapshots: &[VenueSnapshot], at: i64) -> FundingPoint {
    let mut venues = VENUES
        .iter()
        .map(|exchange| {
            let snapshot = snapshots
                .iter()
                .filter(|s| s.exchange == *exchange)
                .max_by_key(|s| s.received_at_ms);
            let reason = snapshot
                .map(|s| invalid_reason(s, at))
                .unwrap_or(Some("no_data"));
            let finite = |v: f64| v.is_finite().then_some(v);
            FundingVenue {
                exchange: (*exchange).into(),
                rate: snapshot.and_then(|s| finite(s.rate)),
                rate8h: snapshot
                    .filter(|s| s.interval_hours.is_finite() && s.interval_hours > 0.0)
                    .and_then(|s| finite(s.rate * 8.0 / s.interval_hours)),
                interval_hours: snapshot.and_then(|s| finite(s.interval_hours)),
                oi_notional_usd: snapshot.and_then(|s| finite(s.oi_notional_usd)),
                weight: None,
                source_time_ms: snapshot.map(|s| s.source_time_ms),
                oi_time_ms: snapshot.map(|s| s.oi_time_ms),
                next_funding_time_ms: snapshot.map(|s| s.next_funding_time_ms),
                status: if reason.is_none() {
                    "healthy"
                } else if reason == Some("stale") || reason == Some("settlement_pending") {
                    "stale"
                } else {
                    "unavailable"
                }
                .into(),
                reason: reason.map(str::to_owned),
            }
        })
        .collect::<Vec<_>>();
    let eligible = venues
        .iter()
        .filter(|v| v.status == "healthy")
        .collect::<Vec<_>>();
    let source_count = eligible.len();
    let total: f64 = eligible.iter().filter_map(|v| v.oi_notional_usd).sum();
    let coverage_key = eligible
        .iter()
        .map(|v| v.exchange.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let mut value = 0.0;
    if total.is_finite() && total > 0.0 {
        for venue in &mut venues {
            if venue.status == "healthy" {
                let weight = venue.oi_notional_usd.unwrap_or_default() / total;
                venue.weight = Some(weight);
                value += weight * venue.rate8h.unwrap_or_default();
            }
        }
    }
    let close = (source_count >= 2 && total.is_finite() && total > 0.0 && value.is_finite())
        .then_some(value);
    FundingPoint {
        time: at / 60_000 * 60_000,
        observed_at_ms: at,
        close,
        high: close,
        low: close,
        source_count,
        coverage_key,
        coverage_changed: false,
        closed: false,
        venues,
    }
}

fn invalid_reason(s: &VenueSnapshot, at: i64) -> Option<&'static str> {
    if !s.rate.is_finite()
        || s.rate.abs() > 1.0
        || !s.interval_hours.is_finite()
        || s.interval_hours <= 0.0
        || s.interval_hours > 24.0
        || !s.oi_notional_usd.is_finite()
        || s.oi_notional_usd <= 0.0
    {
        return Some("invalid_value");
    }
    if [s.source_time_ms, s.received_at_ms, s.oi_time_ms]
        .iter()
        .any(|t| *t <= 0 || *t > at)
    {
        return Some("invalid_time");
    }
    if at - s.source_time_ms > FRESHNESS_MS
        || at - s.oi_time_ms > FRESHNESS_MS
        || at - s.received_at_ms > FRESHNESS_MS
    {
        return Some("stale");
    }
    if s.next_funding_time_ms <= at {
        return Some("settlement_pending");
    }
    None
}

pub fn revalidate(point: &FundingPoint, at: i64) -> FundingPoint {
    let snapshots = point
        .venues
        .iter()
        .filter_map(|v| {
            Some(VenueSnapshot {
                exchange: v.exchange.clone(),
                rate: v.rate?,
                interval_hours: v.interval_hours?,
                oi_notional_usd: v.oi_notional_usd?,
                source_time_ms: v.source_time_ms?,
                received_at_ms: point.observed_at_ms,
                oi_time_ms: v.oi_time_ms?,
                next_funding_time_ms: v.next_funding_time_ms?,
            })
        })
        .collect::<Vec<_>>();
    let mut latest = aggregate(&snapshots, at);
    latest.observed_at_ms = point.observed_at_ms;
    latest.coverage_changed = point.coverage_changed || latest.coverage_key != point.coverage_key;
    latest
}

pub fn interval_ms(interval: &str) -> Option<i64> {
    Some(match interval {
        "1m" => 60_000,
        "5m" => 300_000,
        "15m" => 900_000,
        "30m" => 1_800_000,
        "1h" => 3_600_000,
        "4h" => 14_400_000,
        "1d" => 86_400_000,
        _ => return None,
    })
}
