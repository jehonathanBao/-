use super::super::impact_forecast::calibration_tests::{prior, signal};
use super::super::impact_v4_2::{
    build_hybrid_forecast, CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
};
use super::*;

struct TestStore(SqliteStore);
impl TestStore {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("cwm-calibration-{}.sqlite", uuid::Uuid::new_v4()));
        let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
        store.migrate().unwrap();
        Self(store)
    }
}
impl Drop for TestStore {
    fn drop(&mut self) {
        // Only the unique database created by this fixture, never runtime data.
        let _ = std::fs::remove_file(self.0.path());
    }
}

fn forecast(id: &str, ts: i64) -> ContractWhaleMultiHorizonImpactForecast {
    let mut forecast = build_hybrid_forecast(&signal(id, ts, true), &[], &[], ts);
    forecast.horizons.truncate(1);
    forecast.dominant_horizon = "15m".into();
    forecast.source_policy = "binance_only".into();
    forecast.binance_evidence_complete = true;
    forecast
}

fn outcome(id: &str, ts: i64) -> ContractWhaleHorizonOutcome {
    let mut outcome = prior(id, ts, true);
    outcome.outcome_version = CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION.into();
    outcome
}

#[test]
fn calibration_availability_policy_is_versioned_and_legacy_gate_fails_closed() {
    let store = TestStore::new();
    let current = forecast("policy-current", 2_000_000);
    let mut json = serde_json::to_value(&current).unwrap();
    assert_eq!(json["outcomeAvailabilityPolicy"], "evaluated_by_event_v1");
    json.as_object_mut().unwrap().remove("outcomeAvailabilityPolicy");
    let legacy = serde_json::from_value(json).unwrap();
    let config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    let decision = evaluate_forecast_gate(&store.0, &legacy, &config, current.event_ts).unwrap();
    assert!(!decision.allowed);
    assert_eq!(decision.reason, "outcome_availability_policy_ineligible");
}

#[test]
fn calibration_gate_does_not_mix_legacy_availability_policies() {
    let store = TestStore::new();
    store.0.upsert_contract_whale_impact_forecasts(&[
        forecast("policy-new", 60_000), forecast("policy-old", 120_000),
    ]).unwrap();
    store.0.upsert_contract_whale_horizon_outcomes(&[
        outcome("policy-new", 60_000), outcome("policy-old", 120_000),
    ]).unwrap();
    store.0.with_write_connection(|conn| {
        conn.execute("UPDATE contract_whale_impact_forecasts SET payload_json = json_remove(payload_json, '$.outcomeAvailabilityPolicy') WHERE event_id = ?1", ["policy-old"])?;
        Ok(())
    }).unwrap();
    let current = forecast("policy-current", 2_000_000);
    let evidence = gate_outcomes(&store.0, &current, 900).unwrap();
    assert_eq!(evidence.expected_episodes.len(), 1);
    assert_eq!(evidence.outcomes.len(), 1);
    assert_eq!(evidence.outcomes[0].event_id, "policy-new");
}

#[test]
fn calibration_reference_policy_is_versioned_and_legacy_gate_fails_closed() {
    let store = TestStore::new();
    let current = forecast("reference-policy-current", 2_000_000);
    let mut json = serde_json::to_value(&current).unwrap();
    assert_eq!(json["referenceAvailabilityPolicy"], "received_by_event_v1");
    json.as_object_mut().unwrap().remove("referenceAvailabilityPolicy");
    let legacy = serde_json::from_value(json).unwrap();
    let config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    let decision = evaluate_forecast_gate(&store.0, &legacy, &config, current.event_ts).unwrap();
    assert!(!decision.allowed);
    assert_eq!(decision.reason, "reference_availability_policy_ineligible");
}

