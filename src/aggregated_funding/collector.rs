use super::model::VenueSnapshot;
use anyhow::{anyhow, ensure, Result};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};

fn number(v: &Value, key: &str) -> Result<f64> {
    let n = v
        .get(key)
        .and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok()))
        .ok_or_else(|| anyhow!("missing numeric field"))?;
    ensure!(n.is_finite(), "non-finite field");
    Ok(n)
}
fn timestamp(v: &Value, key: &str) -> Result<i64> {
    v.get(key)
        .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
        .ok_or_else(|| anyhow!("missing timestamp"))
}
fn okx_item(v: &Value) -> Result<&Value> {
    ensure!(v["code"] == "0", "upstream rejected request");
    v["data"]
        .as_array()
        .and_then(|a| a.first())
        .ok_or_else(|| anyhow!("empty data"))
}
pub fn normalize_binance(
    symbol: &str,
    rate: &Value,
    oi: &Value,
    info: &Value,
    received: i64,
) -> Result<VenueSnapshot> {
    ensure!(
        rate["symbol"] == symbol && oi["symbol"] == symbol,
        "symbol mismatch"
    );
    let metadata = info
        .as_array()
        .and_then(|a| a.iter().find(|v| v["symbol"] == symbol))
        .ok_or_else(|| anyhow!("funding interval unavailable"))?;
    Ok(VenueSnapshot {
        exchange: "binance".into(),
        rate: number(rate, "lastFundingRate")?,
        interval_hours: number(metadata, "fundingIntervalHours")?,
        oi_notional_usd: number(oi, "openInterest")? * number(rate, "markPrice")?,
        source_time_ms: timestamp(rate, "time")?,
        received_at_ms: received,
        oi_time_ms: timestamp(oi, "time")?,
        next_funding_time_ms: timestamp(rate, "nextFundingTime")?,
    })
}
pub fn normalize_okx(
    symbol: &str,
    rate: &Value,
    oi: &Value,
    received: i64,
) -> Result<VenueSnapshot> {
    let inst = format!("{}-USDT-SWAP", symbol.trim_end_matches("USDT"));
    let r = okx_item(rate)?;
    let o = okx_item(oi)?;
    ensure!(
        r["instId"] == inst && o["instId"] == inst,
        "symbol mismatch"
    );
    ensure!(
        r["method"] == "current_period",
        "unsupported funding mechanism"
    );
    let settlement = timestamp(r, "fundingTime")?;
    // prevFundingTime describes the currently accruing period. The following
    // period may have a different length after a schedule adjustment.
    let duration = match timestamp(r, "prevFundingTime") {
        Ok(previous) => settlement.checked_sub(previous),
        Err(_) => timestamp(r, "nextFundingTime")?.checked_sub(settlement),
    }
    .ok_or_else(|| anyhow!("invalid funding interval"))?;
    ensure!(
        duration > 0 && duration <= 86_400_000,
        "invalid funding interval"
    );
    Ok(VenueSnapshot {
        exchange: "okx".into(),
        rate: number(r, "fundingRate")?,
        interval_hours: duration as f64 / 3_600_000.0,
        oi_notional_usd: number(o, "oiUsd")?,
        source_time_ms: timestamp(r, "ts")?,
        received_at_ms: received,
        oi_time_ms: timestamp(o, "ts")?,
        next_funding_time_ms: settlement,
    })
}
pub fn normalize_bybit(symbol: &str, ticker: &Value, received: i64) -> Result<VenueSnapshot> {
    ensure!(ticker["retCode"] == 0, "upstream rejected request");
    let item = ticker["result"]["list"]
        .as_array()
        .and_then(|a| a.iter().find(|v| v["symbol"] == symbol))
        .ok_or_else(|| anyhow!("symbol missing"))?;
    let ts = timestamp(ticker, "time")?;
    Ok(VenueSnapshot {
        exchange: "bybit".into(),
        rate: number(item, "fundingRate")?,
        interval_hours: number(item, "fundingIntervalHour")?,
        oi_notional_usd: number(item, "openInterestValue")?,
        source_time_ms: ts,
        received_at_ms: received,
        oi_time_ms: ts,
        next_funding_time_ms: timestamp(item, "nextFundingTime")?,
    })
}

