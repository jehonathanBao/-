use btc_toxic_flow_monitor_rs::api::discord_notification_routes::{
    build_tof_anomaly_alert_request, discord_embed_color_from_direction, discord_payload_for_tests,
    evaluate_discord_alert_gate, normalize_signal_direction, reserve_discord_push_for_tests,
    reserve_discord_push_for_tests_with_cooldown, reset_discord_auto_push_for_tests,
    reset_discord_push_limits_for_tests, DiscordAlertMode, DiscordNotificationRequest,
    NormalizedDiscordDirection,
};
use btc_toxic_flow_monitor_rs::runtime::{
    perp_tof_metrics::PerpTofMetrics,
    tof_metrics::{
        build_tof_metrics_from_observed, enhance_signal_summary, ObservedTofSnapshot, TofDirection,
        TofSummaryInput,
    },
};
use std::{collections::BTreeMap, fs, path::Path};

static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct RestoredEnv(Vec<(&'static str, Option<String>)>);

impl RestoredEnv {
    fn set(values: &[(&'static str, &'static str)]) -> Self {
        let originals = values
            .iter()
            .map(|(key, _)| (*key, std::env::var(key).ok()))
            .collect();
        for (key, value) in values {
            std::env::set_var(key, value);
        }
        Self(originals)
    }
}

impl Drop for RestoredEnv {
    fn drop(&mut self) {
        for (key, original) in self.0.drain(..) {
            if let Some(value) = original {
                std::env::set_var(key, value);
            } else {
                std::env::remove_var(key);
            }
        }
    }
}

fn tof_anomaly_snapshot() -> ObservedTofSnapshot {
    let observed_at_ms = chrono::Utc::now().timestamp_millis();
    ObservedTofSnapshot {
        symbol: "BTC-PERP".into(),
        observed_at_ms,
        source_times: btc_toxic_flow_monitor_rs::runtime::tof_metrics::ObservedTofSourceTimes {
            flow_trade_at_ms: Some(observed_at_ms),
            book_at_ms: Some(observed_at_ms),
            vpin_completed_at_ms: Some(observed_at_ms),
            vpin_last_trade_at_ms: Some(observed_at_ms),
            vpin_window_started_at_ms: Some(observed_at_ms - 1000),
            liquidity_computed_at_ms: Some(observed_at_ms),
        },
        buy_volume: 300.0,
        sell_volume: 100.0,
        trade_count: 40,
        window_ms: 5_000,
        vpin: Some(0.82),
        vpin_zscore: Some(2.4),
        vpin_percentile: Some(0.96),
        vpin_bucket_count: 20,
        vpin_window_volume: 2_000.0,
        per_venue_vpin: BTreeMap::new(),
        bid_depth_withdrawal: None,
        ask_depth_withdrawal: None,
        spread_bps: None,
        book_update_rate: Some(100.0),
        sweep_score: Some(80.0),
    }
}

fn tof_direction_request(
    buy: f64,
    sell: f64,
    bid_withdrawal: Option<f64>,
    ask_withdrawal: Option<f64>,
) -> DiscordNotificationRequest {
    let mut snapshot = tof_anomaly_snapshot();
    snapshot.buy_volume = buy;
    snapshot.sell_volume = sell;
    snapshot.bid_depth_withdrawal = bid_withdrawal;
    snapshot.ask_depth_withdrawal = ask_withdrawal;
    snapshot.spread_bps = Some(7.0);
    let mut request = high_request();
    request.alert_family = Some("tof_anomaly".into());
    request.tof_metrics = Some(build_tof_metrics_from_observed(
        &snapshot,
        &snapshot.symbol,
        snapshot.observed_at_ms,
        snapshot.observed_at_ms,
        0,
    ));
    request
}

fn tof_direction_fields(request: &DiscordNotificationRequest) -> (String, String, String) {
    let payload = discord_payload_for_tests(request);
    let embed = &payload.embeds[0];
    let field = |name| {
        embed
            .fields
            .iter()
            .find(|field| field.name == name)
            .unwrap_or_else(|| panic!("missing TOF field: {name}"))
            .value
            .clone()
    };
    (
        embed.title.clone(),
        field("短线压力方向"),
        field("方向依据"),
    )
}

#[test]
fn tof_direction_renders_existing_flow_and_book_rules_in_title_and_fields() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    let _env = RestoredEnv::set(&[("TOF_DEPTH_WITHDRAWAL_THRESHOLD", "35")]);
    for (buy, sell, bid, ask, expected, evidence) in [
        (300.0, 100.0, 12.0, 62.0, "偏多", "+50.0%"),
        (100.0, 300.0, 62.0, 12.0, "偏空", "-50.0%"),
        (300.0, 100.0, 62.0, 12.0, "方向未确认", "成交与盘口方向相反"),
        (300.0, 100.0, 60.0, 62.0, "方向未确认", "双边盘口撤离"),
        (100.0, 100.0, 12.0, 12.0, "中性", "+0.0%"),
        (125.0, 75.0, 35.0, 35.0, "中性", "+25.0%"),
        (75.0, 125.0, 35.0, 35.0, "中性", "-25.0%"),
    ] {
        let mut request = tof_direction_request(buy, sell, Some(bid), Some(ask));
        // Client declarations and cached computed direction cannot override observed inputs.
        request.side = Some("bearish".into());
        request.metrics_direction = Some("bearish".into());
        request.tof_metrics.as_mut().unwrap().metrics_direction = TofDirection::Bearish;
        let (title, direction, reason) = tof_direction_fields(&request);
        assert_eq!(direction, expected);
        assert!(title.ends_with(&format!("· {expected}")), "{title}");
        assert!(reason.contains(evidence), "{reason}");
        assert!(reason.contains(&format!("买盘撤离 {bid:.1}%")), "{reason}");
        assert!(reason.contains(&format!("卖盘撤离 {ask:.1}%")), "{reason}");
        assert_eq!(
            discord_payload_for_tests(&request).embeds[0].color,
            15_548_997
        );
    }
}

#[test]
fn tof_direction_explains_partial_and_missing_evidence_without_faking_zero() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    let _env = RestoredEnv::set(&[("TOF_DEPTH_WITHDRAWAL_THRESHOLD", "35")]);
    let flow_only = tof_direction_request(300.0, 100.0, None, None);
    let (_, direction, reason) = tof_direction_fields(&flow_only);
    assert_eq!(direction, "偏多");
    assert!(reason.contains("盘口方向证据不可用"), "{reason}");
    assert!(!reason.contains("撤离 0.0%"));

    let book_only = tof_direction_request(0.0, 0.0, Some(62.0), Some(12.0));
    let (_, direction, reason) = tof_direction_fields(&book_only);
    assert_eq!(direction, "偏空");
    assert!(reason.contains("主动成交方向证据不可用"), "{reason}");
    assert!(!reason.contains("差占比 +0.0%"));

    let mut unavailable = tof_direction_request(300.0, 100.0, Some(12.0), Some(62.0));
    unavailable
        .tof_metrics
        .as_mut()
        .unwrap()
        .metric_lineage
        .clear();
    let (_, direction, reason) = tof_direction_fields(&unavailable);
    assert_eq!(direction, "方向未确认");
    assert!(reason.contains("有效方向证据不足"));
    unavailable.tof_metrics = None;
    assert_eq!(tof_direction_fields(&unavailable).1, "方向未确认");
}

