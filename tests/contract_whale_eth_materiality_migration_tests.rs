mod support;

use btc_toxic_flow_monitor_rs::{
    contract_whale_monitor::{
        impact_grade::{
            apply_impact_assessment_to_signal, ContractEventImpactAssessment,
            ContractEventImpactGrade, ImpactGradeState,
        },
        persistence::{
            backfill_contract_whale_impact_grades_nonblocking,
            materialize_contract_whale_impact_grades_nonblocking,
        },
        types::{ContractFlowBucket, ContractWhaleSignal},
    },
    storage::{
        contract_whale_repo::{ContractWhaleDiscordOutboxStatus, ContractWhaleRepo},
        ContractEventGradeRepo, SqliteStore,
    },
};
use support::temp_store;

const DAY_MS: i64 = 86_400_000;

fn eth_signal(id: &str, ts: i64, notional_usd: f64) -> ContractWhaleSignal {
    let mut signal: ContractWhaleSignal = serde_json::from_value(serde_json::json!({
        "id": id, "ts": ts, "symbol": "ETH", "baseAsset": "ETH", "quantityUnit": "ETH",
        "windowSec": 60, "signalType": "aggressive_buy", "direction": "buy",
        "severity": "medium", "score": 90, "totalVolumeBtc": notional_usd / 4000.0,
        "netVolumeBtc": notional_usd / 4000.0 * 0.8, "totalNotionalUsd": notional_usd,
        "dominance": 0.8, "priceMovePct": 0.7, "mainExchange": "binance",
        "exchanges": [], "dataQuality": 95, "thresholdProfile": "binance_only",
        "impactLevel": "C", "impactGradeState": "confirmed", "impactGradeVersion": "cwm_impact_v3_5",
        "discordEligible": false, "discordSent": false, "discordReason": "event_tape_projection_pending",
        "finalResult": "synthetic migration fixture", "readOnly": true,
        "analysisOnly": true, "executionEnabled": false,
        "eventLifecycle": {"eventId": id, "startTime": ts, "lastUpdateTime": ts}
    })).unwrap();
    // Preserve the explicit source profile when the persisted signal is reloaded.
    signal.active_sources.eligible_contract_sources = vec!["binance".into()];
    signal
}

fn seed_complete_eth_evidence(store: &SqliteStore, signal: &ContractWhaleSignal) {
    let cutoff = signal.ts - 600_000;
    let mut buckets = (0..10_000)
        .map(|index| {
            let volume = 10.0 + (index % 100) as f64;
            serde_json::from_value::<ContractFlowBucket>(serde_json::json!({
                "tsBucket": cutoff - (10_000 - index) as i64 * 60_000,
                "exchange": "binance", "symbol": "ETH", "marketType": "perp",
                "sourceRole": "primary", "buyVolumeBtc": volume, "sellVolumeBtc": 0.0,
                "buyNotionalUsd": volume * 4000.0, "sellNotionalUsd": 0.0,
                "tradeCount": 10, "maxSingleTradeBtc": volume, "vwap": 4000.0
            }))
            .unwrap()
        })
        .collect::<Vec<_>>();
    for (exchange, share) in [("binance", 0.9), ("bitfinex", 0.1)] {
        let volume = signal.total_volume_btc * share;
        buckets.push(
            serde_json::from_value(serde_json::json!({
                "tsBucket": signal.ts - 1000, "exchange": exchange, "symbol": "ETH",
                "marketType": "perp", "sourceRole": "primary",
                "buyVolumeBtc": volume * 0.9, "sellVolumeBtc": volume * 0.1,
                "buyNotionalUsd": volume * 0.9 * 4000.0,
                "sellNotionalUsd": volume * 0.1 * 4000.0,
                "tradeCount": 100, "maxSingleTradeBtc": volume / 100.0, "vwap": 4000.0
            }))
            .unwrap(),
        );
    }
    store.upsert_contract_flow_buckets(&buckets).unwrap();
}

fn legacy_policy(notional_usd: f64) -> serde_json::Value {
    serde_json::json!({
        "policyVersion": "legacy_global_v0", "symbol": "ETH",
        "bMinEventNotionalUsd": 50_000_000.0, "aMinEventNotionalUsd": 150_000_000.0,
        "sMinLiveLiquidationNotionalUsd": 250_000_000.0,
        "sMinUniqueTurnoverNotionalUsd": 1_000_000_000.0,
        "totalNotionalUsd": notional_usd, "nativeBtcFallback": false
    })
}

