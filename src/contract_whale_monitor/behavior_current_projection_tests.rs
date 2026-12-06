// Existing-case equivalence, including the original full-history rebuild path.
#[tokio::test]
async fn r34_current_storage_projection_preserves_nonempty_coupled_evidence() {
    use super::super::{behavior_read_model, trader_context::TraderContextRuntime};
    use crate::contract_whale_monitor::execution_process::evaluate_source_admission;
    use crate::storage::trader_context_repo as context_repo;
    for preboot in [false, true] {
        let path = std::env::temp_dir().join(format!(
            "r34-current-equivalence-{}.sqlite",
            uuid::Uuid::new_v4()
        ));
        let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
        store.migrate().unwrap();
        let other_path = path.with_extension("current.sqlite");
        let other = SqliteStore::open(other_path.to_str().unwrap()).unwrap();
        other.migrate().unwrap();
        let sources = vec![
            qualified_source("r34-a", END - 60_000),
            qualified_source("r34-b", END),
        ];
        for target in [&store, &other] {
            target.upsert_contract_whale_signals(&sources).unwrap();
        }
        let prices = (END - 180_000..=NOW)
            .step_by(1000)
            .map(|ts_ms| ExecutionPricePoint {
                ts_ms,
                price: if ts_ms < END - 120_000 { 100.0 } else { 100.4 },
            })
            .collect::<Vec<_>>();
        let processes = build_execution_processes(&sources, &prices, NOW);
        assert_eq!(processes.len(), 1, "nonempty real builder fixture");
        let case = &processes[0].process;
        assert_eq!(case.source_event_ids.len(), 2);
        for target in [&store, &other] {
            target
                .with_write_connection(|c| {
                    ledger::initialize(c)?;
                    super::super::behavior_diagnostics::initialize(c)?;
                    super::super::hunter_case_ledger::initialize(c)?;
                    context_repo::initialize(c)?;
                    price_ledger::initialize(c)?;
                    for p in &prices {
                        price_ledger::observe_price(
                            c,
                            &price_ledger::PriceObservation {
                                reference_source: price_ledger::COMPOSITE_REFERENCE_SOURCE.into(),
                                source_ts_ms: p.ts_ms,
                                received_at_ms: p.ts_ms,
                                price: p.price,
                            },
                            p.ts_ms,
                        )?;
                    }
                    for s in &sources {
                        context_repo::remember_source(
                            c,
                            &case.process_id,
                            &s.id,
                            &evaluate_source_admission(s).causal_evidence_key,
                            NOW - 5_000,
                            None,
                        )?;
                    }
                    Ok(())
                })
                .unwrap();
        }
        let old = behavior_read_model::Runtime::default();
        let current = behavior_read_model::Runtime::default();
        let old_context = TraderContextRuntime::default();
        let current_context = TraderContextRuntime::default();
        // Omitting the earlier preboot member reproduces the original caller's
        // narrower cohort and forces its full persistent-history reconstruction.
        let supplied = if preboot {
            vec![sources[1].clone()]
        } else {
            store
                .with_connection(|c| Ok(load_sources(c, NOW - 14_400_000, NOW)?))
                .unwrap()
        };
        assert!(old.schedule_with_context(
            store.clone(),
            NOW,
            NOW,
            supplied,
            prices.clone(),
            processes.clone(),
            old_context.clone()
        ));
        assert!(current.schedule_current(other.clone(), NOW, NOW, current_context.clone()));
        let completed = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let a = old.metrics();
                let b = current.metrics();
                if a["busy"] == false
                    && a["historyBusy"] == false
                    && b["busy"] == false
                    && b["historyBusy"] == false
                    && old_context.metrics()["busy"] == false
                    && current_context.metrics()["busy"] == false
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
        let old_view = old.snapshot(NOW + 1_000);
        let new_view = current.snapshot(NOW + 1_000);
        let old_case = old_context.snapshot(true, NOW + 1_000);
        let new_case = current_context.snapshot(true, NOW + 1_000);
        // Retain the actual defer/budget classification before removing fixtures.
        // Evidence equality below is unchanged, including persistence reasons.
        let old_context_diagnostic = old_context.metrics();
        let current_context_diagnostic = current_context.metrics();
        let old_writer_diagnostic = store.writer_diagnostics();
        let current_writer_diagnostic = other.writer_diagnostics();
        drop(other);
        std::fs::remove_file(other_path).unwrap();
        drop(store);
        std::fs::remove_file(path).unwrap();
        assert!(
            completed.is_ok(),
            "both complete paths must finish within the shared bound"
        );
        let mut a = old_view.expect("old projection");
        let mut b = new_view.expect("current projection");
        assert_eq!(a["dataState"], "fresh");
        assert_eq!(b["dataState"], "fresh");
        // Only runtime bookkeeping and independent history observation clocks
        // differ. All causal/current public evidence remains in the comparison.
        for key in [
            "calculatedAtMs",
            "publishedAtMs",
            "readModelMetrics",
            "historicalSummaryAsOfMs",
            "historicalSummaryExpiresAtMs",
            "historicalSummaryState",
            "diagnostics",
            "evaluationSummary",
        ] {
            a.as_object_mut().unwrap().remove(key);
            b.as_object_mut().unwrap().remove(key);
        }
        assert_eq!(a, b, "current public projection differs; preboot={preboot}");
        assert_eq!(
            old_case.cases.len(),
            1,
            "old fixture must contain a real case"
        );
        assert_eq!(
            new_case.cases.len(),
            1,
            "current path must admit that same case"
        );
        let mut a = serde_json::to_value(old_case).unwrap();
        let mut b = serde_json::to_value(new_case).unwrap();
        for key in ["calculatedAtMs", "publishedAtMs", "runtimeMetrics"] {
            a.as_object_mut().unwrap().remove(key);
            b.as_object_mut().unwrap().remove(key);
        }
        assert_eq!(a, b, "complete context evidence differs; preboot={preboot}; old_context={old_context_diagnostic}; current_context={current_context_diagnostic}; old_writer={old_writer_diagnostic:?}; current_writer={current_writer_diagnostic:?}");
    }
}