#[test]
fn tof_direction_ignores_unverified_expired_inferred_or_invalid_metrics() {
    use btc_toxic_flow_monitor_rs::runtime::metric_provenance::MetricProvenance;
    let _guard = ENV_LOCK.lock().expect("env lock");
    for failure in [
        "unverified",
        "expired",
        "future",
        "missing_time",
        "unavailable",
        "not_fresh",
        "not_eligible",
        "inferred",
        "nan",
        "infinity",
        "out_of_range",
    ] {
        let mut request = tof_direction_request(300.0, 100.0, Some(12.0), Some(62.0));
        request.side = Some("bullish".into());
        request.metrics_direction = Some("bullish".into());
        if failure == "unverified" {
            request.server_evidence_verified = false;
        }
        let metrics = request.tof_metrics.as_mut().unwrap();
        for key in ["tradeImbalance", "depth"] {
            let lineage = metrics.metric_lineage.get_mut(key).unwrap();
            match failure {
                "expired" => {
                    lineage.observed_at_ms = Some(chrono::Utc::now().timestamp_millis() - 120_001)
                }
                "future" => {
                    lineage.observed_at_ms = Some(chrono::Utc::now().timestamp_millis() + 60_000)
                }
                "missing_time" => lineage.observed_at_ms = None,
                "unavailable" => lineage.available = false,
                "not_fresh" => lineage.fresh = false,
                "not_eligible" => lineage.alert_eligible = false,
                "inferred" => lineage.provenance = MetricProvenance::Inferred,
                _ => (),
            }
        }
        match failure {
            "nan" => {
                metrics.trade_imbalance = f64::NAN;
                metrics.ask_depth_withdrawal = f64::NAN;
            }
            "infinity" => {
                metrics.trade_imbalance = f64::INFINITY;
                metrics.bid_depth_withdrawal = f64::INFINITY;
            }
            "out_of_range" => {
                metrics.trade_imbalance = 1.01;
                metrics.bid_depth_withdrawal = -1.0;
            }
            _ => (),
        }
        let (title, direction, reason) = tof_direction_fields(&request);
        assert_eq!(direction, "方向未确认", "{failure}");
        assert!(title.ends_with("· 方向未确认"));
        assert!(!reason.contains("+50.0%"), "{failure}: {reason}");
    }
}

#[test]
fn tof_direction_rechecks_each_family_independently_at_render_time() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    let _env = RestoredEnv::set(&[("TOF_DEPTH_WITHDRAWAL_THRESHOLD", "35")]);
    let mut request = tof_direction_request(300.0, 100.0, Some(62.0), Some(12.0));
    assert_eq!(tof_direction_fields(&request).1, "方向未确认");
    request
        .tof_metrics
        .as_mut()
        .unwrap()
        .metric_lineage
        .get_mut("tradeImbalance")
        .unwrap()
        .observed_at_ms = Some(chrono::Utc::now().timestamp_millis() - 120_001);
    let (_, direction, reason) = tof_direction_fields(&request);
    assert_eq!(direction, "偏空");
    assert!(reason.contains("主动成交方向证据不可用"));
    let metrics = request.tof_metrics.as_mut().unwrap();
    metrics
        .metric_lineage
        .get_mut("tradeImbalance")
        .unwrap()
        .observed_at_ms = Some(chrono::Utc::now().timestamp_millis());
    metrics
        .metric_lineage
        .get_mut("depth")
        .unwrap()
        .alert_eligible = false;
    let (_, direction, reason) = tof_direction_fields(&request);
    assert_eq!(direction, "偏多");
    assert!(reason.contains("盘口方向证据不可用"));
}

