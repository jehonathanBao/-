#![recursion_limit = "512"]

use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    behavior_grade::assess_btc_behavior_grade,
    impact_grade::{
        assess_contract_impact_episode, ContractEventImpactAssessment,
        ContractEventImpactGrade as Grade, ContractImpactEpisode,
    },
    types::ContractWhaleSignal,
    ContractWhaleRuntimeConfig,
};
use btc_toxic_flow_monitor_rs::storage::contract_whale_repo::ContractWhaleRepo;

const END: i64 = 1_791_234_000_000;

fn row(id: &str, end: i64) -> ContractWhaleSignal {
    serde_json::from_value(serde_json::json!({
        "id":id,"ts":end-1,"symbol":"BTC","windowSec":60,
        "signalType":"aggressive_buy","direction":"buy","severity":"high","score":90,
        "totalVolumeBtc":100.0,"netVolumeBtc":60.0,"totalNotionalUsd":8_000_000.0,
        "dominance":0.8,"orderPriceUsd":80_000.0,"priceMovePct":0.15,
        "priceResponseType":"trend_follow_up","priceResponseTypeV2":"trend_follow_up",
        "flowDirection":"buy_dominant","mainExchange":"binance","activeContractSources":["binance"],
        "exchanges":[],"dataQuality":95,"discordEligible":false,"discordSent":false,
        "discordReason":"candidate","finalResult":"candidate",
        "readOnly":true,"analysisOnly":true,"executionEnabled":false,
        "spotConfirmation":{"status":"confirmed","confirmationType":"confirms_contract_direction",
            "score":80,"latestSignalAt":end-1},
        "sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":60,
            "observedBins":6,"expectedBins":6,"baselineBins":120,"coverage":1.0,
            "alignedBinFraction":1.0,"netParticipation":0.6,"anomalyPercentile":99.0,
            "status":"candidate","attribution":"persistent_buy_pressure_unattributed"}
    }))
    .unwrap()
}

fn legacy(end: i64, extreme: bool) -> ContractEventImpactAssessment {
    assess_contract_impact_episode(
        &ContractImpactEpisode {
            episode_id: "legacy-episode".into(),
            symbol: "BTC".into(),
            start_time_ms: end - 60_000,
            end_time_ms: end,
            source_event_ids: vec!["legacy-source".into()],
            peak_window_volume_btc: 100_000.0,
            total_volume_btc: 100_000.0,
            total_notional_usd: 8_000_000_000.0,
            net_volume_btc: 60_000.0,
            unique_turnover_btc: extreme.then_some(100_000.0),
            unique_turnover_notional_usd: extreme.then_some(8_000_000_000.0),
            live_liquidation_btc: None,
            live_liquidation_notional_usd: None,
            peak_abs_price_move_pct: Some(2.0),
            peak_abs_oi_change_pct: None,
            confirmed_sources: vec!["binance".into(), "bitfinex".into()],
            data_quality: 95,
            robust_percentile: Some(100.0),
            robust_z: Some(9.0),
            baseline_sample_count: 100_000,
            baseline_context: None,
            volume_basis: Some("raw_deduplicated".into()),
        },
        &ContractWhaleRuntimeConfig::default(),
        end,
    )
}

fn assess(
    source: &ContractWhaleSignal,
    history: &[ContractWhaleSignal],
) -> ContractEventImpactAssessment {
    assess_btc_behavior_grade(
        &legacy(source.ts + 1, false),
        source,
        history,
        source.ts + 2,
    )
}

use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    behavior_grade::prepare_behavior_phase_for_delivery,
    behavior_process::{build_behavior_processes, BehaviorProcessState, BehaviorProcessTransition},
    discord_notifier::{
        build_contract_whale_discord_payload, evaluate_contract_whale_event_tape_gate,
        ContractWhaleDiscordCooldownStore, ContractWhaleDiscordSettings,
    },
};

fn candidate() -> (ContractWhaleSignal, BehaviorProcessTransition) {
    let mut source = row("candidate", END);
    source.total_volume_btc = 1000.0;
    source.net_volume_btc = 600.0;
    source.total_notional_usd = 80_000_000.0;
    let process = build_behavior_processes(&[source.clone()], END + 1).remove(0);
    assert_eq!(process.state, BehaviorProcessState::Waiting);
    (
        source,
        BehaviorProcessTransition {
            process,
            transition_key: "test".into(),
            fresh_independent_windows: 1,
        },
    )
}

