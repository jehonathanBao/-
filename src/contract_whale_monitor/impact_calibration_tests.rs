use super::super::types::{ContractExchange, ContractWhaleActiveFlowDirection};
use super::*;

pub(crate) fn signal(id: &str, ts: i64, bearish: bool) -> ContractWhaleSignal {
    let mut signal: ContractWhaleSignal = serde_json::from_value(serde_json::json!({
        "id":id, "ts":ts, "symbol":"BTC", "windowSec":15,
        "signalType":"aggressive_sell", "direction":if bearish { "sell" } else { "buy" },
        "severity":"high", "score":80, "totalVolumeBtc":100,
        "netVolumeBtc":if bearish { -80 } else { 80 }, "totalNotionalUsd":8000000,
        "dominance":0.8, "mainExchange":"binance", "exchanges":[], "dataQuality":90,
        "discordEligible":false, "discordSent":false, "discordReason":"", "finalResult":"",
        "readOnly":true, "analysisOnly":true, "executionEnabled":false
    }))
    .unwrap();
    signal.classification_v2.flow_direction = if bearish {
        ContractWhaleActiveFlowDirection::SellDominant
    } else {
        ContractWhaleActiveFlowDirection::BuyDominant
    };
    signal.price_move_pct = Some(if bearish { -0.2 } else { 0.2 });
    signal.oi_change_pct = Some(0.3);
    signal
}

pub(crate) fn reference(ts: i64, source: &str, price: f64) -> ContractReferencePriceSnapshot {
    ContractReferencePriceSnapshot {
        ts_bucket: ts.div_euclid(60_000) * 60_000,
        exchange: ContractExchange::Binance,
        symbol: "BTC".into(),
        price_source: source.into(),
        price,
        premium_bps: None,
        event_time_ms: ts,
        received_at_ms: ts,
    }
}

pub(crate) fn outcomes(
    signal: &ContractWhaleSignal,
    refs: &[ContractReferencePriceSnapshot],
    now: i64,
) -> Vec<ContractWhaleHorizonOutcome> {
    evaluate_horizon_outcomes(
        signal,
        ContractWhaleOutcomeInputs {
            flow_buckets: &[],
            reference_prices: refs,
            oi_snapshots: &[],
            funding_snapshots: &[],
            liquidation_buckets: &[],
        },
        now,
    )
}

pub(crate) fn prior(id: &str, ts: i64, bearish: bool) -> ContractWhaleHorizonOutcome {
    let signal = signal(id, ts, bearish);
    let refs = (0..=15)
        .map(|minute| {
            reference(
                ts + minute * 60_000,
                "index",
                100.0
                    + if bearish {
                        -(minute as f64) / 15.0
                    } else {
                        minute as f64 / 15.0
                    },
            )
        })
        .collect::<Vec<_>>();
    outcomes(&signal, &refs, ts + 900_000).remove(0)
}

#[test]
fn calibration_bullish_control_and_exact_bearish_signed_outcome() {
    for bearish in [false, true] {
        let signal = signal("signed", 60_000, bearish);
        let entry = 77329.07249373439;
        let end = if bearish {
            77190.32824074072
        } else {
            entry + (entry - 77190.32824074072)
        };
        let values = outcomes(
            &signal,
            &[
                reference(60_000, "index", entry),
                reference(960_000, "index", end),
            ],
            960_000,
        );
        assert!((values[0].signed_markout_bps.unwrap() - 17.942055752).abs() < 1e-8);
        assert_eq!(values[0].follow_through, Some(true));
    }
}

#[test]
fn calibration_future_close_is_not_available_at_bucket_open() {
    let signal = signal("reference", 90_000, false);
    let refs = [reference(119_999, "index", 120.0)];
    let path = preferred_reference_path(&signal, &refs, "index", &[]);
    assert!(reference_price_at_or_before(&path, 90_000, 120_000).is_none());
    assert!(reference_for_forecast(&signal, &refs).is_none());
    assert_eq!(prior_structure_levels(&refs, 90_000), (None, None));
    let health = forecast_data_stream_health(&signal, &refs);
    let reference_health = health
        .iter()
        .find(|row| row.stream == "binance_mark_index")
        .unwrap();
    assert_eq!(reference_health.status, "unavailable");
    assert_eq!(reference_health.last_event_ts, None);
}

