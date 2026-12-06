mod support;

#[test]
fn discord_card_explains_recorded_materiality_without_adding_fields() {
    let mut signal = sample_medium_impact_signal("C", 100);
    signal.discord_reason = "event_tape_visible".into();
    signal.impact_reason_codes = vec!["c_below_percentile_floor".into()];
    let mut json = serde_json::to_value(&signal).unwrap();
    let mut evidence = serde_json::to_value(sample_v3_assessment(ContractEventImpactGrade::C).evidence).unwrap();
    evidence["materialityPolicy"] = serde_json::json!({
        "policyVersion": "symbol_materiality_v1", "symbol": "ETH", "totalNotionalUsd": 443_348_112.0,
        "bMinEventNotionalUsd": 40_000_000.0, "aMinEventNotionalUsd": 120_000_000.0,
        "sMinLiveLiquidationNotionalUsd": 250_000_000.0, "sMinUniqueTurnoverNotionalUsd": 800_000_000.0,
        "nativeBtcFallback": false,
    });
    json["impactEvidence"] = evidence;
    let signal = serde_json::from_value(json).unwrap();
    let payload = build_contract_whale_discord_payload(&signal);
    let fields = payload["embeds"][0]["fields"].as_array().unwrap();
    assert_eq!(fields.len(), 25);
    let state = fields.iter().find(|field| field["name"] == "评级状态").unwrap()["value"].as_str().unwrap();
    assert!(state.contains("ETH 独立资金门槛"));
    assert!(state.contains("B $40M / A $120M"));
    assert!(state.contains("历史分位未达 B 级"));
    assert!(!state.contains("资金量未达 B 级"));
    assert!(state.chars().count() <= 1024);
}

#[test]
fn btc_event_tape_rejects_legacy_letters_without_canonical_behavior() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::discord_notifier::evaluate_contract_whale_event_tape_gate;
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    for grade in ["B", "A", "S", "UNRATED"] {
        let mut signal = sample_medium_impact_signal(grade, 100);
        signal.id = format!("tape-{grade}");
        signal.impact_grade_state = Some("provisional".into());
        let decision = evaluate_contract_whale_event_tape_gate(
            &settings,
            &signal,
            &cooldown,
            signal.ts - 1,
            signal.ts,
        );
        assert!(!decision.allowed, "{grade}: {}", decision.reason);
        assert_eq!(decision.reason,"btc_behavior_not_confirmed");
    }
}

#[test]
fn event_tape_rejects_history_and_hidden_rows() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::discord_notifier::evaluate_contract_whale_event_tape_gate;
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let signal = sample_s_signal();
    assert_eq!(
        evaluate_contract_whale_event_tape_gate(
            &settings, &signal, &cooldown, signal.ts, signal.ts
        )
        .reason,
        "cached_before_boot_display_only"
    );
    for case in 0..4 {
        let mut hidden = signal.clone();
        match case {
            0 => hidden.event_quality.valid = false,
            1 => hidden.price_deviation_filtered = true,
            2 => {
                hidden.total_volume_btc = 499.0;
                hidden.event_lifecycle = Default::default();
            }
            _ => hidden.total_volume_btc = f64::NAN,
        }
        assert!(
            !evaluate_contract_whale_event_tape_gate(
                &settings,
                &hidden,
                &cooldown,
                signal.ts - 1,
                signal.ts
            )
            .allowed,
            "case {case}"
        );
    }
}

#[tokio::test]
async fn event_tape_sustained_c_keeps_grade_status_and_dry_run_boundary() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::discord_notifier::{
        evaluate_contract_whale_event_tape_gate, notify_contract_whale_event_tape,
    };
    let mut signal = sample_medium_impact_signal("C", 100);
    signal.impact_grade_version = Some("cwm_impact_v3_5".into());
    signal.impact_grade_state = Some("provisional".into());
    signal.sustained_flow = Some(
        serde_json::from_value(serde_json::json!({
            "version":"sustained_public_flow_v2", "windowSec":300,
            "observedBins":5,"expectedBins":5,"baselineBins":60,"coverage":1.0,
            "alignedBinFraction":1.0,"netParticipation":0.5,"anomalyPercentile":99.0,
            "status":"candidate","attribution":"persistent_buy_pressure_unattributed"
        }))
        .unwrap(),
    );
    signal.discord_reason = "sustained_candidate_display_only".into();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let mut settings = ContractWhaleDiscordSettings::dry_run_for_tests();
    let outcome =
        notify_contract_whale_event_tape(&settings, &signal, None, &cooldown, signal.ts - 1).await;
    assert!(!outcome.eligible && !outcome.sent);
    assert_eq!(outcome.reason, "behavior_source_grade_unavailable_display_only");
    let payload = outcome.payload.unwrap();
    assert!(payload["content"]
        .as_str()
        .unwrap()
        .contains("合约市场事件 UNRATED"));
    settings.enabled = false;
    assert_eq!(
        evaluate_contract_whale_event_tape_gate(
            &settings,
            &signal,
            &cooldown,
            signal.ts - 1,
            signal.ts
        )
        .reason,
        "disabled"
    );
    settings.enabled = true;
    signal.symbol = "ETH".into();
    signal.base_asset = "ETH".into();
    signal.quantity_unit = "ETH".into();
    signal.total_volume_btc = 20_000.0;
    signal.total_notional_usd = 60_000_000.0;
    signal.event_lifecycle = Default::default();
    signal.event_lifecycle.unique_turnover_available = true;
    signal.event_lifecycle.unique_turnover_notional_usd = Some(60_000_000.0);
    signal.impact_evidence = Some(serde_json::from_value(serde_json::json!({
        "dataQuality":100,"confirmedSourceCount":2,"baselineSampleCount":10000,"robustPercentile":95.0,
        "baselineContext":{"windowSec":signal.window_sec,"thresholdProfile":signal.threshold_profile,
            "requiredSamples":100,"lookbackFromMs":0,"lookbackToMs":signal.ts-1,"policyVersion":"window_population_7d_v1"},
        "materialityPolicy":{"policyVersion":"symbol_materiality_v1","symbol":"ETH","nativeBtcFallback":false}
    })).unwrap());
    for grade in ["C", "B", "A", "S", "UNRATED"] {
        signal.impact_level = Some(grade.into());
        let decision = evaluate_contract_whale_event_tape_gate(
            &settings, &signal, &cooldown, signal.ts - 1, signal.ts,
        );
        assert_eq!(decision.allowed, grade != "C", "ETH {grade}: {}", decision.reason);
        if grade == "C" { assert_eq!(decision.reason, "c_grade_display_only"); }
    }
    signal.impact_level = Some("B".into());
    signal.total_volume_btc = 50.0;
    signal.total_notional_usd = 150_000.0;
    signal.net_volume_btc = 25.0;
    signal.oi_change_1m_btc = None;
    signal.oi_change_5m_btc = None;
    signal.price_move_pct = Some(0.01);
    signal.event_quality = Default::default();
    assert_eq!(
        evaluate_contract_whale_event_tape_gate(
            &settings,
            &signal,
            &cooldown,
            signal.ts - 1,
            signal.ts
        )
        .reason,
        "bad_quality",
        "sustained default quality must be recomputed exactly as the tape"
    );
}

