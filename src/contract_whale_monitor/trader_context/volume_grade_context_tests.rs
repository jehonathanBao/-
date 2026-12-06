use super::canonical_grade;
use crate::contract_whale_monitor::{
    behavior_grade, config,
    impact_grade::{
        AssessmentStatus, ContractEventImpactAssessment, ContractEventImpactGrade as Grade,
        ImpactGradeEvidence, ImpactGradeState,
    },
    types::{ContractFlowBucket, ContractWhaleSignal},
    volume_grade,
};
use crate::storage::{
    contract_event_grade_repo::ContractEventGradeRepo, contract_whale_repo::ContractWhaleRepo,
    SqliteStore,
};
use rusqlite::params;
const END: i64 = 1_800_000_000_000;
fn fixture() -> (
    SqliteStore,
    ContractWhaleSignal,
    ContractEventImpactAssessment,
) {
    let path = std::env::temp_dir().join(format!("volume-context-{}.sqlite", uuid::Uuid::new_v4()));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    let source:ContractWhaleSignal=serde_json::from_value(serde_json::json!({"id":"context-source","ts":END-1,"symbol":"BTC","windowSec":60,"signalType":"aggressive_buy","direction":"buy","severity":"high","score":95,"totalVolumeBtc":100.0,"netVolumeBtc":60.0,"totalNotionalUsd":8000000.0,"dominance":0.8,"mainExchange":"binance","exchanges":[],"dataQuality":95,"discordEligible":false,"discordSent":false,"discordReason":"candidate","finalResult":"candidate","readOnly":true,"analysisOnly":true,"executionEnabled":false})).unwrap();
    store.upsert_contract_whale_signal(&source).unwrap();
    store
        .with_connection(|c| {
            c.execute(
                "UPDATE contract_whale_signals SET created_at=?1 WHERE signal_id=?2",
                params![END, source.id],
            )?;
            Ok(())
        })
        .unwrap();
    let configured = config::contract_whale_runtime_config()
        .impact_grade_v3
        .grade_version;
    let mut evidence = serde_json::to_value(ImpactGradeEvidence::default()).unwrap();
    evidence["behaviorRating"] = serde_json::json!({"policyVersion":behavior_grade::BTC_BEHAVIOR_GRADE_POLICY,"sourceEventId":source.id,"causalCutoffMs":END,"processId":"source-process","behavior":"buy","processState":"confirmed","qualifiedIndependentWindows":2,"closedMinuteBins":2,"latestWindowQualified":true,"qualifiedWindowIds":[],"contextLoadedRows":2,"contextTruncated":false,"supportingEvidence":[],"contradictingEvidence":[],"missingEvidence":[],"marketImpactGrade":"S","marketImpactState":"confirmed","marketImpactIsCausal":true,"gradeSemantics":"behavior"});
    let old = ContractEventImpactAssessment {
        event_id: source.id.clone(),
        episode_id: "episode".into(),
        symbol: "BTC".into(),
        grade_version: behavior_grade::canonical_grade_version("BTC", &configured),
        grade: Grade::S,
        state: ImpactGradeState::Confirmed,
        status: AssessmentStatus::Graded,
        reason_codes: vec![],
        assessed_at_ms: END,
        evidence: serde_json::from_value(evidence).unwrap(),
    };
    ContractEventGradeRepo::new(store.clone())
        .upsert_assessment(&old, END)
        .unwrap();
    let buckets = (0..300)
        .map(|i| ContractFlowBucket {
            ts_bucket: END - 300000 + i * 1000,
            exchange: "binance".into(),
            symbol: "BTC".into(),
            buy_volume_btc: 7.0,
            sell_volume_btc: 3.0,
            trade_count: 2,
            ..Default::default()
        })
        .collect::<Vec<_>>();
    let mut new = volume_grade::apply_volume_grade(&old, &source, &buckets, END);
    new.grade_version = volume_grade::canonical_grade_version("BTC", &configured);
    (store, source, new)
}
fn read(
    store: &SqliteStore,
    source: &ContractWhaleSignal,
    cutoff: i64,
) -> Option<super::GradeAssociation> {
    store
        .with_connection(|c| canonical_grade(c, &source.id, source.ts, cutoff))
        .unwrap()
}
#[test]
fn new_grade_owns_letter_and_retains_behavior_process() {
    let (store, source, new) = fixture();
    assert_eq!(new.grade, Grade::A);
    ContractEventGradeRepo::new(store.clone())
        .upsert_assessment(&new, END)
        .unwrap();
    let result = read(&store, &source, END).unwrap();
    assert_eq!(result.grade, "A");
    assert_eq!(result.grade_process_id, "source-process");
    assert_eq!(result.source_event_id, source.id);
    assert!(store
        .with_connection(|c| canonical_grade(c, &source.id, source.ts - 1, END))
        .unwrap()
        .is_none());
}
#[test]
fn absent_or_future_assessment_preserves_legacy_at_cutoff() {
    let (store, source, new) = fixture();
    assert_eq!(read(&store, &source, END).unwrap().grade, "S");
    ContractEventGradeRepo::new(store.clone())
        .upsert_assessment(&new, END + 1)
        .unwrap();
    assert_eq!(read(&store, &source, END).unwrap().grade, "S");
    assert_eq!(read(&store, &source, END + 1).unwrap().grade, "A");
}
#[test]
fn present_invalid_unrated_and_oversize_proofs_never_borrow_legacy() {
    for case in 0..9 {
        let (store, source, mut new) = fixture();
        match case {
            0 => new.evidence.volume_rating.as_mut().unwrap().windows.clear(),
            1 => new.evidence.volume_rating.as_mut().unwrap().source_event_id = "neighbor".into(),
            2 => {
                new.evidence
                    .volume_rating
                    .as_mut()
                    .unwrap()
                    .source_cutoff_ms -= 1
            }
            3 => {
                new.evidence
                    .behavior_rating
                    .as_mut()
                    .unwrap()
                    .source_event_id = "neighbor".into()
            }
            4 => new = volume_grade::apply_volume_grade(&new, &source, &[], END),
            5 => {
                new.evidence
                    .volume_rating
                    .as_mut()
                    .unwrap()
                    .total_volume_base = Some(900000.0)
            }
            6 => new.assessed_at_ms = END + 100,
            _ => {}
        }
        ContractEventGradeRepo::new(store.clone())
            .upsert_assessment(&new, END)
            .unwrap();
        if case >= 7 {
            store.with_connection(|c|{c.execute("UPDATE contract_event_impact_grades SET evidence_json=?1 WHERE grade_version=?2",params![if case==7 {"x".repeat(262145)}else{"{".into()},new.grade_version])?;Ok(())}).unwrap();
        }
        assert!(read(&store, &source, END).is_none(), "case {case}");
    }
}
#[test]
fn source_payload_identity_and_bound_are_required() {
    for case in 0..3 {
        let (store, source, new) = fixture();
        ContractEventGradeRepo::new(store.clone())
            .upsert_assessment(&new, END)
            .unwrap();
        store
            .with_connection(|c| {
                let payload = match case {
                    0 => {
                        let mut v = serde_json::to_value(&source)?;
                        v["id"] = "neighbor".into();
                        v.to_string()
                    }
                    1 => "x".repeat(262145),
                    _ => "{".into(),
                };
                c.execute(
                    "UPDATE contract_whale_signals SET payload_json=?1 WHERE signal_id=?2",
                    params![payload, source.id],
                )?;
                Ok(())
            })
            .unwrap();
        assert!(read(&store, &source, END).is_none());
    }
}

