// Synthetic public-market fixtures only; never contacts a network or delivery service.
#[path = "../src/btc_orderbook_wall/engine.rs"]
mod engine;
#[path = "../src/btc_orderbook_wall/model.rs"]
mod model;

use engine::Engine;
use serde_json::{json, Value};

const NOW: i64 = 1_789_730_000_000;

#[test]
fn diff_batches_may_exceed_snapshot_depth_without_losing_the_wall() {
    let mut f = Feed::new();
    let mut asks: Vec<Value> = (0..1500)
        .map(|i| json!([(100200 + i).to_string(), "1"]))
        .collect();
    asks.push(json!(["101800", "1250"]));
    let events = f.update(json!([]), json!(asks));
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].price, 101800.0);
    assert_eq!(events[0].quantity_btc, 1250.0);
    assert_eq!(f.engine.status(f.at).status, "live");
}

#[test]
fn diff_and_snapshot_level_limits_remain_bounded_separately() {
    let mut f = Feed::new();
    let asks: Vec<Value> = (0..16385)
        .map(|i| json!([(100200 + i).to_string(), "1"]))
        .collect();
    assert!(f.engine.apply_update(&frame(101, NOW + 1000, json!([]), json!(asks)), NOW + 1000, true).is_err());
    let mut large_snapshot = snapshot();
    large_snapshot["asks"] = json!((0..1001).map(|i| json!([(100200 + i).to_string(), "1"])).collect::<Vec<_>>());
    assert!(Engine::default().install_snapshot(&large_snapshot, NOW).is_err());
}

fn snapshot() -> Value {
    json!({"lastUpdateId":100,"bids":[["99900","10"],["98000","10"]],
        "asks":[["100100","10"],["102000","10"]]})
}

fn frame(u: u64, at: i64, bids: Value, asks: Value) -> Value {
    json!({"s":"BTCUSDT","U":u,"u":u,"pu":u-1,"E":at,"b":bids,"a":asks})
}

struct Feed {
    engine: Engine,
    u: u64,
    at: i64,
}

impl Feed {
    fn new() -> Self {
        Self::with_snapshot(snapshot())
    }
    fn with_snapshot(value: Value) -> Self {
        let mut engine = Engine::default();
        engine.install_snapshot(&value, NOW).unwrap();
        assert!(engine
            .apply_update(&frame(100, NOW, json!([]), json!([])), NOW, true)
            .unwrap()
            .is_empty());
        Self {
            engine,
            u: 100,
            at: NOW,
        }
    }
    fn update(&mut self, bids: Value, asks: Value) -> Vec<model::WallEvent> {
        self.u += 1;
        self.at += 1000;
        self.engine
            .apply_update(&frame(self.u, self.at, bids, asks), self.at, true)
            .unwrap()
    }
    fn seconds(&mut self, seconds: usize) {
        for _ in 0..seconds {
            self.update(json!([]), json!([]));
        }
    }
}

#[test]
fn strict_threshold_and_precise_previous_quantity() {
    let mut f = Feed::new();
    assert!(f.update(json!([["99000", "1000"]]), json!([])).is_empty());
    let e = f.update(json!([["99000", "1000.00000001"]]), json!([]));
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].event_type, "threshold_crossed");
    assert_eq!(e[0].previous_quantity_btc, Some(1000.0));
    assert!((e[0].added_quantity_btc.unwrap() - 0.00000001).abs() < 1e-16);
    assert_eq!(e[0].quality, "known_previous");
}

#[test]
fn single_levels_do_not_aggregate_and_both_sides_work() {
    let mut f = Feed::new();
    assert!(f
        .update(json!([["99000", "600"], ["99001", "600"]]), json!([]))
        .is_empty());
    let e = f.update(json!([["99000", "1010"]]), json!([["101000", "1001"]]));
    assert_eq!(e.len(), 2);
    assert!(e.iter().any(|e| matches!(e.side, model::Side::Bid)));
    assert!(e.iter().any(|e| matches!(e.side, model::Side::Ask)));
}

#[test]
fn exact_band_boundary_and_atomic_post_update_mid() {
    let mut f = Feed::new();
    let e = f.update(
        json!([["98000", "1001"], ["97999.99999999", "1001"]]),
        json!([["102000", "1001"], ["102000.00000001", "1001"]]),
    );
    assert_eq!(e.len(), 2);
    assert!(e.iter().all(|e| (e.distance_pct - 2.0).abs() < 1e-12));
    let mut f = Feed::new();
    let e = f.update(
        json!([["99900", "0"], ["99000", "1001"]]),
        json!([["100100", "0"], ["100000", "10"], ["101490", "1001"]]),
    );
    assert_eq!(e.len(), 2); // new mid 99500; ask 101490 is exactly +2%.
    assert!(e
        .iter()
        .any(|e| e.price == 101490.0 && e.distance_pct == 2.0));
}

