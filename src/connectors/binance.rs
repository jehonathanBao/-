use std::{collections::BTreeMap, sync::Arc, time::Duration};

use futures_util::{SinkExt, StreamExt};
use parking_lot::RwLock;
use serde::Deserialize;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

use crate::{
    market_data::{
        desk_stream::{DeskChannel, DeskReason, DeskStreamEvent, DeskSymbol, DeskTrade},
        event_bus::{MarketDataBus, MarketDataEvent},
        execution_stream::{
            ExecutionMarket, ExecutionProvenance, ExecutionStreamEvent, VisibleExecutionBook,
            VisibleExecutionTrade,
        },
    },
    normalizers::{
        book::{normalize_book, RawBookInput},
        trade::{normalize_binance_agg_trade, BinanceAggTrade},
    },
    types::market::{Venue, VenueConnectionStatus, VenueHealth},
};

use super::manager::{mark_book, mark_message, mark_parse_error, mark_trade, set_status};

const MARKET_URL: &str =
    "wss://fstream.binance.com/market/stream?streams=btcusdt@aggTrade/ethusdt@aggTrade";
const BOOK_URL: &str =
    "wss://fstream.binance.com/public/stream?streams=btcusdt@depth20@100ms/ethusdt@depth20@100ms";
const REST_SYMBOLS: [&str; 2] = ["BTCUSDT", "ETHUSDT"];
const CONNECT_TIMEOUT_SECS: u64 = 8;
const REST_POLL_INTERVAL_MS: u64 = 1000;
const REST_FALLBACK_MAX_MS: u64 = 30_000;

