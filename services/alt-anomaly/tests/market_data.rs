use bacm_anomaly::collector::{aggregate_five_minutes, parse_kline, parse_universe};
use bacm_anomaly::collector::{
    extend_backoff, history_complete, parse_oi_history, resolve_funding_interval,
    retry_backoff_seconds, select_oi_candidate, SymbolMeta, WS_IDLE_TIMEOUT_SECONDS,
};
use bacm_anomaly::types::Bar;
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn rate_limit_honors_long_server_bans_and_never_shortens_existing_deadline() {
    assert_eq!(retry_backoff_seconds(418, Some("1800")), 1800);
    assert_eq!(retry_backoff_seconds(418, Some("259200")), 259200);
    let now = tokio::time::Instant::now();
    let existing = now + std::time::Duration::from_secs(1800);
    assert_eq!(extend_backoff(existing, now, 60), existing);
    assert!(retry_backoff_seconds(418, None) >= 3600);
}

#[test]
fn cold_start_preserves_hot_polling_and_reserves_cold_slots() {
    let mut universe: Vec<_> = (0..600)
        .map(|i| SymbolMeta {
            symbol: format!("C{i}USDT"),
            onboard_ms: 0,
        })
        .collect();
    let hot: Vec<_> = (0..30).map(|i| format!("H{i}USDT")).collect();
    universe.extend(hot.iter().map(|s| SymbolMeta {
        symbol: s.clone(),
        onboard_ms: 0,
    }));
    let now = 1_700_000_000_000;
    let mut last = BTreeMap::new();
    for s in &hot {
        last.insert(s.clone(), now - 31_000);
    }
    let first = select_oi_candidate(&universe, &hot, &last, now, 0).unwrap();
    assert!(first.1);
    let reserved = select_oi_candidate(&universe, &hot, &last, now, 4).unwrap();
    assert!(!reserved.1);
    let mut streak = 0;
    let mut seen_hot = 0;
    let mut seen_cold = 0;
    for tick in 0..38 {
        let at = now + tick * 500;
        let (meta, is_hot) = select_oi_candidate(&universe, &hot, &last, at, streak).unwrap();
        last.insert(meta.symbol, at);
        if is_hot {
            seen_hot += 1;
            streak += 1
        } else {
            seen_cold += 1;
            streak = 0;
        }
    }
    assert_eq!(seen_hot, 30);
    assert!(seen_cold >= 7);
}

#[test]
fn bootstrap_requires_complete_klines_and_rejects_bad_oi_history() {
    let meta = SymbolMeta {
        symbol: "SOLUSDT".into(),
        onboard_ms: 0,
    };
    let mut bars = (0..1440)
        .map(|i| Bar {
            symbol: meta.symbol.clone(),
            open_time_ms: i * 60000,
            period_sec: 60,
            open: 1.,
            high: 2.,
            low: 0.5,
            close: 1.5,
            quote_volume: 10.,
            taker_buy_quote: 7.,
            trades: 10,
            complete: true,
            historical: true,
            gap: false,
        })
        .collect::<Vec<_>>();
    assert!(history_complete(&bars, &meta, 86_400_000));
    bars.remove(500);
    assert!(!history_complete(&bars, &meta, 86_400_000));
    assert!(!history_complete(&[], &meta, 86_400_000));
    let young = SymbolMeta {
        symbol: meta.symbol.clone(),
        onboard_ms: 86_400_000 - 60_000,
    };
    assert!(history_complete(&bars[1438..], &young, 86_400_000));
    assert!(parse_oi_history(&json!([]), &meta, 86_400_000).is_none());
    let oi: Vec<_> = (1..=288)
        .map(|i| json!({"timestamp":i*300000,"sumOpenInterest":"100"}))
        .collect();
    assert_eq!(
        parse_oi_history(&json!(oi), &meta, 86_400_000)
            .unwrap()
            .len(),
        288
    );
    assert!(parse_oi_history(
        &json!([{"timestamp":86400000,"sumOpenInterest":"NaN"}]),
        &meta,
        86_400_000
    )
    .is_none());
}

