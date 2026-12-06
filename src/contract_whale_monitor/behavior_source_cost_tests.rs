//! Explicitly synthetic, bounded, offline release cost experiment. Never a server gate.
use super::*;
use crate::storage::contract_whale_repo::ContractWhaleRepo;
use crate::storage::trader_context_repo as context_repo;
use crate::toxicity::tof_alert_outcome as price_ledger;
use sha2::{Digest, Sha256};
const END: i64 = 1_800_000_000_000;
const NOW: i64 = END + 30_000;

fn qualified_source(id: &str, end: i64) -> ContractWhaleSignal {
        let mut value: serde_json::Value = serde_json::from_str(r#"{
            "id":"fixture","ts":1,"symbol":"BTC","windowSec":60,
            "signalType":"aggressive_buy","direction":"buy","severity":"medium","score":50,
            "totalVolumeBtc":100.0,"netVolumeBtc":20.0,"totalNotionalUsd":10000.0,
            "dominance":0.2,"orderPriceUsd":100.0,"priceMovePct":0.15,
            "priceResponseType":"no_clear_response","flowDirection":"balanced",
            "dynamicThresholds":{"followPct":0.05,"noFollowPct":0.02},
            "mainExchange":"binance","activeContractSources":["binance"],"exchanges":[],
            "dataQuality":95,"discordEligible":false,"discordSent":false,
            "discordReason":"candidate","finalResult":"candidate",
            "readOnly":true,"analysisOnly":true,"executionEnabled":false,
            "spotConfirmation":{"status":"confirmed","confirmationType":"confirms_contract_direction",
                "direction":"buy","score":80,"latestSignalAt":1},
            "sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":60,
                "observedBins":6,"expectedBins":6,"baselineBins":120,"coverage":1.0,
                "alignedBinFraction":1.0,"netParticipation":0.2,"anomalyPercentile":99.0,
                "admissionReason":"concentrated_directional_flow","status":"candidate",
                "attribution":"persistent_buy_pressure_unattributed"}
        }"#).unwrap();
        value["id"] = id.into();
        value["ts"] = (end - 1).into();
        value["spotConfirmation"]["latestSignalAt"] = (end - 1).into();
        serde_json::from_value(value).unwrap()
    }