#[test]
fn unknown_previous_is_null_and_isolated_prices_do_not_expand_coverage() {
    let mut s = snapshot();
    s["bids"] = json!([["99900", "10"], ["99500", "10"]]);
    s["asks"] = json!([["100100", "10"], ["100500", "10"]]);
    let mut f = Feed::with_snapshot(s);
    let e = f.update(json!([["98500", "1001"]]), json!([["101500", "1001"]]));
    assert_eq!(e.len(), 2);
    assert!(e.iter().all(|e| e.event_type == "first_observed"
        && e.previous_quantity_btc.is_none()
        && e.added_quantity_btc.is_none()));
    let status = f.engine.status(f.at);
    assert!(!status.full_band_covered);
    assert_eq!(status.bid_coverage_pct, Some(0.5));
    assert_eq!(status.ask_coverage_pct, Some(0.5));
}

#[test]
fn snapshot_and_bootstrap_are_silent_without_followups() {
    let mut s = snapshot();
    s["bids"]
        .as_array_mut()
        .unwrap()
        .push(json!(["99000", "1200"]));
    let mut f = Feed::with_snapshot(s);
    f.seconds(61);
    assert!(f.update(json!([["99000", "3000"]]), json!([])).is_empty());
    assert!(f.update(json!([["99000", "100"]]), json!([])).is_empty());
    assert!(f.update(json!([["99000", "0"]]), json!([])).is_empty());
    let mut e = Engine::default();
    e.install_snapshot(&snapshot(), NOW).unwrap();
    assert_eq!(e.status(NOW).status, "syncing");
    assert!(e
        .apply_update(
            &frame(100, NOW, json!([["99000", "1001"]]), json!([])),
            NOW,
            true
        )
        .unwrap()
        .is_empty());
}

#[test]
fn suppressed_frames_establish_silent_baseline() {
    let mut f = Feed::new();
    f.u += 1;
    f.at += 1000;
    assert!(f
        .engine
        .apply_update(
            &frame(f.u, f.at, json!([["99000", "1001"]]), json!([])),
            f.at,
            false
        )
        .unwrap()
        .is_empty());
    f.seconds(61);
    assert!(f.update(json!([["99000", "3000"]]), json!([])).is_empty());
}

#[test]
fn growth_uses_queued_baseline_and_cooldown() {
    let mut f = Feed::new();
    let first = f.update(json!([["99000", "1200"]]), json!([])).remove(0);
    assert!(f.update(json!([["99000", "1800"]]), json!([])).is_empty());
    f.seconds(58);
    let e = f.update(json!([["99000", "1800"]]), json!([]));
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].event_type, "increased");
    assert_eq!(e[0].wall_id, first.wall_id);
    assert_eq!(e[0].previous_quantity_btc, Some(1200.0));
    assert_eq!(e[0].added_quantity_btc, Some(600.0));
    f.seconds(59);
    assert!(f.update(json!([["99000", "2600"]]), json!([])).is_empty());
    let e = f.update(json!([["99000", "2700"]]), json!([]));
    assert_eq!(e[0].previous_quantity_btc, Some(1800.0));
    assert_ne!(e[0].event_id, first.event_id);
}

#[test]
fn reduction_once_and_disappearance_overrides_reduction() {
    let mut f = Feed::new();
    f.update(json!([["99000", "1500"]]), json!([]));
    assert!(f.update(json!([["99000", "301"]]), json!([])).is_empty());
    let e = f.update(json!([["99000", "300"]]), json!([]));
    assert_eq!(e[0].event_type, "reduced");
    assert!(f.update(json!([["99000", "200"]]), json!([])).is_empty());
    let e = f.update(json!([["99000", "0"]]), json!([]));
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].event_type, "disappeared");
    assert!(f.update(json!([["99000", "0"]]), json!([])).is_empty());
    let mut f = Feed::new();
    f.update(json!([["99000", "1500"]]), json!([]));
    let e = f.update(json!([["99000", "0"]]), json!([]));
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].event_type, "disappeared");
}

#[test]
fn rearm_requires_thirty_continuous_seconds_below_eight_hundred() {
    let mut f = Feed::new();
    let id = f.update(json!([["99000", "1200"]]), json!([]))[0]
        .wall_id
        .clone();
    f.update(json!([["99000", "800"]]), json!([]));
    f.seconds(28);
    assert!(f.update(json!([["99000", "1200"]]), json!([])).is_empty());
    f.update(json!([["99000", "0"]]), json!([]));
    f.seconds(30);
    let e = f.update(json!([["99000", "1200"]]), json!([]));
    assert_eq!(e.len(), 1);
    assert_ne!(e[0].wall_id, id);
}