#[test]
fn tof_anomaly_requires_independent_observed_book_evidence_at_candidate_and_gate() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    let _env = RestoredEnv::set(&[
        ("TOF_DISCORD_ALERT_ENABLED", "true"),
        ("TOF_DISCORD_VPIN_THRESHOLD", "70"),
        ("TOF_DISCORD_RELATIVE_VPIN_THRESHOLD", "90"),
        ("TOF_DISCORD_TOF_THRESHOLD", "75"),
    ]);
    let mut snapshot = tof_anomaly_snapshot();
    let now_ms = snapshot.observed_at_ms;
    assert!(
        build_tof_anomaly_alert_request(&snapshot, now_ms).is_none(),
        "raw and relative VPIN share the trade family"
    );

    snapshot.bid_depth_withdrawal = Some(0.0);
    snapshot.ask_depth_withdrawal = Some(62.0);
    let candidate = build_tof_anomaly_alert_request(&snapshot, now_ms)
        .expect("fresh observed depth independently confirms trade hazard");
    assert!(candidate.reason.as_deref().unwrap().contains("depth"));
    assert!(evaluate_discord_alert_gate(&candidate, DiscordAlertMode::Preview).allowed);

    let mut invalid = build_tof_anomaly_alert_request(&snapshot, now_ms).unwrap();
    invalid
        .tof_metrics
        .as_mut()
        .unwrap()
        .metric_lineage
        .get_mut("depth")
        .unwrap()
        .fresh = false;
    assert_eq!(
        evaluate_discord_alert_gate(&invalid, DiscordAlertMode::Preview).reason,
        "independent_evidence_unavailable"
    );
    invalid = build_tof_anomaly_alert_request(&snapshot, now_ms).unwrap();
    invalid
        .tof_metrics
        .as_mut()
        .unwrap()
        .metric_lineage
        .remove("depth");
    assert_eq!(
        evaluate_discord_alert_gate(&invalid, DiscordAlertMode::Preview).reason,
        "independent_evidence_unavailable"
    );

    invalid = build_tof_anomaly_alert_request(&snapshot, now_ms).unwrap();
    invalid
        .tof_metrics
        .as_mut()
        .unwrap()
        .metric_lineage
        .get_mut("depth")
        .unwrap()
        .observed_at_ms = Some(now_ms - 120_001);
    assert_eq!(
        evaluate_discord_alert_gate(&invalid, DiscordAlertMode::Preview).reason,
        "independent_evidence_unavailable"
    );
    invalid = build_tof_anomaly_alert_request(&snapshot, now_ms).unwrap();
    invalid
        .tof_metrics
        .as_mut()
        .unwrap()
        .metric_lineage
        .get_mut("depth")
        .unwrap()
        .observed_at_ms = Some(now_ms + 60_000);
    assert_eq!(
        evaluate_discord_alert_gate(&invalid, DiscordAlertMode::Preview).reason,
        "independent_evidence_unavailable"
    );

    snapshot.bid_depth_withdrawal = None;
    snapshot.ask_depth_withdrawal = None;
    snapshot.spread_bps = Some(7.0);
    assert!(
        build_tof_anomaly_alert_request(&snapshot, now_ms).is_some(),
        "fresh observed wide spread independently confirms trade hazard"
    );
    snapshot.spread_bps = Some(4.0);
    assert!(build_tof_anomaly_alert_request(&snapshot, now_ms).is_none());

    snapshot.spread_bps = None;
    snapshot.bid_depth_withdrawal = Some(0.0);
    snapshot.ask_depth_withdrawal = Some(62.0);
    snapshot.vpin = Some(0.50);
    snapshot.vpin_percentile = Some(1.2);
    assert!(
        build_tof_anomaly_alert_request(&snapshot, now_ms).is_none(),
        "invalid relative percentile must not be clamped into trade authority"
    );
}

#[test]
fn tof_direction_flows_from_real_candidate_without_changing_gate_or_dedupe() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    let _env = RestoredEnv::set(&[
        ("TOF_DISCORD_ALERT_ENABLED", "true"),
        ("TOF_DEPTH_WITHDRAWAL_THRESHOLD", "35"),
        ("TOF_DISCORD_VPIN_THRESHOLD", "70"),
        ("TOF_DISCORD_RELATIVE_VPIN_THRESHOLD", "90"),
        ("TOF_DISCORD_TOF_THRESHOLD", "75"),
    ]);
    let mut previews = Vec::new();
    for (buy, sell, bid, ask, expected_side, expected_label) in [
        (300.0, 100.0, 12.0, 62.0, "bullish", "偏多"),
        (100.0, 300.0, 62.0, 12.0, "bearish", "偏空"),
        (300.0, 100.0, 62.0, 12.0, "mixed", "方向未确认"),
        (100.0, 100.0, 12.0, 12.0, "neutral", "中性"),
    ] {
        let mut snapshot = tof_anomaly_snapshot();
        snapshot.buy_volume = buy;
        snapshot.sell_volume = sell;
        snapshot.bid_depth_withdrawal = Some(bid);
        snapshot.ask_depth_withdrawal = Some(ask);
        snapshot.spread_bps = Some(7.0);
        let request = build_tof_anomaly_alert_request(&snapshot, snapshot.observed_at_ms).unwrap();
        let gate = evaluate_discord_alert_gate(&request, DiscordAlertMode::Preview);
        assert!(gate.allowed, "{expected_label}: {}", gate.reason);
        assert_eq!(request.side.as_deref(), Some(expected_side));
        assert_eq!(request.metrics_direction.as_deref(), Some(expected_side));
        assert_eq!(request.dedupe_key, request.signal_id);
        assert_eq!(
            request.signal_id.as_deref(),
            Some(format!("tof-anomaly:BTC-PERP:{}", snapshot.observed_at_ms / 60_000).as_str())
        );
        let (title, label, _) = tof_direction_fields(&request);
        assert_eq!(label, expected_label);
        assert!(title.ends_with(&format!("· {expected_label}")));
        let payload = discord_payload_for_tests(&request);
        assert!(
            payload.content.is_none(),
            "local preview must not mention anyone"
        );
        previews.push(serde_json::json!({"label": label, "previewOnly": true, "payload": payload}));
    }
    // Optional local evidence capture only. No transport or Discord client is called.
    if let Some(directory) = std::env::var_os("TOF_DIRECTION_CAPTURE_DIR") {
        let directory = std::path::PathBuf::from(directory);
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join("local-payload-previews.json"),
            serde_json::to_vec_pretty(&previews).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn tof_direction_respects_the_existing_depth_threshold_and_fallback() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    let request = tof_direction_request(100.0, 100.0, Some(12.0), Some(62.0));
    for (configured, expected) in [
        ("80", "中性"),
        ("62", "中性"),
        ("61", "偏多"),
        ("NaN", "偏多"),
        ("-1", "偏多"),
        ("0", "偏多"),
    ] {
        let _env = RestoredEnv::set(&[("TOF_DEPTH_WITHDRAWAL_THRESHOLD", configured)]);
        assert_eq!(
            tof_direction_fields(&request).1,
            expected,
            "configured={configured}"
        );
    }
}