#[test]
fn calibration_gate_does_not_mix_legacy_reference_policies() {
    let store = TestStore::new();
    store.0.upsert_contract_whale_impact_forecasts(&[
        forecast("reference-new", 60_000), forecast("reference-old", 120_000),
    ]).unwrap();
    store.0.upsert_contract_whale_horizon_outcomes(&[
        outcome("reference-new", 60_000), outcome("reference-old", 120_000),
    ]).unwrap();
    store.0.with_write_connection(|conn| {
        conn.execute("UPDATE contract_whale_impact_forecasts SET payload_json = json_remove(payload_json, '$.referenceAvailabilityPolicy') WHERE event_id = ?1", ["reference-old"])?;
        Ok(())
    }).unwrap();
    let current = forecast("reference-policy-current", 2_000_000);
    let evidence = gate_outcomes(&store.0, &current, 900).unwrap();
    assert_eq!(evidence.expected_episodes.len(), 1);
    assert_eq!(evidence.outcomes.len(), 1);
    assert_eq!(evidence.outcomes[0].event_id, "reference-new");
}

fn economic_fixture(
    markouts: impl Fn(usize) -> f64,
    cost: f64,
) -> (TestStore, ContractWhaleMultiHorizonImpactForecast) {
    let store = TestStore::new();
    let mut forecasts = Vec::new();
    let mut outcomes = Vec::new();
    for index in 0..200 {
        let id = format!("economic-{index}");
        let ts = 60_000 + index as i64 * 1_000;
        forecasts.push(forecast(&id, ts));
        let mut item = outcome(&id, ts);
        item.signed_markout_bps = Some(markouts(index));
        outcomes.push(item);
    }
    store
        .0
        .upsert_contract_whale_impact_forecasts(&forecasts)
        .unwrap();
    store
        .0
        .upsert_contract_whale_horizon_outcomes(&outcomes)
        .unwrap();
    let mut current = forecast("economic-current", 2_000_000);
    current.transaction_cost_bps = cost;
    (store, current)
}

fn multi_horizon_economic_fixture() -> (TestStore, ContractWhaleMultiHorizonImpactForecast) {
    let store = TestStore::new();
    let mut forecasts = Vec::new();
    let mut outcomes = Vec::new();
    for index in 0..200 {
        let id = format!("multi-{index}");
        let ts = 60_000 + index as i64 * 1_000;
        let prior_forecast = build_hybrid_forecast(&signal(&id, ts, true), &[], &[], ts);
        forecasts.push(prior_forecast);
        let first = outcome(&id, ts);
        for horizon_sec in super::super::impact_forecast::HORIZONS_SEC {
            let mut item = first.clone();
            item.horizon_sec = horizon_sec;
            item.evaluated_at = ts + horizon_sec as i64 * 1_000;
            item.signed_markout_bps = Some(25.0);
            outcomes.push(item);
        }
    }
    store
        .0
        .upsert_contract_whale_impact_forecasts(&forecasts)
        .unwrap();
    store
        .0
        .upsert_contract_whale_horizon_outcomes(&outcomes)
        .unwrap();
    let mut current = build_hybrid_forecast(
        &signal("multi-current", 100_000_000, true),
        &[],
        &[],
        100_000_000,
    );
    current.source_policy = "binance_only".into();
    current.binance_evidence_complete = true;
    current.transaction_cost_bps = 15.0;
    (store, current)
}

#[test]
fn calibration_gate_multi_horizon_selected_open_reserves_one_idempotent_unit() {
    let (store, current) = multi_horizon_economic_fixture();
    let mut config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    config.auto_gate_max_alerts_per_day = 1;
    let first = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert!(first.allowed);
    assert_eq!(first.state, "OPEN");
    let again = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert!(again.allowed);
    let charged: i64 = store.0.with_connection(|conn| {
        conn.query_row("SELECT COUNT(*) FROM contract_whale_v42_gate_evaluations WHERE gate_version = ?1 AND allowed = 1", [GATE_VERSION], |row| row.get(0)).map_err(Into::into)
    }).unwrap();
    assert_eq!(charged, 1);
}