#[test]
fn price_only_range_entry_and_exit_never_emit_new_or_removal() {
    let mut s = snapshot();
    s["bids"]
        .as_array_mut()
        .unwrap()
        .push(json!(["96000", "10"]));
    let mut f = Feed::with_snapshot(s);
    assert!(f.update(json!([["97000", "1200"]]), json!([])).is_empty());
    assert!(f
        .update(
            json!([["99900", "0"], ["98000", "0"], ["97700", "10"]]),
            json!([])
        )
        .is_empty());
    assert_eq!(f.engine.views(f.at)[0].status, "active");
    assert!(f
        .update(json!([]), json!([["100100", "0"], ["101000", "10"]]))
        .is_empty());
    assert_eq!(f.engine.views(f.at)[0].status, "out_of_range");
}

#[test]
fn duplicate_update_does_not_refresh_freshness_or_increment_count() {
    let mut f = Feed::new();
    f.update(json!([]), json!([]));
    let before = f.engine.status(f.at);
    assert!(f
        .engine
        .apply_update(
            &frame(f.u, f.at + 1000, json!([]), json!([])),
            f.at + 1000,
            true
        )
        .unwrap()
        .is_empty());
    assert_eq!(f.engine.status(f.at + 1000).as_of_ms, before.as_of_ms);
    assert_eq!(
        f.engine.status(f.at + 1000).update_count,
        before.update_count
    );
    assert_eq!(f.engine.status(f.at + 3001).status, "stale");
}

#[test]
fn gaps_crossed_books_wrong_symbols_and_malformed_frames_fail_closed() {
    let invalid = vec![
        json!({"pu":0}),
        json!({"s":"ETHUSDT"}),
        json!({"U":200}),
        json!({"b":[["101000","10"]]}),
        json!({"b":[["99000","-1"]]}),
        json!({"b":[["99000","NaN"]]}),
        json!({"b":[["99000","1e3"]]}),
        json!({"b":[["99000","0.000000001"]]}),
        json!({"b":[["99000","99999999999999999999"]]}),
        json!({"b":[["0","1"]]}),
        json!({"b":[["99000",1001]]}),
        json!({"b":[["99000","0"],["99000","1500"]]}),
    ];
    for replacement in invalid {
        let mut f = Feed::new();
        f.update(json!([["99000", "1200"]]), json!([]));
        let mut value = frame(f.u + 1, f.at + 1000, json!([["99000", "0"]]), json!([]));
        for (key, v) in replacement.as_object().unwrap() {
            value[key] = v.clone();
        }
        let error = f
            .engine
            .apply_update(&value, f.at + 1000, true)
            .unwrap_err()
            .to_string();
        assert!(error.starts_with("btc_wall_"), "{error}");
        assert_ne!(f.engine.status(f.at + 1000).status, "live");
        let view = f.engine.views(f.at + 1000);
        assert_eq!(view[0].status, "unknown");
        assert_eq!(view[0].quantity_btc, 1200.0);
    }
}

#[test]
fn stale_receipt_source_and_clock_anomalies_cannot_refresh() {
    for (now, source) in [
        (NOW + 4000, NOW + 4000),
        (NOW + 1000, NOW - 3001),
        (NOW + 1000, NOW + 1001),
        (NOW - 1, NOW - 1),
        (NOW + 1000, NOW - 1),
    ] {
        let mut f = Feed::new();
        let before = f.engine.status(NOW).as_of_ms;
        assert!(f
            .engine
            .apply_update(
                &frame(101, source, json!([["99000", "1200"]]), json!([])),
                now,
                true
            )
            .is_err());
        assert_ne!(f.engine.status(now).status, "live");
        assert_eq!(f.engine.status(now).as_of_ms, before);
    }
}

#[test]
fn snapshot_alignment_accepts_overlap_and_rejects_missing_bridge() {
    let mut e = Engine::default();
    e.install_snapshot(&snapshot(), NOW).unwrap();
    let mut v = frame(102, NOW, json!([]), json!([]));
    v["U"] = json!(99);
    assert!(e.apply_update(&v, NOW, false).unwrap().is_empty());
    assert_eq!(e.status(NOW).status, "live");
    let mut e = Engine::default();
    e.install_snapshot(&snapshot(), NOW).unwrap();
    assert!(e
        .apply_update(&frame(101, NOW, json!([]), json!([])), NOW, true)
        .is_err());
    assert_ne!(e.status(NOW).status, "live");
}

