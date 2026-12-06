#![recursion_limit = "512"]

use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    behavior_grade::{
        assess_btc_behavior_grade, canonical_grade_version, BTC_BEHAVIOR_GRADE_POLICY,
    },
    impact_grade::{
        assess_contract_impact_episode, ContractEventImpactAssessment,
        ContractEventImpactGrade as Grade, ContractImpactEpisode, ImpactGradeState,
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
    assess_btc_behavior_grade(&legacy(source.ts + 1, false), source, history, END + 1)
}

#[test]
fn enormous_trade_without_persistent_behavior_cannot_become_major_behavior() {
    let mut source = row("huge", END);
    source.total_volume_btc = 100_000.0;
    source.net_volume_btc = 60_000.0;
    source.total_notional_usd = 8_000_000_000.0;
    source.sustained_flow = None;
    let value = assess_btc_behavior_grade(&legacy(END, true), &source, &[], END + 1);
    assert_eq!(value.grade, Grade::C);
    assert!(value
        .reason_codes
        .contains(&"btc_behavior_no_qualified_pattern".into()));
}

#[test]
fn one_qualified_window_is_b_candidate_two_disjoint_windows_confirm_a() {
    let a = row("a", END - 60_000);
    let b = row("b", END);
    let first = assess(&a, &[]);
    assert_eq!(first.grade, Grade::B);
    let second = assess(&b, &[a.clone()]);
    assert_eq!(second.grade, Grade::A);
    assert_eq!(second.state, ImpactGradeState::Confirmed);
    assert_eq!(
        second
            .evidence
            .behavior_rating
            .as_ref()
            .unwrap()
            .policy_version,
        BTC_BEHAVIOR_GRADE_POLICY
    );
    assert_ne!(
        first.episode_id, second.episode_id,
        "a future confirmation cannot rewrite an older source grade"
    );
    assert_eq!(
        second
            .evidence
            .behavior_rating
            .as_ref()
            .unwrap()
            .qualified_independent_windows,
        2
    );
}

#[test]
fn behavior_confirmation_does_not_require_large_amount_or_legacy_a() {
    let a = row("a", END - 60_000);
    let b = row("b", END);
    let mut old = legacy(END, false);
    old.grade = Grade::C;
    old.state = ImpactGradeState::EvidenceInsufficient;
    let value = assess_btc_behavior_grade(&old, &b, &[a], END + 1);
    assert_eq!(value.grade, Grade::A);
}

#[test]
fn overlapping_and_duplicate_windows_never_manufacture_a() {
    let a = row("a", END);
    let b = row("b", END);
    assert_eq!(assess(&b, &[a, b.clone()]).grade, Grade::B);
    let source = row("source", END);
    assert_eq!(
        assess(&source, &[source.clone(), source.clone()]).grade,
        Grade::B
    );
}

#[test]
fn future_windows_and_future_legacy_s_cannot_upgrade_earlier_event() {
    let a = row("a", END - 120_000);
    let b = row("b", END - 60_000);
    let c = row("c", END);
    assert_eq!(assess(&a, &[b.clone(), c.clone()]).grade, Grade::B);
    let future_s = legacy(END + 60_000, true);
    let value = assess_btc_behavior_grade(&future_s, &c, &[a, b], END + 1);
    assert_eq!(value.grade, Grade::A);
    assert!(value
        .evidence
        .behavior_rating
        .as_ref()
        .unwrap()
        .market_impact_grade
        .is_none());
}

#[test]
fn s_requires_strengthened_behavior_and_separate_causal_hard_impact() {
    let a = row("a", END - 120_000);
    let b = row("b", END - 60_000);
    let c = row("c", END);
    assert_eq!(assess(&c, &[a.clone(), b.clone()]).grade, Grade::A);
    let value = assess_btc_behavior_grade(&legacy(END, true), &c, &[a, b], END + 1);
    assert_eq!(value.grade, Grade::S);
}