#[test]
fn calibration_gate_linked_reservation_counts_once_across_version_labels() {
    let (store, current) = economic_fixture(|_| 25.0, 15.0);
    let mut config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    config.auto_gate_max_alerts_per_day = 2;
    assert!(
        evaluate_forecast_gate(&store.0, &current, &config, current.event_ts)
            .unwrap()
            .allowed
    );
    store.0.with_write_connection(|conn| {
        conn.execute("UPDATE contract_whale_v42_gate_budget_reservations SET gate_version = 'cwm_v4_2_auto_gate_v3_net_edge' WHERE event_id = ?1", [&current.event_id])?;
        conn.execute("UPDATE contract_whale_v42_gate_evaluations SET gate_version = 'cwm_v4_2_auto_gate_v3_net_edge' WHERE id = (SELECT selected_evaluation_id FROM contract_whale_v42_gate_budget_reservations WHERE event_id = ?1)", [&current.event_id])?;
        Ok(())
    }).unwrap();
    assert!(
        evaluate_forecast_gate(&store.0, &current, &config, current.event_ts)
            .unwrap()
            .allowed
    );
    let mut next = current.clone();
    next.event_id = "next-version-budget-event".into();
    next.episode_id = "next-version-budget-episode".into();
    assert!(
        evaluate_forecast_gate(&store.0, &next, &config, next.event_ts)
            .unwrap()
            .allowed
    );
    let reservations: i64 = store
        .0
        .with_connection(|conn| {
            conn.query_row(
                "SELECT COUNT(*) FROM contract_whale_v42_gate_budget_reservations",
                [],
                |row| row.get(0),
            )
            .map_err(Into::into)
        })
        .unwrap();
    assert_eq!(reservations, 2);
}

#[test]
fn calibration_gate_multi_horizon_canary_reserves_only_selected_event() {
    let (store, mut current) = multi_horizon_economic_fixture();
    let mut config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    config.auto_gate_min_open_samples = 1_000;
    config.auto_gate_canary_enabled = true;
    config.auto_gate_max_alerts_per_day = 1;
    for index in 0..1_000 {
        let candidate = format!("budget-canary-{index}");
        if deterministic_canary_slot(&candidate) {
            current.event_id = candidate;
            break;
        }
    }
    assert!(deterministic_canary_slot(&current.event_id));
    let first = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert_eq!(first.reason, "canary_sampled");
    assert!(first.allowed);
    let again = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert!(again.allowed);
    let charged: i64 = store.0.with_connection(|conn| {
        conn.query_row("SELECT COUNT(*) FROM contract_whale_v42_gate_evaluations WHERE gate_version = ?1 AND allowed = 1", [GATE_VERSION], |row| row.get(0)).map_err(Into::into)
    }).unwrap();
    assert_eq!(charged, 1);
}

#[test]
fn calibration_gate_reused_reservation_keeps_current_health_diagnostics() {
    let (store, first) = economic_fixture(|_| 25.0, 15.0);
    let mut config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    config.auto_gate_max_alerts_per_day = 1;

    let first_decision = evaluate_forecast_gate(&store.0, &first, &config, first.event_ts).unwrap();
    assert!(first_decision.allowed);
    assert_eq!(first_decision.state, "OPEN");

    let mut second = first.clone();
    second.event_id = "economic-other-event".into();
    second.episode_id = "economic-other-episode".into();
    second.transaction_cost_bps = 30.0;
    let second_decision =
        evaluate_forecast_gate(&store.0, &second, &config, first.event_ts + 1_000).unwrap();
    assert!(!second_decision.allowed);
    assert_eq!(second_decision.net_mean_bps, Some(-5.0));
    assert_eq!(second_decision.net_median_bps, Some(-5.0));

    let retry_at = first.event_ts + 2_000;
    let retry = evaluate_forecast_gate(&store.0, &first, &config, retry_at).unwrap();
    assert!(retry.allowed);
    assert_eq!(retry.state, "OPEN");
    let snapshot = health(&store.0, &config).unwrap();
    let current = snapshot
        .cohorts
        .iter()
        .find(|item| item.cohort_key == retry.cohort_key)
        .unwrap();
    assert_eq!(current.state, retry.state);
    assert_eq!(current.reason, retry.reason);
    assert_eq!(current.last_evaluated_at_ms, retry_at);
    assert_eq!(current.raw_sample_count, retry.raw_sample_count);
    assert_eq!(current.effective_sample_count, retry.effective_sample_count);
    assert_eq!(current.unique_episode_count, retry.unique_episode_count);
    assert_eq!(current.transaction_cost_bps, retry.transaction_cost_bps);
    assert_eq!(current.net_mean_bps, retry.net_mean_bps);
    assert_eq!(current.net_median_bps, retry.net_median_bps);
    assert_eq!(current.net_edge_basis, retry.net_edge_basis);
    assert_eq!(current.transaction_cost_bps, Some(15.0));
    assert_eq!(current.net_mean_bps, Some(10.0));
    assert_eq!(current.net_median_bps, Some(10.0));

    let (reservations, charged_evaluations, linked_charges): (i64, i64, i64) = store.0.with_connection(|conn| {
        let reservations = conn.query_row(
            "SELECT COUNT(*) FROM contract_whale_v42_gate_budget_reservations", [], |row| row.get(0)
        )?;
        let charged = conn.query_row(
            "SELECT COUNT(*) FROM contract_whale_v42_gate_evaluations WHERE allowed = 1", [], |row| row.get(0)
        )?;
        let linked = conn.query_row(
            "SELECT COUNT(*) FROM contract_whale_v42_gate_budget_reservations r JOIN contract_whale_v42_gate_evaluations e ON e.id = r.selected_evaluation_id WHERE e.allowed = 1", [], |row| row.get(0)
        )?;
        Ok((reservations, charged, linked))
    }).unwrap();
    assert_eq!(reservations, 1);
    assert_eq!(charged_evaluations, 1);
    assert_eq!(linked_charges, 1);
}