#[test]
fn reconnect_and_restore_preserve_dedupe_but_not_gap_evidence() {
    let mut f = Feed::new();
    let id = f.update(json!([["99000", "1200"]]), json!([]))[0]
        .wall_id
        .clone();
    let checkpoint = f.engine.checkpoint().unwrap();
    assert!(!checkpoint.contains("bids"));
    assert!(!checkpoint.contains("asks"));
    let mut restored = Engine::restore(&checkpoint).unwrap();
    assert_eq!(restored.views(f.at)[0].status, "unknown");
    assert_eq!(restored.views(f.at)[0].quantity_btc, 1200.0);
    let mut s = snapshot();
    s["bids"]
        .as_array_mut()
        .unwrap()
        .push(json!(["99000", "1200"]));
    restored.install_snapshot(&s, f.at).unwrap();
    restored
        .apply_update(&frame(100, f.at, json!([]), json!([])), f.at, false)
        .unwrap();
    let e = restored
        .apply_update(
            &frame(101, f.at + 1000, json!([["99000", "1201"]]), json!([])),
            f.at + 1000,
            true,
        )
        .unwrap();
    assert!(e.is_empty());
    assert_eq!(restored.views(f.at + 1000)[0].wall_id, id);
    restored.reset_sync();
    let mut partial = snapshot();
    partial["bids"] = json!([["99900", "10"], ["99500", "10"]]);
    restored.install_snapshot(&partial, f.at + 2000).unwrap();
    restored
        .apply_update(
            &frame(100, f.at + 2000, json!([]), json!([])),
            f.at + 2000,
            false,
        )
        .unwrap();
    assert!(restored
        .apply_update(
            &frame(101, f.at + 3000, json!([["99000", "0"]]), json!([])),
            f.at + 3000,
            true
        )
        .unwrap()
        .is_empty());
}

#[test]
fn rearm_timer_resets_on_restart_and_gap() {
    let mut f = Feed::new();
    f.update(json!([["99000", "1200"]]), json!([]));
    f.update(json!([["99000", "800"]]), json!([]));
    f.seconds(29);
    let mut e = Engine::restore(&f.engine.checkpoint().unwrap()).unwrap();
    let mut s = snapshot();
    s["bids"]
        .as_array_mut()
        .unwrap()
        .push(json!(["99000", "800"]));
    e.install_snapshot(&s, f.at).unwrap();
    e.apply_update(&frame(100, f.at, json!([]), json!([])), f.at, false)
        .unwrap();
    assert!(e
        .apply_update(
            &frame(101, f.at + 1000, json!([["99000", "1200"]]), json!([])),
            f.at + 1000,
            true
        )
        .unwrap()
        .is_empty());
}

#[test]
fn views_are_bounded_sorted_and_never_active_when_stale() {
    let mut f = Feed::new();
    let rows: Vec<Value> = (0..110)
        .map(|i| json!([(99000 + i).to_string(), "1200"]))
        .collect();
    f.update(json!(rows), json!([]));
    assert_eq!(f.engine.views(f.at).len(), 100);
    assert!(f.engine.views(f.at).iter().all(|v| v.status == "active"));
    assert!(f
        .engine
        .views(f.at + 3001)
        .iter()
        .all(|v| v.status == "unknown"));
    let value = serde_json::to_value(f.engine.status(f.at)).unwrap();
    assert!(value.get("fullBandCovered").is_some());
    let value = serde_json::to_value(&f.engine.views(f.at)[0]).unwrap();
    assert!(value.get("wallId").is_some());
}

#[test]
fn full_coverage_requires_continuous_snapshot_band() {
    let f = Feed::new();
    assert!(f.engine.status(f.at).full_band_covered);
}

#[test]
fn futures_sequence_continuity_uses_pu_not_numeric_adjacency() {
    let mut f = Feed::new();
    let mut value = frame(200, NOW + 1000, json!([["99000", "1200"]]), json!([]));
    value["U"] = json!(190);
    value["pu"] = json!(100);
    assert_eq!(
        f.engine
            .apply_update(&value, NOW + 1000, true)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn stale_previous_source_requires_resync_even_when_next_source_is_fresh() {
    let mut e = Engine::default();
    e.install_snapshot(&snapshot(), NOW).unwrap();
    e.apply_update(&frame(100, NOW - 2500, json!([]), json!([])), NOW, false)
        .unwrap();
    assert_eq!(e.status(NOW).as_of_ms, Some(NOW - 2500));
    assert!(e
        .apply_update(
            &frame(101, NOW + 1000, json!([["99000", "1200"]]), json!([])),
            NOW + 1000,
            true
        )
        .is_err());
    assert_eq!(e.status(NOW + 1000).as_of_ms, Some(NOW - 2500));
}

#[test]
fn duplicate_cannot_hide_clock_reversal_or_stale_receipt() {
    for at in [NOW - 1, NOW + 3001] {
        let mut f = Feed::new();
        assert!(f
            .engine
            .apply_update(&frame(100, at, json!([]), json!([])), at, true)
            .is_err());
        assert_eq!(f.engine.status(at).status, "syncing");
    }
}

#[test]
fn growth_preserves_last_queued_baseline_across_suppressed_updates() {
    let mut f = Feed::new();
    f.update(json!([["99000", "1200"]]), json!([]));
    f.u += 1;
    f.at += 1000;
    f.engine
        .apply_update(
            &frame(f.u, f.at, json!([["99000", "1300"]]), json!([])),
            f.at,
            false,
        )
        .unwrap();
    f.seconds(59);
    let e = f.update(json!([["99000", "1800"]]), json!([]));
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].previous_quantity_btc, Some(1200.0));
}