#[test]
fn calibration_forecast_excludes_reference_received_after_event_or_with_invalid_clock() {
    let signal = signal("reference-asof", 90_000, false);
    let valid = reference(70_000, "index", 100.0);
    let mut late = reference(80_000, "index", 120.0);
    late.received_at_ms = 90_001;
    let mut invalid = reference(85_000, "mark", 130.0);
    invalid.received_at_ms = 0;
    let mut backwards = reference(86_000, "mark", 140.0);
    backwards.received_at_ms = 85_999;
    let refs = [valid, late, invalid, backwards];
    assert_eq!(reference_for_forecast(&signal, &refs), Some((100.0, "index".into())));
    assert_eq!(prior_structure_levels(&refs, signal.ts), (Some(100.0), Some(100.0)));
    let health = forecast_data_stream_health(&signal, &refs);
    let reference_health = health.iter().find(|row| row.stream == "binance_mark_index").unwrap();
    assert_eq!(reference_health.last_event_ts, Some(70_000));
}

#[test]
fn calibration_forecast_does_not_use_unwitnessed_event_vwap_as_reference() {
    let mut signal = signal("unwitnessed-vwap", 90_000, false);
    signal.order_price_usd = Some(75_000.0);
    assert_eq!(reference_for_forecast(&signal, &[]), None);
    let forecast = build_forecast(&signal, &[], &[], signal.ts);
    assert!(!forecast.reference_price_available);
    assert_eq!(forecast.trade_plan.reference_price, None);
    assert_eq!(forecast.trade_plan.event_vwap, None);
    assert_eq!(forecast.trade_plan.event_high, None);
    assert_eq!(forecast.trade_plan.event_low, None);
    assert_eq!(forecast.trade_plan.confirmation_price, None);
    assert_eq!(forecast.trade_plan.invalidation_price, None);
}

#[test]
fn calibration_entry_never_uses_future_nearest_price() {
    let signal = signal("reference", 90_000, false);
    let refs = [
        reference(120_000, "index", 120.0),
        reference(990_000, "index", 125.0),
    ];
    assert!(reference_for_forecast(&signal, &refs).is_none());
    assert!(outcomes(&signal, &refs, 990_000)[0].entry_price.is_none());
}

#[test]
fn calibration_preferred_reference_beats_newer_vwap() {
    let signal = signal("reference", 90_000, false);
    for source in ["index", "mark"] {
        let refs = [reference(60_000, source, 100.0)];
        let path = preferred_reference_path(&signal, &refs, source, &[(89_000, 110.0)]);
        assert_eq!(
            reference_price_at_or_before(&path, 90_000, 120_000),
            Some((100.0, source.into()))
        );
        assert_eq!(
            reference_price_at_or_before(&path, 200_001, 120_000),
            Some((110.0, "perp_vwap".into()))
        );
    }
}

#[test]
fn calibration_coverage_counts_unique_minutes_and_excludes_future_endpoint() {
    let signal = signal("coverage", 60_000, false);
    let mut refs = (0..16)
        .map(|second| reference(60_000 + second * 1_000, "index", 100.0))
        .collect::<Vec<_>>();
    refs.push(reference(960_000, "index", 101.0));
    let first = outcomes(&signal, &refs, 960_000).remove(0);
    assert!(
        (first.price_coverage - 2.0 / 15.0).abs() < 1e-9,
        "{}",
        first.price_coverage
    );
    assert!(first.price_data_degraded);
    refs.pop();
    refs.push(reference(960_001, "index", 110.0));
    assert!(outcomes(&signal, &refs, 960_000)[0].end_price.is_none());
}

