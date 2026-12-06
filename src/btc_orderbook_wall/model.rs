use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Bid,
    Ask,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WallEvent {
    pub event_id: String,
    pub wall_id: String,
    pub event_type: String,
    pub side: Side,
    pub price: f64,
    pub quantity_btc: f64,
    pub previous_quantity_btc: Option<f64>,
    pub added_quantity_btc: Option<f64>,
    pub distance_pct: f64,
    pub notional_usd: f64,
    pub observed_at_ms: i64,
    pub first_seen_ms: i64,
    pub quality: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WallView {
    pub wall_id: String,
    pub side: Side,
    pub price: f64,
    pub quantity_btc: f64,
    pub distance_pct: f64,
    pub notional_usd: f64,
    pub first_seen_ms: i64,
    pub last_seen_ms: i64,
    pub status: String,
    pub origin: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookStatus {
    pub status: String,
    pub as_of_ms: Option<i64>,
    pub mid: Option<f64>,
    pub bid_coverage_pct: Option<f64>,
    pub ask_coverage_pct: Option<f64>,
    pub full_band_covered: bool,
    pub update_count: u64,
}