#[derive(Debug, Deserialize)]
struct Combined {
    stream: Option<serde_json::Value>,
    data: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct Depth {
    #[serde(rename = "E")]
    event_time: Option<i64>,
    #[serde(rename = "T")]
    transaction_time: Option<serde_json::Value>,
    #[serde(rename = "U")]
    first_update_id: Option<serde_json::Value>,
    #[serde(rename = "u")]
    final_update_id: Option<serde_json::Value>,
    #[serde(rename = "pu")]
    previous_final_update_id: Option<serde_json::Value>,
    st: Option<serde_json::Value>,
    s: Option<String>,
    #[serde(alias = "b")]
    bids: Option<Vec<[String; 2]>>,
    #[serde(alias = "a")]
    asks: Option<Vec<[String; 2]>>,
}

#[derive(Debug, Deserialize)]
struct RestAggTrade {
    a: serde_json::Value,
    p: String,
    q: String,
    #[serde(rename = "T")]
    trade_time: Option<i64>,
    m: bool,
}

pub async fn run(bus: MarketDataBus, health: Arc<RwLock<BTreeMap<String, VenueHealth>>>) {
    let connected = Arc::new(RwLock::new([false; 2]));
    tokio::join!(
        run_channel(
            MARKET_URL,
            0,
            connected.clone(),
            bus.clone(),
            health.clone()
        ),
        run_channel(BOOK_URL, 1, connected, bus, health)
    );
}

fn channel_status(
    connected: &RwLock<[bool; 2]>,
    channel: usize,
    status: VenueConnectionStatus,
) -> VenueConnectionStatus {
    let mut states = connected.write();
    states[channel] = matches!(status, VenueConnectionStatus::Connected);
    if matches!(status, VenueConnectionStatus::Connected) && !states.iter().all(|live| *live) {
        VenueConnectionStatus::Degraded
    } else {
        status
    }
}

async fn run_channel(
    url: &str,
    channel: usize,
    connected: Arc<RwLock<[bool; 2]>>,
    bus: MarketDataBus,
    health: Arc<RwLock<BTreeMap<String, VenueHealth>>>,
) {
    let rest_client = reqwest::Client::new();
    let desk_channel = if channel == 0 {
        DeskChannel::Trades
    } else {
        DeskChannel::Quotes
    };
    bus.reset_desk_channel(desk_channel);
    loop {
        set_status(
            &bus,
            &health,
            Venue::Binance,
            channel_status(&connected, channel, VenueConnectionStatus::Connecting),
            None,
        );
        match tokio::time::timeout(
            Duration::from_secs(CONNECT_TIMEOUT_SECS),
            connect_async(url),
        )
        .await
        {
            Ok(Ok((ws, _))) => {
                set_status(
                    &bus,
                    &health,
                    Venue::Binance,
                    channel_status(&connected, channel, VenueConnectionStatus::Connected),
                    None,
                );
                let (mut write, mut read) = ws.split();
                while let Ok(Some(message)) =
                    tokio::time::timeout(Duration::from_secs(30), read.next()).await
                {
                    match message {
                        Ok(message) => {
                            if let Message::Ping(payload) = message {
                                if write.send(Message::Pong(payload)).await.is_err() {
                                    break;
                                }
                                continue;
                            }
                            if matches!(message, Message::Close(_)) {
                                break;
                            }
                            if let Ok(text) = message.to_text() {
                                mark_message(&bus, &health, Venue::Binance);
                                handle_channel_message(text, desk_channel, &bus, &health);
                            }
                        }
                        Err(error) => {
                            set_status(
                                &bus,
                                &health,
                                Venue::Binance,
                                channel_status(
                                    &connected,
                                    channel,
                                    VenueConnectionStatus::Degraded,
                                ),
                                Some(error.to_string()),
                            );
                            break;
                        }
                    }
                }
                // Only this socket can revoke this desk channel. Aggregate venue
                // health remains available to the unchanged execution observer.
                bus.reset_desk_channel(desk_channel);
            }
            Ok(Err(error)) => {
                set_status(
                    &bus,
                    &health,
                    Venue::Binance,
                    channel_status(&connected, channel, VenueConnectionStatus::Error),
                    Some(error.to_string()),
                );
                if let Err(error) =
                    run_rest_polling(&rest_client, &bus, &health, channel == 0).await
                {
                    set_status(
                        &bus,
                        &health,
                        Venue::Binance,
                        VenueConnectionStatus::Error,
                        Some(format!("binance rest fallback failed: {error}")),
                    );
                }
            }
            Err(_) => {
                set_status(
                    &bus,
                    &health,
                    Venue::Binance,
                    channel_status(&connected, channel, VenueConnectionStatus::Degraded),
                    Some(format!(
                        "binance websocket connect timed out after {CONNECT_TIMEOUT_SECS}s; using REST fallback"
                    )),
                );
                if let Err(error) =
                    run_rest_polling(&rest_client, &bus, &health, channel == 0).await
                {
                    set_status(
                        &bus,
                        &health,
                        Venue::Binance,
                        VenueConnectionStatus::Error,
                        Some(format!("binance rest fallback failed: {error}")),
                    );
                }
            }
        }
        set_status(
            &bus,
            &health,
            Venue::Binance,
            channel_status(&connected, channel, VenueConnectionStatus::Reconnecting),
            None,
        );
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

async fn run_rest_polling(
    client: &reqwest::Client,
    bus: &MarketDataBus,
    health: &Arc<RwLock<BTreeMap<String, VenueHealth>>>,
    market_channel: bool,
) -> anyhow::Result<()> {
    set_status(
        bus,
        health,
        Venue::Binance,
        VenueConnectionStatus::Degraded,
        Some("binance websocket unavailable; reading public REST polling fallback".to_string()),
    );
    let fallback_deadline =
        tokio::time::Instant::now() + Duration::from_millis(REST_FALLBACK_MAX_MS);
    let mut interval = tokio::time::interval(Duration::from_millis(REST_POLL_INTERVAL_MS));
    loop {
        interval.tick().await;
        if tokio::time::Instant::now() >= fallback_deadline {
            return Ok(());
        }
        if market_channel {
            fetch_rest_trades(client, bus, health).await?;
        } else {
            fetch_rest_depth(client, bus, health).await?;
        }
    }
}

async fn fetch_rest_trades(
    client: &reqwest::Client,
    bus: &MarketDataBus,
    health: &Arc<RwLock<BTreeMap<String, VenueHealth>>>,
) -> anyhow::Result<()> {
    bus.reset_execution("rest_fallback");
    for symbol in REST_SYMBOLS {
        let url = format!("https://fapi.binance.com/fapi/v1/aggTrades?symbol={symbol}&limit=100");
        let trades = client
            .get(url)
            .timeout(Duration::from_secs(5))
            .send()
            .await?
            .error_for_status()?
            .json::<Vec<RestAggTrade>>()
            .await?;
        for raw in trades {
            let raw = BinanceAggTrade {
                s: symbol.to_string(),
                a: Some(raw.a),
                t: None,
                p: raw.p,
                q: raw.q,
                trade_time: raw.trade_time,
                event_time: raw.trade_time,
                m: raw.m,
            };
            if let Some(trade) = normalize_binance_agg_trade(raw) {
                mark_trade(bus, health, Venue::Binance, trade.ts);
                bus.publish(MarketDataEvent::Trade(trade));
            }
        }
    }
    Ok(())
}

async fn fetch_rest_depth(
    client: &reqwest::Client,
    bus: &MarketDataBus,
    health: &Arc<RwLock<BTreeMap<String, VenueHealth>>>,
) -> anyhow::Result<()> {
    bus.reset_execution("rest_fallback");
    for symbol in REST_SYMBOLS {
        let url = format!("https://fapi.binance.com/fapi/v1/depth?symbol={symbol}&limit=20");
        let mut raw = client
            .get(url)
            .timeout(Duration::from_secs(5))
            .send()
            .await?
            .error_for_status()?
            .json::<Depth>()
            .await?;
        raw.s = Some(symbol.to_string());
        handle_depth(raw, bus, health, None);
    }
    Ok(())
}

fn handle_channel_message(
    text: &str,
    channel: DeskChannel,
    bus: &MarketDataBus,
    health: &Arc<RwLock<BTreeMap<String, VenueHealth>>>,
) {
    let received_at_ms = crate::normalizers::trade::now_ms();
    publish_desk_message(text, channel, bus, received_at_ms);
    handle_legacy_message(text, bus, health, received_at_ms);
}

#[cfg(test)]
fn handle_message(
    text: &str,
    bus: &MarketDataBus,
    health: &Arc<RwLock<BTreeMap<String, VenueHealth>>>,
) {
    let channel = if serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| value["data"]["e"].as_str().map(str::to_owned))
        .as_deref()
        == Some("aggTrade")
    {
        DeskChannel::Trades
    } else {
        DeskChannel::Quotes
    };
    handle_channel_message(text, channel, bus, health);
}

/// Fixed synthetic RX adapter for cross-module tests; absent from release builds.
#[cfg(test)]
pub(crate) fn handle_synthetic_price_message(text:&str,bus:&MarketDataBus,received:i64,clock:fn()->i64) {
    let mut map=BTreeMap::new();
    let mut health=VenueHealth::start_attempted_with_symbol(Venue::Binance,"BTC-PERP");
    health.status=crate::types::market::VenueConnectionStatus::Connected;
    map.insert(Venue::Binance.as_key().to_string(),health);
    handle_legacy_message_clock(text,bus,&Arc::new(RwLock::new(map)),received,clock);
}

/// Independent q / public-mid qualification on the existing socket only.
/// Unknown or conflicting stream identity revokes the whole affected channel;
/// a known, matching BTC/ETH identity permits symbol-local invalidation.
fn publish_desk_message(text: &str, channel: DeskChannel, bus: &MarketDataBus, received: i64) {
    let Ok(combined) = serde_json::from_str::<Combined>(text) else {
        bus.invalidate_desk(channel, None, received, DeskReason::MalformedSource);
        return;
    };
    let data = &combined.data;
    let symbol = data
        .get("s")
        .and_then(serde_json::Value::as_str)
        .and_then(DeskSymbol::from_provider);
    let stream = combined.stream.as_ref().and_then(serde_json::Value::as_str);
    let expected_stream = symbol.map(|symbol| {
        format!(
            "{}{}",
            symbol.provider().to_ascii_lowercase(),
            match channel {
                DeskChannel::Trades => "@aggTrade",
                DeskChannel::Quotes => "@depth20@100ms",
            }
        )
    });
    let scoped = symbol.filter(|_| stream == expected_stream.as_deref());
    let Some(symbol) = scoped else {
        bus.invalidate_desk(channel, None, received, DeskReason::InvalidSource);
        return;
    };
    let event_time = data.get("E").and_then(serde_json::Value::as_i64);
    let transaction_time = data.get("T").and_then(serde_json::Value::as_i64);
    let reject_clock = || {
        bus.publish_desk(DeskStreamEvent::ClockRejected {
            channel,
            symbol: scoped,
            epoch: bus.desk_epoch(channel),
            event_at_ms: event_time,
            transaction_at_ms: transaction_time,
            received_at_ms: received,
        })
    };
    let (Some(event_time), Some(transaction_time)) = (event_time, transaction_time) else {
        reject_clock();
        return;
    };
    let provenance = ExecutionProvenance {
        market: ExecutionMarket::BinanceUsdsPerpetual,
        provider_symbol: symbol.provider().into(),
        epoch: bus.desk_epoch(channel),
        received_at_ms: received,
        event_time_ms: event_time,
        transaction_time_ms: transaction_time,
    };
    if !provenance.valid_for(
        Venue::Binance,
        symbol.normalized(),
        transaction_time,
        received,
    ) {
        reject_clock();
        return;
    }
    if data
        .get("st")
        .is_some_and(|value| value.as_u64() != Some(1))
    {
        bus.invalidate_desk(channel, scoped, received, DeskReason::InvalidSource);
        return;
    }
    let event = match channel {
        DeskChannel::Trades => (|| {
            if data.get("e")?.as_str()? != "aggTrade" || data.get("a")?.as_u64()? == 0 {
                return None;
            }
            let raw: BinanceAggTrade = serde_json::from_value(data.clone()).ok()?;
            let trade = normalize_binance_agg_trade(raw)?;
            let row = DeskTrade {
                total_quantity: trade.size_btc,
                trade,
                provenance,
            };
            row.valid(received).then_some(DeskStreamEvent::Trade(row))
        })(),
        DeskChannel::Quotes => (|| {
            if data.get("e")?.as_str()? != "depthUpdate" {
                return None;
            }
            let raw: Depth = serde_json::from_value(data.clone()).ok()?;
            let bids = raw.bids?;
            let asks = raw.asks?;
            if !valid_execution_levels(&bids) || !valid_execution_levels(&asks) {
                return None;
            }
            let book = normalize_book(RawBookInput {
                venue: Venue::Binance,
                symbol: symbol.provider().into(),
                ts: transaction_time,
                bids: parse_levels(bids),
                asks: parse_levels(asks),
            })?;
            let row = VisibleExecutionBook {
                book,
                provenance,
                first_update_id: raw.first_update_id?.as_u64()?,
                final_update_id: raw.final_update_id?.as_u64()?,
                previous_final_update_id: raw.previous_final_update_id?.as_u64()?,
            };
            row.valid(received).then_some(DeskStreamEvent::Quote(row))
        })(),
    };
    if let Some(event) = event {
        bus.publish_desk(event);
    } else {
        bus.invalidate_desk(channel, scoped, received, DeskReason::InvalidSource);
    }
}

fn handle_legacy_message(
    text: &str,
    bus: &MarketDataBus,
    health: &Arc<RwLock<BTreeMap<String, VenueHealth>>>,
    received_at_ms: i64,
) {
    handle_legacy_message_clock(text,bus,health,received_at_ms,crate::normalizers::trade::now_ms);
}
fn handle_legacy_message_clock(
    text:&str,bus:&MarketDataBus,health:&Arc<RwLock<BTreeMap<String,VenueHealth>>>,received_at_ms:i64,clock:fn()->i64,
) {
    let Ok(combined) = serde_json::from_str::<Combined>(text) else {
        mark_parse_error(
            bus,
            health,
            Venue::Binance,
            "binance combined stream json parse error",
        );
        bus.reset_execution("execution_json_parse_error");
        return;
    };
    if matches!(
        combined.data.get("e").and_then(|v| v.as_str()),
        Some("aggTrade" | "trade")
    ) {
        if let Ok(raw) = serde_json::from_value::<BinanceAggTrade>(combined.data.clone()) {
            if let Some(trade) = normalize_binance_agg_trade(raw) {
                mark_trade(bus, health, Venue::Binance, trade.ts);
                let visible = visible_trade_from_payload(
                    &combined.data,
                    combined.stream.as_ref().and_then(serde_json::Value::as_str),
                    &trade,
                    bus.execution_epoch(),
                    received_at_ms,
                    clock,
                );
                bus.publish(MarketDataEvent::Trade(trade));
                if let Some(visible) = visible {
                    bus.publish_execution(ExecutionStreamEvent::Trade(visible));
                } else {
                    bus.reset_execution("invalid_visible_trade_metadata");
                }
            } else {
                mark_parse_error(
                    bus,
                    health,
                    Venue::Binance,
                    "binance aggTrade normalize failed",
                );
                bus.reset_execution("execution_trade_normalize_error");
            }
        } else {
            mark_parse_error(bus, health, Venue::Binance, "binance aggTrade schema error");
            bus.reset_execution("execution_trade_schema_error");
        }
        return;
    }

    let is_partial_stream = combined.data.get("e").and_then(|value| value.as_str())
        == Some("depthUpdate")
        && combined
            .data
            .get("s")
            .and_then(|value| value.as_str())
            .is_some_and(|symbol| {
                combined.stream.as_ref().and_then(serde_json::Value::as_str)
                    == Some(format!("{}@depth20@100ms", symbol.to_ascii_lowercase()).as_str())
            });
    if let Ok(raw) = serde_json::from_value::<Depth>(combined.data) {
        handle_depth(
            raw,
            bus,
            health,
            is_partial_stream.then_some(received_at_ms),
        );
    } else {
        mark_parse_error(bus, health, Venue::Binance, "binance depth schema error");
        bus.reset_execution("execution_book_schema_error");
    }
}

fn handle_depth(
    raw: Depth,
    bus: &MarketDataBus,
    health: &Arc<RwLock<BTreeMap<String, VenueHealth>>>,
    received_at_ms: Option<i64>,
) {
    // These fields are required only for the separate execution observer. The
    // original general book continues using E and its existing normalization.
    let execution_metadata = (
        raw.s.clone(),
        raw.event_time,
        raw.transaction_time
            .as_ref()
            .and_then(serde_json::Value::as_i64),
        raw.first_update_id
            .as_ref()
            .and_then(serde_json::Value::as_u64),
        raw.final_update_id
            .as_ref()
            .and_then(serde_json::Value::as_u64),
        raw.previous_final_update_id
            .as_ref()
            .and_then(serde_json::Value::as_u64),
        raw.st
            .as_ref()
            .is_none_or(|value| value.as_u64() == Some(1)),
        raw.bids
            .as_ref()
            .is_some_and(|rows| valid_execution_levels(rows))
            && raw
                .asks
                .as_ref()
                .is_some_and(|rows| valid_execution_levels(rows)),
    );
    let book = normalize_book(RawBookInput {
        venue: Venue::Binance,
        symbol: raw.s.unwrap_or_else(|| "BTCUSDT".to_string()),
        ts: raw
            .event_time
            .unwrap_or_else(crate::normalizers::trade::now_ms),
        bids: parse_levels(raw.bids.unwrap_or_default()),
        asks: parse_levels(raw.asks.unwrap_or_default()),
    });
    if let Some(book) = book {
        mark_book(bus, health, Venue::Binance, book.ts);
        let (symbol, event_time, transaction_time, first, last, previous, market, levels_valid) =
            execution_metadata;
        let visible = (|| {
            let received = received_at_ms?;
            if !levels_valid || !market {
                return None;
            }
            let mut execution_book = book.clone();
            execution_book.ts = transaction_time?;
            let row = VisibleExecutionBook {
                book: execution_book,
                provenance: ExecutionProvenance {
                    market: ExecutionMarket::BinanceUsdsPerpetual,
                    provider_symbol: symbol?,
                    epoch: bus.execution_epoch(),
                    received_at_ms: received,
                    event_time_ms: event_time?,
                    transaction_time_ms: transaction_time?,
                },
                first_update_id: first?,
                final_update_id: last?,
                previous_final_update_id: previous?,
            };
            row.valid(crate::normalizers::trade::now_ms())
                .then_some(row)
        })();
        bus.publish(MarketDataEvent::Book(book));
        if let Some(visible) = visible {
            bus.publish_execution(ExecutionStreamEvent::Book(visible));
        } else {
            bus.reset_execution("invalid_visible_book_metadata");
        }
    } else {
        bus.reset_execution("execution_book_normalize_error");
    }
}

fn valid_execution_levels(rows: &[[String; 2]]) -> bool {
    !rows.is_empty()
        && rows.len() <= 20
        && rows.iter().all(|[price, quantity]| {
            price
                .parse::<f64>()
                .is_ok_and(|value| value.is_finite() && value > 0.0)
                && quantity
                    .parse::<f64>()
                    .is_ok_and(|value| value.is_finite() && value > 0.0)
        })
}

fn visible_trade_from_payload(
    data: &serde_json::Value,
    stream: Option<&str>,
    general: &crate::types::market::NormalizedTrade,
    epoch: u64,
    received_at_ms: i64,
    clock:fn()->i64,
) -> Option<VisibleExecutionTrade> {
    let symbol = data.get("s")?.as_str()?;
    if data.get("e")?.as_str()? != "aggTrade"
        || stream != Some(format!("{}@aggTrade", symbol.to_ascii_lowercase()).as_str())
        || data
            .get("st")
            .is_some_and(|value| value.as_u64() != Some(1))
    {
        return None;
    }
    let total_quantity = data.get("q")?.as_str()?.parse::<f64>().ok()?;
    let normal_quantity = data.get("nq")?.as_str()?.parse::<f64>().ok()?;
    let aggregate_id = data.get("a")?.as_u64()?;
    let transaction_time = data.get("T")?.as_i64()?;
    let mut trade = general.clone();
    trade.ts = transaction_time;
    trade.trade_id = Some(aggregate_id.to_string());
    trade.size_btc = normal_quantity;
    trade.size_usd = normal_quantity * trade.price;
    let row = VisibleExecutionTrade {
        trade,
        provenance: ExecutionProvenance {
            market: ExecutionMarket::BinanceUsdsPerpetual,
            provider_symbol: symbol.into(),
            epoch,
            received_at_ms,
            event_time_ms: data.get("E")?.as_i64()?,
            transaction_time_ms: transaction_time,
        },
        total_quantity,
        normal_quantity,
    };
    row.valid(clock())
        .then_some(row)
}

fn parse_levels(levels: Vec<[String; 2]>) -> Vec<(f64, f64)> {
    levels
        .into_iter()
        .filter_map(|[price, size]| Some((price.parse().ok()?, size.parse().ok()?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn btc_desk_reliability_missing_nq_is_independent_from_legacy_execution() {
        let bus = MarketDataBus::new(32);
        let mut legacy = bus.subscribe_execution();
        let desk = crate::market_data::btc_desk::BtcDeskService::new(bus.clone(), true);
        desk.start();
        let mut payload = current_payload("trade");
        payload["data"].as_object_mut().unwrap().remove("nq");
        handle_message(&payload.to_string(), &bus, &test_health());
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
        let snapshot = desk.snapshot(crate::normalizers::trade::now_ms());
        assert!(
            snapshot.session_started_at_ms.is_some(),
            "valid native q must populate desk despite missing nq"
        );
        assert!(matches!(
            legacy.try_recv().unwrap(),
            ExecutionStreamEvent::Reset { .. }
        ));
        desk.stop();
    }

    fn desk_payload(kind: &str, symbol: &str, id: u64, at: i64) -> serde_json::Value {
        let mut value = current_payload(if kind == "aggTrade" { "trade" } else { "book" });
        value["stream"] = serde_json::json!(format!(
            "{}{}",
            symbol.to_ascii_lowercase(),
            if kind == "aggTrade" {
                "@aggTrade"
            } else {
                "@depth20@100ms"
            }
        ));
        value["data"]["s"] = serde_json::json!(symbol);
        value["data"]["E"] = serde_json::json!(at);
        value["data"]["T"] = serde_json::json!(at);
        if kind == "aggTrade" {
            value["data"]["a"] = serde_json::json!(id);
        }
        value
    }
    fn drain_desk(
        rx: &mut tokio::sync::broadcast::Receiver<DeskStreamEvent>,
        state: &mut crate::market_data::btc_desk::DeskState,
        now: i64,
    ) {
        while let Ok(event) = rx.try_recv() {
            state.ingest(event, now);
        }
    }
    #[test]
    fn btc_desk_reliability_eth_and_quote_errors_do_not_erase_btc_q() {
        let bus = MarketDataBus::new(64);
        let mut rx = bus.subscribe_desk();
        let mut state = crate::market_data::btc_desk::DeskState::default();
        publish_desk_message(
            &desk_payload("aggTrade", "BTCUSDT", 1, 100_000).to_string(),
            DeskChannel::Trades,
            &bus,
            100_000,
        );
        publish_desk_message(
            &desk_payload("book", "BTCUSDT", 1, 100_000).to_string(),
            DeskChannel::Quotes,
            &bus,
            100_000,
        );
        drain_desk(&mut rx, &mut state, 100_000);
        let mut eth = desk_payload("aggTrade", "ETHUSDT", 1, 100_100);
        eth["data"]["q"] = serde_json::json!("bad");
        publish_desk_message(&eth.to_string(), DeskChannel::Trades, &bus, 100_100);
        let mut book = desk_payload("book", "BTCUSDT", 1, 100_100);
        book["data"]["b"] = serde_json::json!([["1", "0"]]);
        publish_desk_message(&book.to_string(), DeskChannel::Quotes, &bus, 100_100);
        bus.reset_desk_channel(DeskChannel::Quotes);
        let mut health = test_health().read().get("binance").unwrap().clone();
        health.status = VenueConnectionStatus::Degraded;
        for _ in 0..10 {
            bus.publish(MarketDataEvent::VenueHealth(health.clone()));
        }
        drain_desk(&mut rx, &mut state, crate::normalizers::trade::now_ms());
        let v = serde_json::to_value(state.snapshot(101_000, true)).unwrap();
        assert_eq!(v["gapCount"], 0);
        assert_eq!(v["windows"][0]["all"]["sellBtc"], 100.0);
        assert_eq!(v["quote"]["status"], "stale");
        assert_eq!(v["quote"]["sourceAtMs"], 100_000);
        assert_eq!(v["diagnostics"]["quoteInvalidCount"], 2);
        assert_eq!(
            v["diagnostics"]["reasons"].as_array().unwrap().len(),
            DeskReason::ALL.len()
        );
    }
    #[test]
    fn btc_desk_reliability_malformed_and_wrong_channel_are_conservative() {
        let bus = MarketDataBus::new(16);
        let mut rx = bus.subscribe_desk();
        publish_desk_message("not json", DeskChannel::Trades, &bus, 100_000);
        assert!(matches!(
            rx.try_recv().unwrap(),
            DeskStreamEvent::Invalidate {
                channel: DeskChannel::Trades,
                symbol: None,
                reason: DeskReason::MalformedSource,
                ..
            }
        ));
        let payload = desk_payload("aggTrade", "BTCUSDT", 1, 100_000);
        publish_desk_message(&payload.to_string(), DeskChannel::Quotes, &bus, 100_000);
        assert!(matches!(
            rx.try_recv().unwrap(),
            DeskStreamEvent::Invalidate {
                channel: DeskChannel::Quotes,
                symbol: None,
                ..
            }
        ));
    }
    #[test]
    fn btc_desk_reliability_clock_lead_and_source_validation_matrix() {
        for (field, value, admitted) in [
            ("E", serde_json::json!(101_000), true),
            ("E", serde_json::json!(101_001), false),
            ("T", serde_json::json!(100_001), true),
            ("T", serde_json::json!(101_000), true),
            ("T", serde_json::json!(101_001), false),
            ("a", serde_json::json!("1"), false),
            ("st", serde_json::json!(2), false),
            ("q", serde_json::json!("NaN"), false),
            ("p", serde_json::json!("0"), false),
            ("m", serde_json::json!("false"), false),
        ] {
            let bus = MarketDataBus::new(16);
            let mut rx = bus.subscribe_desk();
            let mut payload = desk_payload("aggTrade", "BTCUSDT", 1, 100_000);
            payload["data"][field] = value;
            publish_desk_message(&payload.to_string(), DeskChannel::Trades, &bus, 100_000);
            assert_eq!(
                matches!(rx.try_recv().unwrap(), DeskStreamEvent::Trade(_)),
                admitted,
                "field {field}"
            );
        }
    }
    #[test]
    fn btc_desk_clock_policy_native_transaction_lead_is_deferred_end_to_end() {
        for channel in [DeskChannel::Trades, DeskChannel::Quotes] {
            for lead in [1, 1_000, 1_001] {
                let bus = MarketDataBus::new(16);
                let mut rx = bus.subscribe_desk();
                let mut state = crate::market_data::btc_desk::DeskState::default();
                let mut payload = desk_payload(
                    if channel == DeskChannel::Trades {
                        "aggTrade"
                    } else {
                        "book"
                    },
                    "BTCUSDT",
                    1,
                    100_000,
                );
                payload["data"]["T"] = serde_json::json!(100_000 + lead);
                payload["data"]["E"] = serde_json::json!(100_000 + (lead + 1).min(1_000));
                publish_desk_message(&payload.to_string(), channel, &bus, 100_000);
                drain_desk(&mut rx, &mut state, 100_000);
                let before = serde_json::to_value(state.snapshot(100_000, true)).unwrap();
                assert!(before["sessionStartedAtMs"].is_null());
                assert!(before["quote"]["sourceAtMs"].is_null());
                assert_eq!(
                    before["diagnostics"]["pendingCount"],
                    usize::from(lead <= 1_000)
                );
                assert_eq!(
                    before["diagnostics"]["lastInvalidClock"].is_null(),
                    lead <= 1_000
                );
                state.drain_pending(100_000 + lead);
                let after = serde_json::to_value(state.snapshot(102_000, true)).unwrap();
                assert_eq!(after["diagnostics"]["pendingCount"], 0);
                if lead <= 1_000 {
                    assert_eq!(after["gapCount"], 0);
                    match channel {
                        DeskChannel::Trades => {
                            assert_eq!(after["sessionStartedAtMs"], 100_000 + lead)
                        }
                        DeskChannel::Quotes => {
                            assert_eq!(after["quote"]["sourceAtMs"], 100_000 + lead);
                            assert_eq!(after["quote"]["receivedAtMs"], 100_000);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn btc_desk_reliability_hour_native_q_replay_keeps_all_windows_fresh() {
        let bus = MarketDataBus::new(8);
        let mut rx = bus.subscribe_desk();
        let mut state = crate::market_data::btc_desk::DeskState::default();
        for second in 0..=3600 {
            let at = 100_000 + second * 1_000;
            let mut payload = desk_payload("aggTrade", "BTCUSDT", second as u64 + 1, at);
            payload["data"].as_object_mut().unwrap().remove("nq");
            payload["data"]["E"] = serde_json::json!(at + 1);
            publish_desk_message(&payload.to_string(), DeskChannel::Trades, &bus, at);
            drain_desk(&mut rx, &mut state, at);
        }
        let v = serde_json::to_value(state.snapshot(3_700_000, true)).unwrap();
        assert_eq!(v["gapCount"], 0);
        for window in v["windows"].as_array().unwrap() {
            assert_eq!(window["status"], "fresh");
        }
        assert!(v["cvd"]["points"].as_array().unwrap().len() <= 62);
        assert!(v["tape"].as_array().unwrap().len() <= 64);
        bus.invalidate_desk(
            DeskChannel::Trades,
            None,
            3_700_001,
            DeskReason::ChannelReset,
        );
        drain_desk(&mut rx, &mut state, 3_700_001);
        assert!(state
            .snapshot(3_700_001, true)
            .session_started_at_ms
            .is_none());
    }

    #[test]
    fn btc_desk_reliability_trade_socket_reset_only_revokes_trade_coverage() {
        let bus = MarketDataBus::new(16);
        let mut rx = bus.subscribe_desk();
        let mut state = crate::market_data::btc_desk::DeskState::default();
        let now = crate::normalizers::trade::now_ms();
        publish_desk_message(
            &desk_payload("aggTrade", "BTCUSDT", 1, now).to_string(),
            DeskChannel::Trades,
            &bus,
            now,
        );
        let mut book = desk_payload("book", "BTCUSDT", 1, now);
        book["data"]["E"] = serde_json::json!(now + 1);
        publish_desk_message(&book.to_string(), DeskChannel::Quotes, &bus, now);
        drain_desk(&mut rx, &mut state, now);
        bus.reset_desk_channel(DeskChannel::Trades);
        let after = crate::normalizers::trade::now_ms();
        drain_desk(&mut rx, &mut state, after);
        let value = serde_json::to_value(state.snapshot(after, true)).unwrap();
        assert_eq!(value["gapCount"], 1);
        assert!(value["sessionStartedAtMs"].is_null());
        assert_eq!(value["quote"]["status"], "fresh");
        assert_eq!(value["quote"]["sourceAtMs"], now);
        assert_eq!(value["quote"]["receivedAtMs"], now);
        assert_eq!(value["diagnostics"]["lastTradeGapReason"], "channel_reset");
    }

    #[test]
    fn btc_desk_reliability_clock_diagnostic_keeps_missing_native_clock_null() {
        let bus = MarketDataBus::new(16);
        let mut rx = bus.subscribe_desk();
        let mut state = crate::market_data::btc_desk::DeskState::default();
        let mut payload = desk_payload("aggTrade", "BTCUSDT", 1, 100_000);
        payload["data"].as_object_mut().unwrap().remove("T");
        publish_desk_message(&payload.to_string(), DeskChannel::Trades, &bus, 100_000);
        drain_desk(&mut rx, &mut state, 100_001);
        let v = serde_json::to_value(state.snapshot(100_001, true)).unwrap();
        let clock = &v["diagnostics"]["lastInvalidClock"];
        assert_eq!(clock["channel"], "trades");
        assert_eq!(clock["eventAtMs"], 100_000);
        assert!(clock["transactionAtMs"].is_null());
        assert!(clock["transactionLeadMs"].is_null());
        assert_eq!(clock["receivedAtMs"], 100_000);
        assert_eq!(clock["observedAtMs"], 100_001);
        assert_eq!(clock["receiveAgeMs"], 1);
    }

    #[test]
    fn btc_desk_reliability_quote_clock_matrix_and_eth_clock_rejection_are_scoped() {
        for (field, bad, accepted) in [
            ("E", serde_json::Value::Null, false),
            ("T", serde_json::Value::Null, false),
            ("E", serde_json::json!("bad"), false),
            ("T", serde_json::json!("bad"), false),
            ("T", serde_json::json!(101_101), false),
            ("E", serde_json::json!(100_101), true),
        ] {
            let bus = MarketDataBus::new(16);
            let mut rx = bus.subscribe_desk();
            let mut state = crate::market_data::btc_desk::DeskState::default();
            publish_desk_message(
                &desk_payload("aggTrade", "BTCUSDT", 1, 100_000).to_string(),
                DeskChannel::Trades,
                &bus,
                100_000,
            );
            publish_desk_message(
                &desk_payload("book", "BTCUSDT", 1, 100_000).to_string(),
                DeskChannel::Quotes,
                &bus,
                100_000,
            );
            drain_desk(&mut rx, &mut state, 100_000);
            let mut payload = desk_payload("book", "BTCUSDT", 1, 100_100);
            if bad.is_null() {
                payload["data"].as_object_mut().unwrap().remove(field);
            } else {
                payload["data"][field] = bad;
            }
            publish_desk_message(&payload.to_string(), DeskChannel::Quotes, &bus, 100_100);
            drain_desk(&mut rx, &mut state, 100_100);
            let value = serde_json::to_value(state.snapshot(101_000, true)).unwrap();
            assert_eq!(value["gapCount"], 0, "quote {field}");
            assert_eq!(value["windows"][0]["all"]["sellBtc"], 100.0);
            assert_eq!(
                value["quote"]["status"],
                if accepted { "fresh" } else { "stale" }
            );
            assert_eq!(
                value["quote"]["sourceAtMs"],
                if accepted { 100_100 } else { 100_000 }
            );
            let mut eth = desk_payload("book", "ETHUSDT", 1, 100_200);
            eth["data"]["E"] = serde_json::json!(101_201);
            publish_desk_message(&eth.to_string(), DeskChannel::Quotes, &bus, 100_200);
            let mut eth_trade = desk_payload("aggTrade", "ETHUSDT", 1, 100_200);
            eth_trade["data"]["T"] = serde_json::json!(101_201);
            publish_desk_message(&eth_trade.to_string(), DeskChannel::Trades, &bus, 100_200);
            drain_desk(&mut rx, &mut state, 100_200);
            let after = serde_json::to_value(state.snapshot(101_000, true)).unwrap();
            assert_eq!(
                after["diagnostics"], value["diagnostics"],
                "ETH clock rejection is local"
            );
            assert_eq!(after["quote"], value["quote"]);
            assert_eq!(after["windows"], value["windows"]);
        }
    }

    #[test]
    fn btc_desk_reliability_invalid_nq_never_disqualifies_valid_q_or_admits_legacy_execution() {
        for nq in [
            serde_json::json!("bad"),
            serde_json::json!("-1"),
            serde_json::json!("101"),
            serde_json::json!("NaN"),
            serde_json::json!(true),
        ] {
            let bus = MarketDataBus::new(32);
            let mut desk_rx = bus.subscribe_desk();
            let mut legacy_rx = bus.subscribe_execution();
            let mut state = crate::market_data::btc_desk::DeskState::default();
            let mut payload = current_payload("trade");
            payload["data"]["nq"] = nq;
            handle_channel_message(
                &payload.to_string(),
                DeskChannel::Trades,
                &bus,
                &test_health(),
            );
            let now = crate::normalizers::trade::now_ms();
            drain_desk(&mut desk_rx, &mut state, now);
            let value = serde_json::to_value(state.snapshot(now + 1_000, true)).unwrap();
            assert_eq!(value["gapCount"], 0);
            assert_eq!(value["windows"][0]["all"]["sellBtc"], 100.0);
            assert!(value["sessionStartedAtMs"].is_number());
            let legacy: Vec<_> = std::iter::from_fn(|| legacy_rx.try_recv().ok()).collect();
            assert!(!legacy.is_empty());
            assert!(legacy
                .iter()
                .all(|event| matches!(event, ExecutionStreamEvent::Reset { .. })));
        }
    }

    #[test]
    fn book_connection_cannot_hide_a_disconnected_trade_stream() {
        let state = RwLock::new([false; 2]);
        assert_eq!(
            channel_status(&state, 1, VenueConnectionStatus::Connected),
            VenueConnectionStatus::Degraded
        );
        assert_eq!(
            channel_status(&state, 0, VenueConnectionStatus::Connected),
            VenueConnectionStatus::Connected
        );
        channel_status(&state, 0, VenueConnectionStatus::Reconnecting);
        assert_eq!(
            channel_status(&state, 1, VenueConnectionStatus::Connected),
            VenueConnectionStatus::Degraded
        );
    }

    fn test_health() -> Arc<RwLock<BTreeMap<String, VenueHealth>>> {
        let mut map = BTreeMap::new();
        map.insert(
            Venue::Binance.as_key().to_string(),
            VenueHealth::start_attempted_with_symbol(Venue::Binance, "BTC-PERP"),
        );
        Arc::new(RwLock::new(map))
    }

    #[test]
    fn combined_trade_message_marks_trade_activity() {
        let bus = MarketDataBus::new(8);
        let health = test_health();
        let mut rx = bus.subscribe();

        handle_message(
            r#"{"stream":"btcusdt@trade","data":{"e":"trade","E":1780252674690,"T":1780252674690,"s":"BTCUSDT","t":7705835712,"p":"73628.00","q":"0.034","X":"MARKET","m":false}}"#,
            &bus,
            &health,
        );

        let trade = loop {
            match rx.try_recv() {
                Ok(MarketDataEvent::Trade(trade)) => break trade,
                Ok(_) => continue,
                Err(error) => panic!("expected trade event, got {error}"),
            }
        };

        assert_eq!(trade.venue, Venue::Binance);
        assert_eq!(trade.symbol, "BTC-PERP");
        assert_eq!(trade.trade_id.as_deref(), Some("7705835712"));

        let snapshot = health.read();
        let binance = snapshot
            .get(Venue::Binance.as_key())
            .expect("binance health");
        assert_eq!(binance.trade_message_count, 1);
        assert!(binance.last_trade_ts.is_some());
        assert!(binance.trade_active);
        assert!(binance.last_parse_error.is_none());
    }

    #[test]
    fn combined_depth_message_marks_book_activity() {
        let bus = MarketDataBus::new(8);
        let health = test_health();
        let mut rx = bus.subscribe();

        handle_message(
            r#"{"stream":"btcusdt@depth20@100ms","data":{"e":"depthUpdate","E":1780252543679,"T":1780252543678,"s":"BTCUSDT","U":10673052221739,"u":10673052230343,"pu":10673052221569,"b":[["73635.80","22.287"],["73635.70","0.010"]],"a":[["73635.90","6.199"],["73636.00","0.003"]]}}"#,
            &bus,
            &health,
        );

        let book = loop {
            match rx.try_recv() {
                Ok(MarketDataEvent::Book(book)) => break book,
                Ok(_) => continue,
                Err(error) => panic!("expected book event, got {error}"),
            }
        };

        assert_eq!(book.venue, Venue::Binance);
        assert_eq!(book.symbol, "BTC-PERP");
        assert_eq!(book.best_bid, 73635.80);
        assert_eq!(book.best_ask, 73635.90);

        let snapshot = health.read();
        let binance = snapshot
            .get(Venue::Binance.as_key())
            .expect("binance health");
        assert_eq!(binance.book_message_count, 1);
        assert!(binance.last_book_ts.is_some());
        assert!(binance.book_active);
        assert!(binance.last_parse_error.is_none());
    }

    fn current_payload(kind: &str) -> serde_json::Value {
        let now = crate::normalizers::trade::now_ms();
        if kind == "trade" {
            serde_json::json!({
                "stream":"btcusdt@aggTrade",
                "data":{"e":"aggTrade","E":now,"T":now-10,"s":"BTCUSDT",
                    "a":1,"p":"60000","q":"100","nq":"10","m":true,"st":1}
            })
        } else {
            serde_json::json!({
                "stream":"btcusdt@depth20@100ms",
                "data":{"e":"depthUpdate","E":now,"T":now-10,"s":"BTCUSDT",
                    "U":102,"u":105,"pu":100,"st":1,
                    "b":[["60000","10"]],"a":[["60001","10"]]}
            })
        }
    }

    #[test]
    fn independent_execution_ingress_preserves_general_q_and_e() {
        let bus = MarketDataBus::new(32);
        let health = test_health();
        let mut general = bus.subscribe();
        let mut execution = bus.subscribe_execution();
        let trade_payload = current_payload("trade");
        handle_message(&trade_payload.to_string(), &bus, &health);
        let general_trade = std::iter::from_fn(|| general.try_recv().ok())
            .find_map(|event| {
                if let MarketDataEvent::Trade(row) = event {
                    Some(row)
                } else {
                    None
                }
            })
            .expect("general total-quantity trade");
        let visible_trade = std::iter::from_fn(|| execution.try_recv().ok())
            .find_map(|event| {
                if let ExecutionStreamEvent::Trade(row) = event {
                    Some(row)
                } else {
                    None
                }
            })
            .expect("independent normal-quantity trade");
        assert_eq!(general_trade.size_btc, 100.0);
        assert_eq!(visible_trade.trade.size_btc, 10.0);
        assert_eq!(visible_trade.total_quantity, 100.0);
        assert_eq!(
            visible_trade.provenance.transaction_time_ms,
            general_trade.ts
        );
        assert!(visible_trade.provenance.received_at_ms >= visible_trade.provenance.event_time_ms);

        let book_payload = current_payload("book");
        handle_message(&book_payload.to_string(), &bus, &health);
        let general_book = std::iter::from_fn(|| general.try_recv().ok())
            .find_map(|event| {
                if let MarketDataEvent::Book(row) = event {
                    Some(row)
                } else {
                    None
                }
            })
            .expect("general event-time book");
        let visible_book = std::iter::from_fn(|| execution.try_recv().ok())
            .find_map(|event| {
                if let ExecutionStreamEvent::Book(row) = event {
                    Some(row)
                } else {
                    None
                }
            })
            .expect("independent transaction-time book");
        assert_eq!(general_book.ts, book_payload["data"]["E"].as_i64().unwrap());
        assert_eq!(
            visible_book.book.ts,
            book_payload["data"]["T"].as_i64().unwrap()
        );
        assert_eq!(visible_book.first_update_id, 102);
        assert_eq!(visible_book.previous_final_update_id, 100);
        assert_eq!(visible_book.final_update_id, 105);
    }

    #[test]
    fn missing_execution_metadata_resets_without_replacing_general_market_data() {
        for (kind, field) in [
            ("trade", "nq"),
            ("trade", "T"),
            ("trade", "E"),
            ("trade", "a"),
            ("book", "T"),
            ("book", "E"),
            ("book", "U"),
            ("book", "u"),
            ("book", "pu"),
        ] {
            let bus = MarketDataBus::new(32);
            let health = test_health();
            let mut execution = bus.subscribe_execution();
            let mut general = bus.subscribe();
            let mut payload = current_payload(kind);
            payload["data"].as_object_mut().unwrap().remove(field);
            handle_message(&payload.to_string(), &bus, &health);
            let mut reset = false;
            while let Ok(event) = execution.try_recv() {
                match event {
                    ExecutionStreamEvent::Reset { .. } => reset = true,
                    _ => panic!("missing {field} must not publish trusted execution {kind}"),
                }
            }
            assert!(reset, "{kind} missing {field}");
            let mut market_event = false;
            while let Ok(event) = general.try_recv() {
                market_event |=
                    matches!(event, MarketDataEvent::Book(_) | MarketDataEvent::Trade(_));
            }
            assert!(
                market_event,
                "general fallback semantics remain for {kind} missing {field}"
            );
        }
    }

    #[test]
    fn nq_zero_is_accepted_but_invalid_or_malformed_levels_reset() {
        for quantity in ["0", "-1", "101", "NaN"] {
            let bus = MarketDataBus::new(32);
            let health = test_health();
            let mut execution = bus.subscribe_execution();
            let mut payload = current_payload("trade");
            payload["data"]["nq"] = quantity.into();
            handle_message(&payload.to_string(), &bus, &health);
            let mut trade = None;
            while let Ok(event) = execution.try_recv() {
                if let ExecutionStreamEvent::Trade(row) = event {
                    trade = Some(row);
                }
            }
            assert_eq!(trade.is_some(), quantity == "0");
        }
        let bus = MarketDataBus::new(32);
        let health = test_health();
        let mut execution = bus.subscribe_execution();
        let mut payload = current_payload("book");
        payload["data"]["b"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!(["59999", "bad"]));
        handle_message(&payload.to_string(), &bus, &health);
        while let Ok(event) = execution.try_recv() {
            assert!(matches!(event, ExecutionStreamEvent::Reset { .. }));
        }
    }

    #[test]
    fn rest_depth_without_execution_provenance_never_produces_a_trusted_snapshot() {
        let bus = MarketDataBus::new(32);
        let health = test_health();
        let mut execution = bus.subscribe_execution();
        let payload = current_payload("book");
        let raw: Depth = serde_json::from_value(payload["data"].clone()).unwrap();
        handle_depth(raw, &bus, &health, None);
        let mut reset = false;
        while let Ok(event) = execution.try_recv() {
            assert!(matches!(event, ExecutionStreamEvent::Reset { .. }));
            reset = true;
        }
        assert!(reset);
    }

    #[test]
    fn invalid_new_metadata_does_not_change_legacy_general_book_parsing() {
        for field in ["T", "U", "u", "pu", "st", "stream"] {
            let bus = MarketDataBus::new(32);
            let health = test_health();
            let mut general = bus.subscribe();
            let mut execution = bus.subscribe_execution();
            let mut payload = current_payload("book");
            if field == "stream" {
                payload["stream"] = serde_json::json!(17);
            } else {
                payload["data"][field] = serde_json::json!("malformed");
            }
            handle_message(&payload.to_string(), &bus, &health);
            let has_general_book = std::iter::from_fn(|| general.try_recv().ok())
                .any(|event| matches!(event, MarketDataEvent::Book(_)));
            assert!(
                has_general_book,
                "new metadata {field} cannot remove the legacy general book"
            );
            while let Ok(event) = execution.try_recv() {
                assert!(matches!(event, ExecutionStreamEvent::Reset { .. }));
            }
        }
    }
}