#[test]
fn duplicate_discord_push_is_suppressed_for_same_signal_key() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    reset_discord_push_limits_for_tests();

    assert_eq!(reserve_discord_push_for_tests("sig_001"), None);
    assert_eq!(
        reserve_discord_push_for_tests("sig_001"),
        Some("DUPLICATE_PUSH_SUPPRESSED")
    );

    reset_discord_push_limits_for_tests();
}

#[test]
fn burst_discord_pushes_are_rate_limited() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    reset_discord_push_limits_for_tests();

    for index in 0..5 {
        assert_eq!(
            reserve_discord_push_for_tests(&format!("sig_{index}")),
            None
        );
    }
    assert_eq!(
        reserve_discord_push_for_tests("sig_over_limit"),
        Some("RATE_LIMITED")
    );

    reset_discord_push_limits_for_tests();
}

#[test]
fn auto_push_high_critical_candidate_passes_gate() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    set_alert_env();
    let decision = evaluate_discord_alert_gate(&high_request(), DiscordAlertMode::Auto);

    assert!(decision.allowed);
    assert_eq!(decision.reason, "passed");

    clear_alert_env();
}

#[test]
fn inferred_or_client_forged_evidence_cannot_pass_short_toxic_gate() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    set_alert_env();

    let mut inferred = high_request();
    inferred.server_evidence_verified = false;
    let decision = evaluate_discord_alert_gate(&inferred, DiscordAlertMode::Auto);
    assert!(!decision.allowed);
    assert_eq!(decision.reason, "authoritative_evidence_unavailable");

    let forged: DiscordNotificationRequest = serde_json::from_value(serde_json::json!({
        "alertFamily": "short_toxic_order",
        "signalId": "forged",
        "level": "critical",
        "score": 99,
        "confidence": 99,
        "dataQuality": 99,
        "serverEvidenceVerified": true
    }))
    .expect("request deserializes");
    assert!(!forged.server_evidence_verified);
    let forged_decision = evaluate_discord_alert_gate(&forged, DiscordAlertMode::Auto);
    assert_eq!(forged_decision.reason, "authoritative_evidence_unavailable");

    let forged_market: DiscordNotificationRequest = serde_json::from_value(serde_json::json!({
        "alertFamily": "market_structure",
        "signalId": "forged-market",
        "mainForceScore": 99,
        "marketStructureConfidence": 99,
        "marketStructureDataQuality": 99,
        "mainForceConfirmed": true,
        "serverEvidenceVerified": true
    }))
    .expect("market request deserializes");
    assert!(!forged_market.server_evidence_verified);
    let forged_market_decision =
        evaluate_discord_alert_gate(&forged_market, DiscordAlertMode::Auto);
    assert_eq!(
        forged_market_decision.reason,
        "authoritative_evidence_unavailable"
    );

    clear_alert_env();
}

#[test]
fn auto_push_rejects_medium_low_score_quality_and_missing_webhook() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    set_alert_env();

    let mut medium = high_request();
    medium.level = Some("medium".to_string());
    assert_eq!(
        evaluate_discord_alert_gate(&medium, DiscordAlertMode::Auto).reason,
        "non_high_risk"
    );

    let mut low = high_request();
    low.level = Some("low".to_string());
    assert_eq!(
        evaluate_discord_alert_gate(&low, DiscordAlertMode::Auto).reason,
        "non_high_risk"
    );

    let mut low_score = high_request();
    low_score.score = Some(84);
    assert_eq!(
        evaluate_discord_alert_gate(&low_score, DiscordAlertMode::Auto).reason,
        "score_below_threshold"
    );

    let mut low_confidence = high_request();
    low_confidence.confidence = Some(69.0);
    assert_eq!(
        evaluate_discord_alert_gate(&low_confidence, DiscordAlertMode::Auto).reason,
        "confidence_below_threshold"
    );

    let mut low_quality = high_request();
    low_quality.data_quality = Some(69.0);
    assert_eq!(
        evaluate_discord_alert_gate(&low_quality, DiscordAlertMode::Auto).reason,
        "data_quality_below_threshold"
    );

    std::env::remove_var("SHORT_TOXIC_DISCORD_WEBHOOK_URL");
    assert_eq!(
        evaluate_discord_alert_gate(&high_request(), DiscordAlertMode::Auto).reason,
        "webhook_missing"
    );

    clear_alert_env();
}

#[test]
fn auto_push_respects_duplicate_and_cooldown_limiters() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    reset_discord_push_limits_for_tests();

    assert_eq!(reserve_discord_push_for_tests("sig_auto_001"), None);
    assert_eq!(
        reserve_discord_push_for_tests("sig_auto_001"),
        Some("DUPLICATE_PUSH_SUPPRESSED")
    );

    reset_discord_push_limits_for_tests();
    assert_eq!(
        reserve_discord_push_for_tests_with_cooldown("sig_auto_001", "BTC:spoof:ask", 60),
        None
    );
    assert_eq!(
        reserve_discord_push_for_tests_with_cooldown("sig_auto_002", "BTC:spoof:ask", 60),
        Some("COOLDOWN_SUPPRESSED")
    );

    reset_discord_push_limits_for_tests();
}