#[test]
fn snapshot_rebase_never_attributes_unchanged_gap_growth_or_reduction() {
    let mut f = Feed::new();
    f.update(json!([["99000", "1200"]]), json!([]));
    f.seconds(60);
    let mut s = snapshot();
    s["bids"]
        .as_array_mut()
        .unwrap()
        .push(json!(["99000", "3000"]));
    f.engine.install_snapshot(&s, f.at).unwrap();
    f.engine
        .apply_update(&frame(100, f.at, json!([]), json!([])), f.at, false)
        .unwrap();
    assert!(f
        .engine
        .apply_update(
            &frame(101, f.at + 1000, json!([["99000", "3000"]]), json!([])),
            f.at + 1000,
            true
        )
        .unwrap()
        .is_empty());
    s["bids"] = json!([["99900", "10"], ["98000", "10"], ["99000", "100"]]);
    f.engine.install_snapshot(&s, f.at + 2000).unwrap();
    f.engine
        .apply_update(
            &frame(100, f.at + 2000, json!([]), json!([])),
            f.at + 2000,
            false,
        )
        .unwrap();
    assert!(f
        .engine
        .apply_update(
            &frame(101, f.at + 3000, json!([["99000", "100"]]), json!([])),
            f.at + 3000,
            true
        )
        .unwrap()
        .is_empty());
}

#[test]
fn removed_notified_wall_remains_available_for_transient_delivery() {
    let mut f = Feed::new();
    let first = f.update(json!([["99000", "1200"]]), json!([])).remove(0);
    f.update(json!([["99000", "0"]]), json!([]));
    let view = f.engine.views(f.at);
    assert_eq!(view[0].wall_id, first.wall_id);
    assert_eq!(view[0].status, "removed");
    assert_eq!(view[0].quantity_btc, 0.0);
}

#[test]
fn best_price_deletion_may_not_reveal_an_uncovered_isolated_level() {
    let mut s = snapshot();
    s["bids"] = json!([["99900", "10"], ["99500", "10"]]);
    let mut f = Feed::with_snapshot(s);
    f.update(json!([["98000", "10"]]), json!([]));
    let value = frame(
        f.u + 1,
        f.at + 1000,
        json!([["99900", "0"], ["99500", "0"], ["99000", "1200"]]),
        json!([]),
    );
    assert!(f.engine.apply_update(&value, f.at + 1000, true).is_err());
}

#[test]
fn book_pruning_shrinks_coverage_without_emitting_removal() {
    let mut f = Feed::new();
    f.update(json!([["98000", "1200"]]), json!([]));
    for batch in 0..6 {
        let rows: Vec<Value> = (0..800)
            .map(|i| json!([format!("99000.{:08}", batch * 800 + i), "1"]))
            .collect();
        assert!(f.update(json!(rows), json!([])).is_empty());
    }
    let status = f.engine.status(f.at);
    assert!(!status.full_band_covered);
    assert!(status.bid_coverage_pct.unwrap() < 2.0);
    assert_eq!(f.engine.views(f.at)[0].status, "active");
    assert_eq!(f.engine.views(f.at)[0].quantity_btc, 1200.0);
    assert!(f.engine.checkpoint().unwrap().len() < 2000);
}

#[test]
fn cache_saturation_is_bounded_and_existing_notified_identity_is_kept() {
    let mut f = Feed::new();
    let first = f.update(json!([["99000", "1200"]]), json!([])).remove(0);
    for batch in 0..4 {
        let rows: Vec<Value> = (0..800)
            .map(|i| json!([format!("99001.{:08}", batch * 800 + i), "1200"]))
            .collect();
        f.update(json!(rows), json!([]));
    }
    let c: Value = serde_json::from_str(&f.engine.checkpoint().unwrap()).unwrap();
    assert!(c["walls"].as_array().unwrap().len() <= 2048);
    assert!(c["walls"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w["id"] == first.wall_id));
    let restore = Engine::restore(&c.to_string()).unwrap();
    assert!(restore.views(f.at).len() <= 100);
}

#[test]
fn frame_and_snapshot_bounds_reject_without_partial_changes() {
    let rows: Vec<Value> = (0..16385)
        .map(|i| json!([(80000 + i).to_string(), "1"]))
        .collect();
    let mut f = Feed::new();
    assert!(f
        .engine
        .apply_update(
            &frame(101, NOW + 1000, json!(rows), json!([])),
            NOW + 1000,
            true
        )
        .is_err());
    let mut s = snapshot();
    s["bids"] = json!(rows);
    assert!(f.engine.install_snapshot(&s, NOW + 1000).is_err());
    assert_eq!(f.engine.status(NOW + 1000).status, "syncing");
}

