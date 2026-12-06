use btc_toxic_flow_monitor_rs::{
    contract_whale_monitor::{
        behavior_grade,
        impact_grade::{
            AssessmentStatus, ContractEventImpactAssessment, ContractEventImpactGrade as Grade,
            ImpactGradeEvidence, ImpactGradeState,
        },
        types::{
            ContractFlowBucket, ContractWhaleMarketType, ContractWhaleSignal,
            ContractWhaleSourceRole,
        },
        volume_grade,
        volume_grade_runtime::materialize_volume_grades,
    },
    storage::{
        contract_event_grade_repo::ContractEventGradeRepo, contract_whale_repo::ContractWhaleRepo,
        SqliteStore,
    },
};

const END: i64 = 1_800_000_000_000;

fn source(id: &str, symbol: &str) -> ContractWhaleSignal {
    serde_json::from_value(serde_json::json!({
        "id":id,"ts":END-1,"symbol":symbol,"windowSec":60,"signalType":"aggressive_buy",
        "direction":"buy","severity":"high","score":90,"totalVolumeBtc":500.0,
        "netVolumeBtc":200.0,"totalNotionalUsd":40_000_000.0,"dominance":0.7,
        "mainExchange":"binance","activeContractSources":["binance"],"exchanges":[],
        "dataQuality":95,"discordEligible":false,"discordSent":false,"discordReason":"candidate",
        "finalResult":"candidate","readOnly":true,"analysisOnly":true,"executionEnabled":false
    }))
    .unwrap()
}

fn buckets(symbol: &str, total: f64, net: f64) -> Vec<ContractFlowBucket> {
    (0..300)
        .map(|i| ContractFlowBucket {
            ts_bucket: END - 300_000 + i * 1000,
            exchange: "binance".into(),
            symbol: symbol.into(),
            market_type: ContractWhaleMarketType::Perp,
            source_role: ContractWhaleSourceRole::Primary,
            buy_volume_btc: (total + net) / 600.0,
            sell_volume_btc: (total - net) / 600.0,
            buy_notional_usd: (total + net) / 600.0 * 80_000.0,
            sell_notional_usd: (total - net) / 600.0 * 80_000.0,
            trade_count: 10,
            vwap: Some(80_000.0),
            ..Default::default()
        })
        .collect()
}

fn diagnostic(source: &ContractWhaleSignal) -> ContractEventImpactAssessment {
    ContractEventImpactAssessment {
        event_id: source.id.clone(),
        episode_id: format!("legacy:{}", source.id),
        symbol: source.symbol.clone(),
        grade_version: "cwm_impact_v3_5".into(),
        grade: Grade::S,
        state: ImpactGradeState::Confirmed,
        status: AssessmentStatus::Graded,
        reason_codes: vec![],
        assessed_at_ms: END,
        evidence: ImpactGradeEvidence {
            data_quality: 95,
            ..Default::default()
        },
    }
}

fn store() -> (SqliteStore, std::path::PathBuf) {
    let path = std::env::temp_dir().join(format!("volume-grade-{}.sqlite", uuid::Uuid::new_v4()));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    (store, path)
}

#[test]
fn realtime_materialization_reads_cumulative_raw_volume_not_a_large_source_snapshot() {
    let (store, _path) = store();
    let source = source("volume-own", "BTC");
    let raw = buckets("BTC", 3_600.0, 1_500.0);
    store.upsert_contract_flow_buckets(&raw).unwrap();
    let results = materialize_volume_grades(
        &store,
        &[source.clone()],
        &[diagnostic(&source)],
        END + 50,
        true,
    )
    .unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].grade, Grade::A);
    let volume = results[0].evidence.volume_rating.as_ref().unwrap();
    assert_eq!(volume.selected_window_sec, Some(300));
    assert_eq!(volume.reference_timeframe.as_deref(), Some("1h"));
    assert!((volume.total_volume_base.unwrap() - 3600.0).abs() < 1e-6);
    assert_eq!(volume.calibration_status, "rough_estimate");
}

#[test]
fn first_source_volume_snapshot_is_frozen_against_repeated_materialization() {
    let (store, _path) = store();
    let source = source("frozen", "BTC");
    let repo = ContractEventGradeRepo::new(store.clone());
    store
        .upsert_contract_flow_buckets(&buckets("BTC", 3600.0, 1500.0))
        .unwrap();
    let first = materialize_volume_grades(
        &store,
        &[source.clone()],
        &[diagnostic(&source)],
        END + 50,
        true,
    )
    .unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].grade, Grade::A);
    store
        .upsert_contract_flow_buckets(&buckets("BTC", 12000.0, 5000.0))
        .unwrap();
    let second = materialize_volume_grades(
        &store,
        &[source.clone()],
        &[diagnostic(&source)],
        END + 100,
        true,
    )
    .unwrap();
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].grade, Grade::A);
    let version = volume_grade::canonical_grade_version("BTC", "cwm_impact_v3_5");
    let stored = repo
        .get_assessment_for_source_signal(&source, &version)
        .unwrap()
        .unwrap();
    assert_eq!(stored.assessed_at_ms, first[0].assessed_at_ms);
    assert_eq!(
        stored.evidence.volume_rating.unwrap().total_volume_base,
        first[0]
            .evidence
            .volume_rating
            .as_ref()
            .unwrap()
            .total_volume_base
    );
}