#[test]
fn calibration_gate_open_respects_daily_cap_for_distinct_events() {
    let (store, current) = economic_fixture(|_| 25.0, 15.0);
    let mut config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    config.auto_gate_max_alerts_per_day = 1;
    assert!(
        evaluate_forecast_gate(&store.0, &current, &config, current.event_ts)
            .unwrap()
            .allowed
    );
    let mut second = current.clone();
    second.event_id = "next-economic-event".into();
    second.episode_id = "next-economic-episode".into();
    let blocked = evaluate_forecast_gate(&store.0, &second, &config, second.event_ts).unwrap();
    assert!(!blocked.allowed);
    assert_eq!(blocked.reason, "daily_alert_budget_exhausted");
}

#[test]
fn calibration_gate_concurrent_stores_reserve_at_most_one_event() {
    let (store, first) = economic_fixture(|_| 25.0, 15.0);
    let second_store = SqliteStore::open(store.0.path().to_str().unwrap()).unwrap();
    second_store.migrate().unwrap();
    let mut second = first.clone();
    second.event_id = "concurrent-second-event".into();
    second.episode_id = "concurrent-second-episode".into();
    let mut config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    config.auto_gate_max_alerts_per_day = 1;
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
    let results = std::thread::scope(|scope| {
        let first_barrier = barrier.clone();
        let second_barrier = barrier.clone();
        let first_store = &store.0;
        let first_event = &first;
        let first_config = &config;
        let first_job = scope.spawn(move || {
            first_barrier.wait();
            evaluate_forecast_gate(first_store, first_event, first_config, first_event.event_ts)
                .unwrap()
        });
        let second_store = &second_store;
        let second_event = &second;
        let second_config = &config;
        let second_job = scope.spawn(move || {
            second_barrier.wait();
            evaluate_forecast_gate(
                second_store,
                second_event,
                second_config,
                second_event.event_ts,
            )
            .unwrap()
        });
        barrier.wait();
        [first_job.join().unwrap(), second_job.join().unwrap()]
    });
    assert_eq!(
        results.iter().filter(|decision| decision.allowed).count(),
        1
    );
    assert_eq!(
        results
            .iter()
            .filter(|decision| decision.reason == "daily_alert_budget_exhausted")
            .count(),
        1
    );
    let reservations: i64 = store
        .0
        .with_connection(|conn| {
            conn.query_row(
                "SELECT COUNT(*) FROM contract_whale_v42_gate_budget_reservations",
                [],
                |row| row.get(0),
            )
            .map_err(Into::into)
        })
        .unwrap();
    assert_eq!(reservations, 1);
}