#[test]
fn calibration_base_forecast_deduplicates_and_rejects_bad_history() {
    let signal = signal("current", 2_000_000, false);
    let valid = prior("prior", 60_000, false);
    let once = build_forecast(&signal, &[valid.clone()], &[], signal.ts);
    let twice = build_forecast(&signal, &[valid.clone(), valid.clone()], &[], signal.ts);
    assert_eq!(
        serde_json::to_value(once).unwrap(),
        serde_json::to_value(twice).unwrap()
    );
    let mut invalid = valid;
    invalid.state = "closed".into();
    assert_eq!(
        build_forecast(&signal, &[invalid], &[], signal.ts).horizons[0].sample_count,
        0
    );
}

#[test]
fn calibration_forecast_provenance_is_observed_not_validated() {
    let current = signal("provenance-current", 2_000_000, true);
    let observed = build_forecast(
        &current,
        &[prior("provenance-prior", 60_000, true)],
        &[],
        current.ts,
    );
    assert_eq!(observed.prediction_source, "historical_observed");
    assert!(!observed.production_ready);
    let model = super::super::impact_v4_2::build_hybrid_forecast(&current, &[], &[], current.ts);
    assert_eq!(model.prediction_source, "model_estimate");
    assert_eq!(
        serde_json::to_value(&model).unwrap()["probabilitySemantics"],
        "uncalibrated_observational_estimate"
    );
    assert!(!model.production_ready);
}

#[test]
fn calibration_legacy_persisted_forecast_is_relabelled_on_read() {
    use crate::storage::{contract_whale_repo::ContractWhaleRepo, SqliteStore};
    let path = std::env::temp_dir().join(format!("cwm-provenance-{}.sqlite", uuid::Uuid::new_v4()));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    let current = signal("legacy-provenance", 2_000_000, true);
    let legacy = build_forecast(&current, &[prior("prior", 60_000, true)], &[], current.ts);
    store
        .upsert_contract_whale_impact_forecasts(&[legacy.clone()])
        .unwrap();
    store.with_write_connection(|conn| {
        conn.execute(
            "UPDATE contract_whale_impact_forecasts SET payload_json = json_remove(json_set(payload_json, '$.predictionSource', 'historical_validated'), '$.probabilitySemantics') WHERE event_id = ?1 AND forecast_version = ?2",
            [&legacy.event_id, &legacy.forecast_version],
        )?;
        Ok(())
    }).unwrap();
    let raw: String = store.with_connection(|conn| {
        conn.query_row("SELECT payload_json FROM contract_whale_impact_forecasts WHERE event_id = ?1 AND forecast_version = ?2", [&legacy.event_id, &legacy.forecast_version], |row| row.get(0)).map_err(Into::into)
    }).unwrap();
    let raw: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(raw["predictionSource"], "historical_validated");
    assert!(raw.get("probabilitySemantics").is_none());
    drop(store);
    let reopened = SqliteStore::open(path.to_str().unwrap()).unwrap();
    reopened.migrate().unwrap();
    let loaded = reopened
        .load_contract_whale_impact_forecasts(&[&legacy.event_id], &legacy.forecast_version)
        .unwrap();
    let displayed = loaded.get(&legacy.event_id).unwrap();
    assert_eq!(displayed.prediction_source, "historical_observed");
    assert_eq!(
        serde_json::to_value(displayed).unwrap()["probabilitySemantics"],
        "uncalibrated_observational_estimate"
    );
    drop(reopened);
    let _ = std::fs::remove_file(path);
}

#[test]
fn calibration_flow_bucket_is_only_known_after_its_second_closes() {
    let signal = signal("flow", 90_000, false);
    let bucket = ContractFlowBucket {
        ts_bucket: 90_000,
        exchange: "binance".into(),
        symbol: "BTC".into(),
        buy_volume_btc: 1.0,
        vwap: Some(100.0),
        ..Default::default()
    };
    assert!(weighted_prices(&signal, &[bucket.clone()], 90_000).is_empty());
    assert_eq!(
        weighted_prices(&signal, &[bucket], 91_000),
        vec![(90_999, 100.0)]
    );
}

