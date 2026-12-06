//! Synthetic SQLite inputs exercise the existing reader and serialized contract.
use super::*;
use crate::contract_whale_monitor::trader_context::confluence::build_confluence;
use serde_json::json;
use std::time::{Duration, Instant};

const START: i64 = 100_000;
const END: i64 = 160_000;
const CUTOFF: i64 = 200_000;

fn database() -> Connection {
    let c = Connection::open_in_memory().unwrap();
    c.execute_batch(
        "CREATE TABLE contract_oi_snapshots (
            ts INTEGER NOT NULL, exchange TEXT NOT NULL, symbol TEXT NOT NULL,
            oi_btc REAL NOT NULL, ct_val_available INTEGER NOT NULL,
            created_at INTEGER NOT NULL, PRIMARY KEY(ts, exchange, symbol));
         CREATE TABLE contract_funding_snapshots (
            ts INTEGER NOT NULL, exchange TEXT NOT NULL, symbol TEXT NOT NULL,
            funding_rate REAL NOT NULL, created_at INTEGER NOT NULL);
         CREATE TABLE contract_liquidation_1s (
            ts_bucket INTEGER NOT NULL, symbol TEXT NOT NULL,
            long_liq_btc REAL NOT NULL, short_liq_btc REAL NOT NULL,
            created_at INTEGER NOT NULL);",
    )
    .unwrap();
    c
}

fn flow(venue: &str) -> WindowFlow {
    WindowFlow {
        source: format!("{venue}_perp_execution"),
        venue: venue.into(),
        market: "perp".into(),
        start_ms: START,
        end_ms: END,
        known_at_ms: END + 1,
        buy_btc: 20.0,
        sell_btc: 5.0,
        buy_usd: 2_000_000.0,
        sell_usd: 500_000.0,
        coverage: 1.0,
    }
}

fn input(cutoff: i64) -> ContextInputs {
    let mut i = ContextInputs::observation(cutoff, "synthetic-oi-window", END - 1).unwrap();
    i.flow = Some(flow("binance"));
    i.venues = vec![flow("binance")];
    i
}

fn insert(c: &Connection, venue: &str, at: i64, known: i64, quantity: f64, converted: bool) {
    c.execute(
        "INSERT INTO contract_oi_snapshots
         (ts,exchange,symbol,oi_btc,ct_val_available,created_at) VALUES(?1,?2,'BTC',?3,?4,?5)",
        params![at, venue, quantity, converted, known],
    )
    .unwrap();
}

fn attach(c: &Connection, i: &mut ContextInputs) {
    attach_background(c, i, Instant::now() + Duration::from_secs(5)).unwrap();
}

#[test]
fn oi_window_observation_preserves_sqlite_endpoint_provenance() {
    let c = database();
    insert(&c, "binance", START - 5_000, START - 4_000, 100.25, true);
    insert(&c, "binance", START + 25_000, START + 26_000, 110.0, true);
    insert(&c, "binance", END - 5_000, END + 10_000, 125.5, true);
    let mut i = input(CUTOFF);
    attach(&c, &mut i);
    let value = serde_json::to_value(build_confluence(&i)).unwrap();
    assert_eq!(
        value.get("oiDetails"),
        Some(&json!([{
            "venue": "binance", "market": "perp",
            "windowStartAtMs": START, "windowEndAtMs": END,
            "startSourceAtMs": START - 5_000, "endSourceAtMs": END - 5_000,
            "startKnownAtMs": START - 4_000, "endKnownAtMs": END + 10_000,
            "startQuantityBtc": 100.25, "endQuantityBtc": 125.5,
            "delta": {
                "status": "available", "value": 25.25, "unit": "BTC",
                "source": "binance_same_contract_oi_quantity_change",
                "sourceAtMs": END - 5_000, "receivedAtMs": END + 10_000,
                "reasonCodes": []
            }
        }]))
    );
    assert_eq!(value["oiSources"].as_array().unwrap().len(), 1);
    assert_eq!(value["oiSources"][0]["value"], 25.25);
}

fn insert_valid_window(c: &Connection, venue: &str, end_quantity: f64) {
    insert(c, venue, START - 5_000, START - 4_000, 100.25, true);
    insert(c, venue, START + 25_000, START + 26_000, 110.0, true);
    insert(c, venue, END - 5_000, END + 10_000, end_quantity, true);
}