#[test]
fn manual_push_still_works_when_auto_push_is_disabled() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    set_alert_env();
    std::env::set_var("SHORT_TOXIC_DISCORD_AUTO_PUSH_ENABLED", "false");

    assert!(!evaluate_discord_alert_gate(&high_request(), DiscordAlertMode::Auto).allowed);
    assert!(evaluate_discord_alert_gate(&high_request(), DiscordAlertMode::Manual).allowed);

    clear_alert_env();
}

#[test]
fn read_only_does_not_disable_notifications_but_dry_run_does() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    set_alert_env();
    std::env::set_var("READ_ONLY", "true");

    assert!(evaluate_discord_alert_gate(&high_request(), DiscordAlertMode::Auto).allowed);

    std::env::set_var("DRY_RUN", "true");
    let decision = evaluate_discord_alert_gate(&high_request(), DiscordAlertMode::Auto);
    assert!(!decision.allowed);
    assert_eq!(decision.reason, "dry_run");

    clear_alert_env();
}

#[test]
fn severity_s_and_a_map_to_high_critical_gate() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    set_alert_env();

    let mut s_level = high_request();
    s_level.level = Some("S".to_string());
    assert!(evaluate_discord_alert_gate(&s_level, DiscordAlertMode::Auto).allowed);

    let mut a_level = high_request();
    a_level.level = Some("A".to_string());
    assert!(evaluate_discord_alert_gate(&a_level, DiscordAlertMode::Auto).allowed);

    clear_alert_env();
}

#[test]
fn discord_auto_push_sent_log_kind_is_defined() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = fs::read_to_string(root.join("src/api/discord_notification_routes.rs"))
        .expect("discord route source");

    assert!(source.contains("alert_gate_evaluated"));
    assert!(source.contains("discord_auto_push_queued"));
    assert!(source.contains("discord_auto_push_sent"));
    assert!(source.contains("discord_auto_push_skipped"));
}

#[test]
fn bullish_discord_payload_uses_green_embed_and_title_emoji() {
    let mut request = high_request();
    request.side = Some("Bid/Buy".to_string());

    let payload = discord_payload_for_tests(&request);
    let embed = payload.embeds.first().expect("discord embed");
    let text = serde_json::to_string(&payload).expect("payload json");

    assert_eq!(
        normalize_signal_direction(Some("Bid/Buy")),
        NormalizedDiscordDirection::Bullish
    );
    assert_eq!(
        discord_embed_color_from_direction(NormalizedDiscordDirection::Bullish),
        5_763_719
    );
    assert_eq!(embed.color, 5_763_719);
    assert!(embed.title.starts_with("🟢"));
    assert!(text.contains("短线有毒订单"));
    assert!(text.contains("虚假挂单 / 撤单诱导"));
    assert!(text.contains("偏多"));
    assert!(text.contains("不代表中长线趋势"));
}

#[test]
fn bearish_discord_payload_uses_red_embed_and_title_emoji() {
    let mut request = high_request();
    request.side = Some("Ask/Sell".to_string());

    let payload = discord_payload_for_tests(&request);
    let embed = payload.embeds.first().expect("discord embed");
    let text = serde_json::to_string(&payload).expect("payload json");

    assert_eq!(
        normalize_signal_direction(Some("Ask/Sell")),
        NormalizedDiscordDirection::Bearish
    );
    assert_eq!(
        discord_embed_color_from_direction(NormalizedDiscordDirection::Bearish),
        15_548_997
    );
    assert_eq!(embed.color, 15_548_997);
    assert!(embed.title.starts_with("🔴"));
    assert!(text.contains("短线有毒订单"));
    assert!(text.contains("虚假挂单 / 撤单诱导"));
    assert!(text.contains("偏空"));
    assert!(text.contains("不代表中长线趋势"));
}

#[test]
fn neutral_discord_payload_uses_gray_embed_and_title_emoji() {
    let mut request = high_request();
    request.side = Some("unknown".to_string());

    let payload = discord_payload_for_tests(&request);
    let embed = payload.embeds.first().expect("discord embed");
    let text = serde_json::to_string(&payload).expect("payload json");

    assert_eq!(
        normalize_signal_direction(Some("unknown")),
        NormalizedDiscordDirection::Neutral
    );
    assert_eq!(
        discord_embed_color_from_direction(NormalizedDiscordDirection::Neutral),
        9_807_270
    );
    assert_eq!(embed.color, 9_807_270);
    assert!(embed.title.starts_with("🟡"));
    assert!(text.contains("短线有毒订单"));
    assert!(text.contains("虚假挂单 / 撤单诱导"));
    assert!(text.contains("中性 / 不明确"));
    assert!(text.contains("不代表中长线趋势"));
}

#[test]
fn direction_colored_payload_still_does_not_leak_sensitive_or_technical_fields() {
    let mut request = high_request();
    request.side = Some("Ask/Sell".to_string());
    request.markout_1s_bps = Some(-2.0);
    request.markout_5s_bps = Some(-4.0);
    request.markout_30s_bps = Some(-8.0);
    request.impact = Some("rawPayload evidence markout webhook token Authorization".to_string());

    let payload = discord_payload_for_tests(&request);
    let text = serde_json::to_string(&payload).expect("payload json");

    assert!(text.contains("短线有毒订单"));
    assert!(text.contains("偏空"));
    for forbidden in [
        "rawPayload",
        "evidence",
        "markout",
        "webhook",
        "token",
        "Authorization",
        "DISCORD_WEBHOOK_URL",
        "OPERATOR_TOKEN",
    ] {
        assert!(
            !text.contains(forbidden),
            "forbidden field leaked into discord payload: {forbidden}"
        );
    }
}