use support::temp_store;

use btc_toxic_flow_monitor_rs::{
    contract_whale_monitor::{
        aggregator::{aggregate_1s_buckets, rolling_window_stats},
        detector::detect_contract_whale_signal,
        discord_notifier::{
            build_contract_whale_discord_log_preview, build_contract_whale_discord_payload,
            evaluate_contract_whale_discord_gate, evaluate_contract_whale_discord_v3_gate,
            notify_contract_whale_discord_with_cooldown, validate_discord_webhook_url,
            ContractWhaleDiscordCooldownStore, ContractWhaleDiscordSettings,
        },
        impact_grade::{
            ContractEventImpactAssessment, ContractEventImpactGrade, ImpactGradeEvidence,
            ImpactGradeState,
        },
        normalizer::{normalize_binance_agg_trade, normalize_bitfinex_trade},
        types::{ContractWhaleDirection, ContractWhaleSeverity, ContractWhaleSignalType},
    },
    storage::contract_whale_repo::{ContractWhaleDiscordOutboxStatus, ContractWhaleRepo},
};

#[test]
fn cwm_discord_outbox_is_idempotent_and_retries_only_when_due() {
    let store = temp_store("cwm-discord-outbox");
    let signal = sample_s_signal();

    assert_eq!(
        store
            .enqueue_contract_whale_discord_outbox(std::slice::from_ref(&signal), signal.ts)
            .unwrap(),
        1
    );
    assert_eq!(
        store
            .enqueue_contract_whale_discord_outbox(std::slice::from_ref(&signal), signal.ts)
            .unwrap(),
        0
    );

    let claimed = store
        .claim_contract_whale_discord_outbox(20, signal.ts)
        .unwrap();
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].signal_id, signal.id);
    assert_eq!(claimed[0].attempts, 1);

    store
        .finish_contract_whale_discord_outbox(
            &signal.id,
            ContractWhaleDiscordOutboxStatus::Retry,
            Some(signal.ts + 1_000),
            None,
            Some("transient failure"),
        )
        .unwrap();
    assert!(store
        .claim_contract_whale_discord_outbox(20, signal.ts + 999)
        .unwrap()
        .is_empty());
    assert_eq!(
        store
            .claim_contract_whale_discord_outbox(20, signal.ts + 1_000)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn cwm_discord_outbox_stats_expose_pending_retry_dead_and_age() {
    let store = temp_store("cwm-discord-outbox-stats");
    let signal = sample_s_signal();
    store
        .enqueue_contract_whale_discord_outbox(std::slice::from_ref(&signal), signal.ts)
        .unwrap();
    let stats = store
        .contract_whale_discord_outbox_stats(signal.ts + 9_000)
        .unwrap();
    assert_eq!(stats.pending, 1);
    assert_eq!(stats.retrying, 0);
    assert_eq!(stats.failed, 0);
    assert_eq!(stats.oldest_pending_age_sec, 9);
}

#[tokio::test]
async fn cwm_discord_dry_run_generates_payload_without_real_send() {
    let store = temp_store("cwm-discord-dry-run");
    let signal = sample_s_signal();
    store.upsert_contract_whale_signal(&signal).unwrap();

    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let outcome = notify_contract_whale_discord_with_cooldown(
        &ContractWhaleDiscordSettings::dry_run_for_tests(),
        &signal,
        Some(store.clone()),
        &cooldown,
    )
    .await;

    assert!(outcome.eligible);
    assert!(!outcome.sent);
    assert!(outcome.dry_run);
    assert_eq!(outcome.reason, "dry_run");

    let stored = store
        .list_contract_whale_signals("BTC", Some(ContractWhaleSeverity::S), 10)
        .unwrap();
    assert_eq!(stored.len(), 1);
    assert!(stored[0].discord_eligible);
    assert!(!stored[0].discord_sent);
}

#[tokio::test]
async fn cwm_discord_rejects_high_single_exchange_by_default() {
    let signal = sample_single_exchange_high_signal();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let outcome = notify_contract_whale_discord_with_cooldown(
        &ContractWhaleDiscordSettings::dry_run_for_tests(),
        &signal,
        None,
        &cooldown,
    )
    .await;

    assert!(!outcome.eligible);
    assert!(!outcome.sent);
    assert_eq!(outcome.reason, "data_quality_low");
}

#[test]
fn cwm_discord_cooldown_blocks_same_direction_without_upgrade() {
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let signal = sample_s_signal();
    let now = signal.ts;

    let first = evaluate_contract_whale_discord_gate(&settings, &signal, &cooldown, now);
    assert!(first.allowed);
    assert_eq!(first.reason, "eligible");

    cooldown.record_sent(&signal, now);
    let mut repeated = signal.clone();
    repeated.id = "contract-whale:BTC:15:1700000060000:buy-repeat".to_string();
    repeated.ts = now + 9_000;
    let second = evaluate_contract_whale_discord_gate(&settings, &repeated, &cooldown, now + 9_000);

    assert!(!second.allowed);
    assert_eq!(second.reason, "cooldown");
}

#[test]
fn cwm_discord_allows_severity_upgrade_and_direction_reversal() {
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let now = 1_700_000_015_000;
    let mut critical = sample_s_signal();
    critical.id = "contract-whale:BTC:15:1700000015000:buy-critical".to_string();
    critical.severity = ContractWhaleSeverity::Critical;
    critical.score = 88;
    cooldown.record_sent(&critical, now);

    let mut upgraded = sample_s_signal();
    upgraded.id = "contract-whale:BTC:15:1700000020000:buy-s".to_string();
    let upgrade =
        evaluate_contract_whale_discord_gate(&settings, &upgraded, &cooldown, now + 60_000);
    assert!(upgrade.allowed);
    assert_eq!(upgrade.reason, "eligible");

    let mut reversed = upgraded.clone();
    reversed.id = "contract-whale:BTC:15:1700000020000:sell-s".to_string();
    reversed.direction = ContractWhaleDirection::Sell;
    reversed.signal_type = ContractWhaleSignalType::AggressiveSell;
    let reversal =
        evaluate_contract_whale_discord_gate(&settings, &reversed, &cooldown, now + 90_000);
    assert!(reversal.allowed);
    assert_eq!(reversal.reason, "eligible");
}

#[test]
fn cwm_discord_gate_reports_duplicate_low_score_and_data_quality_reasons() {
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let signal = sample_s_signal();
    cooldown.record_sent(&signal, signal.ts);

    let duplicate =
        evaluate_contract_whale_discord_gate(&settings, &signal, &cooldown, signal.ts + 10_000);
    assert!(!duplicate.allowed);
    assert_eq!(duplicate.reason, "duplicate");

    let mut low_score = sample_s_signal();
    low_score.id = "contract-whale-low-score".to_string();
    low_score.score = 69;
    let low_score_decision =
        evaluate_contract_whale_discord_gate(&settings, &low_score, &cooldown, low_score.ts);
    assert!(!low_score_decision.allowed);
    assert_eq!(low_score_decision.reason, "low_score");

    let mut low_quality = sample_s_signal();
    low_quality.id = "contract-whale-low-quality".to_string();
    low_quality.data_quality = 69;
    let low_quality_decision =
        evaluate_contract_whale_discord_gate(&settings, &low_quality, &cooldown, low_quality.ts);
    assert!(!low_quality_decision.allowed);
    assert_eq!(low_quality_decision.reason, "data_quality_low");
}

#[test]
fn cwm_v3_discord_gate_uses_confirmed_grade_not_legacy_rank() {
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let mut signal = sample_s_signal();
    signal.severity = ContractWhaleSeverity::Calm;
    signal.score = 1;
    signal.data_quality = 1;
    signal.discord_eligible = false;
    signal.discord_reason = "medium_or_low_display_only".to_string();
    let mut assessment = sample_v3_assessment(ContractEventImpactGrade::A);

    let unsafe_source = evaluate_contract_whale_discord_v3_gate(
        &settings,
        &signal,
        &assessment,
        &cooldown,
        signal.ts,
    );
    assert!(
        !unsafe_source.allowed,
        "canonical A cannot bypass source quality floors"
    );
    signal.severity = ContractWhaleSeverity::High;
    signal.score = 80;
    signal.data_quality = 70;
    let allowed = evaluate_contract_whale_discord_v3_gate(
        &settings,
        &signal,
        &assessment,
        &cooldown,
        signal.ts,
    );
    assert!(allowed.allowed);
    assert_eq!(allowed.reason, "v3_confirmed_grade");

    assessment.grade = ContractEventImpactGrade::B;
    let rejected = evaluate_contract_whale_discord_v3_gate(
        &settings,
        &signal,
        &assessment,
        &cooldown,
        signal.ts,
    );
    assert!(!rejected.allowed);
    assert_eq!(rejected.reason, "v3_grade_not_confirmed");

    assessment.grade = ContractEventImpactGrade::S;
    assessment.state = ImpactGradeState::Provisional;
    let provisional = evaluate_contract_whale_discord_v3_gate(
        &settings,
        &signal,
        &assessment,
        &cooldown,
        signal.ts,
    );
    assert!(!provisional.allowed);
    assert_eq!(provisional.reason, "v3_grade_not_confirmed");
}

#[test]
fn cwm_v3_discord_gate_keeps_operational_warmup_and_cooldown_safeguards() {
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let assessment = sample_v3_assessment(ContractEventImpactGrade::S);
    let mut warmup = sample_s_signal();
    warmup.discord_reason = "warmup_collect_only".to_string();
    let warmup_decision = evaluate_contract_whale_discord_v3_gate(
        &settings,
        &warmup,
        &assessment,
        &cooldown,
        warmup.ts,
    );
    assert!(!warmup_decision.allowed);
    assert_eq!(warmup_decision.reason, "warmup_collect_only");

    let sent = sample_s_signal();
    cooldown.record_sent(&sent, sent.ts);
    let mut repeated = sent.clone();
    repeated.id = "contract-whale-v3-repeat".to_string();
    let cooldown_decision = evaluate_contract_whale_discord_v3_gate(
        &settings,
        &repeated,
        &assessment,
        &cooldown,
        sent.ts + 1_000,
    );
    assert!(!cooldown_decision.allowed);
    assert_eq!(cooldown_decision.reason, "cooldown");
}

#[test]
fn cwm_discord_gate_allows_primary_source_high_override() {
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let mut signal = sample_single_exchange_high_signal();
    signal.id = "contract-whale-primary-high".to_string();
    signal.severity = ContractWhaleSeverity::High;
    signal.score = 54;
    signal.data_quality = 70;
    signal.discord_eligible = true;
    signal.discord_reason = "high_primary_source_extreme".to_string();

    let decision = evaluate_contract_whale_discord_gate(&settings, &signal, &cooldown, signal.ts);
    assert!(decision.allowed);
    assert_eq!(decision.reason, "eligible");
}

#[test]
fn cwm_discord_gate_allows_btc_high_without_multi_exchange_score_gate() {
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let mut signal = sample_single_exchange_high_signal();
    signal.id = "contract-whale-btc-high".to_string();
    signal.severity = ContractWhaleSeverity::High;
    signal.score = 70;
    signal.data_quality = 70;
    signal.discord_eligible = true;
    signal.discord_reason = "btc_high_gate".to_string();

    let decision = evaluate_contract_whale_discord_gate(&settings, &signal, &cooldown, signal.ts);
    assert!(decision.allowed);
    assert_eq!(decision.reason, "eligible");
}

#[test]
fn cwm_discord_gate_keeps_btc_medium_contract_signals_observe_only() {
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let mut signal = sample_signal_variant(
        ContractWhaleSeverity::Medium,
        ContractWhaleSignalType::AggressiveBuy,
        ContractWhaleDirection::Buy,
        "medium observe only",
        0.31,
    );
    signal.id = "contract-whale-btc-medium-all-push".to_string();
    signal.severity = ContractWhaleSeverity::Medium;
    signal.score = 42;
    signal.data_quality = 70;
    signal.discord_eligible = false;
    signal.discord_reason = "medium_observe_only".to_string();

    let decision = evaluate_contract_whale_discord_gate(&settings, &signal, &cooldown, signal.ts);
    assert!(!decision.allowed);
    assert_eq!(decision.reason, "observe_only");
}

#[test]
fn cwm_discord_gate_only_allows_major_legacy_impact_levels() {
    let settings = live_settings_for_tests();

    for level in ["A", "S"] {
        let cooldown = ContractWhaleDiscordCooldownStore::new();
        let signal = sample_medium_impact_signal(level, 80);
        let decision =
            evaluate_contract_whale_discord_gate(&settings, &signal, &cooldown, signal.ts);

        assert!(decision.allowed, "impact level {level} should be allowed");
        assert_eq!(decision.reason, "eligible");
    }

    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let signal = sample_medium_impact_signal("B", 80);
    let decision = evaluate_contract_whale_discord_gate(&settings, &signal, &cooldown, signal.ts);
    assert!(
        !decision.allowed,
        "B is inbox-only and must not be delivered"
    );
    assert_eq!(decision.reason, "observe_only");
}

#[test]
fn cwm_discord_gate_keeps_medium_c_impact_observe_only() {
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let signal = sample_medium_impact_signal("C", 80);

    let decision = evaluate_contract_whale_discord_gate(&settings, &signal, &cooldown, signal.ts);

    assert!(!decision.allowed);
    assert_eq!(decision.reason, "c_grade_display_only");
}

#[test]
fn cwm_discord_gate_does_not_use_lifecycle_volume_to_push_sub_30k_eth() {
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let mut signal = sample_medium_impact_signal("S", 80);
    signal.id = "contract-whale:ETH:15:1700000015000:impact-s".to_string();
    signal.symbol = "ETH".to_string();
    signal.base_asset = "ETH".to_string();
    signal.quantity_unit = "ETH".to_string();
    signal.total_volume_btc = 6_855.0;
    signal.total_volume = 6_855.0;
    signal.net_volume_btc = -3_979.0;
    signal.net_volume = -3_979.0;
    signal.total_notional_usd = 12_000_000.0;
    signal.order_price_usd = Some(1_750.0);
    signal.current_market_price_usd = Some(1_750.0);
    signal.event_lifecycle.volume_accumulated = 40_000.0;

    let decision = evaluate_contract_whale_discord_gate(&settings, &signal, &cooldown, signal.ts);
    assert!(!decision.allowed);
    assert_eq!(decision.reason, "low_score");
}

#[test]
fn cwm_discord_gate_blocks_medium_impact_when_quality_or_warmup_blocks() {
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let low_quality = sample_medium_impact_signal("B", 60);

    let low_quality_decision =
        evaluate_contract_whale_discord_gate(&settings, &low_quality, &cooldown, low_quality.ts);

    assert!(!low_quality_decision.allowed);
    assert_eq!(low_quality_decision.reason, "data_quality_low");

    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let mut warmup = sample_medium_impact_signal("B", 80);
    warmup.discord_eligible = false;
    warmup.discord_reason = "warmup_collect_only".to_string();

    let warmup_decision =
        evaluate_contract_whale_discord_gate(&settings, &warmup, &cooldown, warmup.ts);

    assert!(!warmup_decision.allowed);
    assert_eq!(warmup_decision.reason, "warmup_collect_only");
}

#[test]
fn cwm_discord_gate_dedupes_medium_impact_level_signals() {
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let signal = sample_medium_impact_signal("A", 80);

    let first = evaluate_contract_whale_discord_gate(&settings, &signal, &cooldown, signal.ts);
    assert!(first.allowed);

    cooldown.record_sent(&signal, signal.ts);
    let duplicate =
        evaluate_contract_whale_discord_gate(&settings, &signal, &cooldown, signal.ts + 1_000);

    assert!(!duplicate.allowed);
    assert_eq!(duplicate.reason, "duplicate");
}

#[test]
fn cwm_discord_gate_still_rejects_non_btc_medium_contract_signals() {
    let settings = live_settings_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let mut signal = sample_single_exchange_high_signal();
    signal.id = "contract-whale-eth-medium-display-only".to_string();
    signal.symbol = "ETH".to_string();
    signal.severity = ContractWhaleSeverity::Medium;
    signal.score = 95;
    signal.data_quality = 95;
    signal.discord_eligible = true;
    signal.discord_reason = "medium_or_low_display_only".to_string();

    let decision = evaluate_contract_whale_discord_gate(&settings, &signal, &cooldown, signal.ts);
    assert!(!decision.allowed);
    assert_eq!(decision.reason, "observe_only");
}

#[test]
fn cwm_discord_payload_uses_safe_final_fields_only() {
    let mut signal = sample_s_signal();
    signal.oi_change_5m_btc = Some(900.0);
    signal.oi_change_pct = Some(1.2);
    signal.oi_bias = Some("rising".to_string());
    signal.funding_rate = Some(0.00018);
    signal.funding_bias = Some("long".to_string());
    let payload = build_contract_whale_discord_payload(&signal);
    let text = payload.to_string();

    assert!(text.contains("contract_whale_flow"));
    assert!(text.contains("Risk Score"));
    assert!(text.contains("Data Quality"));
    assert!(text.contains("OI Change"));
    assert!(text.contains("Funding"));
    assert!(text.contains("OI 上升"));
    assert!(text.contains("偏多"));
    assert!(!text.contains("rawPayload"));
    assert!(!text.contains("webhook"));
    assert!(!text.contains("token"));
    assert!(!text.contains("evidence"));
    assert!(!text.contains("markout"));
    assert!(!text.contains("discordEligible"));
    assert!(!text.contains("discordSent"));

    let mut eth_signal = signal.clone();
    eth_signal.symbol = "ETH".to_string();
    eth_signal.base_asset = "ETH".to_string();
    eth_signal.quantity_unit = "ETH".to_string();
    eth_signal.id = "contract-whale:ETH:15:1700000015000:buy".to_string();
    eth_signal.total_volume_btc = 6_855.0;
    eth_signal.total_volume = 6_855.0;
    eth_signal.net_volume_btc = -3_979.0;
    eth_signal.net_volume = -3_979.0;
    eth_signal.total_notional_usd = 12_000_000.0;
    eth_signal.order_price_usd = Some(1_750.0);
    eth_signal.current_market_price_usd = Some(1_750.0);
    let eth_payload = build_contract_whale_discord_payload(&eth_signal).to_string();
    let eth_preview = build_contract_whale_discord_log_preview(&eth_signal);
    assert!(eth_payload.contains("ETH 主力合约异动"));
    assert!(!eth_payload.contains("BTC 主力合约异动"));
    assert!(eth_payload.contains("6855 ETH"));
    assert!(eth_payload.contains("-3979 ETH"));
    assert!(!eth_payload.contains("6855 BTC"));
    assert!(eth_preview.contains("ETH CWM S级"));
}

#[test]
fn cwm_discord_payload_snapshots_cover_core_signal_language() {
    let cases = [
        (
            sample_s_signal(),
            ["S级", "主力拉盘 / Aggressive Buy", "主动买入", "15s"],
        ),
        (
            sample_signal_variant(
                ContractWhaleSeverity::Critical,
                ContractWhaleSignalType::AggressiveSell,
                ContractWhaleDirection::Sell,
                "多平台主动卖出爆发，疑似主力合约砸盘",
                -0.24,
            ),
            ["Critical", "主力砸盘 / Aggressive Sell", "主动卖出", "15s"],
        ),
        (
            sample_signal_variant(
                ContractWhaleSeverity::Critical,
                ContractWhaleSignalType::DownsideAbsorption,
                ContractWhaleDirection::Absorption,
                "主动卖出放大但价格未明显下跌，疑似下方承接吸收",
                -0.02,
            ),
            ["Critical", "空头打不动 / 下方吸收", "卖出被吸收", "15s"],
        ),
        (
            sample_signal_variant(
                ContractWhaleSeverity::High,
                ContractWhaleSignalType::UpsideSuppression,
                ContractWhaleDirection::Suppression,
                "主动买入放大但价格未明显上涨，疑似上方卖盘压制",
                0.02,
            ),
            ["High", "多头打不动 / 上方压制", "买入被压制", "15s"],
        ),
    ];

    for (signal, expected_text) in cases {
        let payload = build_contract_whale_discord_payload(&signal);
        let text = payload.to_string();

        assert!(text.contains("BTC"));
        assert!(text.contains("Symbol"));
        assert!(text.contains("Direction"));
        assert!(text.contains("Window"));
        assert!(text.contains("Total Volume"));
        assert!(text.contains("Notional"));
        assert!(text.contains("Dominance"));
        assert!(text.contains("Exchanges"));
        assert!(text.contains("Price Move"));
        assert!(text.contains("binance"));
        assert!(text.contains("bitfinex"));
        for expected in expected_text {
            assert!(text.contains(expected), "missing `{expected}` in {text}");
        }
        assert!(!text.contains("discordEligible"));
        assert!(!text.contains("discordSent"));
    }
}

#[tokio::test]
async fn cwm_discord_dry_run_and_cooldown_outcomes_have_clear_operator_copy() {
    let dry_run_signal = sample_s_signal();
    let dry_run_preview = build_contract_whale_discord_log_preview(&dry_run_signal);

    assert!(dry_run_preview.contains("BTC CWM S级"));
    assert!(dry_run_preview.contains("score="));
    assert!(dry_run_preview.contains("dataQuality="));
    assert!(!dry_run_preview.contains("webhook"));
    assert!(!dry_run_preview.contains("token"));

    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let settings = live_settings_for_tests();
    cooldown.record_sent(&dry_run_signal, dry_run_signal.ts);
    let mut repeated = dry_run_signal.clone();
    repeated.id = "contract-whale:BTC:15:1700000020000:buy-repeat".to_string();
    repeated.ts = dry_run_signal.ts + 9_000;

    let decision =
        evaluate_contract_whale_discord_gate(&settings, &repeated, &cooldown, repeated.ts);
    assert!(!decision.allowed);
    assert_eq!(decision.reason, "cooldown");
}

#[test]
fn cwm_discord_rate_control_uses_semantic_tier_windows() {
    let settings = live_settings_for_tests();

    let alert_cooldown = ContractWhaleDiscordCooldownStore::new();
    let mut alert = sample_single_exchange_high_signal();
    alert.id = "contract-whale:BTC:15:1700000015000:alert-high".to_string();
    alert.severity = ContractWhaleSeverity::High;
    alert.score = 70;
    alert.data_quality = 70;
    alert.discord_eligible = true;
    alert.discord_reason = "btc_high_gate".to_string();
    alert_cooldown.record_sent(&alert, alert.ts);

    let mut alert_repeat = alert.clone();
    alert_repeat.id = "contract-whale:BTC:15:1700000025000:alert-high-repeat".to_string();
    alert_repeat.ts = alert.ts + 10_000;
    let alert_decision = evaluate_contract_whale_discord_gate(
        &settings,
        &alert_repeat,
        &alert_cooldown,
        alert_repeat.ts,
    );
    assert!(!alert_decision.allowed);
    assert_eq!(alert_decision.reason, "cooldown");

    let execution_cooldown = ContractWhaleDiscordCooldownStore::new();
    let execution = sample_s_signal();
    execution_cooldown.record_sent(&execution, execution.ts);

    let mut execution_repeat = execution.clone();
    execution_repeat.id = "contract-whale:BTC:15:1700000025000:execution-repeat".to_string();
    execution_repeat.ts = execution.ts + 10_000;
    let execution_decision = evaluate_contract_whale_discord_gate(
        &settings,
        &execution_repeat,
        &execution_cooldown,
        execution_repeat.ts,
    );
    assert!(execution_decision.allowed, "{execution_decision:?}");
    assert_eq!(execution_decision.reason, "eligible");
}

#[test]
fn cwm_discord_webhook_validation_allows_only_discord_https_webhooks() {
    assert!(
        validate_discord_webhook_url("https://discord.com/api/webhooks/1234567890/abcdef").is_ok()
    );
    assert!(
        validate_discord_webhook_url("https://discordapp.com/api/webhooks/1234567890/abcdef")
            .is_ok()
    );
    assert!(
        validate_discord_webhook_url("http://discord.com/api/webhooks/1234567890/abcdef").is_err()
    );
    assert!(
        validate_discord_webhook_url("https://127.0.0.1/api/webhooks/1234567890/abcdef").is_err()
    );
    assert!(validate_discord_webhook_url("https://discord.com/channels/123").is_err());
}

fn sample_s_signal() -> btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleSignal
{
    let now = 1_700_000_015_000;
    let trades = vec![
        normalize_binance_agg_trade(now - 1_000, 70_000.0, 3_200.0, false).unwrap(),
        normalize_bitfinex_trade(now - 1_000, 70_000.0, 430.0).unwrap(),
        normalize_binance_agg_trade(now - 1_000, 70_000.0, 500.0, true).unwrap(),
    ];
    let buckets = aggregate_1s_buckets(&trades);
    let mut stats = rolling_window_stats(&buckets, "BTC", 15, now, Some(0.31), Some(10.4), 94)
        .expect("window stats");
    stats.percentile_level = Some(99.9);
    stats.multi_exchange_confirmed = true;
    let mut signal = detect_contract_whale_signal(&stats).expect("signal");
    signal.severity = ContractWhaleSeverity::S;
    signal.score = 94;
    signal.impact_level = None;
    signal.signal_level = None;
    signal.signal_label = None;
    signal.normalized_strength = None;
    signal.impact_score = None;
    signal.impact_z_score = None;
    signal.discord_eligible = true;
    signal.discord_reason = "critical_or_s_gate".to_string();
    signal
}

fn sample_v3_assessment(grade: ContractEventImpactGrade) -> ContractEventImpactAssessment {
    ContractEventImpactAssessment {
        event_id: "contract-whale-v3-event".to_string(),
        episode_id: "contract-whale-v3-episode".to_string(),
        symbol: "BTC".to_string(),
        grade_version: "v3".to_string(),
        grade,
        state: ImpactGradeState::Confirmed,
        status: btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::AssessmentStatus::Graded,
        reason_codes: vec!["test".to_string()],
        assessed_at_ms: 1_700_000_015_000,
        evidence: ImpactGradeEvidence {
            volume_rating: None,
            behavior_rating: None,
            assessment_inputs: None,
            grade_checks: None,
            next_tier_missing: None,
            tail_support: None,
            shadow_assessment: None,
            data_quality: 95,
            peak_window_volume_btc: Some(3_000.0),
            robust_percentile: Some(99.9),
            robust_z: Some(4.2),
            abs_price_move_pct: Some(1.2),
            oi_change_pct: Some(0.8),
            live_liquidation_btc: Some(2_000.0),
            live_liquidation_notional_usd: Some(140_000_000.0),
            unique_turnover_btc: Some(3_000.0),
            unique_turnover_notional_usd: Some(210_000_000.0),
            confirmed_source_count: 2,
            baseline_sample_count: 100,
            baseline_context: None,
            materiality_policy: None,
            tail_required_samples: None,
            flow_anomaly_score: Some(95.0),
            market_impact_score: Some(90.0),
            confidence_score: Some(98.0),
        },
    }
}

#[tokio::test]
async fn main_force_v3_payload_uses_canonical_grade_not_detector_severity() {
    let mut settings = live_settings_for_tests();
    settings.dry_run = true;
    let mut signal = sample_s_signal();
    signal.score = 37;
    signal.severity = ContractWhaleSeverity::Medium;
    let outcome = btc_toxic_flow_monitor_rs::contract_whale_monitor::discord_notifier::notify_contract_whale_discord_v3(
        &settings, &signal, &sample_v3_assessment(ContractEventImpactGrade::A), None,
        &ContractWhaleDiscordCooldownStore::new()).await;
    let payload = outcome.payload.unwrap();
    assert!(payload["content"].as_str().unwrap().contains("异动 A:"));
    assert!(payload["embeds"][0]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .any(|field| field["name"] == "Event Grade" && field["value"] == "A"));
}

#[test]
fn main_force_canonical_a_ignores_legacy_rank_but_keeps_quality_and_warmup() {
    let settings = ContractWhaleDiscordSettings::dry_run_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    let mut signal = sample_s_signal();
    let assessment = sample_v3_assessment(ContractEventImpactGrade::A);
    signal.score = 37;
    signal.severity = ContractWhaleSeverity::Medium;
    let decision = evaluate_contract_whale_discord_v3_gate(
        &settings,
        &signal,
        &assessment,
        &cooldown,
        signal.ts,
    );
    assert!(decision.allowed, "{:?}", decision);
    assert_eq!(decision.reason, "dry_run");
    signal.data_quality = 69;
    assert!(
        !evaluate_contract_whale_discord_v3_gate(
            &settings,
            &signal,
            &assessment,
            &cooldown,
            signal.ts
        )
        .allowed
    );
    signal.data_quality = 95;
    signal.discord_reason = "warmup_collect_only".into();
    assert!(
        !evaluate_contract_whale_discord_v3_gate(
            &settings,
            &signal,
            &assessment,
            &cooldown,
            signal.ts
        )
        .allowed
    );
}

fn sample_single_exchange_high_signal(
) -> btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleSignal {
    let mut signal = sample_s_signal();
    signal.id = "contract-whale:BTC:15:1700000015000:single-exchange-high".to_string();
    signal.severity = ContractWhaleSeverity::High;
    signal.score = 80;
    signal.data_quality = 69;
    signal.discord_eligible = true;
    signal.discord_reason = "high_without_discord_confirmation".to_string();
    signal.multi_exchange_confirmed = false;
    signal.exchanges.truncate(1);
    signal
}

fn sample_signal_variant(
    severity: ContractWhaleSeverity,
    signal_type: ContractWhaleSignalType,
    direction: ContractWhaleDirection,
    final_result: &str,
    price_move_pct: f64,
) -> btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleSignal {
    let mut signal = sample_s_signal();
    signal.id = format!("contract-whale:BTC:15:{}:{:?}", signal.ts, signal_type);
    signal.severity = severity;
    signal.impact_level = None;
    signal.signal_level = None;
    signal.signal_label = None;
    signal.normalized_strength = None;
    signal.impact_score = None;
    signal.impact_z_score = None;
    signal.signal_type = signal_type;
    signal.direction = direction;
    signal.final_result = final_result.to_string();
    signal.price_move_pct = Some(price_move_pct);
    signal.score = match severity {
        ContractWhaleSeverity::High => 86,
        ContractWhaleSeverity::Critical => 88,
        ContractWhaleSeverity::S => 94,
        ContractWhaleSeverity::Medium | ContractWhaleSeverity::Calm => 70,
    };
    if matches!(
        direction,
        ContractWhaleDirection::Sell | ContractWhaleDirection::Absorption
    ) {
        signal.net_volume_btc = -signal.net_volume_btc.abs();
        signal.net_volume = signal.net_volume_btc;
    }
    signal
}

fn sample_medium_impact_signal(
    impact_level: &str,
    data_quality: u8,
) -> btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleSignal {
    let mut signal = sample_signal_variant(
        ContractWhaleSeverity::Medium,
        ContractWhaleSignalType::AggressiveBuy,
        ContractWhaleDirection::Buy,
        "medium impact level signal",
        0.31,
    );
    signal.id = format!("contract-whale:BTC:15:{}:impact-{impact_level}", signal.ts);
    signal.score = 70;
    signal.data_quality = data_quality;
    signal.discord_eligible = impact_level != "C" && data_quality >= 70;
    signal.discord_reason = if signal.discord_eligible {
        "impact_level_gate".to_string()
    } else {
        "medium_observe_only".to_string()
    };
    signal.discord_would_send = signal.discord_eligible;
    signal.impact_level = Some(impact_level.to_string());
    signal.signal_level = Some(
        match impact_level {
            "S" => "S",
            "A" => "L3",
            "B" => "L2",
            _ => "L1",
        }
        .to_string(),
    );
    signal.signal_label = Some(
        match impact_level {
            "S" => "SHOCK IMPACT EVENT",
            "A" => "HIGH IMPACT EVENT",
            "B" => "MEDIUM IMPACT EVENT",
            _ => "LOW IMPACT EVENT",
        }
        .to_string(),
    );
    signal.normalized_strength = Some(
        match impact_level {
            "S" => "EXTREME",
            "A" => "HIGH",
            "B" => "MEDIUM",
            _ => "LOW",
        }
        .to_string(),
    );
    signal.impact_score = Some(match impact_level {
        "S" => 6.0,
        "A" => 3.5,
        "B" => 2.0,
        _ => 1.0,
    });
    signal.impact_z_score = Some(match impact_level {
        "S" => 4.0,
        "A" => 2.8,
        "B" => 1.8,
        _ => 0.5,
    });
    signal
}

fn live_settings_for_tests() -> ContractWhaleDiscordSettings {
    let mut settings = ContractWhaleDiscordSettings::dry_run_for_tests();
    settings.dry_run = false;
    settings.webhook_url = Some("https://discord.com/api/webhooks/1234567890/abcdef".to_string());
    settings
}

#[test]
fn c_grade_cannot_bypass_notification_policy_with_high_legacy_severity() {
    for symbol in ["BTC", "ETH"] {
        let mut signal = sample_s_signal();
        signal.symbol = symbol.into();
        signal.impact_level = Some("C".into());
        let decision = evaluate_contract_whale_discord_gate(
            &live_settings_for_tests(), &signal, &ContractWhaleDiscordCooldownStore::new(), signal.ts,
        );
        assert!(!decision.allowed, "{symbol} C must not use high severity as an override");
        assert_eq!(decision.reason, "c_grade_display_only");
    }
}

#[tokio::test]
async fn c_grade_blocks_a_queued_event_after_canonical_grade_refresh() {
    use btc_toxic_flow_monitor_rs::{
        contract_whale_monitor::{config::contract_whale_runtime_config,
            discord_notifier::notify_contract_whale_event_tape},
        storage::ContractEventGradeRepo,
    };
    let mut signal = sample_medium_impact_signal("A", 100);
    let configured=contract_whale_runtime_config().impact_grade_v3.grade_version.clone();
    signal.impact_grade_version = Some(btc_toxic_flow_monitor_rs::contract_whale_monitor::volume_grade::canonical_grade_version("BTC",&configured));
    let store = temp_store("queued-c-grade-policy");
    store.upsert_contract_whale_signals(&[signal.clone()]).unwrap();
    let mut assessment = sample_v3_assessment(ContractEventImpactGrade::C);
    assessment.event_id = signal.id.clone();
    assessment.episode_id = signal.id.clone();
    assessment.grade_version = configured;
    assessment.evidence.baseline_context = Some(serde_json::from_value(serde_json::json!({
        "windowSec":signal.window_sec,"thresholdProfile":signal.threshold_profile,
        "requiredSamples":100,"lookbackFromMs":0,"lookbackToMs":signal.ts-1,
        "policyVersion":"window_population_7d_v1"
    })).unwrap());
    let assessment=btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_grade::assess_btc_behavior_grade(&assessment,&signal,&[],signal.ts+1);
    let end=(signal.ts+1)/1000*1000;
    let buckets=(0..300).map(|i|btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractFlowBucket{
        ts_bucket:end-300000+i*1000,exchange:"binance".into(),symbol:"BTC".into(),
        buy_volume_btc:2.0/3.0,sell_volume_btc:1.0/3.0,trade_count:2,..Default::default()
    }).collect::<Vec<_>>();
    let assessment=btc_toxic_flow_monitor_rs::contract_whale_monitor::volume_grade::apply_volume_grade(&assessment,&signal,&buckets,signal.ts+1);
    assert_eq!(assessment.grade,ContractEventImpactGrade::C);
    ContractEventGradeRepo::new(store.clone()).freeze_volume_assessment(&signal,&assessment, signal.ts+1).unwrap();
    let result = notify_contract_whale_event_tape(
        &ContractWhaleDiscordSettings::dry_run_for_tests(), &signal, Some(store),
        &ContractWhaleDiscordCooldownStore::new(), signal.ts - 1,
    ).await;
    assert!(!result.eligible && !result.sent);
    assert_eq!(result.reason, "c_grade_display_only");
}