#[test]
fn calibration_gate_legacy_allowed_evaluation_blocks_current_open() {
    let (store, current) = economic_fixture(|_| 25.0, 15.0);
    store.0.with_write_connection(|conn| {
        conn.execute("INSERT INTO contract_whale_v42_gate_evaluations (gate_version,cohort_key,evaluated_at_ms,state,allowed,reason,raw_sample_count,effective_sample_count,accuracy,coverage,payload_json) VALUES ('cwm_v4_2_auto_gate_v2','BTC:15m:bearish',?1,'OPEN',1,'legacy',200,200,1,1,'{}')", [current.event_ts - 1])?;
        Ok(())
    }).unwrap();
    let mut config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    config.auto_gate_max_alerts_per_day = 1;
    let decision = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert!(!decision.allowed);
    assert_eq!(decision.reason, "daily_alert_budget_exhausted");
}

#[test]
fn calibration_gate_rejects_perfect_accuracy_when_cost_exceeds_payoff() {
    let (store, current) = economic_fixture(|_| 1.0, 15.0);
    let config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    let decision = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert_eq!(decision.raw_sample_count, 200);
    assert_eq!(decision.accuracy, 1.0);
    assert!(!decision.allowed);
    assert_eq!(decision.reason, "net_edge_not_established");
}

#[test]
fn calibration_gate_rejects_win_rate_when_losses_dominate_payoff() {
    let (store, current) = economic_fixture(|index| if index < 120 { 1.0 } else { -10.0 }, 0.0);
    let config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    let decision = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert_eq!(decision.accuracy, 0.60);
    assert_eq!(decision.reason, "net_edge_not_established");
    assert!(!decision.allowed);
}

#[test]
fn calibration_gate_rejects_positive_mean_with_negative_median() {
    let (store, current) = economic_fixture(|index| if index < 120 { -1.0 } else { 100.0 }, 0.0);
    let mut config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    config.auto_gate_min_accuracy = 0.35;
    let decision = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert!(decision.net_mean_bps.unwrap() > 0.0);
    assert_eq!(decision.net_median_bps, Some(-1.0));
    assert_eq!(decision.reason, "net_edge_not_established");
    assert!(!decision.allowed);
}

#[test]
fn calibration_gate_rejects_invalid_declared_cost() {
    for cost in [-1.0, f64::NAN, f64::INFINITY] {
        let (store, current) = economic_fixture(|_| 25.0, cost);
        let config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
        let decision =
            evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
        assert!(!decision.allowed);
        assert_eq!(decision.reason, "invalid_transaction_cost_bps");
    }
}

#[test]
fn calibration_gate_canary_cannot_override_negative_net_edge() {
    let (store, mut current) = economic_fixture(|_| 1.0, 15.0);
    let mut config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    config.auto_gate_min_open_samples = 1_000;
    config.auto_gate_canary_enabled = true;
    for index in 0..1_000 {
        let candidate = format!("canary-{index}");
        if deterministic_canary_slot(&candidate) {
            current.event_id = candidate;
            break;
        }
    }
    assert!(deterministic_canary_slot(&current.event_id));
    let decision = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert_eq!(decision.reason, "net_edge_not_established");
    assert!(!decision.allowed);
}

#[test]
fn calibration_gate_opens_only_for_positive_net_mean_and_median() {
    let (store, current) = economic_fixture(|_| 25.0, 15.0);
    let config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    let decision = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert!(decision.allowed);
    assert_eq!(decision.state, "OPEN");
    assert_eq!(decision.net_mean_bps, Some(10.0));
    assert_eq!(decision.net_median_bps, Some(10.0));
    let reopened = SqliteStore::open(store.0.path().to_str().unwrap()).unwrap();
    reopened.migrate().unwrap();
    let snapshot = health(&reopened, &config).unwrap();
    assert_eq!(snapshot.version, GATE_VERSION);
    assert_eq!(snapshot.cohorts.len(), 1);
    assert_eq!(snapshot.cohorts[0].transaction_cost_bps, Some(15.0));
    assert_eq!(snapshot.cohorts[0].net_mean_bps, Some(10.0));
    assert_eq!(snapshot.cohorts[0].net_median_bps, Some(10.0));
    assert_eq!(
        snapshot.cohorts[0].net_edge_basis,
        "observed_signed_markout_minus_declared_cost_bps"
    );
    let persisted_payload = reopened.with_connection(|conn| {
        conn.query_row(
            "SELECT payload_json FROM contract_whale_v42_gate_evaluations WHERE gate_version = ?1 ORDER BY id DESC LIMIT 1",
            [GATE_VERSION],
            |row| row.get::<_, String>(0),
        ).map_err(Into::into)
    }).unwrap();
    let persisted: serde_json::Value = serde_json::from_str(&persisted_payload).unwrap();
    assert_eq!(persisted["netMeanBps"], 10.0);
    assert_eq!(persisted["netMedianBps"], 10.0);
}

