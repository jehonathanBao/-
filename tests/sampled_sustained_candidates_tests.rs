use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    config::ContractWhaleRuntimeConfig,
    execution_process::evaluate_source_admission,
    sustained_flow::{candidates, sampled_sustained_candidates},
    types::{
        ContractFlowBucket, ContractWhaleMarketContext, ContractWhaleMarketType,
        ContractWhaleSignal, ContractWhaleSourceRole,
    },
};

const END: i64 = 10_800_000;

fn history(active_seconds: i64) -> Vec<ContractFlowBucket> {
    (0..10_800)
        .map(|second| {
            let active = second >= 10_800 - active_seconds;
            let price = if active {
                60_000.0
                    * (1.0
                        + (second - (10_800 - active_seconds)) as f64 / active_seconds as f64
                            * 0.002)
            } else {
                60_000.0
            };
            let buy = if active { 0.012 } else { 0.0101 };
            let sell = if active { 0.008 } else { 0.01 };
            ContractFlowBucket {
                ts_bucket: second * 1_000,
                exchange: "binance".into(),
                symbol: "BTC".into(),
                market_type: ContractWhaleMarketType::Perp,
                source_role: ContractWhaleSourceRole::Primary,
                buy_volume_btc: buy,
                sell_volume_btc: sell,
                buy_notional_usd: buy * price,
                sell_notional_usd: sell * price,
                trade_count: 40,
                max_single_trade_btc: 0.0005,
                vwap: Some(price),
                ..Default::default()
            }
        })
        .collect()
}

fn sample(rows: &[ContractFlowBucket], booted: i64) -> Vec<ContractWhaleSignal> {
    sampled_sustained_candidates(
        rows,
        "BTC",
        END + 20_000,
        booted,
        &ContractWhaleMarketContext::default(),
        &ContractWhaleRuntimeConfig::default(),
    )
}

fn json(rows: &[ContractWhaleSignal]) -> serde_json::Value {
    serde_json::to_value(rows).unwrap()
}

#[test]
fn raw_60s_sustained_uses_prior_5m_micro_context_and_window_only_volume() {
    let rows = history(60);
    let output = sample(&rows, END - 120_000);
    assert_eq!(output.len(), 1);
    let signal = &output[0];
    assert_eq!(signal.window_sec, 60);
    assert!((signal.total_volume_btc - 1.2).abs() < 1e-9);
    assert!((signal.net_volume_btc - 0.24).abs() < 1e-9);
    assert!(signal.price_move_pct.unwrap() > 0.19);
    assert!(
        !signal
            .classification_v2
            .evidence
            .degradation_reasons
            .iter()
            .any(|reason| reason.starts_with("micro_volatility_")),
        "{:?}",
        signal.classification_v2.evidence
    );
    assert!(evaluate_source_admission(signal).source_admitted);
    assert!(signal.spot_confirmation.status != "confirmed");
    assert!(!evaluate_source_admission(signal).source_qualified);
}

#[test]
fn legacy_60s_candidate_keeps_existing_micro_degradation() {
    let output = candidates(
        &history(60),
        "BTC",
        END,
        0,
        &Default::default(),
        &ContractWhaleRuntimeConfig::default(),
    );
    assert_eq!(output.len(), 1);
    assert!(output[0]
        .classification_v2
        .evidence
        .degradation_reasons
        .iter()
        .any(|reason| reason == "micro_volatility_insufficient_samples"));
}

#[test]
fn raw_source_identity_is_independent_and_notification_flags_are_disabled() {
    let output = sample(&history(60), 0);
    assert_eq!(output[0].id, format!("cwm-raw-sustained:BTC:60:{END}"));
    assert_eq!(output[0].ts, END - 1);
    assert!(!output[0].discord_eligible && !output[0].discord_would_send);
    assert!(!output[0].discord_sent && !output[0].execution_enabled);
    assert!(output[0].read_only && output[0].analysis_only);
    assert_eq!(json(&output), json(&sample(&history(60), 0)));
}

#[test]
fn shorter_postboot_candidate_survives_preboot_long_candidate() {
    let output = sample(&history(3_600), END - 120_000);
    assert_eq!(output.len(), 1, "a closed 60s window is entirely postboot");
    assert_eq!(output[0].window_sec, 60);
}

#[test]
fn preboot_only_windows_and_non_btc_requests_are_not_replayed() {
    let rows = history(60);
    assert!(sample(&rows, END - 30_000).is_empty());
    assert!(sampled_sustained_candidates(
        &rows,
        "ETH",
        END,
        0,
        &Default::default(),
        &ContractWhaleRuntimeConfig::default()
    )
    .is_empty());
}

#[test]
fn non_perp_nonprimary_and_other_venues_cannot_supply_raw_execution() {
    for (market, role, venue) in [
        (
            ContractWhaleMarketType::Spot,
            ContractWhaleSourceRole::Primary,
            "binance",
        ),
        (
            ContractWhaleMarketType::Perp,
            ContractWhaleSourceRole::Confirmation,
            "binance",
        ),
        (
            ContractWhaleMarketType::Perp,
            ContractWhaleSourceRole::Optional,
            "binance",
        ),
        (
            ContractWhaleMarketType::Perp,
            ContractWhaleSourceRole::Disabled,
            "binance",
        ),
        (
            ContractWhaleMarketType::Perp,
            ContractWhaleSourceRole::Primary,
            "okx",
        ),
    ] {
        let mut rows = history(60);
        for row in &mut rows {
            row.market_type = market;
            row.source_role = role;
            row.exchange = venue.into();
        }
        assert!(sample(&rows, 0).is_empty(), "{market:?}/{role:?}/{venue}");
    }
}