#[test]
fn maintenance_does_not_regrade_historical_sources_into_new_namespace() {
    let (store, _path) = store();
    let source = source("old", "BTC");
    store
        .upsert_contract_flow_buckets(&buckets("BTC", 12000.0, 5000.0))
        .unwrap();
    let values = materialize_volume_grades(
        &store,
        &[source.clone()],
        &[diagnostic(&source)],
        END + 50,
        false,
    )
    .unwrap();
    assert!(values.is_empty());
    assert!(ContractEventGradeRepo::new(store)
        .get_assessment(
            &source.id,
            &volume_grade::canonical_grade_version("BTC", "cwm_impact_v3_5")
        )
        .unwrap()
        .is_none());
}

#[test]
fn display_can_keep_real_legacy_grade_but_delivery_cannot_borrow_a_legacy_or_aliased_grade() {
    let (store, _path) = store();
    let source = source("legacy-own", "BTC");
    let repo = ContractEventGradeRepo::new(store.clone());
    let old =
        behavior_grade::assess_btc_behavior_grade(&diagnostic(&source), &source, &[], END + 50);
    repo.upsert_assessment(&old, END + 50).unwrap();
    let version = volume_grade::canonical_grade_version("BTC", "cwm_impact_v3_5");
    let display = repo
        .get_assessment_for_signal(&source, &version)
        .unwrap()
        .unwrap();
    assert_eq!(display.grade_version, old.grade_version);
    assert!(repo
        .get_assessment_for_source_signal(&source, &version)
        .unwrap()
        .is_none());
}

#[test]
fn newer_source_and_projected_peak_cannot_share_volume_grade_for_delivery() {
    let (store, _path) = store();
    let source = source("older-peak", "BTC");
    let repo = ContractEventGradeRepo::new(store.clone());
    store
        .upsert_contract_flow_buckets(&buckets("BTC", 12000.0, 5000.0))
        .unwrap();
    let values = materialize_volume_grades(
        &store,
        &[source.clone()],
        &[diagnostic(&source)],
        END + 50,
        true,
    )
    .unwrap();
    assert_eq!(values.len(), 1);
    let mut projected = source.clone();
    projected.ts += 30_000;
    let version = volume_grade::canonical_grade_version("BTC", "cwm_impact_v3_5");
    assert!(repo
        .get_assessment_for_signal(&projected, &version)
        .unwrap()
        .is_some());
    assert!(repo
        .get_assessment_for_source_signal(&projected, &version)
        .unwrap()
        .is_none());
    projected.id = "newer-source".into();
    projected.merged_from = vec![source.id.clone()];
    assert!(repo
        .get_assessment_for_signal(&projected, &version)
        .unwrap()
        .is_none());
}

#[test]
fn other_venues_and_future_buckets_cannot_upgrade_source() {
    let (store, _path) = store();
    let source = source("scope", "BTC");
    let mut raw = buckets("BTC", 1200.0, 450.0);
    let mut elsewhere = buckets("BTC", 100000.0, 50000.0);
    for row in &mut elsewhere {
        row.exchange = "okx".into();
    }
    raw.extend(elsewhere);
    let mut future = buckets("BTC", 100000.0, 50000.0);
    for row in &mut future {
        row.ts_bucket += 900_000;
    }
    raw.extend(future);
    store.upsert_contract_flow_buckets(&raw).unwrap();
    let values = materialize_volume_grades(
        &store,
        &[source.clone()],
        &[diagnostic(&source)],
        END + 50,
        true,
    )
    .unwrap();
    assert_eq!(values.len(), 1);
    assert_eq!(values[0].grade, Grade::B);
}