#[test]
fn calibration_signed_success_rejects_unknown_and_nonfinite() {
    for direction in ["bullish", "bearish", "buy", "sell"] {
        assert!(aligned_success(direction, 17.942055752), "{direction}");
        assert!(!aligned_success(direction, -17.942055752));
        assert!(!aligned_success(direction, f64::INFINITY));
        assert!(!aligned_success(direction, f64::NAN));
        assert!(!aligned_success(direction, 0.0));
    }
    assert!(!aligned_success("unknown", 1.0));
    assert!(!aligned_success("neutral", 1.0));
}

#[test]
fn calibration_gate_counts_missing_expected_outcomes() {
    let store = TestStore::new();
    store
        .0
        .upsert_contract_whale_impact_forecasts(&[forecast("a", 60_000), forecast("b", 120_000)])
        .unwrap();
    store
        .0
        .upsert_contract_whale_horizon_outcomes(&[outcome("a", 60_000)])
        .unwrap();
    let current = forecast("current", 2_000_000);
    let config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    let decision = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert_eq!(decision.raw_sample_count, 1);
    assert_eq!(decision.accuracy, 1.0);
    assert_eq!(decision.coverage, 0.5);
    assert!(!decision.allowed);
    assert_eq!(decision.reason, "missing_or_invalid_outcomes");
}

#[test]
fn calibration_gate_excludes_unmatured_and_duplicate_episode_outcomes() {
    let store = TestStore::new();
    let a = outcome("a", 60_000);
    let mut duplicate = a.clone();
    duplicate.event_id = "duplicate".into();
    let mut duplicate_forecast = forecast("duplicate", 60_000);
    duplicate_forecast.episode_id = "a".into();
    store
        .0
        .upsert_contract_whale_impact_forecasts(&[
            forecast("a", 60_000),
            duplicate_forecast,
            forecast("future", 1_900_000),
        ])
        .unwrap();
    store
        .0
        .upsert_contract_whale_horizon_outcomes(&[
            a.clone(),
            duplicate,
            outcome("future", 1_900_000),
        ])
        .unwrap();
    let current = forecast("current", 2_000_000);
    let config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    let first = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert_eq!(first.raw_sample_count, 1);
    assert_eq!(first.unique_episode_count, 1);
    assert_eq!(first.effective_sample_count, 1.0);
    assert_eq!(first.coverage, 1.0);
    store
        .0
        .upsert_contract_whale_horizon_outcomes(&[a])
        .unwrap();
    let repeated = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert_eq!(
        serde_json::to_value(first).unwrap(),
        serde_json::to_value(repeated).unwrap()
    );
}

#[test]
fn calibration_gate_closed_and_invalid_outcomes_cannot_open() {
    let store = TestStore::new();
    store
        .0
        .upsert_contract_whale_impact_forecasts(&[
            forecast("closed", 60_000),
            forecast("invalid", 120_000),
        ])
        .unwrap();
    let mut closed = outcome("closed", 60_000);
    closed.state = "closed".into();
    let mut invalid = outcome("invalid", 120_000);
    invalid.price_coverage = 0.1;
    store
        .0
        .upsert_contract_whale_horizon_outcomes(&[closed, invalid])
        .unwrap();
    let current = forecast("current", 2_000_000);
    let mut config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    config.auto_gate_min_open_samples = 1;
    config.auto_gate_min_open_effective_samples = 0.5;
    let decision = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert!(!decision.allowed);
    assert_eq!(decision.coverage, 0.0);
    assert_eq!(decision.raw_sample_count, 0);
    assert!(!current.production_ready);
}