#[test]
fn funding_interval_requires_successful_current_metadata_and_heartbeat_tolerates_quiet_market() {
    let mut intervals = BTreeMap::new();
    intervals.insert("SOLUSDT".into(), 4.);
    assert_eq!(
        resolve_funding_interval("SOLUSDT", &intervals, true),
        Some(4.)
    );
    assert_eq!(
        resolve_funding_interval("BNBUSDT", &intervals, true),
        Some(8.)
    );
    assert_eq!(resolve_funding_interval("BNBUSDT", &intervals, false), None);
    assert_eq!(resolve_funding_interval("SOLUSDT", &intervals, false), None);
    const { assert!(WS_IDLE_TIMEOUT_SECONDS >= 210) };
}

#[test]
fn websocket_diagnostics_never_copy_external_error_text_or_urls() {
    use bacm_anomaly::collector::ws_error_category;
    use tokio_tungstenite::tungstenite::Error;
    let error = Error::Io(std::io::Error::other(
        "secret-token-url example.invalid private detail",
    ));
    assert_eq!(ws_error_category(&error), "network_io");
    assert_eq!(
        ws_error_category(&Error::ConnectionClosed),
        "websocket_closed"
    );
}

#[test]
fn universe_rejects_other_products_duplicates_and_overflow() {
    let row = |s: &str, kind: &str, underlying: &str| json!({"symbol":s,"contractType":kind,"status":"TRADING","quoteAsset":"USDT","underlyingType":underlying,"onboardDate":0});
    let data = json!({"symbols":[row("BTCUSDT","PERPETUAL","COIN"),row("ETHUSDT","PERPETUAL","COIN"),row("SOLUSDT","PERPETUAL","COIN"),row("SOLUSDT","PERPETUAL","COIN"),row("GOLDUSDT","PERPETUAL","COMMODITY"),row("XRPUSDT","CURRENT_QUARTER","COIN"),row("../BAD","PERPETUAL","COIN")]});
    let result = parse_universe(&data, 1200);
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].symbol, "SOLUSDT");
}

#[test]
fn historical_klines_reject_partial_future_and_invalid_values() {
    let row = json!([0, "1", "2", "0.5", "1.5", "100", 59999, "150", 10, "70", "100", "0"]);
    assert!(parse_kline("SOLUSDT", &row, 60000).unwrap().historical);
    assert!(parse_kline("SOLUSDT", &row, 30000).is_none());
    let mut bad = row.clone();
    bad[7] = json!("NaN");
    assert!(parse_kline("SOLUSDT", &bad, 60000).is_none());
    bad = row.clone();
    bad[10] = json!("151");
    assert!(parse_kline("SOLUSDT", &bad, 60000).is_none());
}

#[test]
fn five_minute_aggregation_requires_all_five_contiguous_valid_minutes() {
    let mut bars = (0..5)
        .map(|i| Bar {
            symbol: "SOLUSDT".into(),
            open_time_ms: i * 60000,
            period_sec: 60,
            open: 1.,
            high: 2.,
            low: 0.5,
            close: 1.5,
            quote_volume: 10.,
            taker_buy_quote: 7.,
            trades: 10,
            complete: true,
            historical: false,
            gap: false,
        })
        .collect::<Vec<_>>();
    let full = aggregate_five_minutes(&bars).unwrap();
    assert_eq!(full.quote_volume, 50.);
    assert_eq!(full.period_sec, 300);
    bars[2].gap = true;
    assert!(aggregate_five_minutes(&bars).is_none());
    bars[2].gap = false;
    assert!(aggregate_five_minutes(&bars[1..]).is_none());
    bars[2].open_time_ms += 1000;
    assert!(aggregate_five_minutes(&bars).is_none());
}