#[test]
fn generic_legacy_upserts_cannot_overwrite_a_frozen_volume_decision() {
    let (store, _path) = store();
    let source = source("immutable-upserts", "BTC");
    let repo = ContractEventGradeRepo::new(store);
    let first = volume_grade::apply_volume_grade(
        &diagnostic(&source),
        &source,
        &buckets("BTC", 3600.0, 1500.0),
        END + 50,
    );
    repo.freeze_volume_assessment(&source, &first, END + 50)
        .unwrap();
    let later = volume_grade::apply_volume_grade(
        &diagnostic(&source),
        &source,
        &buckets("BTC", 12000.0, 5000.0),
        END + 100,
    );
    repo.upsert_assessment(&later, END + 100).unwrap();
    repo.upsert_assessment_with_aliases(&later, &[(&source.id, None, Some(&source.id))], END + 100)
        .unwrap();
    let stored = repo
        .get_assessment_for_source_signal(&source, &first.grade_version)
        .unwrap()
        .unwrap();
    assert_eq!(stored.grade, Grade::A);
    assert_eq!(stored.assessed_at_ms, END + 50);
}

#[test]
fn unavailable_first_decision_does_not_mature_when_later_data_arrives() {
    let (store, _path) = store();
    let source = source("frozen-unrated", "BTC");
    let first = materialize_volume_grades(&store, &[source.clone()], &[], END + 50, true).unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].state, ImpactGradeState::EvidenceInsufficient);
    store
        .upsert_contract_flow_buckets(&buckets("BTC", 12000.0, 5000.0))
        .unwrap();
    let later = materialize_volume_grades(&store, &[source.clone()], &[], END + 100, true).unwrap();
    assert_eq!(
        later[0].evidence.volume_rating.as_ref().unwrap().grade,
        None
    );
    assert_eq!(later[0].assessed_at_ms, first[0].assessed_at_ms);
    let mut projected = source;
    btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::apply_impact_assessment_to_signal(&mut projected,&later[0]);
    assert_eq!(projected.impact_level.as_deref(), Some("UNRATED"));
    assert!(projected.signal_label.unwrap().contains("量能未评级"));
}

