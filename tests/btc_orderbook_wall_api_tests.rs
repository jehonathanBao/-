mod support;

use btc_toxic_flow_monitor_rs::{api::server::router, app::AppState, config::AppConfig};

#[tokio::test]
async fn btc_wall_read_only_route_is_disabled_without_starting_runtime() {
    let mut config = AppConfig::from_env().unwrap();
    config.api_host = "127.0.0.1".parse().unwrap();
    config.api_port = 0;
    config.sqlite_enabled = false;
    let state = AppState::new(config);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, router(state)).await.unwrap() });
    let client = support::test_http_client();
    let url = format!("http://{addr}/api/btc-orderbook-wall");
    let response = client.get(&url).send().await.unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let value: serde_json::Value = response.json().await.unwrap();
    assert_eq!(value["status"], "disabled");
    assert_eq!(value["symbol"], "BTCUSDT");
    assert_eq!(value["enabled"], false);
    assert_eq!(value["readOnly"], true);
    assert_eq!(value["executionEnabled"], false);
    assert_eq!(value["thresholdBtc"], 1000);
    assert_eq!(value["bandPct"], 2);
    assert_eq!(value["exchange"], "binance");
    assert_eq!(value["market"], "usd_m_perpetual");
    assert_eq!(value["sourceStatus"], "syncing");
    assert_eq!(value["notification"]["status"], "disabled");
    assert_eq!(value["coverage"]["fullBandCovered"], false);
    assert!(value["midPrice"].is_null());
    assert!(value["sourceAsOfMs"].is_null());
    assert!(value["coverage"]["bidPct"].is_null());
    assert!(value["coverage"]["askPct"].is_null());
    assert!(value["errorCode"].is_null());
    assert!(value["asOfMs"].as_i64().unwrap() > 0);
    assert!(value["walls"].as_array().unwrap().is_empty());
    assert!(value["recentEvents"].as_array().unwrap().is_empty());
    let text = value.to_string();
    assert!(!text.contains("webhook"));
    assert!(!text.contains("recipient"));
    for query in [
        "limit=0",
        "limit=101",
        "limit=-1",
        "limit=1.5",
        "symbol=ETHUSDT",
        "symbol=",
        "limit=nan",
        "unknown=x",
    ] {
        assert_eq!(
            client
                .get(format!("{url}?{query}"))
                .send()
                .await
                .unwrap()
                .status(),
            reqwest::StatusCode::BAD_REQUEST,
            "{query}"
        );
    }
    for limit in [1, 30, 100] {
        let response = client
            .get(format!("{url}?limit={limit}&symbol=BTCUSDT"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(
            response.json::<serde_json::Value>().await.unwrap()["status"],
            "disabled"
        );
    }
    for method in [
        reqwest::Method::POST,
        reqwest::Method::PUT,
        reqwest::Method::PATCH,
        reqwest::Method::DELETE,
    ] {
        assert_eq!(
            client.request(method, &url).send().await.unwrap().status(),
            reqwest::StatusCode::METHOD_NOT_ALLOWED
        );
    }
    server.abort();
}