#[test]
fn oi_window_old_cutoff_does_not_backfill_later_known_endpoints() {
    let c = database();
    insert_valid_window(&c, "binance", 125.5);
    let mut old = input(END + 5_000);
    attach(&c, &mut old);
    let historical = serde_json::to_value(build_confluence(&old)).unwrap();
    assert_eq!(historical["oiDetails"], json!([]));
    assert!(old.oi.is_empty());

    let mut current = input(CUTOFF);
    attach(&c, &mut current);
    assert_eq!(
        serde_json::to_value(build_confluence(&current)).unwrap()["oiDetails"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // Re-reading the original cutoff still excludes the later-known row.
    let mut old_again = input(END + 5_000);
    attach(&c, &mut old_again);
    assert!(old_again.oi.is_empty());
    assert_eq!(
        serde_json::to_value(build_confluence(&old_again)).unwrap()["oiDetails"],
        historical["oiDetails"]
    );
}

#[test]
fn oi_window_stale_or_unconverted_sqlite_endpoints_remain_missing() {
    for (start, middle, end, converted) in [
        (START - 30_001, START + 30_000, END, true),
        (START, START + 15_000, END - 30_001, true),
        (START, START + 30_000, END, false),
        (START, START + 45_001, END, true),
    ] {
        let c = database();
        insert(&c, "binance", start, start + 1, 100.0, true);
        insert(&c, "binance", middle, middle + 1, 110.0, converted);
        insert(&c, "binance", end, end + 1, 120.0, true);
        let mut i = input(CUTOFF);
        attach(&c, &mut i);
        assert!(i.oi.is_empty(), "invalid fixture start={start} end={end}");
        assert_eq!(
            serde_json::to_value(build_confluence(&i)).unwrap()["oiDetails"],
            json!([])
        );
    }
}

#[test]
fn oi_window_requires_matching_flow_window_and_venue_without_changing_legacy_oi() {
    let c = database();
    insert_valid_window(&c, "okx", 125.5);
    let mut i = input(CUTOFF);
    attach(&c, &mut i);
    let absent_venue = serde_json::to_value(build_confluence(&i)).unwrap();
    assert_eq!(absent_venue["oiDetails"], json!([]));
    assert_eq!(absent_venue["oiSources"][0]["value"], 25.25);
    assert_eq!(absent_venue["oi"]["value"], 25.25);

    i.venues.push(flow("okx"));
    let matched = serde_json::to_value(build_confluence(&i)).unwrap();
    assert_eq!(matched["oiDetails"].as_array().unwrap().len(), 1);
    i.flow.as_mut().unwrap().start_ms += 1_000;
    for f in &mut i.venues {
        f.start_ms += 1_000;
    }
    let mismatched = serde_json::to_value(build_confluence(&i)).unwrap();
    assert_eq!(mismatched["oiDetails"], json!([]));
    assert_eq!(mismatched["oiSources"], matched["oiSources"]);
    assert_eq!(mismatched["oi"], matched["oi"]);
}

#[test]
fn oi_window_opposing_sources_keep_separate_original_quantities() {
    let c = database();
    insert_valid_window(&c, "binance", 125.5);
    insert_valid_window(&c, "okx", 90.25);
    let mut i = input(CUTOFF);
    i.venues.push(flow("okx"));
    attach(&c, &mut i);
    let value = serde_json::to_value(build_confluence(&i)).unwrap();
    let details = value["oiDetails"].as_array().unwrap();
    assert_eq!(details.len(), 2);
    assert_eq!(details[0]["venue"], "binance");
    assert_eq!(details[0]["delta"]["value"], 25.25);
    assert_eq!(details[1]["venue"], "okx");
    assert_eq!(details[1]["startQuantityBtc"], 100.25);
    assert_eq!(details[1]["endQuantityBtc"], 90.25);
    assert_eq!(details[1]["delta"]["value"], -10.0);
    assert_eq!(value["oi"]["value"], serde_json::Value::Null);
    assert_eq!(value["oiSources"].as_array().unwrap().len(), 2);
}

#[test]
fn oi_window_legacy_confluence_deserializes_with_empty_details() {
    let mut value = serde_json::to_value(build_confluence(&input(CUTOFF))).unwrap();
    value.as_object_mut().unwrap().remove("oiDetails");
    let restored: ConfluenceContext = serde_json::from_value(value).unwrap();
    assert_eq!(
        serde_json::to_value(restored).unwrap()["oiDetails"],
        json!([])
    );
}

#[test]
fn oi_window_publication_rejects_corrupt_provenance_without_rewriting_legacy_metrics() {
    let c = database();
    insert_valid_window(&c, "binance", 125.5);
    let mut original = input(CUTOFF);
    attach(&c, &mut original);
    let legacy = serde_json::to_value(build_confluence(&original)).unwrap();
    type Corruption = (&'static str, fn(&mut OiWindowObservation));
    let corruptions: &[Corruption] = &[
        ("venue", |o| o.venue = "unsupported".into()),
        ("market", |o| o.market = "spot".into()),
        ("window start", |o| o.window_start_at_ms += 1),
        ("window end", |o| o.window_end_at_ms -= 1),
        ("zero source", |o| o.start_source_at_ms = 0),
        ("negative source", |o| o.end_source_at_ms = i64::MIN),
        ("start after window", |o| o.start_source_at_ms = START + 1),
        ("start stale", |o| o.start_source_at_ms = START - 30_001),
        ("end after window", |o| o.end_source_at_ms = END + 1),
        ("end stale", |o| o.end_source_at_ms = END - 30_001),
        ("equal endpoints", |o| {
            o.end_source_at_ms = o.start_source_at_ms
        }),
        ("start knowledge predates source", |o| {
            o.start_known_at_ms = o.start_source_at_ms - 1
        }),
        ("end knowledge predates source", |o| {
            o.end_known_at_ms = o.end_source_at_ms - 1
        }),
        ("start knowledge beyond cutoff", |o| {
            o.start_known_at_ms = CUTOFF + 1
        }),
        ("end knowledge beyond cutoff", |o| {
            o.end_known_at_ms = CUTOFF + 1
        }),
        ("negative start quantity", |o| o.start_quantity_btc = -1.0),
        ("negative end quantity", |o| o.end_quantity_btc = -1.0),
        ("non-finite start quantity", |o| {
            o.start_quantity_btc = f64::NAN
        }),
        ("non-finite end quantity", |o| {
            o.end_quantity_btc = f64::INFINITY
        }),
        ("unavailable delta", |o| {
            o.delta.status = EvidenceStatus::Unavailable
        }),
        ("stale delta", |o| o.delta.status = EvidenceStatus::Stale),
        ("missing delta", |o| o.delta.value = None),
        ("non-finite delta", |o| o.delta.value = Some(f64::NAN)),
        ("wrong delta", |o| o.delta.value = Some(25.0)),
        ("wrong unit", |o| o.delta.unit = "USD".into()),
        ("wrong source identity", |o| {
            o.delta.source = "okx_same_contract_oi_quantity_change".into()
        }),
        ("wrong source clock", |o| {
            o.delta.source_at_ms = Some(END - 4_999)
        }),
        ("wrong known clock", |o| {
            o.delta.received_at_ms = Some(END + 10_001)
        }),
        ("not original metric", |o| {
            o.delta.reason_codes.push("altered".into())
        }),
    ];
    for (name, corrupt) in corruptions {
        let mut i = original.clone();
        corrupt(&mut i.oi_windows[0]);
        let value = serde_json::to_value(build_confluence(&i)).unwrap();
        assert_eq!(value["oiDetails"], json!([]), "accepted {name}");
        assert_eq!(value["oiSources"], legacy["oiSources"], "changed {name}");
        assert_eq!(value["oi"], legacy["oi"], "changed {name}");
    }
}

#[test]
fn oi_window_cannot_publish_without_its_original_qualified_metric() {
    let c = database();
    insert_valid_window(&c, "binance", 125.5);
    let mut i = input(CUTOFF);
    attach(&c, &mut i);
    assert_eq!(build_confluence(&i).oi_details.len(), 1);
    i.oi.clear();
    assert!(build_confluence(&i).oi_details.is_empty());
}

#[test]
fn oi_window_exact_existing_age_tolerance_remains_accepted() {
    let c = database();
    insert(&c, "binance", START - 30_000, START - 29_999, 100.0, true);
    insert(&c, "binance", START + 10_000, START + 10_001, 110.0, true);
    insert(&c, "binance", END - 30_000, END - 29_999, 120.0, true);
    let mut i = input(CUTOFF);
    attach(&c, &mut i);
    let details = build_confluence(&i).oi_details;
    assert_eq!(details.len(), 1);
    assert_eq!(details[0].start_source_at_ms, START - 30_000);
    assert_eq!(details[0].end_source_at_ms, END - 30_000);
    assert_eq!(details[0].delta.value, Some(20.0));
}

#[test]
fn oi_window_details_are_bounded_and_absence_preserves_valid_inputs() {
    let c = database();
    let mut i = input(CUTOFF);
    assert!(i.validate().is_ok());
    assert!(build_confluence(&i).oi_details.is_empty());
    insert_valid_window(&c, "binance", 125.5);
    attach(&c, &mut i);
    let observation = i.oi_windows[0].clone();
    i.oi_windows = vec![observation.clone(); 12];
    assert!(i.validate().is_ok());
    assert_eq!(build_confluence(&i).oi_details.len(), 12);
    i.oi_windows.push(observation);
    assert_eq!(i.validate(), Err(ContextBuildError::ObservationLimit));
    assert!(build_confluence(&i).oi_details.is_empty());
}