#[test]
fn invalid_checkpoint_is_safe_and_continuity_timers_are_not_persisted() {
    let mut f = Feed::new();
    f.update(json!([["99000", "1200"]]), json!([]));
    f.update(json!([["99000", "800"]]), json!([]));
    let c = f.engine.checkpoint().unwrap();
    assert!(!c.contains("lowSince"));
    assert!(!c.contains("armed"));
    assert_eq!(
        Engine::restore("sensitive raw frame")
            .err()
            .unwrap()
            .to_string(),
        "btc_wall_invalid_checkpoint"
    );
    let mut c: Value = serde_json::from_str(&c).unwrap();
    c["walls"][0]["price"] = json!(-1);
    assert!(Engine::restore(&c.to_string()).is_err());
}

#[test]
fn safe_limits_accept_exact_maximum_decimal_and_reject_overflow() {
    let mut f = Feed::new();
    let e = f.update(json!([["99000", "92233720368.54775807"]]), json!([]));
    assert_eq!(e.len(), 1);
    assert!(f
        .engine
        .apply_update(
            &frame(
                f.u + 1,
                f.at + 1000,
                json!([["99000", "92233720368.54775808"]]),
                json!([])
            ),
            f.at + 1000,
            true
        )
        .is_err());
}

#[test]
fn stale_snapshot_and_clock_reversal_are_rejected() {
    let mut f = Feed::new();
    f.update(json!([]), json!([]));
    assert!(f.engine.install_snapshot(&snapshot(), NOW).is_err());
    let mut s = snapshot();
    s["E"] = json!(NOW - 3001);
    assert!(Engine::default().install_snapshot(&s, NOW).is_err());
}

#[test]
fn completed_rearm_survives_intermediate_quantity_until_next_crossing() {
    let mut f = Feed::new();
    let first = f.update(json!([["99000", "1200"]]), json!([])).remove(0);
    f.update(json!([["99000", "800"]]), json!([]));
    f.seconds(30);
    assert!(f.update(json!([["99000", "900"]]), json!([])).is_empty());
    let e = f.update(json!([["99000", "1200"]]), json!([]));
    assert_eq!(e.len(), 1);
    assert_ne!(e[0].wall_id, first.wall_id);
}

#[test]
fn delayed_source_first_seen_never_follows_its_observed_event() {
    let mut f = Feed::new();
    let e = f
        .engine
        .apply_update(
            &frame(101, NOW + 500, json!([["99000", "1200"]]), json!([])),
            NOW + 1000,
            true,
        )
        .unwrap();
    assert_eq!(e.len(), 1);
    assert!(e[0].first_seen_ms <= e[0].observed_at_ms);
    assert_eq!(f.engine.status(NOW + 1000).as_of_ms, Some(NOW + 500));
}

#[test]
fn muted_or_outside_growth_cannot_be_replayed_by_unchanged_quantity() {
    let mut f = Feed::new();
    f.update(json!([["99000", "1200"]]), json!([]));
    f.seconds(60);
    f.u += 1;
    f.at += 1000;
    f.engine
        .apply_update(
            &frame(f.u, f.at, json!([["99000", "3000"]]), json!([])),
            f.at,
            false,
        )
        .unwrap();
    assert!(f.update(json!([["99000", "3000"]]), json!([])).is_empty());
}

#[test]
fn active_views_precede_more_recent_removed_and_unknown_views() {
    let mut f = Feed::new();
    f.update(json!([["99000", "1200"], ["99100", "1200"]]), json!([]));
    f.update(json!([["99100", "0"]]), json!([]));
    let views = f.engine.views(f.at);
    assert_eq!(views[0].status, "active");
    assert_eq!(views[1].status, "removed");
}

#[test]
fn targeted_lookup_finds_active_wall_outside_public_hundred_without_mutation() {
    let mut f = Feed::new();
    let rows: Vec<Value> = (0..110)
        .map(|i| json!([(99000 + i).to_string(), "1200"]))
        .collect();
    let events = f.update(json!(rows), json!([]));
    let target = &events.iter().find(|e| e.price == 99109.0).unwrap().wall_id;
    let public = f.engine.views(f.at);
    assert_eq!(public.len(), 100);
    assert!(public.iter().all(|w| &w.wall_id != target));
    let checkpoint = f.engine.checkpoint().unwrap();
    let status = serde_json::to_value(f.engine.status(f.at)).unwrap();
    let wall = f
        .engine
        .view_by_id(target, f.at)
        .expect("retained active wall");
    assert_eq!(wall.wall_id, *target);
    assert_eq!(wall.status, "active");
    assert_eq!(wall.quantity_btc, 1200.0);
    assert_eq!(f.engine.checkpoint().unwrap(), checkpoint);
    assert_eq!(serde_json::to_value(f.engine.status(f.at)).unwrap(), status);
    for listed in public {
        assert_eq!(
            serde_json::to_value(f.engine.view_by_id(&listed.wall_id, f.at).unwrap()).unwrap(),
            serde_json::to_value(listed).unwrap()
        );
    }
    assert!(f.engine.view_by_id("unknown-wall-id", f.at).is_none());
    assert!(f.engine.view_by_id("", f.at).is_none());
}

