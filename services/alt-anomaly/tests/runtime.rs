use bacm_anomaly::runtime::{notification_allowed, parse_cursor, pressure_action, MemoryAction};
use bacm_anomaly::{
    collector::Control,
    config::Config,
    runtime::{initial_summary, update_input_health_at},
    types::ResourceSnapshot,
};
use std::sync::atomic::Ordering;

#[test]
fn cumulative_loss_does_not_claim_current_backpressure_or_repaired_windows() {
    let config = Config::from_lookup(|_| None).expect("config");
    let mut summary = initial_summary(
        &config,
        ResourceSnapshot {
            disk_used_bytes: 0,
            disk_reserved_bytes: 0,
            disk_limit_bytes: 0,
            filesystem_free_bytes: 0,
            memory_rss_bytes: None,
            memory_limit_bytes: 0,
            pressure: "normal".into(),
            backfill_paused: false,
            writes_paused: false,
            reclaimed_bytes: 0,
            last_cleanup_ms: None,
        },
        "dry_run",
    );
    summary.enabled = true;
    summary.last_data_at_ms = Some(1_000_000);
    let control = Control::default();
    control.dropped.store(4, Ordering::Relaxed);
    control.last_drop_at_ms.store(999_999, Ordering::Relaxed);
    update_input_health_at(&mut summary, &control, 0, 1_000_000);
    assert_eq!(summary.dropped_messages, 4);
    assert_eq!(summary.backpressure_state, "active");
    assert_eq!(summary.input_freshness, "fresh");
    assert_eq!(summary.window_completeness, "unknown");

    update_input_health_at(&mut summary, &control, 0, 1_090_000);
    assert_eq!(summary.dropped_messages, 4);
    assert_eq!(summary.backpressure_state, "clear");
    assert_eq!(summary.window_completeness, "unknown");
    update_input_health_at(&mut summary, &control, 0, 1_100_000);
    assert_eq!(summary.input_freshness, "stale");
    control.dropped.store(5, Ordering::Relaxed);
    control.last_drop_at_ms.store(1_090_000, Ordering::Relaxed);
    update_input_health_at(&mut summary, &control, 0, 1_090_001);
    assert_eq!(summary.backpressure_state, "active");
    assert_eq!(summary.dropped_messages, 5);
}

#[test]
fn quiet_transport_after_queue_loss_does_not_restore_live_analytics() {
    let config = Config::from_lookup(|_| None).expect("config");
    let mut summary = initial_summary(
        &config,
        ResourceSnapshot {
            disk_used_bytes: 0,
            disk_reserved_bytes: 0,
            disk_limit_bytes: 0,
            filesystem_free_bytes: 0,
            memory_rss_bytes: None,
            memory_limit_bytes: 0,
            pressure: "normal".into(),
            backfill_paused: false,
            writes_paused: false,
            reclaimed_bytes: 0,
            last_cleanup_ms: None,
        },
        "dry_run",
    );
    summary.enabled = true;
    summary.universe_count = 1;
    summary.baseline_ready_symbols = 1;
    summary.last_data_at_ms = Some(1_090_000);
    let control = Control::default();
    control.connected.write().insert("SOLUSDT".into());
    control.dropped.store(4, Ordering::Relaxed);
    control.last_drop_at_ms.store(1_000_000, Ordering::Relaxed);
    control.degraded.store(true, Ordering::Relaxed);
    // This is the same transition invoked by main's maintenance branch.
    assert!(
        !bacm_anomaly::runtime::clear_transport_degraded_after_maintenance(
            &control,
            3,
            0,
            100,
            summary.universe_count,
            summary.last_data_at_ms,
            1_090_000,
        )
    );
    assert!(control.degraded.load(Ordering::Relaxed));
    assert!(
        bacm_anomaly::runtime::clear_transport_degraded_after_maintenance(
            &control,
            4,
            0,
            100,
            summary.universe_count,
            summary.last_data_at_ms,
            1_090_000,
        )
    );
    assert!(!control.degraded.load(Ordering::Relaxed));
    update_input_health_at(&mut summary, &control, 0, 1_090_000);
    assert_eq!(summary.backpressure_state, "clear");
    assert_eq!(summary.window_completeness, "unknown");
    assert_eq!(summary.status, "degraded");
}

#[test]
fn memory_pressure_scales_with_cap_and_does_not_call_normal_missing_rss() {
    assert_eq!(
        pressure_action(Some(899 * 1024 * 1024), 1536 * 1024 * 1024),
        MemoryAction::Normal
    );
    assert_eq!(
        pressure_action(Some(901 * 1024 * 1024), 1536 * 1024 * 1024),
        MemoryAction::PauseBackfill
    );
    assert_eq!(
        pressure_action(Some(1201 * 1024 * 1024), 1536 * 1024 * 1024),
        MemoryAction::Shed
    );
    assert_eq!(
        pressure_action(Some(1351 * 1024 * 1024), 1536 * 1024 * 1024),
        MemoryAction::Restart
    );
    assert_eq!(
        pressure_action(None, 1536 * 1024 * 1024),
        MemoryAction::Unknown
    );
}
#[test]
fn cursor_is_bounded_and_validated() {
    assert!(parse_cursor(Some("1700000000000:abc-123".into())).is_ok());
    for value in ["-1:abc", "x:abc", "1:", "1:../../file", "1:abc:extra"] {
        assert!(parse_cursor(Some(value.into())).is_err());
    }
}
#[test]
fn no_history_or_restart_replay_and_future_rejected() {
    assert!(notification_allowed(1000, 2000, 2000, 3000));
    assert!(!notification_allowed(3000, 2000, 2000, 4000));
    assert!(!notification_allowed(1000, 2000, 2000, 200000));
    assert!(!notification_allowed(1000, 2000, 5000, 3000));
}