fn digest(value: &Value) -> String {
    format!("{:x}", Sha256::digest(serde_json::to_vec(value).unwrap()))
}
fn normalized_projection(mut value: Value) -> Value {
    // Exclude only delivery bookkeeping and independently refreshed history.
    for key in ["calculatedAtMs", "publishedAtMs", "readModelMetrics",
        "historicalSummaryAsOfMs", "historicalSummaryExpiresAtMs", "historicalSummaryState",
        "diagnostics", "evaluationSummary"] {
        value.as_object_mut().unwrap().remove(key);
    }
    value
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "explicit synthetic release experiment; run --release --ignored --nocapture"]
async fn p03_synthetic_release_source_cost() {
    assert!(!cfg!(debug_assertions), "cost evidence requires --release");
    for count in [2usize, 200] {
        let sources = (0..count).map(|n| qualified_source(&format!("p03-synthetic-{n:03}"),
            END - ((count - 1 - n) as i64 * 1_000))).collect::<Vec<_>>();
        let prices = (END - 300_000..=NOW).step_by(1000).map(|ts_ms|
            ExecutionPricePoint {ts_ms, price: if ts_ms < END - 120_000 {100.0} else {100.4}}
        ).collect::<Vec<_>>();
        let processes = super::super::execution_process::build_execution_processes(&sources, &prices, NOW);
        assert!(!processes.is_empty(), "benchmark must build real nonempty processes");
        let fixture = json!({"kind":"synthetic_bounded_not_production", "sources":sources,
            "prices":prices, "cutoff":NOW, "firstSeenAtMs":NOW-5000, "budgetMs":1000});
        let fixture_sha = digest(&fixture);
        let path = std::env::temp_dir().join(format!("p03-cost-{}.sqlite",uuid::Uuid::new_v4()));
        let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
        store.migrate().unwrap();
        store.upsert_contract_whale_signals(&sources).unwrap();
        store.with_write_connection(|c| {
            super::super::behavior_evaluation::initialize(c)?;
            super::super::behavior_diagnostics::initialize(c)?;
            super::super::hunter_case_ledger::initialize(c)?;
            context_repo::initialize(c)?;
            price_ledger::initialize(c)?;
            for p in &prices {
                price_ledger::observe_price(c, &price_ledger::PriceObservation {
                    reference_source: price_ledger::COMPOSITE_REFERENCE_SOURCE.into(),
                    source_ts_ms:p.ts_ms, received_at_ms:p.ts_ms, price:p.price}, p.ts_ms)?;
            }
            for process in &processes {
                for source_id in &process.process.source_event_ids {
                    let source = sources.iter().find(|s|&s.id==source_id).unwrap();
                    context_repo::remember_source(c,&process.process.process_id,&source.id,
                        &super::super::execution_process::evaluate_source_admission(source).causal_evidence_key,
                        NOW-5000,None)?;
                }
            }
            Ok(())
        }).unwrap();
        let mut reference: Option<(Value, Value)> = None;
        let mut failures = 0;
        for iteration in 0..16 {
            let runtime = Runtime::default();
            // This benchmark measures the current source job; history has its own
            // independently tested scheduler. A recent genuine attempt suppresses
            // unrelated history work, identically in every frozen A/B version.
            runtime.inner.history_attempt_at.store(NOW,Ordering::Release);
            let context = super::super::trader_context::TraderContextRuntime::default();
            let accepted = runtime.schedule_current(store.clone(),NOW,NOW,context.clone());
            let source_done = runtime.wait_idle(Duration::from_secs(5)).await;
            let context_done = context.wait_idle(Duration::from_secs(5)).await;
            let metrics = runtime.metrics();
            let run = metrics["lastSourceRun"].clone();
            let raw_cost = *runtime.inner.source_cost_sample.lock().unwrap();
            let cost = raw_cost.map(|(parts,total)| {
                let mut cost = serde_json::Map::new();
                for (name,duration) in SOURCE_PHASES.into_iter().zip(parts) {
                    cost.insert(name.into(),duration.map(|d|json!(d.as_nanos() as u64)).unwrap_or(Value::Null));
                }
                cost.insert("source_total".into(),json!(total.as_nanos() as u64));
                Value::Object(cost)
            });
            let view = runtime.snapshot(NOW+1000).map(normalized_projection);
            let snapshot = context.snapshot(true,NOW+1000);
            let case_count = snapshot.cases.len();
            let first_seen = snapshot.cases.iter().map(|c|c.first_seen_at_ms).collect::<Vec<_>>();
            let mut context_value = serde_json::to_value(snapshot).unwrap();
            for key in ["calculatedAtMs","publishedAtMs","runtimeMetrics"] {
                context_value.as_object_mut().unwrap().remove(key);
            }
            let okay = accepted && source_done && context_done && run["status"]=="completed"
                && view.as_ref().is_some_and(|v|v["sourceObservationCount"]==count)
                && case_count>0 && first_seen.iter().all(|t|*t==NOW-5000);
            let contents = view.as_ref().map(|v|(v.clone(),context_value.clone()));
            let equal = reference.as_ref().is_none_or(|r|Some(r)==contents.as_ref());
            println!("P03_SAMPLE {}",json!({"fixtureSha256":fixture_sha,"synthetic":true,
                "count":count,"iteration":iteration,"firstForProfile":iteration==0,
                "accepted":accepted,"sourceDone":source_done,"contextDone":context_done,
                "sourceRun":run,"timingsNs":cost,"contextMetrics":context.metrics(),
                "projectionSha256":view.as_ref().map(digest),"contextSha256":digest(&context_value),
                "caseCount":case_count,"firstSeenAtMs":first_seen,"correct":okay&&equal}));
            if !okay || !equal {failures+=1;}
            if reference.is_none() {reference=contents;}
        }
        drop(store);
        std::fs::remove_file(path).unwrap();
        assert_eq!(failures,0,"all cold, failure, timeout and success samples retained above");
    }
}
