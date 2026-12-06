use bacm_anomaly::{
    delivery::DeliveryConfig,
    storage::OutboxState,
    types::{Detection, Event, Grade},
};

fn event(grade: Grade, eligible: bool) -> Event {
    Event {
        id: "alt-SOLUSDT-1800000000000".into(),
        opened_at_ms: 1_800_000_000_000,
        updated_at_ms: 1_800_000_060_000,
        peak_grade: grade,
        closed: false,
        notification_state: "pending".into(),
        notification_reason: "strong_anomaly_confirmed".into(),
        message_id: None,
        policy_version: "bacm-anomaly-v1".into(),
        detection: Detection {
            symbol: "SOLUSDT".into(),
            timestamp_ms: 1_800_000_060_000,
            window_sec: 60,
            grade,
            kind: "volume".into(),
            direction: "up".into(),
            notional_usd: 1_000_000.0,
            reference_volume_24h: 100_000_000.0,
            volume_multiple: Some(5.0),
            price_change_pct: 0.6,
            net_taker_ratio: 0.4,
            oi_change_pct: None,
            oi_span_sec: None,
            funding_rate_8h: None,
            baseline_samples: 120,
            baseline_required: 60,
            baseline_state: "ready".into(),
            evidence: vec!["成交放大".into()],
            missing: vec!["持仓数据未取得".into()],
            market_wide: false,
            notification_eligible: eligible,
            notification_reason: "strong_anomaly_confirmed".into(),
        },
    }
}

#[tokio::test]
async fn default_disabled_delivery_is_simulated_and_never_claims_receipt() {
    let config = DeliveryConfig::from_env(false);
    assert_eq!(config.mode(), "dry_run");
    let result = config.send(&[event(Grade::S, true)]).await;
    assert_eq!(result.state, OutboxState::Simulated);
    assert_eq!(result.reason, "dry_run");
    assert!(result.message_id.is_none());
}

#[tokio::test]
async fn early_or_ineligible_events_and_oversized_batches_are_rejected() {
    let config = DeliveryConfig::from_env(false);
    for (grade, eligible) in [
        (Grade::C, true),
        (Grade::B, true),
        (Grade::A, true),
        (Grade::A, false),
        (Grade::S, false),
    ] {
        let result = config.send(&[event(grade, eligible)]).await;
        assert_eq!(result.state, OutboxState::Failed);
        assert_eq!(result.reason, "notification_ineligible");
    }
    for events in [vec![], vec![event(Grade::A, true); 11]] {
        let result = config.send(&events).await;
        assert_eq!(result.state, OutboxState::Failed);
        assert_eq!(result.reason, "invalid_batch");
    }
}

#[tokio::test]
async fn legacy_a_and_mixed_s_a_batches_cannot_bypass_the_final_gate() {
    let config = DeliveryConfig::from_env(false);
    let mut downgraded = event(Grade::A, true);
    downgraded.peak_grade = Grade::S;
    for events in [
        vec![downgraded],
        vec![event(Grade::S, true), event(Grade::A, true)],
    ] {
        let result = config.send(&events).await;
        assert_eq!(result.state, OutboxState::Failed);
        assert_eq!(result.reason, "notification_ineligible");
        assert!(result.message_id.is_none());
    }
}