#[test]
fn ordinary_latest_print_or_unqualified_price_cannot_borrow_previous_confirmation() {
    let a = row("a", END - 120_000);
    let b = row("b", END - 60_000);
    let mut c = row("c", END);
    c.sustained_flow = None;
    assert_eq!(assess(&c, &[a.clone(), b.clone()]).grade, Grade::C);
    c = row("c", END);
    c.price_move_pct = Some(-0.15);
    assert_eq!(assess(&c, &[a, b]).grade, Grade::C);
}

#[test]
fn wrong_or_future_source_never_gets_b_and_eth_legacy_is_unchanged() {
    let mut source = row("future", END + 60_000);
    assert_eq!(assess(&source, &[]).grade, Grade::C);
    source = row("eth", END);
    source.symbol = "ETH".into();
    let mut old = legacy(END, false);
    old.symbol = "ETH".into();
    assert_eq!(
        serde_json::to_value(assess_btc_behavior_grade(&old, &source, &[], END + 1)).unwrap(),
        serde_json::to_value(old).unwrap()
    );
    assert_eq!(
        canonical_grade_version("ETH", "cwm_impact_v3_5"),
        "cwm_impact_v3_5"
    );
    let version = canonical_grade_version("BTC", "cwm_impact_v3_5");
    assert_eq!(version, "cwm_impact_v3_5_btc_behavior_v1");
    assert_eq!(canonical_grade_version("BTC", &version), version);
}