#[test]
fn short_toxic_discord_payload_excludes_perp_and_advanced_context() {
    let mut request = high_request();
    request.final_candidate_type = Some("High Risk Bullish Candidate".to_string());
    request.perp_candidate_type = Some("OpenInterestCandidate".to_string());
    request.metrics_direction = Some("bullish".to_string());
    request.perp_score = Some(87);
    request.perp_tof_metrics = Some(PerpTofMetrics {
        oi_change: 150_000.0,
        oi_direction: "long_increase".to_string(),
        funding_rate: -0.071,
        funding_side: "short".to_string(),
        liquidation_pressure: 82.0,
        squeeze_side: "short".to_string(),
        agg_buy_volume: 1_500_000.0,
        agg_sell_volume: 420_000.0,
        direction_bias: TofDirection::Bullish,
        metrics_direction: TofDirection::Bullish,
        risk_score: 87,
        data_quality: 88.0,
        candidate_type: "OpenInterestCandidate".to_string(),
        explain_tags: vec!["OI long increase".to_string()],
        confidence: 87.0,
        observed_liquidation_notional: None,
        lineage: Default::default(),
        liquidation_lineage: Default::default(),
    });

    let payload = discord_payload_for_tests(&request);
    let text = serde_json::to_string(&payload).expect("payload json");

    assert!(text.contains("短线有毒订单"));
    assert!(text.contains("不代表中长线趋势"));
    for forbidden in [
        "合约 TOF 指标",
        "高级指标",
        "最终候选",
        "OpenInterestCandidate",
        "MarketPressureHeatmapCandidate",
        "rawPayload",
        "evidence",
        "markout",
        "webhook",
        "token",
    ] {
        assert!(!text.contains(forbidden));
    }
}

#[test]
fn unavailable_tof_payload_does_not_claim_sweep_spike_book_or_l2_evidence() {
    let mut request = high_request();
    request.signal_type = Some("unclassified_toxic_flow".to_string());
    request.candidate_type = None;
    request.tof_metrics = Some(
        enhance_signal_summary(&TofSummaryInput {
            signal_kind: "unclassified_toxic_flow",
            direction_bias: "bearish",
            severity: "critical",
            confidence: 0.9,
            quality_bucket: "unavailable",
            summary: "detector-only",
            existing_risk_score: 92,
            existing_data_quality: 88.0,
        })
        .tof_metrics,
    );

    let payload = discord_payload_for_tests(&request);
    let text = serde_json::to_string(&payload).expect("payload json");

    assert!(text.contains("短线毒性风险升高"));
    for unsupported in ["扫盘", "插针", "扫穿", "L2"] {
        assert!(
            !text.contains(unsupported),
            "unavailable TOF must not claim {unsupported} evidence"
        );
    }
}

#[test]
fn discord_tof_field_respects_per_metric_lineage() {
    let mut request = high_request();
    let now_ms = chrono::Utc::now().timestamp_millis();
    let metrics = build_tof_metrics_from_observed(
        &ObservedTofSnapshot {
            symbol: "BTC-PERP".to_string(),
            observed_at_ms: now_ms,
            source_times: tof_anomaly_snapshot().source_times,
            buy_volume: 300.0,
            sell_volume: 100.0,
            trade_count: 40,
            window_ms: 5_000,
            vpin: Some(0.82),
            vpin_zscore: Some(2.4),
            vpin_percentile: Some(0.96),
            vpin_bucket_count: 20,
            vpin_window_volume: 2_000.0,
            per_venue_vpin: BTreeMap::from([("binance".to_string(), 0.82)]),
            bid_depth_withdrawal: Some(12.0),
            ask_depth_withdrawal: Some(60.0),
            spread_bps: None,
            book_update_rate: None,
            sweep_score: None,
        },
        "BTC-PERP",
        now_ms - 500,
        now_ms,
        92,
    );
    assert!(metrics.lineage.alert_eligible);
    assert!(!metrics.metric_lineage["spread"].available);
    request.tof_score = Some(metrics.tof_score);
    request.tof_metrics = Some(metrics);

    let payload = discord_payload_for_tests(&request);
    let text = serde_json::to_string(&payload).expect("payload json");

    assert!(text.contains("Spread N/A"));
    assert!(!text.contains("Spread 0.0bps"));
    assert!(text.contains("Depth 60"));
}

#[test]
fn short_toxic_payload_omits_expired_book_and_trade_claims_despite_fresh_flags() {
    let now_ms = chrono::Utc::now().timestamp_millis();
    let mut snapshot = tof_anomaly_snapshot();
    snapshot.observed_at_ms = now_ms;
    snapshot.bid_depth_withdrawal = Some(12.0);
    snapshot.ask_depth_withdrawal = Some(62.0);
    snapshot.spread_bps = Some(7.0);
    let metrics = build_tof_metrics_from_observed(&snapshot, "BTC-PERP", now_ms, now_ms, 92);
    let mut request = high_request();
    request.tof_score = Some(metrics.tof_score);
    request.tof_metrics = Some(metrics);

    let fresh = serde_json::to_string(&discord_payload_for_tests(&request)).unwrap();
    assert!(fresh.contains("VPIN 82"));
    assert!(fresh.contains("Spread 7.0bps"));
    assert!(fresh.contains("Depth 62"));
    assert!(fresh.contains("当前观察到较宽价差"));
    assert!(fresh.contains("近端盘口深度快速消失"));

    let stale = request.tof_metrics.as_mut().unwrap();
    for key in ["vpin", "tradeImbalance", "depth", "spread"] {
        let lineage = stale.metric_lineage.get_mut(key).unwrap();
        assert!(lineage.fresh && lineage.alert_eligible);
        lineage.observed_at_ms = Some(now_ms - 120_001);
    }
    let expired = serde_json::to_string(&discord_payload_for_tests(&request)).unwrap();
    for absent in ["VPIN N/A", "Imbalance N/A", "Spread N/A", "Depth N/A"] {
        assert!(
            expired.contains(absent),
            "expired metric should show {absent}"
        );
    }
    for claim in [
        "当前观察到较宽价差",
        "近端盘口深度快速消失",
        "主动成交方向不平衡",
    ] {
        assert!(
            !expired.contains(claim),
            "expired metric must not claim {claim}"
        );
    }
    request.tof_metrics.as_mut().unwrap().lineage.observed_at_ms = Some(now_ms - 120_001);
    let expired_composite = serde_json::to_string(&discord_payload_for_tests(&request)).unwrap();
    assert!(
        !expired_composite.contains("TOF 指标"),
        "expired overall TOF lineage must hide the composite metric block"
    );
}