#[test]
fn calibration_gate_legacy_forecast_and_missing_candidates_fail_closed() {
    let store = TestStore::new();
    store
        .0
        .upsert_contract_whale_horizon_outcomes(&[outcome("orphan", 60_000)])
        .unwrap();
    let mut current = forecast("current", 2_000_000);
    let config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    let decision = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert_eq!(decision.coverage, 0.0);
    assert_eq!(decision.raw_sample_count, 0);
    assert_eq!(decision.reason, "expected_candidates_unavailable");
    current.forecast_version = "cwm_impact_v4_2_hybrid".into();
    let decision = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert!(!decision.allowed);
    assert_eq!(decision.reason, "forecast_version_ineligible");
}

#[test]
fn calibration_gate_uses_kish_effective_size_and_weighted_accuracy() {
    let store = TestStore::new();
    store
        .0
        .upsert_contract_whale_impact_forecasts(&[forecast("a", 60_000), forecast("b", 120_000)])
        .unwrap();
    let mut fallback = outcome("b", 120_000);
    fallback.behavior = "other".into();
    fallback.signed_markout_bps = Some(-10.0);
    store
        .0
        .upsert_contract_whale_horizon_outcomes(&[outcome("a", 60_000), fallback])
        .unwrap();
    let current = forecast("current", 2_000_000);
    let config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    let decision = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    let expected = super::super::impact_v4_2::effective_sample_size(&[1.0, 0.60]);
    assert!((decision.effective_sample_count - expected).abs() < 1e-9);
    assert!((decision.accuracy - 1.0 / 1.60).abs() < 1e-9);
}

#[test]
fn calibration_version_bump_preserves_daily_alert_budget() {
    let (store, current) = economic_fixture(|_| 25.0, 15.0);
    store
        .0
        .with_write_connection(|conn| {
            conn.execute(
                "INSERT INTO contract_whale_v42_gate_evaluations
            (gate_version, cohort_key, evaluated_at_ms, state, allowed, reason,
             raw_sample_count, effective_sample_count, accuracy, coverage, payload_json)
            VALUES (?1, 'BTC:15m:bearish', ?2, 'OPEN', 1, 'fixture', 1, 1, 1, 1, '{}')",
                rusqlite::params!["cwm_v4_2_auto_gate_v1", current.event_ts - 1],
            )?;
            Ok(())
        })
        .unwrap();
    let mut config = super::super::config::ContractWhaleImpactV4HybridConfig::default();
    config.auto_gate_max_alerts_per_day = 1;
    let decision = evaluate_forecast_gate(&store.0, &current, &config, current.event_ts).unwrap();
    assert!(!decision.allowed);
    assert_eq!(decision.reason, "daily_alert_budget_exhausted");
}

#[test]
fn calibration_gate_budget_reservation_migration_is_idempotent() {
    let store = TestStore::new();
    store.0.migrate().unwrap();
    store.0.migrate().unwrap();
    let table_count: i64 = store.0.with_connection(|conn| {
        conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'contract_whale_v42_gate_budget_reservations'",
            [],
            |row| row.get(0),
        ).map_err(Into::into)
    }).unwrap();
    assert_eq!(table_count, 1);
}

#[test]
fn calibration_gate_excludes_outcomes_computed_after_decision_event_time() {
    let current=forecast("gate-asof-current",2_000_000);
    let mut previous=outcome("gate-asof-prior",60_000);
    previous.evaluated_at=current.event_ts+1;
    let evidence=GateEvidence {expected_episodes:[previous.episode_id.clone()].into_iter().collect(),outcomes:vec![previous]};
    let config=super::super::config::ContractWhaleImpactV4HybridConfig::default();
    let (gate,status)=calculate(&current,&evidence,&config,current.event_ts,"15m",900);
    assert_eq!(gate.raw_sample_count,0);
    assert_eq!(status.raw_sample_count,0);
    assert!(!gate.allowed);
}