#[test]
fn concurrent_source_freezes_have_one_immutable_winner() {
    let (store, _path) = store();
    let source = source("concurrent-source", "BTC");
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let workers = [(3600.0, 1500.0), (12000.0, 5000.0)]
        .into_iter()
        .map(|(total, net)| {
            let store = store.clone();
            let source = source.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                let candidate = volume_grade::apply_volume_grade(
                    &diagnostic(&source),
                    &source,
                    &buckets("BTC", total, net),
                    END + 50,
                );
                barrier.wait();
                ContractEventGradeRepo::new(store)
                    .freeze_volume_assessment(&source, &candidate, END + 50)
                    .unwrap()
            })
        })
        .collect::<Vec<_>>();
    let values = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(values[0].grade, values[1].grade);
    assert!(matches!(values[0].grade, Grade::A | Grade::S));
    let count = store
        .with_connection(|c| {
            Ok(c.query_row(
                "SELECT COUNT(*) FROM contract_event_impact_grades",
                [],
                |r| r.get::<_, i64>(0),
            )?)
        })
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn eth_volume_is_measured_in_eth_and_old_sources_are_not_silently_regraded() {
    let (store, _path) = store();
    let source = source("eth-own", "ETH");
    store
        .upsert_contract_flow_buckets(&buckets("ETH", 90000.0, 30000.0))
        .unwrap();
    let values = materialize_volume_grades(&store, &[source.clone()], &[], END + 50, true).unwrap();
    assert_eq!(values[0].grade, Grade::A);
    assert_eq!(
        values[0].evidence.volume_rating.as_ref().unwrap().symbol,
        "ETH"
    );
    let mut historical = source;
    historical.id = "historical".into();
    historical.ts -= 180001;
    assert!(
        materialize_volume_grades(&store, &[historical], &[], END + 50, true)
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn actual_background_materializer_persists_the_new_source_grade() {
    let (store, _path) = store();
    let source = source("background-hook", "BTC");
    store
        .upsert_contract_whale_signals(&[source.clone()])
        .unwrap();
    store
        .upsert_contract_flow_buckets(&buckets("BTC", 3600.0, 1500.0))
        .unwrap();
    let values=btc_toxic_flow_monitor_rs::contract_whale_monitor::persistence::materialize_contract_whale_impact_grades_nonblocking(Some(store.clone()),vec![source.clone()],END+50).await.unwrap();
    let volume = values
        .iter()
        .find(|value| value.evidence.volume_rating.is_some())
        .unwrap();
    assert_eq!(volume.grade, Grade::A);
    let stored = ContractEventGradeRepo::new(store)
        .get_assessment_for_source_signal(&source, &volume.grade_version)
        .unwrap()
        .unwrap();
    assert_eq!(stored.grade, volume.grade);
}

#[test]
fn new_a_is_protected_by_existing_permanent_retention() {
    let (store, _path) = store();
    let source = source("retained-volume-a", "BTC");
    store
        .upsert_contract_whale_signals(&[source.clone()])
        .unwrap();
    let assessment = volume_grade::apply_volume_grade(
        &diagnostic(&source),
        &source,
        &buckets("BTC", 3600.0, 1500.0),
        END + 50,
    );
    ContractEventGradeRepo::new(store.clone())
        .freeze_volume_assessment(&source, &assessment, END + 50)
        .unwrap();
    let result = store
        .prune_contract_whale_retention(0, 0, 0, 0, 0, 0, END + 100, END + 100)
        .unwrap();
    assert_eq!(result.permanent_signals_archived, 1);
    let version=store.with_connection(|c|Ok(c.query_row("SELECT impact_grade_version FROM contract_whale_signal_permanent WHERE signal_id=?1",[&source.id],|r|r.get::<_,String>(0))?)).unwrap();
    assert_eq!(version, assessment.grade_version);
    assert_eq!(
        ContractEventGradeRepo::new(store)
            .get_assessment_for_source_signal(&source, &version)
            .unwrap()
            .unwrap()
            .grade,
        Grade::A
    );
}

#[test]
fn only_an_actual_source_receipt_is_inherited_and_aliases_do_not_authorize_a_new_source() {
    let (store, _path) = store();
    let mut source = source("received", "BTC");
    source.discord_sent = true;
    source.discord_sent_at = Some(END);
    let repo = ContractEventGradeRepo::new(store);
    let value = volume_grade::apply_volume_grade(
        &diagnostic(&source),
        &source,
        &buckets("BTC", 3600.0, 1500.0),
        END + 50,
    );
    repo.freeze_volume_assessment(&source, &value, END + 50)
        .unwrap();
    assert!(repo
        .alert_already_sent(&source.id, &value.grade_version)
        .unwrap());
    let mut newer = source;
    newer.id = "unreceived".into();
    newer.merged_from = vec!["received".into()];
    newer.discord_sent = false;
    newer.discord_sent_at = None;
    let own = volume_grade::apply_volume_grade(
        &diagnostic(&newer),
        &newer,
        &buckets("BTC", 3600.0, 1500.0),
        END + 50,
    );
    repo.freeze_volume_assessment(&newer, &own, END + 50)
        .unwrap();
    assert!(!repo
        .alert_already_sent(&newer.id, &own.grade_version)
        .unwrap());
    assert!(!repo
        .alert_already_sent("absent", &own.grade_version)
        .unwrap());
    assert!(repo
        .mark_alert_sent(&newer.id, &own.grade_version, END + 100)
        .unwrap());
    assert!(!repo
        .mark_alert_sent(&newer.id, &own.grade_version, END + 101)
        .unwrap());
    assert!(repo
        .alert_already_sent(&newer.id, &own.grade_version)
        .unwrap());
}

#[test]
fn shared_failed_volume_read_marks_every_affected_decision_unavailable() {
    let (store,_path)=store();
    store.upsert_contract_flow_buckets(&buckets("BTC",3600.0,1500.0)).unwrap();
    store.with_write_connection(|db| {
        db.execute("UPDATE contract_flow_1s SET trade_count=-1 WHERE symbol='BTC' AND ts_bucket=?1",[END-1000])?;
        Ok(())
    }).unwrap();
    let a=source("failed-read-a","BTC");
    let b=source("failed-read-b","BTC");
    let result=materialize_volume_grades(&store,&[a,b],&[],END+100,true).unwrap();
    assert_eq!(result.len(),2);
    for assessment in &result {
        assert_eq!(assessment.state,ImpactGradeState::EvidenceInsufficient);
        assert!(assessment.reason_codes.iter().any(|x|x=="volume_read_unavailable"),
            "missing read failure reason for {}: {:?}",assessment.event_id,assessment.reason_codes);
        assert!(assessment.evidence.volume_rating.as_ref().unwrap().reason_codes.iter().any(|x|x=="volume_read_unavailable"));
    }
}

#[test]
fn read_failure_cache_is_scoped_to_exact_window() {
    let (store,_path)=store();
    store.upsert_contract_flow_buckets(&buckets("BTC",3600.0,1500.0)).unwrap();
    store.with_write_connection(|db| {
        db.execute("UPDATE contract_flow_1s SET trade_count=-1 WHERE symbol='BTC' AND ts_bucket=?1",[END-1000])?;Ok(())
    }).unwrap();
    let a=source("failed-window","BTC");
    let mut b=source("earlier-good-window","BTC");
    b.ts=END-5001;
    let result=materialize_volume_grades(&store,&[a,b],&[],END+100,true).unwrap();
    assert_eq!(result.len(),2);
    assert!(result[0].reason_codes.iter().any(|x|x=="volume_read_unavailable"));
    assert!(!result[1].reason_codes.iter().any(|x|x=="volume_read_unavailable"));
}
