//! Read-only public contract trades. This route subscribes to the existing
//! market-data bus; opening a socket never starts collectors or modifies runtime.
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    sync::{Arc, OnceLock},
    time::Duration,
};

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Query, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use futures_util::{Sink, SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::Semaphore,
    time::{Instant, MissedTickBehavior},
};

use crate::{
    app::AppState,
    contract_whale_monitor::config::contract_whale_runtime_config,
    market_data::event_bus::MarketDataEvent,
    normalizers::trade::now_ms,
    types::{
        flow::FlowState,
        market::{AggressorSide, NormalizedTrade},
    },
};

const BATCH_INTERVAL_MS: u64 = 100;
const HEARTBEAT_MS: i64 = 1_000;
const MAX_TRADE_AGE_MS: i64 = 5_000;
const MAX_SEEN_IDS: usize = 32_768;
const MAX_TRADE_ID_BYTES: usize = 128;
const SEND_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_STREAM_CLIENTS: usize = 16;
static STREAM_CLIENTS: OnceLock<Arc<Semaphore>> = OnceLock::new();

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractFlowWsQuery {
    symbol: String,
}

pub fn parse_contract_flow_symbol(value: &str) -> Option<&'static str> {
    match value.trim().to_ascii_uppercase().as_str() {
        "BTC" => Some("BTC"),
        "ETH" => Some("ETH"),
        _ => None,
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractFlowBatch {
    pub buy_volume: f64,
    pub sell_volume: f64,
    pub buy_count: u64,
    pub sell_count: u64,
    pub venues: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractFlowWindow {
    pub symbol: String,
    pub quantity_unit: String,
    pub buy_volume: f64,
    pub sell_volume: f64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractFlowWsSnapshot {
    #[serde(rename = "type")]
    pub message_type: &'static str,
    pub symbol: String,
    pub sequence: u64,
    pub generated_at_ms: i64,
    pub source_time_ms: Option<i64>,
    pub batch: ContractFlowBatch,
    pub window60s: Option<ContractFlowWindow>,
    pub lagged_events: u64,
    pub status: &'static str,
    pub read_only: bool,
}

/// Bounded connection-local accumulator. No trade ID is exposed to clients.
pub struct ContractFlowBatcher {
    symbol: &'static str,
    normalized_symbol: String,
    allowed_venues: BTreeSet<String>,
    seen: HashMap<(String, String), i64>,
    seen_order: VecDeque<((String, String), i64)>,
    pending: ContractFlowBatch,
    pending_venues: BTreeSet<String>,
    source_time_ms: Option<i64>,
    sequence: u64,
    lagged_events: u64,
    degraded_until_ms: i64,
    last_sent_ms: Option<i64>,
}

impl ContractFlowBatcher {
    pub fn new(symbol: &'static str, allowed_venues: BTreeSet<String>) -> Self {
        Self {
            symbol,
            normalized_symbol: format!("{symbol}-PERP"),
            allowed_venues,
            seen: HashMap::new(),
            seen_order: VecDeque::new(),
            pending: ContractFlowBatch::default(),
            pending_venues: BTreeSet::new(),
            source_time_ms: None,
            sequence: 0,
            lagged_events: 0,
            degraded_until_ms: 0,
            last_sent_ms: None,
        }
    }

    pub fn accept_trade(&mut self, trade: &NormalizedTrade, now: i64) -> bool {
        let Some(key) = self.trade_key(trade, now) else {
            return false;
        };
        self.prune_seen(now);
        if self.seen.contains_key(&key) {
            return false;
        }
        if self.seen.len() >= MAX_SEEN_IDS {
            self.degraded_until_ms = now.saturating_add(MAX_TRADE_AGE_MS);
            return false;
        }
        let next_volume = match trade.aggressor_side {
            AggressorSide::Buy => self.pending.buy_volume + trade.size_btc,
            AggressorSide::Sell => self.pending.sell_volume + trade.size_btc,
        };
        if !next_volume.is_finite() {
            self.degraded_until_ms = now.saturating_add(MAX_TRADE_AGE_MS);
            return false;
        }
        self.seen.insert(key.clone(), now);
        self.seen_order.push_back((key, now));
        match trade.aggressor_side {
            AggressorSide::Buy => {
                self.pending.buy_volume = next_volume;
                self.pending.buy_count = self.pending.buy_count.saturating_add(1);
            }
            AggressorSide::Sell => {
                self.pending.sell_volume = next_volume;
                self.pending.sell_count = self.pending.sell_count.saturating_add(1);
            }
        }
        self.pending_venues.insert(trade.venue.as_key().to_string());
        self.source_time_ms = Some(
            self.source_time_ms
                .map_or(trade.ts, |last| last.max(trade.ts)),
        );
        true
    }

    /// Seed the connection baseline without creating volume, a source clock,
    /// or motion. Recent exchange IDs may be resent by a REST fallback after
    /// a pause/reconnect, while distinct IDs sharing their timestamp remain new.
    pub fn seed_recent_trades(&mut self, trades: &[NormalizedTrade], now: i64) {
        self.prune_seen(now);
        for trade in trades {
            let Some(key) = self.trade_key(trade, now) else {
                continue;
            };
            if self.seen.contains_key(&key) {
                continue;
            }
            if self.seen.len() >= MAX_SEEN_IDS {
                self.degraded_until_ms = now.saturating_add(MAX_TRADE_AGE_MS);
                break;
            }
            self.seen.insert(key.clone(), now);
            self.seen_order.push_back((key, now));
        }
    }

    fn trade_key(&self, trade: &NormalizedTrade, now: i64) -> Option<(String, String)> {
        let venue = trade.venue.as_key();
        if trade.symbol != self.normalized_symbol
            || !self.allowed_venues.contains(venue)
            || trade.ts <= 0
            || trade.ts > now
            || now.saturating_sub(trade.ts) > MAX_TRADE_AGE_MS
            || !trade.price.is_finite()
            || trade.price <= 0.0
            || !trade.size_btc.is_finite()
            || trade.size_btc <= 0.0
            || !trade.size_usd.is_finite()
            || trade.size_usd <= 0.0
        {
            return None;
        }
        let Some(id) = trade
            .trade_id
            .as_deref()
            .filter(|id| !id.trim().is_empty() && id.len() <= MAX_TRADE_ID_BYTES)
        else {
            // Without an exchange ID a replay cannot be distinguished from a
            // new execution. It may remain in canonical totals, never a pulse.
            return None;
        };
        Some((venue.to_string(), id.to_string()))
    }

    fn prune_seen(&mut self, now: i64) {
        // Retain IDs longer than the accepted source age so reconnect/resend
        // cannot become a new pulse even at the inclusive 5-second boundary.
        while self
            .seen_order
            .front()
            .is_some_and(|(_, at)| now.saturating_sub(*at) > MAX_TRADE_AGE_MS + HEARTBEAT_MS)
        {
            if let Some((key, _)) = self.seen_order.pop_front() {
                self.seen.remove(&key);
            }
        }
    }

    pub fn record_lag(&mut self, skipped: u64, now: i64) {
        self.lagged_events = self.lagged_events.saturating_add(skipped);
        self.degraded_until_ms = now.saturating_add(MAX_TRADE_AGE_MS);
        self.pending = ContractFlowBatch::default();
        self.pending_venues.clear();
    }

    pub fn snapshot_if_due(
        &mut self,
        now: i64,
        window60s: Option<ContractFlowWindow>,
    ) -> Option<ContractFlowWsSnapshot> {
        let has_batch = self.pending.buy_count > 0 || self.pending.sell_count > 0;
        if !has_batch
            && self
                .last_sent_ms
                .is_some_and(|last| now.saturating_sub(last) < HEARTBEAT_MS)
        {
            return None;
        }
        self.sequence = self.sequence.saturating_add(1);
        self.last_sent_ms = Some(now);
        let mut batch = std::mem::take(&mut self.pending);
        batch.venues = std::mem::take(&mut self.pending_venues)
            .into_iter()
            .collect();
        let status = if now < self.degraded_until_ms {
            "degraded"
        } else if self.source_time_ms.is_none() {
            "waiting"
        } else if self
            .source_time_ms
            .is_some_and(|ts| now.saturating_sub(ts) > MAX_TRADE_AGE_MS)
        {
            "delayed"
        } else {
            "fresh"
        };
        Some(ContractFlowWsSnapshot {
            message_type: "contract_flow",
            symbol: self.symbol.to_string(),
            sequence: self.sequence,
            generated_at_ms: now,
            source_time_ms: self.source_time_ms,
            batch,
            window60s,
            lagged_events: self.lagged_events,
            status,
            read_only: true,
        })
    }
}

/// Same configured contract-source filter as the summary, with no storage,
/// detector, grade, or alert work on the high-frequency stream.
pub fn contract_flow_window(
    flow: &FlowState,
    symbol: &str,
    allowed_venues: &BTreeSet<String>,
    now: i64,
) -> Option<ContractFlowWindow> {
    if flow.symbol != format!("{symbol}-PERP")
        || flow.updated_at <= 0
        || flow.updated_at > now
        || now.saturating_sub(flow.updated_at) > MAX_TRADE_AGE_MS
    {
        return None;
    }
    let window = flow
        .windows
        .values()
        .find(|window| window.window_ms == 60_000)?;
    if window.symbol != flow.symbol
        || window.now_ts <= 0
        || window.now_ts > now
        || now.saturating_sub(window.now_ts) > MAX_TRADE_AGE_MS
    {
        return None;
    }
    let mut buy = 0.0;
    let mut sell = 0.0;
    let mut observed = false;
    for (venue, row) in &window.venue_breakdown {
        if !allowed_venues.contains(venue) || row.trade_count == 0 {
            continue;
        }
        if !row.aggressive_buy_btc.is_finite()
            || row.aggressive_buy_btc < 0.0
            || !row.aggressive_sell_btc.is_finite()
            || row.aggressive_sell_btc < 0.0
            || !row.last_trade_ts.is_some_and(|ts| {
                ts > 0 && ts <= window.now_ts && window.now_ts.saturating_sub(ts) <= 60_000
            })
        {
            return None;
        }
        buy += row.aggressive_buy_btc;
        sell += row.aggressive_sell_btc;
        observed = true;
    }
    if !observed || !buy.is_finite() || !sell.is_finite() {
        return None;
    }
    Some(ContractFlowWindow {
        symbol: symbol.to_string(),
        quantity_unit: symbol.to_string(),
        buy_volume: buy,
        sell_volume: sell,
        updated_at_ms: window.now_ts,
    })
}

pub async fn contract_flow_ws_route(
    State(state): State<AppState>,
    Query(query): Query<ContractFlowWsQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let Some(symbol) = parse_contract_flow_symbol(&query.symbol) else {
        return (StatusCode::BAD_REQUEST, "unsupported contract-flow symbol").into_response();
    };
    // Existing API middleware checks operator access before this handler. WS
    // additionally checks the same dashboard origins because CORS alone does
    // not reject a WebSocket upgrade from an unrelated page.
    if let Some(origin) = headers.get(header::ORIGIN) {
        let mut allowed = vec![
            format!("http://127.0.0.1:{}", state.config().api_port),
            format!("http://localhost:{}", state.config().api_port),
        ];
        if let Ok(configured) = std::env::var("ALLOWED_DASHBOARD_ORIGIN") {
            allowed.push(configured);
        }
        if !allowed
            .iter()
            .any(|value| origin.as_bytes() == value.as_bytes())
        {
            return (StatusCode::FORBIDDEN, "dashboard origin rejected").into_response();
        }
    }
    let limiter = STREAM_CLIENTS
        .get_or_init(|| Arc::new(Semaphore::new(MAX_STREAM_CLIENTS)))
        .clone();
    let Ok(permit) = limiter.try_acquire_owned() else {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            "contract-flow stream capacity reached",
        )
            .into_response();
    };
    ws.max_message_size(4096)
        .max_frame_size(4096)
        .on_upgrade(move |socket| async move {
            // The owned permit spans the connection and is released for every
            // exit, including timeout, close, upgrade failure, and cancellation.
            let _permit = permit;
            stream_contract_flow(socket, state, symbol).await;
        })
        .into_response()
}

async fn send_bounded<S: Sink<Message> + Unpin>(sender: &mut S, message: Message) -> bool {
    matches!(
        tokio::time::timeout(SEND_TIMEOUT, sender.send(message)).await,
        Ok(Ok(()))
    )
}

async fn stream_contract_flow(socket: WebSocket, state: AppState, symbol: &'static str) {
    let (mut sender, mut receiver) = socket.split();
    let mut trades = state.subscribe_contract_market_data();
    let config = contract_whale_runtime_config();
    let allowed_venues = ["binance", "bybit", "okx", "bitfinex"]
        .into_iter()
        .filter(|venue| config.exchange_enabled(venue))
        .map(str::to_string)
        .collect::<BTreeSet<_>>();
    let mut batcher = ContractFlowBatcher::new(symbol, allowed_venues.clone());
    // Subscribe before reading the baseline. A trade that enters both the
    // buffer and receiver during this handoff is treated as initial history,
    // so it cannot be replayed as a new pulse on a resumed connection.
    let baseline_at = now_ms();
    batcher.seed_recent_trades(
        &state.recent_contract_trades_for_stream(
            symbol,
            baseline_at.saturating_sub(MAX_TRADE_AGE_MS),
        ),
        now_ms(),
    );
    let mut interval = tokio::time::interval(Duration::from_millis(BATCH_INTERVAL_MS));
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut last_window = Instant::now() - Duration::from_secs(1);
    let mut window = None;
    loop {
        tokio::select! {
            event = trades.recv() => match event {
                Ok(MarketDataEvent::Trade(trade)) => { batcher.accept_trade(&trade, now_ms()); }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => batcher.record_lag(skipped, now_ms()),
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            },
            _ = interval.tick() => {
                if last_window.elapsed() >= Duration::from_secs(1) {
                    let flow = state.flow_state_for_symbol(&format!("{symbol}-PERP"));
                    // Non-primary symbols are computed on read. Validate after
                    // that computation so crossing a millisecond does not turn
                    // a freshly computed ETH window into a future timestamp.
                    window = contract_flow_window(&flow, symbol, &allowed_venues, now_ms());
                    last_window = Instant::now();
                }
                let now = now_ms();
                if let Some(snapshot) = batcher.snapshot_if_due(now, window.clone()) {
                    let Ok(payload) = serde_json::to_string(&snapshot) else { break; };
                    if !send_bounded(&mut sender, Message::Text(payload)).await { break; }
                }
            },
            incoming = receiver.next() => match incoming {
                Some(Ok(Message::Ping(payload))) => { if !send_bounded(&mut sender, Message::Pong(payload)).await { break; } }
                Some(Ok(Message::Pong(_))) => {}
                // This endpoint accepts no client commands or uploaded data.
                Some(Ok(_)) | Some(Err(_)) | None => break,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        pin::Pin,
        task::{Context, Poll},
    };

    struct StalledSink;
    impl Sink<Message> for StalledSink {
        type Error = ();
        fn poll_ready(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            Poll::Pending
        }
        fn start_send(self: Pin<&mut Self>, _: Message) -> Result<(), Self::Error> {
            unreachable!("stalled sink cannot become ready")
        }
        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            Poll::Pending
        }
        fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }
    }

    #[tokio::test]
    async fn stalled_client_send_is_bounded() {
        assert!(!send_bounded(&mut StalledSink, Message::Text("test".to_string())).await);
    }
}