#[test]
fn market_structure_main_force_gate_passes_with_separate_family() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    set_market_structure_env();

    let mut request = high_request();
    request.alert_family = Some("market_structure".to_string());
    request.level = Some("Major".to_string());
    request.main_force_score = Some(84);
    request.market_structure_confidence = Some(76.0);
    request.market_structure_data_quality = Some(74.0);
    request.extreme_impact_score = Some(58);
    request.structure_bias = Some(62);
    request.main_force_confirmed = Some(true);

    let decision = evaluate_discord_alert_gate(&request, DiscordAlertMode::Auto);
    assert!(decision.allowed);
    assert_eq!(decision.reason, "passed");

    clear_alert_env();
}

#[test]
fn market_structure_extreme_gate_passes_without_main_force_confirmation() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    set_market_structure_env();

    let mut request = high_request();
    request.alert_family = Some("market_structure".to_string());
    request.level = Some("Extreme".to_string());
    request.main_force_score = Some(54);
    request.market_structure_confidence = Some(52.0);
    request.market_structure_data_quality = Some(76.0);
    request.extreme_impact_score = Some(91);
    request.structure_bias = Some(-68);
    request.main_force_confirmed = Some(false);

    let decision = evaluate_discord_alert_gate(&request, DiscordAlertMode::Auto);
    assert!(decision.allowed);
    assert_eq!(decision.reason, "passed");

    clear_alert_env();
}

#[test]
fn market_structure_impact_level_a_enters_discord_gate_without_extreme_score() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    set_market_structure_env();

    let mut request = high_request();
    request.alert_family = Some("market_structure".to_string());
    request.level = Some("A".to_string());
    request.main_force_score = Some(54);
    request.market_structure_confidence = Some(52.0);
    request.market_structure_data_quality = Some(76.0);
    request.extreme_impact_score = Some(64);
    request.structure_bias = Some(20);
    request.main_force_confirmed = Some(false);
    request.impact_level = Some("A".to_string());

    let decision = evaluate_discord_alert_gate(&request, DiscordAlertMode::Auto);
    assert!(decision.allowed);
    assert_eq!(decision.reason, "passed");
    assert_eq!(decision.score, 85);

    clear_alert_env();
}

#[test]
fn market_structure_impact_level_b_enters_discord_gate_without_extreme_score() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    set_market_structure_env();

    let mut request = high_request();
    request.alert_family = Some("market_structure".to_string());
    request.level = Some("B".to_string());
    request.main_force_score = Some(54);
    request.market_structure_confidence = Some(52.0);
    request.market_structure_data_quality = Some(76.0);
    request.extreme_impact_score = Some(64);
    request.structure_bias = Some(-20);
    request.main_force_confirmed = Some(false);
    request.impact_level = Some("B".to_string());

    let decision = evaluate_discord_alert_gate(&request, DiscordAlertMode::Auto);
    assert!(decision.allowed);
    assert_eq!(decision.reason, "passed");
    assert_eq!(decision.score, 80);

    clear_alert_env();
}

#[test]
fn market_structure_discord_payload_uses_main_force_wording() {
    let mut request = high_request();
    request.alert_family = Some("market_structure".to_string());
    request.level = Some("Major".to_string());
    request.main_force_score = Some(84);
    request.market_structure_confidence = Some(76.0);
    request.market_structure_data_quality = Some(74.0);
    request.extreme_impact_score = Some(58);
    request.structure_bias = Some(62);
    request.market_structure_severity = Some("Major".to_string());
    request.regime_type = Some("main_force_long_build".to_string());
    request.spot_score = Some(71);
    request.contract_score = Some(86);
    request.cross_confirm_score = Some(74);
    request.main_force_confirmed = Some(true);
    request.oi_score = Some(82);
    request.liquidation_score = Some(44);

    let payload = discord_payload_for_tests(&request);
    let text = serde_json::to_string(&payload).expect("payload json");

    assert!(text.contains("主力结构异动"));
    assert!(text.contains("主力建多"));
    assert!(text.contains("主力评分"));
    assert!(text.contains("结构方向"));
    assert!(text.contains("现货评分"));
    assert!(text.contains("合约评分"));
    assert!(text.contains("现货合约确认"));
    assert!(text.contains("高概率主力建多，不是单纯清算推动。"));
    assert!(!text.contains("现货主动买入跟随"));
}

#[test]
fn market_structure_discord_payload_uses_extreme_impact_wording() {
    let mut request = high_request();
    request.alert_family = Some("market_structure".to_string());
    request.level = Some("Extreme".to_string());
    request.main_force_score = Some(54);
    request.market_structure_confidence = Some(52.0);
    request.market_structure_data_quality = Some(76.0);
    request.extreme_impact_score = Some(91);
    request.structure_bias = Some(-68);
    request.market_structure_severity = Some("Extreme".to_string());
    request.regime_type = Some("long_liquidation_cascade".to_string());
    request.spot_score = Some(42);
    request.contract_score = Some(89);
    request.cross_confirm_score = Some(48);
    request.main_force_confirmed = Some(false);
    request.oi_score = Some(52);
    request.liquidation_score = Some(91);

    let payload = discord_payload_for_tests(&request);
    let text = serde_json::to_string(&payload).expect("payload json");

    assert!(text.contains("极端行情冲击"));
    assert!(text.contains("多头清算瀑布"));
    assert!(text.contains("极端冲击"));
    assert!(text.contains("暂不确认是主力建空"));
    assert!(!text.contains("多头清算显著增加"));
}

