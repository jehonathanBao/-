//! Public market input. Fixed hosts, bounded messages, bounded REST responses.
use crate::{config::Config, types::Bar};
use futures_util::{SinkExt, StreamExt};
use parking_lot::RwLock;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::sync::{mpsc, watch, Mutex};
use tokio_tungstenite::tungstenite::{protocol::WebSocketConfig, Message};

const REST: &str = "https://fapi.binance.com";
// Binance server pings every180s. A quiet shard must survive until that heartbeat.
pub const WS_IDLE_TIMEOUT_SECONDS: u64 = 210;
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn retry_backoff_seconds(status: u16, header: Option<&str>) -> u64 {
    // Official IP bans range from2minutes to3days; never cap them at5minutes.
    header
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(if status == 418 { 3600 } else { 60 })
        .clamp(1, 259_200)
}
pub fn extend_backoff(
    existing: tokio::time::Instant,
    now: tokio::time::Instant,
    seconds: u64,
) -> tokio::time::Instant {
    existing.max(now + Duration::from_secs(seconds))
}
pub fn select_oi_candidate(
    universe: &[SymbolMeta],
    hot: &[String],
    last: &BTreeMap<String, i64>,
    now: i64,
    hot_streak: u8,
) -> Option<(SymbolMeta, bool)> {
    let hot: BTreeSet<_> = hot.iter().take(30).map(String::as_str).collect();
    let oldest = |is_hot: bool| {
        universe
            .iter()
            .filter(|meta| {
                hot.contains(meta.symbol.as_str()) == is_hot
                    && now.saturating_sub(last.get(&meta.symbol).copied().unwrap_or(0))
                        >= if is_hot { 30_000 } else { 600_000 }
            })
            .min_by_key(|meta| last.get(&meta.symbol).copied().unwrap_or(0))
    };
    let h = oldest(true);
    let c = oldest(false);
    match (h, c) {
        (Some(_), Some(c)) if hot_streak >= 4 => Some((c.clone(), false)),
        (Some(h), _) => Some((h.clone(), true)),
        (_, Some(c)) => Some((c.clone(), false)),
        _ => None,
    }
}
pub fn history_complete(bars: &[Bar], meta: &SymbolMeta, end: i64) -> bool {
    let start = (end - 1440 * 60_000).max(meta.onboard_ms.div_euclid(60_000) * 60_000);
    if start >= end || bars.len() != ((end - start) / 60_000) as usize {
        return false;
    }
    bars.iter().enumerate().all(|(i, bar)| {
        bar.valid()
            && bar.complete
            && !bar.gap
            && bar.symbol == meta.symbol
            && bar.period_sec == 60
            && bar.open_time_ms == start + i as i64 * 60_000
    })
}
pub fn parse_oi_history(value: &Value, meta: &SymbolMeta, now: i64) -> Option<Vec<(i64, f64)>> {
    let rows = value.as_array()?;
    if rows.is_empty() || rows.len() > 288 {
        return None;
    }
    let mut values = Vec::with_capacity(rows.len());
    for row in rows {
        let time = row["timestamp"].as_i64()?;
        let amount = number(&row["sumOpenInterest"])?;
        if time <= 0 || time > now || time % 300_000 != 0 || amount <= 0.0 {
            return None;
        }
        values.push((time, amount));
    }
    if values
        .windows(2)
        .any(|pair| pair[1].0 - pair[0].0 != 300_000)
    {
        return None;
    }
    let latest = values.last()?.0;
    if now - latest > 600_000 {
        return None;
    }
    let required = ((latest - meta.onboard_ms.max(0)) / 300_000).clamp(1, 288) as usize;
    (values.len() >= required).then_some(values)
}
pub fn resolve_funding_interval(
    symbol: &str,
    intervals: &BTreeMap<String, f64>,
    metadata_valid: bool,
) -> Option<f64> {
    // /fundingInfo returns adjusted symbols only. The documented standard is8h;
    // a failed metadata refresh makes both adjusted and default intervals unknown.
    metadata_valid.then(|| intervals.get(symbol).copied().unwrap_or(8.0))
}