#[test]
fn disabled_perp_or_configured_confirmation_role_is_not_a_primary_feed() {
    let rows = history(60);
    for role in [
        ContractWhaleSourceRole::Confirmation,
        ContractWhaleSourceRole::Disabled,
    ] {
        let mut config = ContractWhaleRuntimeConfig::default();
        config.exchanges.binance.perp.role = role;
        assert!(
            sampled_sustained_candidates(&rows, "BTC", END, 0, &Default::default(), &config)
                .is_empty()
        );
    }
    let mut config = ContractWhaleRuntimeConfig::default();
    config.exchanges.binance.perp.enabled = false;
    config.exchanges.binance.oi.enabled = true;
    assert!(
        sampled_sustained_candidates(&rows, "BTC", END, 0, &Default::default(), &config).is_empty()
    );
}

#[test]
fn canonical_identical_duplicates_never_increase_turnover_or_confirmation() {
    let rows = history(60);
    let expected = json(&sample(&rows, 0));
    let mut duplicate = rows.clone();
    duplicate.extend(rows.iter().cloned().map(|mut row| {
        row.exchange = "BINANCE".into();
        row.symbol = "btc".into();
        row
    }));
    duplicate.reverse();
    assert_eq!(json(&sample(&duplicate, 0)), expected);
}

#[test]
fn conflicting_duplicate_is_unusable_in_either_input_order() {
    let mut rows = history(60);
    let mut conflict = rows.last().unwrap().clone();
    conflict.buy_volume_btc = 100.0;
    conflict.buy_notional_usd = 6_000_000.0;
    rows.push(conflict);
    assert!(sample(&rows, 0).is_empty());
    rows.reverse();
    assert!(sample(&rows, 0).is_empty());
}

#[test]
fn future_or_current_open_minute_cannot_supply_flow_or_price_history() {
    let rows = history(60);
    let expected = json(&sample(&rows, 0));
    let mut with_future = rows.clone();
    for offset in 0..120 {
        let mut future = rows.last().unwrap().clone();
        future.ts_bucket = END + offset * 1_000;
        future.buy_volume_btc = f64::NAN;
        future.vwap = Some(1.0);
        with_future.push(future);
    }
    assert_eq!(json(&sample(&with_future, 0)), expected);
    assert!(sample(&with_future[rows.len()..], 0).is_empty());
}

#[test]
fn invalid_relevant_values_are_not_zero_filled_or_silently_dropped() {
    for invalid in [f64::NAN, f64::INFINITY, -1.0] {
        let mut rows = history(60);
        rows.last_mut().unwrap().buy_notional_usd = invalid;
        assert!(sample(&rows, 0).is_empty());
    }
}

#[test]
fn genuinely_missing_micro_context_remains_degraded_and_unadmitted() {
    let mut rows = history(60);
    for row in rows.iter_mut().filter(|row| row.ts_bucket < END - 60_000) {
        row.vwap = None;
    }
    let output = sample(&rows, 0);
    assert_eq!(output.len(), 1);
    assert!(output[0]
        .classification_v2
        .evidence
        .degradation_reasons
        .iter()
        .any(|reason| reason == "micro_volatility_insufficient_samples"));
    assert!(!evaluate_source_admission(&output[0]).source_admitted);
}

#[test]
fn ordinary_persistent_bias_and_same_volume_nonpersistent_flow_are_not_anomalies() {
    let mut ordinary = history(10_800);
    for row in &mut ordinary {
        row.vwap = Some(60_000.0);
        row.buy_notional_usd = row.buy_volume_btc * 60_000.0;
        row.sell_notional_usd = row.sell_volume_btc * 60_000.0;
    }
    assert!(sample(&ordinary, 0).is_empty());
    let mut alternating = history(60);
    for row in alternating
        .iter_mut()
        .filter(|row| row.ts_bucket >= END - 60_000)
    {
        if (row.ts_bucket / 10_000) % 2 == 0 {
            std::mem::swap(&mut row.buy_volume_btc, &mut row.sell_volume_btc);
            std::mem::swap(&mut row.buy_notional_usd, &mut row.sell_notional_usd);
        }
    }
    assert!(sample(&alternating, 0).is_empty());
}

#[test]
fn multiple_qualifying_horizons_produce_one_longest_shadow_source() {
    let output = sample(&history(3_600), 0);
    assert_eq!(output.len(), 1);
    assert_eq!(output[0].window_sec, 3_600);
    assert_eq!(
        output[0]
            .sustained_flow
            .as_ref()
            .unwrap()
            .process_observations,
        0
    );
}

#[test]
fn explicit_other_product_cannot_borrow_btcusdt_execution_context() {
    let mut rows = history(60);
    assert_eq!(
        sample(&rows, 0).len(),
        1,
        "legacy absent product remains unknown-compatible"
    );
    for row in &mut rows {
        row.product_id = Some("BTCUSDT".into());
    }
    assert_eq!(sample(&rows, 0).len(), 1);
    for row in &mut rows {
        row.product_id = Some("BTCUSD".into());
    }
    assert!(
        sample(&rows, 0).is_empty(),
        "coin-margined product is not the USD-M book"
    );
}

#[test]
fn gross_total_notional_volume_vwap_mismatch_is_unusable() {
    let mut rows = history(60);
    let row = rows.last_mut().unwrap();
    // Keep side ratios, source timestamps and VWAP unchanged. Only the purported
    // USD turnover becomes incompatible with the measured BTC volume and price.
    row.buy_notional_usd *= 100.0;
    row.sell_notional_usd *= 100.0;
    assert!(sample(&rows, 0).is_empty());
}
