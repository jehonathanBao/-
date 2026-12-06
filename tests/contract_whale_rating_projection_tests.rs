use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    impact_grade::{
        assess_contract_impact_episode, ContractEventImpactGrade, ContractImpactEpisode,
    },
    ContractWhaleRuntimeConfig,
};
use btc_toxic_flow_monitor_rs::storage::{ContractEventGradeRepo, SqliteStore};

fn large_b_episode() -> ContractImpactEpisode {
    serde_json::from_value(serde_json::json!({
        "episodeId": "rating-explanation-roundtrip",
        "symbol": "BTC",
        "startTimeMs": 1_700_000_000_000_i64,
        "endTimeMs": 1_700_000_120_000_i64,
        "sourceEventIds": ["rating-explanation-source"],
        "peakWindowVolumeBtc": 7482.644,
        "totalVolumeBtc": 9000.0,
        "totalNotionalUsd": 770_040_706.3084,
        "netVolumeBtc": -2900.0,
        "volumeBasis": "raw_deduplicated",
        "uniqueTurnoverBtc": 7502.259,
        "uniqueTurnoverNotionalUsd": 643_409_372.7017,
        "liveLiquidationBtc": 156.822,
        "liveLiquidationNotionalUsd": 13_411_469.87588,
        "peakAbsPriceMovePct": 0.9274,
        "peakAbsOiChangePct": 0.8311,
        "confirmedSources": ["binance", "bitfinex"],
        "dataQuality": 95,
        "robustPercentile": 100.0,
        "robustZ": 3.2934,
        "baselineSampleCount": 3024,
        "baselineContext": {
            "windowSec": 300,
            "thresholdProfile": "binance_bitfinex",
            "requiredSamples": 2016,
            "lookbackFromMs": 1_698_789_900_000_i64,
            "lookbackToMs": 1_699_999_500_000_i64,
            "policyVersion": "window_population_7d_v1"
        }
    }))
    .unwrap()
}

#[test]
fn exact_rating_inputs_and_a_missing_gate_survive_storage_and_restart() {
    let episode = large_b_episode();
    let cfg = ContractWhaleRuntimeConfig::default();
    let value = assess_contract_impact_episode(&episode, &cfg, episode.end_time_ms);
    assert_eq!(value.grade, ContractEventImpactGrade::B);
    let evidence = serde_json::to_value(&value.evidence).unwrap();
    assert_eq!(evidence["assessmentInputs"]["totalVolumeNative"], 9000.0);
    assert_eq!(evidence["assessmentInputs"]["netVolumeNative"], -2900.0);
    assert_eq!(
        evidence["assessmentInputs"]["volumeBasis"],
        "raw_deduplicated"
    );
    assert_eq!(evidence["nextTierMissing"]["grade"], "A");
    let missing = evidence["nextTierMissing"]["checks"].as_array().unwrap();
    assert_eq!(
        missing.len(),
        1,
        "only the A robust-Z gate should be missing"
    );
    assert_eq!(missing[0]["actual"], 3.2934);
    assert_eq!(missing[0]["threshold"], 4.0);

    let path =
        std::env::temp_dir().join(format!("rating-evidence-{}.sqlite", uuid::Uuid::new_v4()));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    let repo = ContractEventGradeRepo::new(store.clone());
    repo.upsert_assessment(&value, episode.end_time_ms).unwrap();
    assert!(repo
        .mark_alert_sent(
            &value.event_id,
            &value.grade_version,
            episode.end_time_ms + 1
        )
        .unwrap());
    repo.upsert_assessment(&value, episode.end_time_ms + 2)
        .unwrap();
    assert!(!repo
        .mark_alert_sent(
            &value.event_id,
            &value.grade_version,
            episode.end_time_ms + 3
        )
        .unwrap());
    let loaded = repo
        .get_assessment(&value.event_id, &value.grade_version)
        .unwrap()
        .unwrap();
    assert_eq!(serde_json::to_value(&loaded.evidence).unwrap(), evidence);
    assert_eq!(loaded.grade, value.grade);
    assert_eq!(loaded.state, value.state);
    drop(repo);
    drop(store);
    let reopened = SqliteStore::open(path.to_str().unwrap()).unwrap();
    let reopened_repo = ContractEventGradeRepo::new(reopened.clone());
    let after_restart = reopened_repo
        .get_assessment(&value.event_id, &value.grade_version)
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::to_value(after_restart.evidence).unwrap(),
        evidence
    );
    assert_eq!(after_restart.grade, ContractEventImpactGrade::B);
    drop(reopened_repo);
    drop(reopened);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn legacy_episode_without_volume_basis_remains_unknown_in_saved_explanation() {
    let mut doc = serde_json::to_value(large_b_episode()).unwrap();
    doc.as_object_mut().unwrap().remove("volumeBasis");
    let episode: ContractImpactEpisode = serde_json::from_value(doc).unwrap();
    let value = assess_contract_impact_episode(
        &episode,
        &ContractWhaleRuntimeConfig::default(),
        episode.end_time_ms,
    );
    let evidence = serde_json::to_value(value.evidence).unwrap();
    assert!(evidence["assessmentInputs"].is_object());
    assert!(evidence["assessmentInputs"]["volumeBasis"].is_null());
}