#[derive(Debug, Clone)]
pub struct SymbolMeta {
    pub symbol: String,
    pub onboard_ms: i64,
}
#[derive(Debug, Clone)]
pub struct Trade {
    pub symbol: String,
    pub ts: i64,
    pub price: f64,
    pub quote: f64,
    pub buy: bool,
    pub id: u64,
}
#[derive(Debug)]
pub enum MarketMessage {
    Universe(Vec<SymbolMeta>),
    Bar(Bar),
    Trade(Trade),
    Ticker {
        symbol: String,
        volume: f64,
    },
    Funding {
        symbol: String,
        rate: f64,
        interval: Option<f64>,
        ts: i64,
    },
    Oi {
        symbol: String,
        amount: f64,
        ts: i64,
    },
    OiHistory {
        symbol: String,
        values: Vec<(i64, f64)>,
    },
    Gap(Vec<String>),
    BootstrapDone(String),
}

#[derive(Default)]
pub struct Control {
    pub backfill_paused: AtomicBool,
    pub degraded: AtomicBool,
    pub dropped: AtomicU64,
    pub last_drop_at_ms: AtomicI64,
    pub rest_errors: AtomicU64,
    pub ws_errors: AtomicU64,
    pub last_ws_error: RwLock<Option<String>>,
    pub universe: RwLock<Vec<SymbolMeta>>,
    pub connected: RwLock<BTreeSet<String>>,
    pub hot: RwLock<Vec<String>>,
}

pub fn ws_error_category(error: &tokio_tungstenite::tungstenite::Error) -> String {
    use tokio_tungstenite::tungstenite::Error;
    match error {
        Error::Http(response) => format!("handshake_http_{}", response.status().as_u16()),
        Error::Tls(_) => "tls_error".into(),
        Error::Io(error) => match error.kind() {
            std::io::ErrorKind::TimedOut => "connect_timeout",
            std::io::ErrorKind::ConnectionRefused => "connection_refused",
            std::io::ErrorKind::AddrNotAvailable => "network_address_unavailable",
            _ => "network_io",
        }
        .into(),
        Error::Url(_) => "websocket_url".into(),
        Error::Protocol(_) => "websocket_protocol".into(),
        Error::Capacity(_) => "websocket_capacity".into(),
        Error::ConnectionClosed | Error::AlreadyClosed => "websocket_closed".into(),
        _ => "websocket_error".into(),
    }
}
fn record_ws_error(control: &Control, reason: String) {
    control.ws_errors.fetch_add(1, Ordering::Relaxed);
    *control.last_ws_error.write() = Some(reason);
}

pub fn valid_symbol(s: &str) -> bool {
    s.ends_with("USDT")
        && s.len() <= 32
        && s.len() > 4
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

pub fn parse_universe(value: &Value, limit: usize) -> Vec<SymbolMeta> {
    let mut seen = BTreeSet::new();
    value
        .get("symbols")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let s = v["symbol"].as_str()?;
            (valid_symbol(s)
                && !matches!(s, "BTCUSDT" | "ETHUSDT")
                && v["status"] == "TRADING"
                && v["contractType"] == "PERPETUAL"
                && v["quoteAsset"] == "USDT"
                && v["underlyingType"] == "COIN"
                && seen.insert(s.to_string()))
            .then(|| SymbolMeta {
                symbol: s.to_string(),
                onboard_ms: v["onboardDate"].as_i64().unwrap_or(0),
            })
        })
        .take(limit.min(1200))
        .collect()
}