async fn seed_legacy_assessment(
    store: &SqliteStore,
    signal: &ContractWhaleSignal,
    grade: &str,
    policy: Option<serde_json::Value>,
) -> ContractEventImpactAssessment {
    store.upsert_contract_whale_signal(signal).unwrap();
    let generated = materialize_contract_whale_impact_grades_nonblocking(
        Some(store.clone()),
        vec![signal.clone()],
        signal.ts + 1000,
    )
    .await
    .unwrap();
    assert_eq!(generated.len(), 1);
    let mut value = serde_json::to_value(&generated[0]).unwrap();
    value["eventId"] = value["episodeId"].clone();
    value["grade"] = grade.into();
    value["state"] = "confirmed".into();
    value["status"] = "graded".into();
    value["reasonCodes"] = serde_json::json!(["legacy_confirmed_fixture"]);
    value["evidence"]["materialityPolicy"] = policy.unwrap_or(serde_json::Value::Null);
    let original: ContractEventImpactAssessment = serde_json::from_value(value).unwrap();
    ContractEventGradeRepo::new(store.clone())
        .upsert_assessment(&original, signal.ts + 1000)
        .unwrap();
    original
}

fn outbox_snapshot(store: &SqliteStore) -> Vec<(String, String, i64, Option<i64>, String)> {
    store
        .with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT signal_id, status, attempts, sent_at, payload_json
             FROM contract_whale_discord_outbox ORDER BY signal_id",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .unwrap()
}

fn assert_eth_policy(value: &ContractEventImpactAssessment, expected_notional: f64) {
    let json = serde_json::to_value(value).unwrap();
    let policy = &json["evidence"]["materialityPolicy"];
    assert_eq!(
        value.grade_version, "cwm_impact_v3_5",
        "the grade namespace must remain stable"
    );
    assert_eq!(policy["policyVersion"], "symbol_materiality_v1");
    assert_eq!(policy["symbol"], "ETH");
    assert_eq!(policy["bMinEventNotionalUsd"], 40_000_000.0);
    assert_eq!(policy["aMinEventNotionalUsd"], 120_000_000.0);
    assert_eq!(policy["sMinLiveLiquidationNotionalUsd"], 250_000_000.0);
    assert_eq!(policy["sMinUniqueTurnoverNotionalUsd"], 800_000_000.0);
    assert_eq!(policy["totalNotionalUsd"], expected_notional);
    assert_eq!(policy["nativeBtcFallback"], false);
}

#[tokio::test]
async fn complete_historical_eth_evidence_regrades_without_enqueuing_unsent_history() {
    let store = temp_store("eth-policy-history-unsent");
    let signal = eth_signal("historical-unsent", 30 * DAY_MS, 45_000_000.0);
    seed_complete_eth_evidence(&store, &signal);
    let old = seed_legacy_assessment(&store, &signal, "C", Some(legacy_policy(45_000_000.0))).await;
    let raw_before = store.list_contract_whale_signals("ETH", None, 10).unwrap();
    let before = outbox_snapshot(&store);
    assert!(before.is_empty());
    backfill_contract_whale_impact_grades_nonblocking(
        Some(store.clone()),
        signal.ts,
        signal.ts,
        signal.ts + 5000,
    )
    .await
    .unwrap();
    let refreshed = ContractEventGradeRepo::new(store.clone())
        .get_assessment(&old.event_id, &old.grade_version)
        .unwrap()
        .unwrap();
    assert_eq!(refreshed.grade, ContractEventImpactGrade::B);
    assert_eq!(refreshed.state, ImpactGradeState::Confirmed);
    assert_eth_policy(&refreshed, 45_000_000.0);
    assert_eq!(outbox_snapshot(&store), before);
    assert_eq!(
        serde_json::to_value(store.list_contract_whale_signals("ETH", None, 10).unwrap()).unwrap(),
        serde_json::to_value(raw_before).unwrap(),
        "maintenance changes the grade ledger, not raw delivery state",
    );
}