#[test]
fn btc_candidate_alert_prepares_own_b_as_unconfirmed_phase() {
    let (source, transition) = candidate();
    let grade = assess(&source, &[]);
    assert_eq!(grade.grade, Grade::B);
    let outbound =
        prepare_behavior_phase_for_delivery(&source, &transition, &source, Some(&grade), END + 1)
            .expect(
                "a qualified B must be deliverable as a candidate, without promoting its grade",
            );
    assert_eq!(outbound.impact_level.as_deref(), Some("B"));
    assert!(outbound.final_result.contains("候选预警（尚未确认）"));
    let mut settings = ContractWhaleDiscordSettings::dry_run_for_tests();
    settings.enabled = true;
    let decision = evaluate_contract_whale_event_tape_gate(
        &settings,
        &outbound,
        &ContractWhaleDiscordCooldownStore::default(),
        END - 120_000,
        END + 1,
    );
    assert!(decision.allowed, "{}", decision.reason);
    let payload = build_contract_whale_discord_payload(&outbound);
    assert!(payload["content"]
        .as_str()
        .unwrap()
        .contains("B 级行为候选预警"));
    let fields = payload["embeds"][0]["fields"].as_array().unwrap();
    assert!(fields
        .iter()
        .any(|f| f["name"] == "评级状态" && f["value"].as_str().unwrap().contains("行为尚未确认")));
}

#[test]
fn btc_candidate_alert_once_per_process_then_independent_confirmation() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_process::BehaviorProcessTracker;
    let (source, _) = candidate();
    let mut tracker = BehaviorProcessTracker::default();
    tracker.initialize_session(END - 120_000);
    let first = tracker
        .preview_with_candidates(source.clone(), END + 1)
        .unwrap();
    assert_eq!(first.process.state, BehaviorProcessState::Waiting);
    assert!(!first.process.state.is_actionable());
    assert!(
        tracker
            .preview_with_candidates(source.clone(), END + 2)
            .is_some(),
        "retry before durable enqueue"
    );
    tracker.acknowledge(&first.transition_key, END + 2);
    assert!(tracker
        .preview_with_candidates(source.clone(), END + 3)
        .is_none());
    let mut overlap = source.clone();
    overlap.id = "overlap".into();
    overlap.ts += 1_000;
    assert!(
        tracker
            .preview_with_candidates(overlap, END + 1_001)
            .is_none(),
        "overlap cannot spam candidates"
    );
    let mut next = source.clone();
    next.id = "confirmation".into();
    next.ts += 60_000;
    let confirmed = tracker
        .preview_with_candidates(next.clone(), END + 60_001)
        .unwrap();
    assert_eq!(confirmed.process.state, BehaviorProcessState::Confirmed);
    assert_ne!(first.transition_key, confirmed.transition_key);
    let grade = assess(&next, &[source.clone()]);
    assert_eq!(grade.grade, Grade::A);
    let a =
        prepare_behavior_phase_for_delivery(&next, &confirmed, &next, Some(&grade), END + 60_001)
            .unwrap();
    assert!(
        evaluate_contract_whale_event_tape_gate(
            &ContractWhaleDiscordSettings::dry_run_for_tests(),
            &a,
            &ContractWhaleDiscordCooldownStore::default(),
            END - 120_000,
            END + 60_001
        )
        .allowed
    );
    let bgrade = assess(&source, &[]);
    let b = prepare_behavior_phase_for_delivery(&source, &first, &source, Some(&bgrade), END + 1)
        .unwrap();
    let phase=btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_process::behavior_phase_metadata;
    assert_ne!(phase(&a).unwrap().alias, phase(&b).unwrap().alias);
}

#[test]
fn btc_candidate_alert_boot_history_unqualified_and_expired_stay_silent() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_process::BehaviorProcessTracker;
    let (source, _) = candidate();
    let mut tracker = BehaviorProcessTracker::default();
    tracker.bootstrap(&[source.clone()], END + 1);
    assert!(tracker
        .preview_with_candidates(source.clone(), END + 2)
        .is_none());
    let mut tracker = BehaviorProcessTracker::default();
    tracker.initialize_session(END - 120_000);
    let mut no_pattern = source.clone();
    no_pattern.sustained_flow = None;
    assert!(tracker
        .preview_with_candidates(no_pattern, END + 1)
        .is_none());
    assert!(tracker
        .preview_with_candidates(source, END + 180_002)
        .is_none());
}