pub struct Collector {
    client: reqwest::Client,
    oi: BTreeMap<(String, String), Value>,
}

impl Collector {
    pub fn new() -> Result<Self> {
        Ok(Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(7))
                .connect_timeout(Duration::from_secs(4))
                .redirect(reqwest::redirect::Policy::none())
                .user_agent("ToxicOrderMonitor/1.0 (public market data)")
                .build()?,
            oi: BTreeMap::new(),
        })
    }

    // Only these fixed public HTTPS endpoints are reachable; no caller supplies a URL.
    pub async fn poll(&mut self, refresh_oi: bool) -> Vec<(String, VenueSnapshot)> {
        let info = fetch(&self.client, "https://fapi.binance.com/fapi/v1/fundingInfo").await;
        let jobs = ["BTCUSDT", "ETHUSDT"]
            .into_iter()
            .flat_map(|symbol| {
                ["binance", "okx", "bybit"]
                    .into_iter()
                    .map(move |venue| (symbol, venue))
            })
            .collect::<Vec<_>>();
        let results = futures_util::future::join_all(jobs.iter().map(|(symbol, venue)| {
            let cached = self
                .oi
                .get(&(symbol.to_string(), venue.to_string()))
                .cloned();
            poll_venue(
                &self.client,
                symbol,
                venue,
                info.as_ref().ok(),
                cached,
                refresh_oi,
            )
        }))
        .await;
        let mut snapshots = Vec::new();
        for ((symbol, venue), result) in jobs.into_iter().zip(results) {
            if let Ok((snapshot, oi)) = result {
                if let Some(oi) = oi {
                    self.oi.insert((symbol.into(), venue.into()), oi);
                }
                snapshots.push((symbol.into(), snapshot));
            }
        }
        snapshots
    }
}

async fn fetch(client: &reqwest::Client, url: &str) -> Result<Value> {
    let mut response = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await?
        .error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= 1_048_576,
            "upstream response too large"
        );
        bytes.extend_from_slice(&chunk);
    }
    Ok(serde_json::from_slice(&bytes)?)
}

async fn poll_venue(
    client: &reqwest::Client,
    symbol: &str,
    venue: &str,
    info: Option<&Value>,
    cached: Option<Value>,
    refresh: bool,
) -> Result<(VenueSnapshot, Option<Value>)> {
    let now = || chrono::Utc::now().timestamp_millis();
    if venue == "bybit" {
        let data = fetch(
            client,
            &format!("https://api.bybit.com/v5/market/tickers?category=linear&symbol={symbol}"),
        )
        .await?;
        return Ok((normalize_bybit(symbol, &data, now())?, None));
    }
    let inst = format!("{}-USDT-SWAP", symbol.trim_end_matches("USDT"));
    let (rate_url, oi_url) =
        if venue == "binance" {
            (
                format!("https://fapi.binance.com/fapi/v1/premiumIndex?symbol={symbol}"),
                format!("https://fapi.binance.com/fapi/v1/openInterest?symbol={symbol}"),
            )
        } else {
            (format!("https://openapi.okx.com/api/v5/public/funding-rate?instId={inst}"),
         format!("https://openapi.okx.com/api/v5/public/open-interest?instType=SWAP&instId={inst}"))
        };
    let oi_request = async {
        match cached {
            Some(value) if !refresh => Ok(value),
            _ => fetch(client, &oi_url).await,
        }
    };
    let (rate, oi) = tokio::join!(fetch(client, &rate_url), oi_request);
    let rate = rate?;
    let oi = oi?;
    let snapshot = if venue == "binance" {
        normalize_binance(
            symbol,
            &rate,
            &oi,
            info.ok_or_else(|| anyhow!("metadata unavailable"))?,
            now(),
        )?
    } else {
        normalize_okx(symbol, &rate, &oi, now())?
    };
    Ok((snapshot, Some(oi)))
}