fn number(v: &Value) -> Option<f64> {
    v.as_str()
        .and_then(|s| s.parse().ok())
        .or_else(|| v.as_f64())
        .filter(|n: &f64| n.is_finite())
}
pub fn parse_kline(symbol: &str, v: &Value, now: i64) -> Option<Bar> {
    let a = v.as_array()?;
    if a.len() < 11 || !valid_symbol(symbol) || a[6].as_i64()? >= now {
        return None;
    }
    let bar = Bar {
        symbol: symbol.into(),
        open_time_ms: a[0].as_i64()?,
        period_sec: 60,
        open: number(&a[1])?,
        high: number(&a[2])?,
        low: number(&a[3])?,
        close: number(&a[4])?,
        quote_volume: number(&a[7])?,
        taker_buy_quote: number(&a[10])?,
        trades: a[8].as_u64()?,
        complete: true,
        historical: true,
        gap: false,
    };
    (bar.valid() && bar.open_time_ms % 60_000 == 0 && bar.end_ms() <= now).then_some(bar)
}

pub fn aggregate_five_minutes(bars: &[Bar]) -> Option<Bar> {
    if bars.len() != 5 || bars[0].open_time_ms % 300_000 != 0 {
        return None;
    }
    let first = &bars[0];
    if bars.iter().enumerate().any(|(i, b)| {
        !b.valid()
            || !b.complete
            || b.gap
            || b.symbol != first.symbol
            || b.period_sec != 60
            || b.open_time_ms != first.open_time_ms + i as i64 * 60_000
    }) {
        return None;
    }
    let mut out = first.clone();
    out.period_sec = 300;
    out.high = bars
        .iter()
        .map(|b| b.high)
        .fold(f64::NEG_INFINITY, f64::max);
    out.low = bars.iter().map(|b| b.low).fold(f64::INFINITY, f64::min);
    out.close = bars[4].close;
    out.quote_volume = bars.iter().map(|b| b.quote_volume).sum();
    out.taker_buy_quote = bars.iter().map(|b| b.taker_buy_quote).sum();
    out.trades = bars.iter().map(|b| b.trades).sum();
    out.historical = bars.iter().any(|b| b.historical);
    out.valid().then_some(out)
}

struct PublicRest {
    client: reqwest::Client,
    next: Mutex<tokio::time::Instant>,
    turn: Mutex<()>,
    interval: Duration,
    control: Arc<Control>,
    stop: watch::Receiver<bool>,
}
impl PublicRest {
    fn new(config: &Config, control: Arc<Control>, stop: watch::Receiver<bool>) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(15))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("fixed HTTP client"),
            next: Mutex::new(tokio::time::Instant::now()),
            turn: Mutex::new(()),
            interval: Duration::from_millis(config.rest_interval_ms),
            control,
            stop,
        }
    }
    async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value, &'static str> {
        let mut stop = self.stop.clone();
        // FIFO admission keeps backfill, OI and metadata from starving each other;
        // the separate deadline lock still accepts a newly observed long ban.
        let permit = self.turn.lock().await;
        loop {
            if *stop.borrow() {
                return Err("market_stopped");
            }
            let wait = {
                let mut next = self.next.lock().await;
                let now = tokio::time::Instant::now();
                if *next <= now {
                    *next = now + self.interval;
                    None
                } else {
                    Some(*next)
                }
            };
            let Some(wait) = wait else { break };
            tokio::select! {_=tokio::time::sleep_until(wait)=>{},_=stop.changed()=>return Err("market_stopped")}
        }
        drop(permit);
        let response = self
            .client
            .get(format!("{REST}{path}"))
            .query(query)
            .send()
            .await
            .map_err(|_| "market_transport")?;
        let status = response.status().as_u16();
        if status == 429 || status == 418 {
            let delay = retry_backoff_seconds(
                status,
                response
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok()),
            );
            let mut next = self.next.lock().await;
            *next = extend_backoff(*next, tokio::time::Instant::now(), delay);
            self.control.rest_errors.fetch_add(1, Ordering::Relaxed);
            return Err("market_rate_limited");
        }
        if !response.status().is_success() {
            return Err("market_http");
        }
        if response
            .headers()
            .get("x-mbx-used-weight-1m")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .is_some_and(|v| v >= 1200)
        {
            let mut next = self.next.lock().await;
            *next = extend_backoff(*next, tokio::time::Instant::now(), 60);
        }
        if response
            .content_length()
            .is_some_and(|v| v > 4 * 1024 * 1024)
        {
            return Err("market_response_large");
        }
        let mut response = response;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| "market_body")? {
            if bytes.len() + chunk.len() > 4 * 1024 * 1024 {
                return Err("market_response_large");
            };
            bytes.extend_from_slice(&chunk)
        }
        serde_json::from_slice(&bytes).map_err(|_| "market_json")
    }
}