#[test]
fn btc_candidate_alert_rejects_wrong_source_process_downgrade_and_staleness() {
    let (source, transition) = candidate();
    let grade = assess(&source, &[]);
    let outbound =
        prepare_behavior_phase_for_delivery(&source, &transition, &source, Some(&grade), END + 1)
            .unwrap();
    let mut settings = ContractWhaleDiscordSettings::dry_run_for_tests();
    settings.enabled = true;
    let cooldown = ContractWhaleDiscordCooldownStore::default();
    let allowed = |row: &ContractWhaleSignal, boot, at| {
        evaluate_contract_whale_event_tape_gate(&settings, row, &cooldown, boot, at).allowed
    };
    assert!(allowed(&outbound, END - 120_000, END + 1));
    for index in 0..9 {
        let mut wrong = outbound.clone();
        match index {
            0 => wrong.impact_level = Some("C".into()),
            1 => wrong.impact_level = Some("A".into()), // a waiting marker cannot claim confirmed A
            2 => wrong.impact_grade_version = Some("legacy".into()),
            3 => wrong.data_quality = 69,
            4 => wrong.discord_reason = "warmup_collect_only".into(),
            5 => {
                wrong
                    .impact_evidence
                    .as_mut()
                    .unwrap()
                    .behavior_rating
                    .as_mut()
                    .unwrap()
                    .source_event_id = "borrowed".into()
            }
            6 => {
                wrong
                    .impact_evidence
                    .as_mut()
                    .unwrap()
                    .behavior_rating
                    .as_mut()
                    .unwrap()
                    .process_id = Some("borrowed".into())
            }
            7 => {
                wrong
                    .impact_evidence
                    .as_mut()
                    .unwrap()
                    .behavior_rating
                    .as_mut()
                    .unwrap()
                    .latest_window_qualified = false
            }
            _ => wrong
                .impact_evidence
                .as_mut()
                .unwrap()
                .behavior_rating
                .as_mut()
                .unwrap()
                .contradicting_evidence
                .push("spot_contract_divergence".into()),
        }
        assert!(!allowed(&wrong, END - 120_000, END + 1), "mutation {index}");
    }
    assert!(!allowed(&outbound, END, END + 1));
    assert!(!allowed(&outbound, END - 120_000, END + 180_002));
    let mut wrong_grade = grade;
    wrong_grade.event_id = "other".into();
    assert!(prepare_behavior_phase_for_delivery(
        &source,
        &transition,
        &source,
        Some(&wrong_grade),
        END + 1
    )
    .is_none());
}