#[test]
fn targeted_lookup_preserves_removed_wall_hidden_by_active_public_views() {
    let mut f = Feed::new();
    let rows: Vec<Value> = (0..110)
        .map(|i| json!([(99000 + i).to_string(), "1200"]))
        .collect();
    let events = f.update(json!(rows), json!([]));
    let target = events
        .iter()
        .find(|e| e.price == 99109.0)
        .unwrap()
        .wall_id
        .clone();
    f.update(json!([["99109", "0"]]), json!([]));
    assert_eq!(f.engine.views(f.at).len(), 100);
    assert!(f.engine.views(f.at).iter().all(|w| w.wall_id != target));
    let removed = f
        .engine
        .view_by_id(&target, f.at)
        .expect("retained removed wall");
    assert_eq!(removed.status, "removed");
    assert_eq!(removed.quantity_btc, 0.0);
    assert_eq!(removed.last_seen_ms, f.at);
    assert_eq!(
        f.engine.view_by_id(&target, f.at + 3001).unwrap().status,
        "unknown"
    );
    f.engine.reset_sync();
    let disconnected = f.engine.view_by_id(&target, f.at).unwrap();
    assert_eq!(disconnected.status, "unknown");
    assert_eq!(disconnected.quantity_btc, 0.0);
}

#[test]
fn targeted_lookup_uses_full_bounded_cache_after_restore_and_preserves_quality() {
    let mut f = Feed::new();
    let rows: Vec<Value> = (0..110)
        .map(|i| json!([(99000 + i).to_string(), "1200"]))
        .collect();
    let events = f.update(json!(rows), json!([]));
    let target = &events.iter().find(|e| e.price == 99109.0).unwrap().wall_id;
    assert_eq!(
        f.engine.view_by_id(target, f.at + 3001).unwrap().status,
        "unknown"
    );
    assert_eq!(
        f.engine.view_by_id(target, f.at - 1).unwrap().status,
        "unknown"
    );
    let restored = Engine::restore(&f.engine.checkpoint().unwrap()).unwrap();
    assert!(restored.views(f.at).iter().all(|w| &w.wall_id != target));
    let unknown = restored.view_by_id(target, f.at).unwrap();
    assert_eq!(unknown.status, "unknown");
    assert_eq!(unknown.quantity_btc, 1200.0);
}

#[test]
fn targeted_lookup_requires_exact_lifecycle_id_after_rearm() {
    let mut f = Feed::new();
    let old = f.update(json!([["99000", "1200"]]), json!([])).remove(0);
    f.update(json!([["99000", "800"]]), json!([]));
    f.seconds(30);
    let new = f.update(json!([["99000", "1200"]]), json!([])).remove(0);
    assert_ne!(old.wall_id, new.wall_id);
    assert!(f.engine.view_by_id(&old.wall_id, f.at).is_none());
    assert_eq!(
        f.engine.view_by_id(&new.wall_id, f.at).unwrap().wall_id,
        new.wall_id
    );
}

#[test]
fn targeted_lookup_preserves_out_of_range_status() {
    let mut f = Feed::new();
    f.update(json!([["97000", "1200"]]), json!([]));
    let public = f.engine.views(f.at).remove(0);
    assert_eq!(public.status, "out_of_range");
    assert_eq!(
        serde_json::to_value(f.engine.view_by_id(&public.wall_id, f.at).unwrap()).unwrap(),
        serde_json::to_value(public).unwrap()
    );
}

fn densify_both_sides(f: &mut Feed, offset: usize) {
    for batch in 0..6 {
        let bids: Vec<Value> = (0..800)
            .map(|i| json!([format!("99500.{:08}", offset + batch * 800 + i), "1"]))
            .collect();
        let asks: Vec<Value> = (0..800)
            .map(|i| json!([format!("100500.{:08}", offset + batch * 800 + i), "1"]))
            .collect();
        assert!(f.update(json!(bids), json!(asks)).is_empty());
    }
}