pub async fn run(
    config: Config,
    tx: mpsc::Sender<MarketMessage>,
    control: Arc<Control>,
    mut stop: watch::Receiver<bool>,
) {
    let rest = Arc::new(PublicRest::new(&config, control.clone(), stop.clone()));
    let (universe_tx, universe_rx) = watch::channel(Vec::<SymbolMeta>::new());
    let mut jobs = tokio::task::JoinSet::new();
    jobs.spawn(stream_supervisor(
        universe_rx.clone(),
        tx.clone(),
        control.clone(),
        stop.clone(),
    ));
    jobs.spawn(backfill(
        rest.clone(),
        universe_rx.clone(),
        tx.clone(),
        control.clone(),
        stop.clone(),
    ));
    jobs.spawn(oi_poll(
        rest.clone(),
        tx.clone(),
        control.clone(),
        stop.clone(),
    ));
    let mut refresh = tokio::time::interval(Duration::from_secs(300));
    loop {
        tokio::select! {
            _=stop.changed()=>{if *stop.borrow(){break}},
            _=refresh.tick()=>{
                if let Ok(data)=rest.get("/fapi/v1/exchangeInfo",&[]).await {
                    let symbols=parse_universe(&data,config.max_symbols);
                    if !symbols.is_empty(){*control.universe.write()=symbols.clone();let _=universe_tx.send(symbols.clone());if tx.send(MarketMessage::Universe(symbols)).await.is_err(){break}}
                }else{control.rest_errors.fetch_add(1,Ordering::Relaxed);}
                if let Ok(data)=rest.get("/fapi/v1/ticker/24hr",&[]).await {
                    if let Some(rows)=data.as_array(){for row in rows {if let (Some(symbol),Some(volume))=(row["symbol"].as_str(),number(&row["quoteVolume"])) {if valid_symbol(symbol)&&volume>=0.0 {let _=tx.send(MarketMessage::Ticker{symbol:symbol.into(),volume}).await;}}}}
                }
            }
        }
    }
    jobs.abort_all();
    while jobs.join_next().await.is_some() {}
}