#[test]
fn btc_candidate_alert_durable_phase_keys_preserve_upgrade_and_receipts() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_process::BehaviorProcessTracker;
    use btc_toxic_flow_monitor_rs::storage::contract_whale_repo::ContractWhaleDiscordOutboxStatus;
    use btc_toxic_flow_monitor_rs::storage::SqliteStore;
    let path = std::env::temp_dir().join(format!("btc-candidate-{}.sqlite", uuid::Uuid::new_v4()));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    let (source, first) = candidate();
    let bgrade = assess(&source, &[]);
    let b = prepare_behavior_phase_for_delivery(&source, &first, &source, Some(&bgrade), END + 1)
        .unwrap();
    store.upsert_contract_whale_signal(&source).unwrap();
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[b.clone()], END + 1)
            .unwrap(),
        1
    );
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[b.clone()], END + 2)
            .unwrap(),
        0
    );
    store
        .update_contract_whale_discord_status(&b.id, true, Some(END + 3))
        .unwrap();
    store
        .finish_contract_whale_discord_outbox(
            &b.id,
            ContractWhaleDiscordOutboxStatus::Sent,
            None,
            Some(END + 3),
            None,
        )
        .unwrap();
    let mut tracker = BehaviorProcessTracker::default();
    tracker.initialize_session(END - 120_000);
    let tr = tracker
        .preview_with_candidates(source.clone(), END + 1)
        .unwrap();
    tracker.acknowledge(&tr.transition_key, END + 2);
    let mut next = source.clone();
    next.id = "confirmation".into();
    next.ts += 60_000;
    let confirmed = tracker
        .preview_with_candidates(next.clone(), END + 60_001)
        .unwrap();
    let agrad = assess(&next, &[source.clone()]);
    let mut a =
        prepare_behavior_phase_for_delivery(&next, &confirmed, &next, Some(&agrad), END + 60_001)
            .unwrap();
    a.merged_from.push(source.id.clone());
    store.upsert_contract_whale_signal(&next).unwrap();
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[a.clone()], END + 60_001)
            .unwrap(),
        1
    );
    let reopen = SqliteStore::open(path.to_str().unwrap()).unwrap();
    assert_eq!(
        reopen
            .enqueue_contract_whale_event_tape(&[b, a], END + 60_002)
            .unwrap(),
        0
    );
    let original = store
        .list_contract_whale_signals("BTC", None, 100)
        .unwrap()
        .into_iter()
        .find(|r| r.id == source.id)
        .unwrap();
    assert!(original.discord_sent);
    assert_eq!(original.discord_sent_at, Some(END + 3));
    drop(reopen);
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn btc_candidate_alert_cannot_consume_confirmed_delivery_evaluation_anchor() {
    use btc_toxic_flow_monitor_rs::{
        contract_whale_monitor::behavior_evaluation_runtime::record_real_delivery,
        storage::SqliteStore,
    };
    let path = std::env::temp_dir().join(format!(
        "btc-candidate-eval-{}.sqlite",
        uuid::Uuid::new_v4()
    ));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    store
        .with_write_connection(|conn| {
            btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_evaluation::initialize(
                conn,
            )?;
            Ok(())
        })
        .unwrap();
    let (source, transition) = candidate();
    let grade = assess(&source, &[]);
    let b =
        prepare_behavior_phase_for_delivery(&source, &transition, &source, Some(&grade), END + 1)
            .unwrap();
    record_real_delivery(Some(store.clone()), &b, "123456789012345678", END + 2).await;
    let count = store
        .with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM contract_behavior_anchors WHERE phase='delivered'",
                [],
                |r| r.get::<_, i64>(0),
            )?)
        })
        .unwrap();
    assert_eq!(
        count, 0,
        "candidate must not steal the confirmed 15-minute reference time"
    );
    let mut next = source.clone();
    next.id = "confirmation".into();
    next.ts += 60_000;
    let process = build_behavior_processes(&[source.clone(), next.clone()], END + 60_001).remove(0);
    assert_eq!(process.state, BehaviorProcessState::Confirmed);
    assert_eq!(process.process_id, transition.process.process_id);
    let confirmed = BehaviorProcessTransition {
        process,
        transition_key: "confirmed".into(),
        fresh_independent_windows: 2,
    };
    let grade = assess(&next, &[source]);
    assert_eq!(grade.grade, Grade::A);
    let a =
        prepare_behavior_phase_for_delivery(&next, &confirmed, &next, Some(&grade), END + 60_001)
            .unwrap();
    record_real_delivery(Some(store.clone()), &a, "123456789012345679", END + 60_002).await;
    record_real_delivery(Some(store.clone()), &a, "123456789012345680", END + 60_003).await;
    let anchor=store.with_connection(|conn| Ok(conn.query_row("SELECT COUNT(*),MIN(anchor_at_ms),MIN(message_id) FROM contract_behavior_anchors WHERE phase='delivered'",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?)))?)).unwrap();
    assert_eq!(anchor, (1, END + 60_002, "123456789012345679".into()));
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn btc_candidate_alert_final_sender_fails_closed_without_own_persisted_grade() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::discord_notifier::notify_contract_whale_event_tape;
    let (mut source, transition) = candidate();
    source.ts = (chrono::Utc::now().timestamp_millis() / 60_000) * 60_000 - 1;
    source.spot_confirmation.latest_signal_at = Some(source.ts);
    // Use an event-time candidate at a live clock for the final lookup test.
    let process = build_behavior_processes(&[source.clone()], source.ts + 1).remove(0);
    assert_eq!(process.state, BehaviorProcessState::Waiting);
    assert!(process.latest_window_qualified);
    let transition = BehaviorProcessTransition {
        process,
        ..transition
    };
    let grade =
        assess_btc_behavior_grade(&legacy(source.ts + 1, false), &source, &[], source.ts + 2);
    assert_eq!(grade.grade, Grade::B);
    let outbound = prepare_behavior_phase_for_delivery(
        &source,
        &transition,
        &source,
        Some(&grade),
        source.ts + 2,
    )
    .unwrap();
    let outcome = notify_contract_whale_event_tape(
        &ContractWhaleDiscordSettings::dry_run_for_tests(),
        &outbound,
        None,
        &ContractWhaleDiscordCooldownStore::default(),
        source.ts - 120_000,
    )
    .await;
    assert!(!outcome.sent);
    assert_eq!(
        outcome.reason,
        "behavior_source_grade_unavailable_display_only"
    );
}
