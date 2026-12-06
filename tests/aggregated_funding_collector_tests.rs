use btc_toxic_flow_monitor_rs::aggregated_funding::collector::{
    normalize_binance, normalize_bybit, normalize_okx,
};
use serde_json::json;

#[test]
fn binance_keeps_decimal_rate_and_oi_timestamp_and_reads_interval() {
    let rate = json!({"symbol":"BTCUSDT","lastFundingRate":"0.0001","markPrice":"80000","time":1000,"nextFundingTime":28_800_000});
    let oi = json!({"symbol":"BTCUSDT","openInterest":"100","time":900});
    let info = json!([{"symbol":"BTCUSDT","fundingIntervalHours":4}]);
    let value = normalize_binance("BTCUSDT", &rate, &oi, &info, 1100).unwrap();
    assert_eq!(value.rate, 0.0001);
    assert_eq!(value.interval_hours, 4.0);
    assert_eq!(value.oi_notional_usd, 8_000_000.0);
    assert_eq!(value.oi_time_ms, 900);
    assert!(normalize_binance("ETHUSDT", &rate, &oi, &info, 1100).is_err());
    assert!(normalize_binance("BTCUSDT", &rate, &oi, &json!([]), 1100).is_err());
}

#[test]
fn okx_current_cycle_uses_its_own_interval_and_funding_time() {
    let rate = json!({"code":"0","data":[{"instId":"BTC-USDT-SWAP","method":"current_period","fundingRate":"-0.0002","ts":"1000","prevFundingTime":"0","fundingTime":"28800000","nextFundingTime":"43200000"}]});
    let oi = json!({"code":"0","data":[{"instId":"BTC-USDT-SWAP","oiUsd":"1000000","ts":"900"}]});
    let value = normalize_okx("BTCUSDT", &rate, &oi, 1100).unwrap();
    assert_eq!(value.rate, -0.0002);
    assert_eq!(value.interval_hours, 8.0);
    assert_eq!(value.next_funding_time_ms, 28_800_000);
    assert!(normalize_okx("BTCUSDT", &json!({"code":"50011","data":[]}), &oi, 1100).is_err());
}

#[test]
fn bybit_requires_success_and_real_interval_no_empty_to_zero() {
    let ticker = json!({"retCode":0,"time":1000,"result":{"list":[{"symbol":"ETHUSDT","fundingRate":"0","openInterestValue":"2000000","fundingIntervalHour":"8","nextFundingTime":"28800000"}]}});
    let value = normalize_bybit("ETHUSDT", &ticker, 1100).unwrap();
    assert_eq!(value.rate, 0.0);
    assert_eq!(value.interval_hours, 8.0);
    let mut invalid = ticker.clone();
    invalid["result"]["list"][0]["fundingRate"] = json!("");
    assert!(normalize_bybit("ETHUSDT", &invalid, 1100).is_err());
    invalid = ticker.clone();
    invalid["retCode"] = json!(10006);
    assert!(normalize_bybit("ETHUSDT", &invalid, 1100).is_err());
}