#[test]
fn sending_a_receipt_cannot_change_an_earlier_volume_grade_association() {
    for case in 0..3 {
        for episode_receipt in [false, true] {
            let (store, source, mut new) = fixture();
            if case == 1 {
                new = volume_grade::apply_volume_grade(&new, &source, &[], END);
            }
            let repo = ContractEventGradeRepo::new(store.clone());
            repo.upsert_assessment(&new, END).unwrap();
            if case == 2 {
                store.with_write_connection(|c|{
                    let mut evidence=serde_json::to_value(&new.evidence)?;
                    evidence["volumeRating"]["windows"]=serde_json::json!([]);
                    c.execute("UPDATE contract_event_impact_grades SET evidence_json=?1 WHERE event_id=?2 AND grade_version=?3",params![evidence.to_string(),new.event_id,new.grade_version])?;Ok(())
                }).unwrap();
            }
            let before = read(&store, &source, END + 1).map(|value| value.grade);
            assert_eq!(before, if case == 0 { Some("A".into()) } else { None });
            if episode_receipt {
                repo.mark_episode_alert_sent(&new.episode_id, &new.grade_version, END + 10)
                    .unwrap();
            } else {
                repo.mark_alert_sent(&source.id, &new.grade_version, END + 10)
                    .unwrap();
            }
            assert_eq!(
                read(&store, &source, END + 1).map(|value| value.grade),
                before,
                "case={case},episode={episode_receipt}"
            );
        }
    }
}