#[test]
fn dense_book_retains_new_deep_walls_zero_and_continuous_rearm() {
    let mut f = Feed::new();
    densify_both_sides(&mut f, 0);
    let first = f.update(json!([["98500", "1250"]]), json!([["101500", "1250"]]));
    assert_eq!(
        first.len(),
        2,
        "dense near book must not swallow 1.5% walls"
    );
    for event in &first {
        assert_eq!(event.event_type, "first_observed");
        assert_eq!(event.previous_quantity_btc, None);
        assert_eq!(event.added_quantity_btc, None);
        assert_eq!(event.distance_pct, 1.5);
        assert_eq!(
            f.engine.view_by_id(&event.wall_id, f.at).unwrap().status,
            "active"
        );
    }
    densify_both_sides(&mut f, 10_000);
    let removed = f.update(json!([["98500", "0"]]), json!([["101500", "0"]]));
    assert_eq!(removed.len(), 2);
    assert!(removed
        .iter()
        .all(|e| e.event_type == "disappeared" && e.previous_quantity_btc == Some(1250.0)));
    densify_both_sides(&mut f, 20_000);
    for event in &first {
        let view = f.engine.view_by_id(&event.wall_id, f.at).unwrap();
        assert_eq!(view.status, "removed");
        assert_eq!(view.quantity_btc, 0.0);
    }
    f.seconds(23); // 29 seconds low, not armed yet.
    let rearmed = f.update(json!([["98500", "1250"]]), json!([["101500", "1250"]]));
    assert_eq!(rearmed.len(), 2);
    for event in &rearmed {
        assert_eq!(event.event_type, "threshold_crossed");
        assert_eq!(event.previous_quantity_btc, Some(0.0));
        assert!(!first.iter().any(|old| old.wall_id == event.wall_id));
    }
}

#[test]
fn protected_deep_wall_does_not_bridge_pruned_holes_or_invent_previous_zero() {
    let mut f = Feed::new();
    let first = f.update(json!([["98500", "1250"]]), json!([["101500", "1250"]]));
    assert_eq!(first.len(), 2);
    densify_both_sides(&mut f, 0);
    let status = f.engine.status(f.at);
    assert!(!status.full_band_covered);
    assert!(status.bid_coverage_pct.unwrap() < 1.0);
    assert!(status.ask_coverage_pct.unwrap() < 1.0);
    assert!(first
        .iter()
        .all(|e| f.engine.view_by_id(&e.wall_id, f.at).unwrap().status == "active"));
    // Originally implicit zero inside the snapshot, now inside discarded holes.
    let events = f.update(json!([["98600", "1250"]]), json!([["101400", "1250"]]));
    assert_eq!(events.len(), 2);
    assert!(events.iter().all(|e| e.event_type == "first_observed"
        && e.previous_quantity_btc.is_none()
        && e.added_quantity_btc.is_none()));
}

#[test]
fn dense_book_protected_levels_keep_exact_threshold_and_two_percent_gates() {
    let mut f = Feed::new();
    densify_both_sides(&mut f, 0);
    let events = f.update(
        json!([
            ["98000", "1000.00000001"],
            ["97999.99999999", "1250"],
            ["98500", "1000"]
        ]),
        json!([
            ["102000", "1000.00000001"],
            ["102000.00000001", "1250"],
            ["101500", "1000"]
        ]),
    );
    assert_eq!(events.len(), 2);
    assert!(events
        .iter()
        .all(|e| e.distance_pct == 2.0 && e.event_type == "first_observed"));
    let crossed = f.update(
        json!([["98500", "1000.00000001"]]),
        json!([["101500", "1000.00000001"]]),
    );
    assert_eq!(crossed.len(), 2);
    assert!(crossed.iter().all(|e| e.event_type == "first_observed"));
}

#[test]
fn optional_symbol_type_accepts_only_um_integer_one_and_missing() {
    for st in [None, Some(json!(1))] {
        let mut f = Feed::new();
        let mut update = frame(101, NOW + 1000, json!([["99000", "1250"]]), json!([]));
        if let Some(st) = st {
            update["st"] = st;
        }
        assert_eq!(
            f.engine
                .apply_update(&update, NOW + 1000, true)
                .unwrap()
                .len(),
            1
        );
    }
    for st in [
        json!(2),
        json!(0),
        json!(3),
        json!("1"),
        json!(1.0),
        json!(true),
        Value::Null,
    ] {
        let mut f = Feed::new();
        let mut update = frame(101, NOW + 1000, json!([["99000", "1250"]]), json!([]));
        update["st"] = st;
        assert_eq!(
            f.engine
                .apply_update(&update, NOW + 1000, true)
                .unwrap_err()
                .to_string(),
            "btc_wall_invalid_market"
        );
        assert_eq!(f.engine.status(NOW + 1000).status, "syncing");
        assert!(f.engine.views(NOW + 1000).is_empty());
        assert_eq!(f.engine.status(NOW + 1000).as_of_ms, Some(NOW));
    }
}

#[test]
fn snapshot_rejects_explicit_non_um_symbol_type() {
    for st in [json!(2), json!("1"), Value::Null] {
        let mut engine = Engine::default();
        let mut value = snapshot();
        value["st"] = st;
        assert_eq!(
            engine
                .install_snapshot(&value, NOW)
                .unwrap_err()
                .to_string(),
            "btc_wall_invalid_market"
        );
        assert_eq!(engine.status(NOW).status, "syncing");
    }
}
