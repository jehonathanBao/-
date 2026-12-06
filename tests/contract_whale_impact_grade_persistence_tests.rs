use std::sync::Arc;

use btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::{
    assess_contract_impact_episode, ContractEventImpactAssessment, ContractImpactEpisode,
};
use btc_toxic_flow_monitor_rs::contract_whale_monitor::ContractWhaleRuntimeConfig;
use btc_toxic_flow_monitor_rs::storage::{ContractEventGradeRepo, SqliteStore};

fn assessment() -> ContractEventImpactAssessment {
    let mut episode = ContractImpactEpisode {
        episode_id: "episode-persist".to_string(),
        symbol: "BTC".to_string(),
        start_time_ms: 1_700_000_000_000,
        end_time_ms: 1_700_000_060_000,
        source_event_ids: vec!["event-persist".to_string()],
        peak_window_volume_btc: 3_000.0,
        total_volume_btc: 3_000.0,
        total_notional_usd: 190_000_000.0,
        net_volume_btc: 1_000.0,
        unique_turnover_btc: None,
        unique_turnover_notional_usd: None,
        live_liquidation_btc: None,
        live_liquidation_notional_usd: None,
        peak_abs_price_move_pct: Some(0.6),
        peak_abs_oi_change_pct: Some(0.4),
        confirmed_sources: vec!["binance".to_string(), "bitfinex".to_string()],
        data_quality: 90,
        robust_percentile: Some(99.5),
        robust_z: Some(4.2),
        baseline_sample_count: 20_000,
        baseline_context: None,
        volume_basis: None,
    };
    episode.episode_id = "episode-persist".to_string();
    assess_contract_impact_episode(
        &episode,
        &ContractWhaleRuntimeConfig::default(),
        1_700_000_100_000,
    )
}