#[tokio::test]
async fn delivered_eth_c_upgrades_keep_receipts_and_cannot_enqueue_again() {
    for (notional, expected_grade) in [
        (45_000_000.0, ContractEventImpactGrade::B),
        (125_000_000.0, ContractEventImpactGrade::A),
    ] {
        let store = temp_store("eth-policy-history-sent");
        let signal = eth_signal("historical-sent", 30 * DAY_MS, notional);
        seed_complete_eth_evidence(&store, &signal);
        let old = seed_legacy_assessment(&store, &signal, "C", Some(legacy_policy(notional))).await;
        assert_eq!(
            store
                .enqueue_contract_whale_event_tape(&[signal.clone()], signal.ts + 1000)
                .unwrap(),
            1
        );
        let sent_at = signal.ts + 2000;
        store
            .update_contract_whale_discord_status(&signal.id, true, Some(sent_at))
            .unwrap();
        store
            .finish_contract_whale_discord_outbox(
                &signal.id,
                ContractWhaleDiscordOutboxStatus::Sent,
                None,
                Some(sent_at),
                None,
            )
            .unwrap();
        let repo = ContractEventGradeRepo::new(store.clone());
        repo.mark_episode_alert_sent(&old.episode_id, &old.grade_version, sent_at)
            .unwrap();
        let before = outbox_snapshot(&store);
        backfill_contract_whale_impact_grades_nonblocking(
            Some(store.clone()),
            signal.ts,
            signal.ts,
            signal.ts + 5000,
        )
        .await
        .unwrap();
        let refreshed = repo
            .get_assessment(&old.event_id, &old.grade_version)
            .unwrap()
            .unwrap();
        assert_eq!(refreshed.grade, expected_grade);
        assert_eth_policy(&refreshed, notional);
        let grade_receipt: Option<i64> = store.with_connection(|conn| Ok(conn.query_row(
            "SELECT discord_sent_at_ms FROM contract_event_impact_grades WHERE event_id = ?1 AND grade_version = ?2",
            [&old.event_id, &old.grade_version], |row| row.get(0),
        )?)).unwrap();
        assert_eq!(grade_receipt, Some(sent_at));
        let mut reprojected = store
            .list_contract_whale_signals("ETH", None, 10)
            .unwrap()
            .remove(0);
        assert!(reprojected.discord_sent);
        assert_eq!(reprojected.discord_sent_at, Some(sent_at));
        apply_impact_assessment_to_signal(&mut reprojected, &refreshed);
        assert_eq!(
            store
                .enqueue_contract_whale_event_tape(&[reprojected], signal.ts + 6000)
                .unwrap(),
            0
        );
        assert_eq!(
            outbox_snapshot(&store),
            before,
            "a C-to-B/A upgrade cannot alter or append an outbound message"
        );
        assert!(store
            .claim_contract_whale_discord_outbox(10, signal.ts + 6000)
            .unwrap()
            .is_empty());
    }
}

#[tokio::test]
async fn expired_confirmed_eth_history_keeps_original_or_missing_policy() {
    for policy in [Some(legacy_policy(125_000_000.0)), None] {
        let store = temp_store("eth-policy-history-expired");
        let signal = eth_signal("expired-confirmed", DAY_MS, 125_000_000.0);
        let old = seed_legacy_assessment(&store, &signal, "A", policy.clone()).await;
        let repo = ContractEventGradeRepo::new(store.clone());
        repo.mark_episode_alert_sent(&old.episode_id, &old.grade_version, signal.ts + 2000)
            .unwrap();
        let before = serde_json::to_value(
            repo.get_assessment(&old.event_id, &old.grade_version)
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            before["evidence"]["materialityPolicy"],
            policy
                .map(|value| {
                    // Compare the persisted typed policy; serde adds explicit nulls
                    // for optional native thresholds absent in this legacy input.
                    let typed: btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::ImpactMaterialityPolicy =
                        serde_json::from_value(value).unwrap();
                    serde_json::to_value(typed).unwrap()
                })
                .unwrap_or(serde_json::Value::Null)
        );
        backfill_contract_whale_impact_grades_nonblocking(
            Some(store.clone()),
            signal.ts,
            signal.ts,
            30 * DAY_MS,
        )
        .await
        .unwrap();
        let retained = repo
            .get_assessment(&old.event_id, &old.grade_version)
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::to_value(&retained).unwrap(),
            before,
            "expired evidence cannot certify the new policy or replace its prior assessment"
        );
        assert_eq!(retained.grade, ContractEventImpactGrade::A);
        assert!(repo
            .episode_alert_already_sent(&old.episode_id, &old.grade_version)
            .unwrap());
        assert!(outbox_snapshot(&store).is_empty());
    }
}