#[tokio::test]
async fn production_materializer_persists_own_causal_behavior_grades_and_keeps_legacy_rows() {
    use btc_toxic_flow_monitor_rs::{
        contract_whale_monitor::persistence::materialize_contract_whale_impact_grades_nonblocking,
        storage::{ContractEventGradeRepo, SqliteStore},
    };
    let path = std::env::temp_dir().join(format!(
        "btc-behavior-materialize-{}.sqlite",
        uuid::Uuid::new_v4()
    ));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    let a = row("a", END - 60_000);
    let b = row("b", END);
    store
        .upsert_contract_whale_signals(&[a.clone(), b.clone()])
        .unwrap();
    let values = materialize_contract_whale_impact_grades_nonblocking(
        Some(store.clone()),
        vec![a.clone(), b.clone()],
        END + 1,
    )
    .await
    .unwrap();
    let version = canonical_grade_version(
        "BTC",
        &ContractWhaleRuntimeConfig::default()
            .impact_grade_v3
            .grade_version,
    );
    let repo = ContractEventGradeRepo::new(store.clone());
    let first = repo
        .get_assessment_for_source_signal(&a, &version)
        .unwrap()
        .expect("own B behavior grade required");
    let last = repo
        .get_assessment_for_source_signal(&b, &version)
        .unwrap()
        .expect("own A behavior grade required");
    assert_eq!(first.grade, Grade::B);
    assert_eq!(last.grade, Grade::A);
    assert_eq!(
        last.status,
        btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::AssessmentStatus::Graded
    );
    assert!(values
        .iter()
        .any(|v| v.event_id == "b" && v.grade_version == version));
    btc_toxic_flow_monitor_rs::contract_whale_monitor::persistence::backfill_contract_whale_impact_grades_nonblocking(
        Some(store.clone()),a.ts,b.ts,END+1000).await.unwrap();
    assert_eq!(
        repo.get_assessment_for_source_signal(&a, &version)
            .unwrap()
            .unwrap()
            .grade,
        Grade::B,
        "maintenance must consume raw source payloads too"
    );
    assert_eq!(
        repo.get_assessment_for_source_signal(&b, &version)
            .unwrap()
            .unwrap()
            .grade,
        Grade::A
    );
    drop(repo);
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn behavior_source_lookup_cannot_borrow_other_source_via_alias() {
    use btc_toxic_flow_monitor_rs::storage::{ContractEventGradeRepo, SqliteStore};
    let path = std::env::temp_dir().join(format!(
        "btc-behavior-alias-{}.sqlite",
        uuid::Uuid::new_v4()
    ));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    let a = row("a", END - 60_000);
    let b = row("b", END);
    let c = row("c", END);
    let value = assess(&b, &[a]);
    let repo = ContractEventGradeRepo::new(store.clone());
    repo.upsert_assessment_with_aliases(&value, &[("c", None, Some("c"))], END + 1)
        .unwrap();
    assert!(repo
        .get_assessment_for_source_signal(&c, &value.grade_version)
        .unwrap()
        .is_none());
    drop(repo);
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn behavior_a_retention_keeps_source_despite_different_lifecycle_alias() {
    use btc_toxic_flow_monitor_rs::storage::{ContractEventGradeRepo, SqliteStore};
    let path = std::env::temp_dir().join(format!(
        "btc-behavior-retain-{}.sqlite",
        uuid::Uuid::new_v4()
    ));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    let a = row("a", END - 60_000);
    let mut b = row("b", END);
    b.event_lifecycle.event_id = "different-projection".into();
    let value = assess(&b, &[a]);
    assert_eq!(value.grade, Grade::A);
    store.upsert_contract_whale_signals(&[b]).unwrap();
    ContractEventGradeRepo::new(store.clone())
        .upsert_assessment(&value, END + 1)
        .unwrap();
    let result = store
        .prune_contract_whale_retention(0, 0, 0, 0, 0, 0, END + 1, END + 1)
        .unwrap();
    assert_eq!(result.permanent_signals_archived, 1);
    let count: i64 = store
        .with_connection(|c| {
            Ok(c.query_row(
                "SELECT COUNT(*) FROM contract_whale_signal_permanent WHERE signal_id='b'",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(count, 1);
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn behavior_candidates_and_nonphase_raw_a_do_not_pass_external_tape_gate() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
        discord_notifier::{
            evaluate_contract_whale_event_tape_gate, ContractWhaleDiscordCooldownStore,
            ContractWhaleDiscordSettings,
        },
        impact_grade::apply_impact_assessment_to_signal,
    };
    let mut settings = ContractWhaleDiscordSettings::from_env(true);
    settings.enabled = true;
    let cooldown = ContractWhaleDiscordCooldownStore::default();
    let mut a = row("candidate", END - 60_000);
    a.total_volume_btc = 1000.0;
    a.net_volume_btc = 600.0;
    a.total_notional_usd = 80_000_000.0;
    let value = assess(&a, &[]);
    apply_impact_assessment_to_signal(&mut a, &value);
    let gate =
        evaluate_contract_whale_event_tape_gate(&settings, &a, &cooldown, END - 120_000, END + 1);
    assert!(!gate.allowed);
    assert_eq!(gate.reason, "btc_behavior_not_confirmed");
    let mut b = row("raw-a", END);
    b.total_volume_btc = 1000.0;
    b.net_volume_btc = 600.0;
    b.total_notional_usd = 80_000_000.0;
    let value = assess(&b, &[a]);
    assert_eq!(value.grade, Grade::A);
    apply_impact_assessment_to_signal(&mut b, &value);
    let gate =
        evaluate_contract_whale_event_tape_gate(&settings, &b, &cooldown, END - 120_000, END + 1);
    assert!(!gate.allowed);
    assert_eq!(gate.reason, "btc_behavior_phase_required");
}

#[test]
fn producer_prepares_own_grade_and_phase_before_gate_and_durable_queue() {
    use btc_toxic_flow_monitor_rs::{
        contract_whale_monitor::{
            behavior_grade::prepare_behavior_phase_for_delivery,
            behavior_process::{build_behavior_processes, BehaviorProcessTransition},
            discord_notifier::{
                evaluate_contract_whale_event_tape_gate, ContractWhaleDiscordCooldownStore,
                ContractWhaleDiscordSettings,
            },
        },
        storage::SqliteStore,
    };
    let mut a = row("producer-a", END - 60_000);
    let mut b = row("producer-b", END);
    for source in [&mut a, &mut b] {
        source.total_volume_btc = 1000.0;
        source.net_volume_btc = 600.0;
        source.total_notional_usd = 80_000_000.0;
    }
    let assessment = assess(&b, &[a.clone()]);
    assert_eq!(assessment.grade, Grade::A);
    let process = build_behavior_processes(&[a.clone(), b.clone()], END + 1).remove(0);
    let transition = BehaviorProcessTransition {
        process,
        transition_key: "producer-confirmed".into(),
        fresh_independent_windows: 2,
    };
    let mut projected = a.clone();
    projected.merged_from.push(b.id.clone());
    let ready = prepare_behavior_phase_for_delivery(
        &projected,
        &transition,
        &b,
        Some(&assessment),
        END + 1,
    )
    .unwrap();
    assert_eq!(ready.id, b.id);
    assert_eq!(ready.impact_level.as_deref(), Some("A"));
    let mut settings = ContractWhaleDiscordSettings::dry_run_for_tests();
    settings.enabled = true;
    let gate = evaluate_contract_whale_event_tape_gate(
        &settings,
        &ready,
        &ContractWhaleDiscordCooldownStore::new(),
        END - 120_000,
        END + 1,
    );
    assert!(gate.allowed, "{}", gate.reason);
    let path = std::env::temp_dir().join(format!(
        "btc-behavior-producer-{}.sqlite",
        uuid::Uuid::new_v4()
    ));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    store.upsert_contract_whale_signals(&[a, b]).unwrap();
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[ready.clone()], END + 1)
            .unwrap(),
        1
    );
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[ready], END + 2)
            .unwrap(),
        0
    );
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn first_maintenance_pass_grades_raw_sources_without_realtime_pregrading() {
    use btc_toxic_flow_monitor_rs::{
        contract_whale_monitor::persistence::backfill_contract_whale_impact_grades_nonblocking,
        storage::{ContractEventGradeRepo, SqliteStore},
    };
    let path = std::env::temp_dir().join(format!(
        "btc-behavior-first-maintenance-{}.sqlite",
        uuid::Uuid::new_v4()
    ));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    let a = row("maintenance-a", END - 60_000);
    let b = row("maintenance-b", END);
    store
        .upsert_contract_whale_signals(&[a.clone(), b.clone()])
        .unwrap();
    backfill_contract_whale_impact_grades_nonblocking(Some(store.clone()), a.ts, b.ts, END + 1)
        .await
        .unwrap();
    let repo = ContractEventGradeRepo::new(store.clone());
    let version = canonical_grade_version(
        "BTC",
        &ContractWhaleRuntimeConfig::default()
            .impact_grade_v3
            .grade_version,
    );
    assert_eq!(
        repo.get_assessment_for_source_signal(&a, &version)
            .unwrap()
            .unwrap()
            .grade,
        Grade::B
    );
    assert_eq!(
        repo.get_assessment_for_source_signal(&b, &version)
            .unwrap()
            .unwrap()
            .grade,
        Grade::A
    );
    drop(repo);
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn missing_or_legacy_payload_version_cannot_bypass_current_btc_send_policy() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
        discord_notifier::{
            evaluate_contract_whale_event_tape_gate, notify_contract_whale_event_tape,
            ContractWhaleDiscordCooldownStore, ContractWhaleDiscordSettings,
        },
        impact_grade::apply_impact_assessment_to_signal,
    };
    let mut signal = row("legacy-payload", END);
    signal.total_volume_btc = 1000.0;
    signal.net_volume_btc = 600.0;
    signal.total_notional_usd = 80_000_000.0;
    let previous = row("legacy-previous", END - 60_000);
    let assessment = assess(&signal, &[previous]);
    apply_impact_assessment_to_signal(&mut signal, &assessment);
    let settings = ContractWhaleDiscordSettings::dry_run_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    for version in [None, Some("cwm_impact_v3_5".into())] {
        signal.impact_grade_version = version;
        let gate = evaluate_contract_whale_event_tape_gate(
            &settings,
            &signal,
            &cooldown,
            END - 120_000,
            END + 1,
        );
        assert!(
            !gate.allowed,
            "legacy queued payload cannot grant permission"
        );
    }
    let outcome =
        notify_contract_whale_event_tape(&settings, &signal, None, &cooldown, END - 120_000).await;
    assert!(!outcome.eligible && !outcome.sent);
    assert_eq!(
        outcome.reason,
        "behavior_source_grade_unavailable_display_only"
    );
}