#[test]
fn assessment_upsert_is_restart_safe_and_send_marker_is_idempotent() {
    let path = std::env::temp_dir().join(format!("impact-grade-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    let repo = ContractEventGradeRepo::new(store.clone());
    let value = assessment();
    repo.upsert_assessment(&value, 1_700_000_100_000).unwrap();
    repo.upsert_assessment(&value, 1_700_000_100_001).unwrap();
    let loaded = repo
        .get_assessment(&value.event_id, &value.grade_version)
        .unwrap()
        .unwrap();
    assert_eq!(loaded.grade, value.grade);
    assert!(repo
        .mark_alert_sent(&value.event_id, &value.grade_version, 1_700_000_100_002)
        .unwrap());
    assert!(!repo
        .mark_alert_sent(&value.event_id, &value.grade_version, 1_700_000_100_003)
        .unwrap());

    let reopened = SqliteStore::open(path.to_str().unwrap()).unwrap();
    reopened.migrate().unwrap();
    let reopened_repo = ContractEventGradeRepo::new(reopened);
    let loaded_after_restart = reopened_repo
        .get_assessment(&value.event_id, &value.grade_version)
        .unwrap()
        .unwrap();
    assert_eq!(loaded_after_restart.episode_id, value.episode_id);
    let _ = std::fs::remove_file(path);
}

#[test]
fn concurrent_upserts_keep_one_materialized_row() {
    let path = std::env::temp_dir().join(format!(
        "impact-grade-concurrent-{}.sqlite",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    let repo = Arc::new(ContractEventGradeRepo::new(store.clone()));
    let value = Arc::new(assessment());
    let handles: Vec<_> = (0..20)
        .map(|index| {
            let repo = Arc::clone(&repo);
            let value = Arc::clone(&value);
            std::thread::spawn(move || repo.upsert_assessment(&value, 1_700_000_100_000 + index))
        })
        .collect();
    for handle in handles {
        handle.join().unwrap().unwrap();
    }
    let count: i64 = store
        .with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM contract_event_impact_grades WHERE event_id = ?1 AND grade_version = ?2",
                [&value.event_id, &value.grade_version],
                |row| row.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(count, 1);
    let _ = std::fs::remove_file(path);
}

#[test]
fn v32_alias_map_resolves_episode_projection_and_source_ids() {
    let path =
        std::env::temp_dir().join(format!("impact-grade-alias-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    let repo = ContractEventGradeRepo::new(store);
    let value = assessment();
    repo.upsert_assessment_with_aliases(
        &value,
        &[
            (value.episode_id.as_str(), Some("projection-1"), None),
            (
                value.event_id.as_str(),
                Some("projection-1"),
                Some(value.event_id.as_str()),
            ),
        ],
        1_700_000_100_000,
    )
    .unwrap();
    assert_eq!(
        repo.get_assessment_for_aliases(&["projection-1"], &value.grade_version)
            .unwrap()
            .unwrap()
            .episode_id,
        value.episode_id
    );
    assert_eq!(
        repo.get_assessment_for_aliases(&[value.event_id.as_str()], &value.grade_version)
            .unwrap()
            .unwrap()
            .grade,
        value.grade
    );
    let _ = std::fs::remove_file(path);
}

#[test]
fn one_aggregated_episode_can_materialize_multiple_source_events() {
    let path = std::env::temp_dir().join(format!(
        "impact-grade-episode-sources-{}.sqlite",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    let repo = ContractEventGradeRepo::new(store.clone());
    let first = assessment();
    let mut second = first.clone();
    second.event_id = "event-persist-2".to_string();
    repo.upsert_assessment(&first, 1_700_000_100_000).unwrap();
    repo.upsert_assessment(&second, 1_700_000_100_001).unwrap();
    let count: i64 = store
        .with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM contract_event_impact_grades WHERE episode_id = ?1 AND grade_version = ?2",
                [&first.episode_id, &first.grade_version],
                |row| row.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(count, 2);
    assert!(!repo
        .episode_alert_already_sent(&first.episode_id, &first.grade_version)
        .unwrap());
    assert!(repo
        .mark_episode_alert_sent(&first.episode_id, &first.grade_version, 1_700_000_100_002,)
        .unwrap());
    assert!(repo
        .episode_alert_already_sent(&second.episode_id, &second.grade_version)
        .unwrap());
    assert!(
        repo.episode_alert_already_sent(&second.episode_id, "next_grade_version")
            .unwrap(),
        "a calibration version change cannot replay an already delivered episode"
    );
    assert!(!repo
        .mark_episode_alert_sent(&second.episode_id, &second.grade_version, 1_700_000_100_003,)
        .unwrap());
    let _ = std::fs::remove_file(path);
}

fn lookup_store() -> SqliteStore {
    let path = std::env::temp_dir().join(format!("impact-lookup-{}.sqlite", uuid::Uuid::new_v4()));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    store
}

fn lookup_signal() -> btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleSignal
{
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
        aggregator::{aggregate_1s_buckets, rolling_window_stats},
        detector::detect_contract_whale_signal,
        normalizer::{normalize_binance_agg_trade, normalize_bitfinex_trade},
    };
    let ts = 1_700_000_060_000;
    let trades = vec![
        normalize_binance_agg_trade(ts - 1_000, 70_000.0, 3_200.0, false).unwrap(),
        normalize_bitfinex_trade(ts - 1_000, 70_000.0, 430.0).unwrap(),
    ];
    let mut signal = detect_contract_whale_signal(
        &rolling_window_stats(
            &aggregate_1s_buckets(&trades),
            "BTC",
            15,
            ts,
            Some(0.31),
            Some(10.4),
            94,
        )
        .unwrap(),
    )
    .unwrap();
    signal.id = "raw-signal".to_string();
    signal.event_lifecycle.event_id = "original-lifecycle".to_string();
    signal.threshold_profile = "default".to_string();
    signal
}

fn scoped_assessment(id: &str, window_sec: u64, profile: &str) -> ContractEventImpactAssessment {
    let mut value = serde_json::to_value(assessment()).unwrap();
    value["eventId"] = id.into();
    value["episodeId"] = id.into();
    value["gradeVersion"] = "cwm_impact_v3_5".into();
    value["evidence"]["baselineContext"] = serde_json::json!({
        "windowSec": window_sec, "thresholdProfile": profile, "requiredSamples": 10000,
        "lookbackFromMs": 1_699_000_000_000_i64, "lookbackToMs": 1_700_000_000_000_i64,
        "policyVersion": "window_7d_v1"
    });
    serde_json::from_value(value).unwrap()
}

#[test]
fn alias_lookup_reexpands_original_lifecycle_from_persisted_raw_signal() {
    use btc_toxic_flow_monitor_rs::storage::contract_whale_repo::ContractWhaleRepo;
    let store = lookup_store();
    let source = lookup_signal();
    store.upsert_contract_whale_signal(&source).unwrap();
    let repo = ContractEventGradeRepo::new(store.clone());
    let value = scoped_assessment("canonical-episode", 15, "default");
    repo.upsert_assessment_with_aliases(
        &value,
        &[("original-lifecycle", Some("old-projection"), None)],
        1,
    )
    .unwrap();
    let loaded = repo
        .get_assessment_for_aliases(&["raw-signal"], &value.grade_version)
        .unwrap();
    assert_eq!(
        loaded.map(|value| value.episode_id),
        Some(value.episode_id.clone())
    );
    let mut projected = source.clone();
    projected.id = "new-projection-row".to_string();
    projected.event_lifecycle.event_id = "new-lifecycle".to_string();
    projected.merged_from = vec![source.id.clone()];
    assert_eq!(
        repo.get_assessment_for_signal(&projected, &value.grade_version)
            .unwrap()
            .unwrap()
            .episode_id,
        value.episode_id
    );
    assert!(repo
        .get_assessment_for_aliases(&["unknown' OR 1=1 --"], &value.grade_version)
        .unwrap()
        .is_none());
    let count: i64 = store.with_connection(|conn| Ok(conn.query_row("SELECT COUNT(*) FROM contract_event_impact_grades WHERE discord_sent_at_ms IS NOT NULL", [], |row| row.get(0))?)).unwrap();
    assert_eq!(count, 0, "reads must not create delivery markers");
    let outbox_count: i64 = store
        .with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM contract_whale_discord_outbox",
                [],
                |row| row.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(
        outbox_count, 0,
        "grade lookups must not enqueue historical alerts"
    );
}

#[test]
fn scoped_lookup_rejects_cross_window_profile_and_symbol_even_when_newer() {
    let store = lookup_store();
    let repo = ContractEventGradeRepo::new(store);
    let signal = lookup_signal();
    let wanted = scoped_assessment("wanted", 15, "default");
    repo.upsert_assessment_with_aliases(
        &wanted,
        &[("wanted", Some("original-lifecycle"), None)],
        1,
    )
    .unwrap();
    for (id, window, profile, symbol) in [
        ("wrong-window", 60, "default", "BTC"),
        ("wrong-profile", 15, "alternate", "BTC"),
        ("wrong-symbol", 15, "default", "ETH"),
    ] {
        let mut other = scoped_assessment(id, window, profile);
        other.symbol = symbol.to_string();
        other.assessed_at_ms += 1000;
        repo.upsert_assessment_with_aliases(&other, &[(id, Some("original-lifecycle"), None)], 2)
            .unwrap();
    }
    let loaded = repo
        .get_assessment_for_signal(&signal, &wanted.grade_version)
        .unwrap()
        .unwrap();
    assert_eq!(loaded.event_id, "wanted");
}

#[test]
fn scoped_lookup_prefers_authoritative_raw_alias_over_newer_lifecycle_match() {
    let repo = ContractEventGradeRepo::new(lookup_store());
    let mut signal = lookup_signal();
    signal.threshold_profile.clear();
    let direct = scoped_assessment("direct", 15, "default");
    let mut fallback = scoped_assessment("fallback", 15, "default");
    fallback.assessed_at_ms += 1000;
    repo.upsert_assessment_with_aliases(&direct, &[("raw-signal", None, Some("raw-signal"))], 1)
        .unwrap();
    repo.upsert_assessment_with_aliases(&fallback, &[("original-lifecycle", None, None)], 2)
        .unwrap();
    let loaded = repo
        .get_assessment_for_signal(&signal, &direct.grade_version)
        .unwrap()
        .unwrap();
    assert_eq!(loaded.event_id, "direct");
}

#[test]
fn scoped_lookup_requires_context_for_v35_but_keeps_legacy_compatibility() {
    let repo = ContractEventGradeRepo::new(lookup_store());
    let signal = lookup_signal();
    let mut value = assessment();
    value.event_id = signal.id.clone();
    value.grade_version = "cwm_impact_v3_4".to_string();
    repo.upsert_assessment(&value, 1).unwrap();
    assert!(repo
        .get_assessment_for_signal(&signal, &value.grade_version)
        .unwrap()
        .is_some());
    value.grade_version = "cwm_impact_v3_5".to_string();
    repo.upsert_assessment(&value, 2).unwrap();
    assert!(repo
        .get_assessment_for_signal(&signal, &value.grade_version)
        .unwrap()
        .is_none());
}

fn phase_source_with_old_projection(
) -> btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleSignal {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
        behavior_process::{
            build_behavior_processes, decorate_behavior_transition, BehaviorProcessState,
            BehaviorProcessTransition,
        },
        types::ContractWhaleActiveFlowDirection,
    };
    let mut signal = lookup_signal();
    signal.id = "latest-source".into();
    signal.ts = btc_toxic_flow_monitor_rs::normalizers::trade::now_ms() - 100;
    signal.classification_v2.flow_direction = ContractWhaleActiveFlowDirection::BuyDominant;
    // The persisted raw detector grade may lag its own canonical assessment.
    signal.impact_level = Some("C".into());
    signal.impact_grade_version = Some(btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_grade::canonical_grade_version("BTC","cwm_impact_v3_5"));
    signal.event_lifecycle.event_id = "old-peak-lifecycle".into();
    signal.merged_from = vec!["old-peak".into()];
    let mut process = build_behavior_processes(&[signal.clone()], signal.ts + 1).remove(0);
    process.state = BehaviorProcessState::Strengthened;
    let transition = BehaviorProcessTransition {
        process,
        transition_key: "strict-source-grade".into(),
        fresh_independent_windows: 2,
    };
    let observed = signal.ts + 1;
    assert!(decorate_behavior_transition(
        &mut signal,
        &transition,
        observed
    ));
    signal
}

fn persist_phase_assessment(
    repo: &ContractEventGradeRepo,
    id: &str,
    alias: &str,
    grade: &str,
    assessed_at_ms: i64,
) {
    let mut value = serde_json::to_value(scoped_assessment(id, 15, "default")).unwrap();
    value["grade"] = grade.into();
    value["state"] = "confirmed".into();
    value["status"] = "graded".into();
    value["assessedAtMs"] = assessed_at_ms.into();
    let value: ContractEventImpactAssessment = serde_json::from_value(value).unwrap();
    repo.upsert_assessment_with_aliases(&value, &[(alias, None, Some(alias))], assessed_at_ms)
        .unwrap();
}

#[tokio::test]
async fn strict_source_missing_latest_never_borrows_old_projection_b() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::discord_notifier::{
        notify_contract_whale_event_tape, ContractWhaleDiscordCooldownStore,
        ContractWhaleDiscordSettings,
    };
    let store = lookup_store();
    let repo = ContractEventGradeRepo::new(store.clone());
    let signal = phase_source_with_old_projection();
    persist_phase_assessment(
        &repo,
        "old-peak-lifecycle",
        "old-peak",
        "B",
        signal.ts + 1000,
    );
    // Legacy display lookup intentionally continues resolving projection aliases.
    assert_eq!(
        repo.get_assessment_for_signal(&signal, "cwm_impact_v3_5")
            .unwrap()
            .unwrap()
            .grade
            .as_str(),
        "B"
    );
    assert!(repo
        .get_assessment_for_source_signal(&signal, "cwm_impact_v3_5")
        .unwrap()
        .is_none());
    let outcome = notify_contract_whale_event_tape(
        &ContractWhaleDiscordSettings::dry_run_for_tests(),
        &signal,
        Some(store),
        &ContractWhaleDiscordCooldownStore::new(),
        signal.ts - 1,
    )
    .await;
    assert!(!outcome.eligible && !outcome.sent);
    assert_eq!(
        outcome.reason,
        "behavior_source_grade_unavailable_display_only"
    );
}

#[tokio::test]
async fn strict_source_own_c_wins_over_newer_old_projection_b() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::discord_notifier::{
        notify_contract_whale_event_tape, ContractWhaleDiscordCooldownStore,
        ContractWhaleDiscordSettings,
    };
    let store = lookup_store();
    let repo = ContractEventGradeRepo::new(store.clone());
    let mut signal = phase_source_with_old_projection();
    // A stale projected payload B must also be corrected to its own current C.
    signal.impact_level = Some("B".into());
    persist_phase_assessment(&repo, "latest-episode", &signal.id, "C", signal.ts);
    persist_phase_assessment(
        &repo,
        "old-peak-lifecycle",
        "old-peak",
        "B",
        signal.ts + 1000,
    );
    persist_current_behavior_fixture(&repo,&signal,"C");
    assert_eq!(
        repo.get_assessment_for_source_signal(&signal, "cwm_impact_v3_5")
            .unwrap()
            .unwrap()
            .grade
            .as_str(),
        "C"
    );
    let outcome = notify_contract_whale_event_tape(
        &ContractWhaleDiscordSettings::dry_run_for_tests(),
        &signal,
        Some(store),
        &ContractWhaleDiscordCooldownStore::new(),
        signal.ts - 1,
    )
    .await;
    assert!(!outcome.eligible && !outcome.sent);
    assert_eq!(outcome.reason, "c_grade_display_only");
}

#[tokio::test]
async fn strict_source_own_behavior_a_can_replace_raw_payload_c() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::discord_notifier::{
        notify_contract_whale_event_tape, ContractWhaleDiscordCooldownStore,
        ContractWhaleDiscordSettings,
    };
    let store = lookup_store();
    let repo = ContractEventGradeRepo::new(store.clone());
    let signal = phase_source_with_old_projection();
    assert_eq!(signal.impact_level.as_deref(), Some("C"));
    persist_phase_assessment(&repo, "latest-episode", &signal.id, "B", signal.ts);
    persist_phase_assessment(
        &repo,
        "old-peak-lifecycle",
        "old-peak",
        "A",
        signal.ts + 1000,
    );
    persist_current_behavior_fixture(&repo,&signal,"A");
    assert_eq!(
        repo.get_assessment_for_source_signal(&signal, "cwm_impact_v3_5")
            .unwrap()
            .unwrap()
            .grade
            .as_str(),
        "B"
    );
    let outcome = notify_contract_whale_event_tape(
        &ContractWhaleDiscordSettings::dry_run_for_tests(),
        &signal,
        Some(store),
        &ContractWhaleDiscordCooldownStore::new(),
        signal.ts - 1,
    )
    .await;
    assert!(
        outcome.eligible && outcome.dry_run && !outcome.sent,
        "{}",
        outcome.reason
    );
    assert_eq!(outcome.reason, "dry_run");
    assert!(outcome.payload.unwrap()["content"]
        .as_str()
        .unwrap()
        .contains(" A"));
}

fn persist_current_behavior_fixture(repo:&ContractEventGradeRepo,signal:&btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleSignal,grade:&str) {
    // Send-boundary projection fixture. Rule-derived B/A/S are tested separately.
    let mut value=btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_grade::assess_btc_behavior_grade(&assessment(),signal,&[],signal.ts+1);
    value.grade=if grade=="A" {btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::ContractEventImpactGrade::A}else{btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::ContractEventImpactGrade::C};
    let rating=value.evidence.behavior_rating.as_mut().unwrap();rating.behavior="persistent_buy_pressure".into();rating.process_state="confirmed".into();rating.qualified_independent_windows=2;
    repo.upsert_assessment(&value,signal.ts+1).unwrap();
}