fn high_request() -> DiscordNotificationRequest {
    DiscordNotificationRequest {
        server_evidence_verified: true,
        alert_family: Some("short_toxic_order".to_string()),
        signal_id: Some("manual-high-direction-color".to_string()),
        id: None,
        dedupe_key: Some("manual-high-direction-color".to_string()),
        exchange: Some("manual-smoke".to_string()),
        symbol: Some("BTC-PERP".to_string()),
        signal_type: Some("spoofing_candidate".to_string()),
        level: Some("critical".to_string()),
        side: Some("Ask/Sell".to_string()),
        score: Some(92),
        confidence: Some(88.0),
        data_quality: Some(88.0),
        reason: Some("Manual smoke test High/Critical candidate Discord path".to_string()),
        impact: None,
        impact_level: None,
        time: Some("2026-06-05T21:51:00.000Z".to_string()),
        price_range: None,
        add_qty: Some(1000.0),
        cancel_qty: Some(900.0),
        fill_qty: Some(10.0),
        cancel_to_trade_ratio: Some(90.0),
        depth_before: Some(100.0),
        depth_after: Some(20.0),
        depth_impact: Some(0.8),
        price_impact_bps: Some(-4.0),
        markout_1s_bps: None,
        markout_5s_bps: None,
        markout_30s_bps: None,
        tof_metrics: None,
        tof_score: None,
        candidate_type: None,
        explain_tags: None,
        direction_confidence: None,
        perp_tof_metrics: None,
        perp_score: None,
        perp_candidate_type: None,
        final_candidate_type: None,
        metrics_direction: None,
        advanced_tof_metrics: None,
        advanced_score: None,
        advanced_candidate_type: None,
        main_force_score: None,
        extreme_impact_score: None,
        structure_bias: None,
        market_structure_confidence: None,
        market_structure_data_quality: None,
        market_structure_severity: None,
        regime_type: None,
        spot_score: None,
        contract_score: None,
        cross_confirm_score: None,
        main_force_confirmed: None,
        signal_agreement: None,
        source_coverage: None,
        oi_score: None,
        liquidation_score: None,
        test: None,
    }
}

fn set_alert_env() {
    reset_discord_push_limits_for_tests();
    reset_discord_auto_push_for_tests();
    std::env::set_var("SHORT_TOXIC_ALERT_MIN_SCORE", "85");
    std::env::set_var("SHORT_TOXIC_ALERT_MIN_CONFIDENCE", "70");
    std::env::set_var("SHORT_TOXIC_ALERT_MIN_DATA_QUALITY", "70");
    std::env::set_var("SHORT_TOXIC_DISCORD_AUTO_PUSH_ENABLED", "true");
    std::env::set_var("SHORT_TOXIC_DISCORD_COOLDOWN_SECONDS", "60");
    std::env::set_var("DRY_RUN", "false");
    std::env::set_var(
        "SHORT_TOXIC_DISCORD_WEBHOOK_URL",
        "https://discord.com/api/webhooks/test-id/test-token",
    );
}

fn set_market_structure_env() {
    reset_discord_push_limits_for_tests();
    reset_discord_auto_push_for_tests();
    std::env::set_var("MARKET_STRUCTURE_ALERT_MIN_SCORE", "80");
    std::env::set_var("MARKET_STRUCTURE_EXTREME_MIN_SCORE", "85");
    std::env::set_var("MARKET_STRUCTURE_ALERT_MIN_CONFIDENCE", "70");
    std::env::set_var("MARKET_STRUCTURE_ALERT_MIN_DATA_QUALITY", "70");
    std::env::set_var("MARKET_STRUCTURE_DISCORD_AUTO_PUSH_ENABLED", "true");
    std::env::set_var("MARKET_STRUCTURE_DISCORD_COOLDOWN_SECONDS", "900");
    std::env::set_var("DRY_RUN", "false");
    std::env::set_var(
        "MARKET_STRUCTURE_DISCORD_WEBHOOK_URL",
        "https://discord.com/api/webhooks/test-id/test-token",
    );
}

fn clear_alert_env() {
    reset_discord_push_limits_for_tests();
    reset_discord_auto_push_for_tests();
    for key in [
        "SHORT_TOXIC_ALERT_MIN_SCORE",
        "SHORT_TOXIC_ALERT_MIN_CONFIDENCE",
        "SHORT_TOXIC_ALERT_MIN_DATA_QUALITY",
        "SHORT_TOXIC_DISCORD_AUTO_PUSH_ENABLED",
        "SHORT_TOXIC_DISCORD_COOLDOWN_SECONDS",
        "SHORT_TOXIC_DISCORD_WEBHOOK_URL",
        "MARKET_STRUCTURE_ALERT_MIN_SCORE",
        "MARKET_STRUCTURE_EXTREME_MIN_SCORE",
        "MARKET_STRUCTURE_ALERT_MIN_CONFIDENCE",
        "MARKET_STRUCTURE_ALERT_MIN_DATA_QUALITY",
        "MARKET_STRUCTURE_DISCORD_AUTO_PUSH_ENABLED",
        "MARKET_STRUCTURE_DISCORD_COOLDOWN_SECONDS",
        "MARKET_STRUCTURE_DISCORD_WEBHOOK_URL",
        "ALERT_MIN_SCORE",
        "ALERT_MIN_CONFIDENCE",
        "ALERT_MIN_DATA_QUALITY",
        "DISCORD_AUTO_PUSH_ENABLED",
        "DRY_RUN",
        "READ_ONLY",
        "DISCORD_WEBHOOK_URL",
    ] {
        std::env::remove_var(key);
    }
}
