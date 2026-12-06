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
    },
    storage::{
        contract_event_grade_repo::ContractEventGradeRepo,
        contract_whale_repo::{ContractWhaleRepo, ContractWhaleSignalQuery},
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

fn query(
    store: &SqliteStore,
    grade: &str,
    offset: usize,
    limit: usize,
) -> Vec<ContractWhaleSignal> {
    store
        .query_contract_whale_signals(&ContractWhaleSignalQuery {
            symbol: Some("BTC".into()),
            impact_level: Some(grade.into()),
            impact_grade_version: Some(volume_grade::canonical_grade_version(
                "BTC",
                "cwm_impact_v3_5",
            )),
            limit,
            offset,
            ..Default::default()
        })
        .unwrap()
}

#[test]
fn malformed_proofs_are_unrated_before_filter_and_pagination() {
    let (store, _) = store();
    let repo = ContractEventGradeRepo::new(store.clone());
    for id in [
        "z-empty",
        "y-calibrated",
        "x-arithmetic",
        "b-valid",
        "a-valid",
    ] {
        let source = source(id, "BTC");
        store
            .upsert_contract_whale_signals(&[source.clone()])
            .unwrap();
        let assessment = volume_grade::apply_volume_grade(
            &diagnostic(&source),
            &source,
            &buckets("BTC", 3600.0, 1500.0),
            END + 50,
        );
        repo.freeze_volume_assessment(&source, &assessment, END + 50)
            .unwrap();
        if id > "b-valid" {
            store.with_write_connection(|conn| {
                let raw: String = conn.query_row("SELECT evidence_json FROM contract_event_impact_grades WHERE event_id=?1",[id],|r|r.get(0))?;
                let mut evidence: serde_json::Value = serde_json::from_str(&raw)?;
                if id.starts_with('z') { evidence["volumeRating"]["windows"] = serde_json::json!([]); }
                if id.starts_with('y') { evidence["volumeRating"]["calibrationStatus"] = serde_json::json!("calibrated"); }
                if id.starts_with('x') { evidence["volumeRating"]["windows"][0]["totalBase"] = serde_json::json!(999999.0); }
                conn.execute("UPDATE contract_event_impact_grades SET evidence_json=?2 WHERE event_id=?1",rusqlite::params![id,evidence.to_string()])?; Ok(())
            }).unwrap();
            assert!(repo
                .get_assessment_for_signal(&source, &assessment.grade_version)
                .unwrap()
                .is_none());
        }
    }
    assert_eq!(query(&store, "A", 0, 1)[0].id, "b-valid");
    assert_eq!(query(&store, "A", 1, 1)[0].id, "a-valid");
    assert!(query(&store, "A", 2, 1).is_empty());
    assert_eq!(
        query(&store, "UNRATED", 0, 10)
            .iter()
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>(),
        vec!["z-empty", "y-calibrated", "x-arithmetic"]
    );
    let cursor = ContractWhaleSignalQuery {
        symbol: Some("BTC".into()),
        impact_level: Some("A".into()),
        impact_grade_version: Some(volume_grade::canonical_grade_version(
            "BTC",
            "cwm_impact_v3_5",
        )),
        cursor_ts: Some(END - 1),
        cursor_signal_id: Some("b-valid".into()),
        limit: 1,
        ..Default::default()
    };
    assert_eq!(
        store.query_contract_whale_signals(&cursor).unwrap()[0].id,
        "a-valid"
    );
}

#[test]
fn missing_volume_row_keeps_legacy_but_present_unrated_does_not_borrow_it() {
    let (store, _) = store();
    let repo = ContractEventGradeRepo::new(store.clone());
    let source = source("legacy", "BTC");
    store
        .upsert_contract_whale_signals(&[source.clone()])
        .unwrap();
    let mut old =
        behavior_grade::assess_btc_behavior_grade(&diagnostic(&source), &source, &[], END + 50);
    old.grade = Grade::A;
    old.state = ImpactGradeState::Confirmed;
    old.reason_codes.clear();
    repo.upsert_assessment(&old, END + 50).unwrap();
    assert_eq!(query(&store, "A", 0, 10).len(), 1);
    let unavailable =
        volume_grade::apply_volume_grade(&diagnostic(&source), &source, &[], END + 50);
    repo.freeze_volume_assessment(&source, &unavailable, END + 50)
        .unwrap();
    assert!(query(&store, "A", 0, 10).is_empty());
    assert_eq!(query(&store, "UNRATED", 0, 10).len(), 1);
}