async fn backfill(
    rest: Arc<PublicRest>,
    mut universe: watch::Receiver<Vec<SymbolMeta>>,
    tx: mpsc::Sender<MarketMessage>,
    control: Arc<Control>,
    mut stop: watch::Receiver<bool>,
) {
    let mut bars_done = BTreeSet::new();
    let mut oi_done = BTreeSet::new();
    loop {
        let list = universe.borrow().clone();
        for meta in list {
            if bars_done.contains(&meta.symbol) && oi_done.contains(&meta.symbol) {
                continue;
            }
            while control.backfill_paused.load(Ordering::Relaxed) {
                tokio::select! {_=tokio::time::sleep(Duration::from_secs(5))=>{},_=stop.changed()=>return}
            }
            if *stop.borrow() {
                return;
            }
            if !bars_done.contains(&meta.symbol) {
                // First4hours for this symbol, then preceding20. Real closed bars
                // are sent even after a partial failure, but completion is strict.
                let end = now_ms().div_euclid(60_000) * 60_000;
                let mut all = Vec::new();
                let mut ok = true;
                for (start, finish, limit) in [
                    (end - 240 * 60_000, end - 1, 240),
                    (end - 960 * 60_000, end - 240 * 60_000 - 1, 720),
                    (end - 1440 * 60_000, end - 960 * 60_000 - 1, 480),
                ] {
                    if control.backfill_paused.load(Ordering::Relaxed) {
                        ok = false;
                        break;
                    }
                    match rest
                        .get(
                            "/fapi/v1/klines",
                            &[
                                ("symbol", meta.symbol.clone()),
                                ("interval", "1m".into()),
                                ("startTime", start.to_string()),
                                ("endTime", finish.to_string()),
                                ("limit", limit.to_string()),
                            ],
                        )
                        .await
                    {
                        Ok(data) => {
                            if let Some(rows) = data.as_array() {
                                all.extend(
                                    rows.iter()
                                        .filter_map(|r| parse_kline(&meta.symbol, r, end)),
                                )
                            } else {
                                ok = false;
                                break;
                            }
                        }
                        Err(_) => {
                            control.rest_errors.fetch_add(1, Ordering::Relaxed);
                            ok = false;
                            break;
                        }
                    }
                }
                all.sort_by_key(|b| b.open_time_ms);
                all.dedup_by_key(|b| b.open_time_ms);
                let complete = ok && history_complete(&all, &meta, end);
                for bar in all {
                    if tx.send(MarketMessage::Bar(bar)).await.is_err() {
                        return;
                    }
                }
                if complete {
                    bars_done.insert(meta.symbol.clone());
                    let _ = tx
                        .send(MarketMessage::BootstrapDone(meta.symbol.clone()))
                        .await;
                }
            }
            // OI bootstrap retries independently; successful kline backfill must
            // never suppress recovery from an OI endpoint failure.
            if !oi_done.contains(&meta.symbol) && !control.backfill_paused.load(Ordering::Relaxed) {
                if let Ok(data) = rest
                    .get(
                        "/futures/data/openInterestHist",
                        &[
                            ("symbol", meta.symbol.clone()),
                            ("period", "5m".into()),
                            ("limit", "288".into()),
                        ],
                    )
                    .await
                {
                    if let Some(values) = parse_oi_history(&data, &meta, now_ms()) {
                        if tx
                            .send(MarketMessage::OiHistory {
                                symbol: meta.symbol.clone(),
                                values,
                            })
                            .await
                            .is_err()
                        {
                            return;
                        }
                        oi_done.insert(meta.symbol.clone());
                    } else {
                        control.rest_errors.fetch_add(1, Ordering::Relaxed);
                    }
                } else {
                    control.rest_errors.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        let current: BTreeSet<_> = control
            .universe
            .read()
            .iter()
            .map(|s| s.symbol.clone())
            .collect();
        bars_done.retain(|s| current.contains(s));
        oi_done.retain(|s| current.contains(s));
        tokio::select! {_=tokio::time::sleep(Duration::from_secs(30))=>{},_=universe.changed()=>{},_=stop.changed()=>return}
    }
}

async fn oi_poll(
    rest: Arc<PublicRest>,
    tx: mpsc::Sender<MarketMessage>,
    control: Arc<Control>,
    mut stop: watch::Receiver<bool>,
) {
    let mut last = BTreeMap::<String, i64>::new();
    let mut intervals = BTreeMap::new();
    let mut funding_refresh = 0;
    let mut last_funding_poll = 0;
    let mut funding_valid = false;
    let mut hot_streak = 0u8;
    loop {
        let now = now_ms();
        if now - funding_refresh > 300_000 {
            funding_refresh = now;
            funding_valid = false;
            if let Ok(data) = rest.get("/fapi/v1/fundingInfo", &[]).await {
                if let Some(rows) = data.as_array() {
                    let mut updated = BTreeMap::new();
                    let mut valid = true;
                    for row in rows {
                        if let (Some(s), Some(i)) =
                            (row["symbol"].as_str(), number(&row["fundingIntervalHours"]))
                        {
                            if valid_symbol(s) && i > 0.0 && i <= 24.0 {
                                updated.insert(s.to_string(), i);
                            } else {
                                valid = false;
                            }
                        } else {
                            valid = false;
                        }
                    }
                    if valid {
                        intervals = updated;
                        funding_valid = true;
                    }
                }
            } else {
                control.rest_errors.fetch_add(1, Ordering::Relaxed);
            }
        }
        let hot = control.hot.read().clone();
        let universe = control.universe.read().clone();
        let allowed: BTreeSet<_> = universe.iter().map(|s| s.symbol.clone()).collect();
        last.retain(|s, _| allowed.contains(s));
        let candidate = select_oi_candidate(&universe, &hot, &last, now, hot_streak);
        if let Some((meta, is_hot)) = candidate {
            hot_streak = if is_hot {
                hot_streak.saturating_add(1)
            } else {
                0
            };
            last.insert(meta.symbol.clone(), now);
            match rest
                .get("/fapi/v1/openInterest", &[("symbol", meta.symbol.clone())])
                .await
            {
                Ok(data) => {
                    if let Some(amount) = number(&data["openInterest"]).filter(|n| *n > 0.0) {
                        let ts = data["time"].as_i64().unwrap_or(now_ms());
                        let _ = tx
                            .send(MarketMessage::Oi {
                                symbol: meta.symbol.clone(),
                                amount,
                                ts,
                            })
                            .await;
                    }
                }
                Err(_) => {
                    control.rest_errors.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        // Mark/funding context is one all-market request, never one per OI request.
        if now - last_funding_poll >= 30_000 {
            last_funding_poll = now;
            if let Ok(data) = rest.get("/fapi/v1/premiumIndex", &[]).await {
                for row in data.as_array().into_iter().flatten() {
                    if let (Some(s), Some(rate)) =
                        (row["symbol"].as_str(), number(&row["lastFundingRate"]))
                    {
                        if allowed.contains(s) {
                            let _ = tx
                                .send(MarketMessage::Funding {
                                    symbol: s.into(),
                                    rate,
                                    interval: resolve_funding_interval(
                                        s,
                                        &intervals,
                                        funding_valid,
                                    ),
                                    ts: row["time"].as_i64().unwrap_or(now),
                                })
                                .await;
                        }
                    }
                }
            }
        }
        tokio::select! {_=tokio::time::sleep(Duration::from_millis(250))=>{},_=stop.changed()=>return}
    }
}

async fn stream_supervisor(
    mut universe: watch::Receiver<Vec<SymbolMeta>>,
    tx: mpsc::Sender<MarketMessage>,
    control: Arc<Control>,
    mut stop: watch::Receiver<bool>,
) {
    let mut jobs = tokio::task::JoinSet::new();
    let mut active = Vec::<String>::new();
    loop {
        let list = universe
            .borrow()
            .iter()
            .map(|m| m.symbol.clone())
            .collect::<Vec<_>>();
        if list != active {
            jobs.abort_all();
            while jobs.join_next().await.is_some() {}
            control.connected.write().clear();
            if !active.is_empty() {
                let _ = tx.send(MarketMessage::Gap(active.clone())).await;
            }
            active = list;
            for symbols in active.chunks(100) {
                jobs.spawn(stream_shard(
                    symbols.to_vec(),
                    tx.clone(),
                    control.clone(),
                    stop.clone(),
                ));
            }
        }
        tokio::select! {_=universe.changed()=>{},_=stop.changed()=>break}
    }
    jobs.abort_all();
    while jobs.join_next().await.is_some() {}
}

async fn stream_shard(
    symbols: Vec<String>,
    tx: mpsc::Sender<MarketMessage>,
    control: Arc<Control>,
    mut stop: watch::Receiver<bool>,
) {
    let streams = symbols
        .iter()
        .flat_map(|s| {
            [
                format!("{}@aggTrade", s.to_ascii_lowercase()),
                format!("{}@kline_1m", s.to_ascii_lowercase()),
            ]
        })
        .collect::<Vec<_>>()
        .join("/");
    let url = format!("wss://fstream.binance.com/market/stream?streams={streams}");
    let mut backoff = 1u64;
    loop {
        if *stop.borrow() {
            return;
        }
        let ws_config = WebSocketConfig {
            max_message_size: Some(256 * 1024),
            max_frame_size: Some(256 * 1024),
            ..Default::default()
        };
        let connect = tokio::time::timeout(
            Duration::from_secs(15),
            crate::ws_proxy::connect(&url, ws_config),
        )
        .await;
        match connect {
            Ok(Ok((mut ws, _))) => {
                control.connected.write().extend(symbols.iter().cloned());
                backoff = 1;
                loop {
                    tokio::select! {
                        _=stop.changed()=>return,
                        message=tokio::time::timeout(Duration::from_secs(WS_IDLE_TIMEOUT_SECONDS),ws.next())=>{
                            match message {
                                Ok(Some(Ok(Message::Ping(p))))=>{if let Err(error)=ws.send(Message::Pong(p)).await{record_ws_error(&control,ws_error_category(&error));break}},
                                Ok(Some(Ok(Message::Text(text))))=>{
                                    let Ok(value)=serde_json::from_str::<Value>(&text)else{continue};let data=value.get("data").unwrap_or(&value);
                                    let Some(message)=parse_stream(data)else{continue};
                                    match tx.try_send(message){Ok(())=>{},Err(mpsc::error::TrySendError::Full(_))=>{control.dropped.fetch_add(1,Ordering::Relaxed);control.last_drop_at_ms.store(now_ms(),Ordering::Relaxed);control.degraded.store(true,Ordering::Relaxed);record_ws_error(&control,"consumer_backpressure".into());break},Err(_)=>return}
                                },
                                Ok(Some(Ok(Message::Pong(_))))=>{},
                                Ok(Some(Err(error)))=>{record_ws_error(&control,ws_error_category(&error));break},
                                Ok(None)|Ok(Some(Ok(Message::Close(_))))=>{record_ws_error(&control,"websocket_closed".into());break},
                                Err(_)=>{record_ws_error(&control,"heartbeat_timeout".into());break},
                                _=>{},
                            }
                        }
                    }
                }
            }
            Ok(Err(error)) => record_ws_error(&control, ws_error_category(&error)),
            Err(_) => record_ws_error(&control, "connect_timeout".into()),
        }
        {
            let mut connected = control.connected.write();
            for s in &symbols {
                connected.remove(s);
            }
        }
        if tx.send(MarketMessage::Gap(symbols.clone())).await.is_err() {
            return;
        }
        tokio::select! {_=tokio::time::sleep(Duration::from_secs(backoff))=>{},_=stop.changed()=>return}
        backoff = (backoff * 2).min(60);
    }
}

fn parse_stream(data: &Value) -> Option<MarketMessage> {
    let symbol = data["s"].as_str()?;
    if !valid_symbol(symbol) {
        return None;
    }
    if data["e"] == "aggTrade" {
        let price = number(&data["p"])?;
        let qty = number(&data["q"])?;
        let quote = price * qty;
        if price <= 0.0 || qty <= 0.0 || !quote.is_finite() {
            return None;
        }
        Some(MarketMessage::Trade(Trade {
            symbol: symbol.into(),
            ts: data["T"].as_i64()?,
            price,
            quote,
            buy: !data["m"].as_bool()?,
            id: data["a"].as_u64()?,
        }))
    } else if data["e"] == "kline" {
        let k = &data["k"];
        if k["x"] != true || k["i"] != "1m" {
            return None;
        }
        let bar = Bar {
            symbol: symbol.into(),
            open_time_ms: k["t"].as_i64()?,
            period_sec: 60,
            open: number(&k["o"])?,
            high: number(&k["h"])?,
            low: number(&k["l"])?,
            close: number(&k["c"])?,
            quote_volume: number(&k["q"])?,
            taker_buy_quote: number(&k["Q"])?,
            trades: k["n"].as_u64()?,
            complete: true,
            historical: false,
            gap: false,
        };
        (bar.valid() && bar.end_ms() <= now_ms() + 2000).then_some(MarketMessage::Bar(bar))
    } else {
        None
    }
}