#[test]
fn calibration_semantic_versions_do_not_reuse_corrupt_rows() {
    assert_ne!(CONTRACT_WHALE_IMPACT_FORECAST_VERSION, "cwm_impact_v4_1");
    assert_ne!(
        super::super::impact_v4_2::CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
        "cwm_impact_v4_2_hybrid"
    );
    assert_ne!(
        super::super::impact_v4_2_gate::GATE_VERSION,
        "cwm_v4_2_auto_gate_v1"
    );
    assert_ne!(
        super::super::impact_v4_2_gate::GATE_VERSION,
        "cwm_v4_2_auto_gate_v2"
    );
}

#[test]
fn calibration_secondary_evidence_never_uses_future_observations() {
    let oi = [ContractOiSnapshot {
        ts: 90_001,
        exchange: ContractExchange::Binance,
        symbol: "BTC".into(),
        oi_btc: 100.0,
        oi_notional_usd: None,
        ct_val_available: true,
        evidence_degraded_reason: None,
    }];
    assert!(nearest_oi(&oi, "BTC", 90_000, 120_000).is_none());
    let funding = [ContractFundingSnapshot {
        ts: 90_001,
        exchange: ContractExchange::Binance,
        symbol: "BTC".into(),
        funding_rate: 0.0001,
    }];
    assert!(funding_change(&funding, "BTC", 90_000, 990_000).is_none());
    let liquidation = [ContractLiquidationBucket {
        ts_bucket: 990_000,
        exchange: "binance".into(),
        symbol: "BTC".into(),
        long_liq_btc: 5.0,
        ..Default::default()
    }];
    assert_eq!(
        liquidation_sum(&liquidation, "BTC", 90_000, 990_000),
        (None, None)
    );
}

#[test]
fn calibration_dense_flow_cannot_inflate_minute_coverage() {
    let signal = signal("dense", 60_000, false);
    let buckets = (0..16)
        .map(|second| ContractFlowBucket {
            ts_bucket: 60_000 + second * 1_000,
            exchange: "binance".into(),
            symbol: "BTC".into(),
            buy_volume_btc: 1.0,
            vwap: Some(500.0),
            ..Default::default()
        })
        .collect::<Vec<_>>();
    let refs = [
        reference(60_000, "index", 100.0),
        reference(960_000, "index", 101.0),
    ];
    let outcome = evaluate_horizon_outcomes(
        &signal,
        ContractWhaleOutcomeInputs {
            flow_buckets: &buckets,
            reference_prices: &refs,
            oi_snapshots: &[],
            funding_snapshots: &[],
            liquidation_buckets: &[],
        },
        960_000,
    )
    .remove(0);
    // The entry is not a future path slot, and the valid index suppresses VWAP.
    assert!((outcome.price_coverage - 1.0 / 15.0).abs() < 1e-9);
    assert!(outcome.mfe_bps.unwrap() < 101.0);
}

#[test]
fn calibration_outcome_computed_after_forecast_cutoff_is_not_a_prior() {
    let current=signal("asof-current",2_000_000,false);
    let mut prior=prior("asof-prior",60_000,false);
    prior.evaluated_at=current.ts;
    let on_time=build_forecast(&current,&[prior.clone()],&[],current.ts);
    assert_eq!(on_time.horizons[0].sample_count,1);
    prior.evaluated_at=current.ts+1;
    let future=build_forecast(&current,&[prior.clone()],&[],current.ts);
    assert_eq!(future.horizons[0].sample_count,0);
    let hybrid=super::super::impact_v4_2::build_hybrid_forecast(&current,&[prior],&[],current.ts);
    assert_eq!(hybrid.horizons[0].sample_count,0);
}
