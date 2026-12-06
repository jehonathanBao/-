#![recursion_limit = "512"]
#[path = "support/trader_context_inputs.rs"]
mod inputs;
use btc_toxic_flow_monitor_rs::{
    alerts::discord_delivery::DiscordDeliveryReceipt,
    contract_whale_monitor::trader_context::{self, types::{ClockedPrice,ContextAnchor}, TraderContextRuntime},
    market_data::price_index::PriceSnapshot,
    storage::{trader_context_repo as repo, SqliteStore},
    toxicity::tof_outcome_runtime::TofOutcomeRuntime,
};
use std::{sync::Arc, time::Duration};
const ACK: i64 = 1_800_000_000_000;
fn price() -> PriceSnapshot {
    PriceSnapshot {
        ts: ACK,
        index_mid: 100000.0,
        spread_bps_median: None,
        imbalance_10bps_median: None,
        bid_depth_btc_10bps_median: None,
        ask_depth_btc_10bps_median: None,
    }
}
fn store() -> (SqliteStore, std::path::PathBuf) {
    let path =
        std::env::temp_dir().join(format!("context-delivery-{}.sqlite", uuid::Uuid::new_v4()));
    let s = SqliteStore::open(path.to_str().unwrap()).unwrap();
    s.migrate().unwrap();
    (s, path)
}
async fn await_recorded_anchor(rt:&TraderContextRuntime,s:&SqliteStore,message:&str)->ContextAnchor {
    let start=std::time::Instant::now();
    loop {
        assert!(start.elapsed()<Duration::from_secs(3),"receipt persistence did not complete: {}",rt.metrics());
        if rt.metrics()["ledgerBusy"]==false {
            let anchor=s.with_connection(|c|Ok(if repo::exists(c,"contract_trader_context_anchors")?{repo::load_anchor(c,"discord",message)?}else{None})).unwrap();
            if let Some(anchor)=anchor {return anchor;}
            // Drive the same retry cadence as production. Never enqueue the
            // receipt again or renew its immutable ACK/reference clock.
            rt.schedule_ledger(s.clone(),ACK+start.elapsed().as_millis() as i64);
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}
#[tokio::test]
async fn receipt_is_retried_after_a_deterministic_busy_writer_without_reenqueueing() {
    let (s,path)=store();let rt=TraderContextRuntime::default();rt.bind_delivery_observer(&s,Arc::new(|_|None));
    let signal=inputs::moderate("busy-delivery-source",ACK-10000,true);
    let receipt=DiscordDeliveryReceipt {message_id:"123456789012345009".into(),channel_id:"223456789012345678".into(),webhook_id:"323456789012345678".into()};
    assert!(trader_context::observe_confirmed_delivery(&s,&signal,&receipt,"https://discord.com/api/webhooks/323456789012345678/synthetic-secret",ACK-100,ACK,&serde_json::json!({})));
    let held=s.clone();let (ready_tx,ready_rx)=tokio::sync::oneshot::channel();let (release_tx,release_rx)=std::sync::mpsc::channel();
    let holder=tokio::task::spawn_blocking(move||held.with_write_connection(|_|{let _=ready_tx.send(());release_rx.recv().unwrap();Ok(())}));
    tokio::time::timeout(Duration::from_secs(3),ready_rx).await.unwrap().unwrap();
    assert!(rt.schedule_ledger(s.clone(),ACK));
    for _ in 0..600 {if rt.metrics()["ledgerBusy"]==false{break;}tokio::time::sleep(Duration::from_millis(5)).await;}
    assert_eq!(rt.metrics()["ledgerBusy"],false);
    assert_eq!(rt.metrics()["ledgerEnqueued"],1);assert_eq!(rt.metrics()["ledgerPersisted"],0);
    assert!(s.with_connection(|c|Ok(!repo::exists(c,"contract_trader_context_anchors")?||repo::load_anchor(c,"discord",&receipt.message_id)?.is_none())).unwrap());
    release_tx.send(()).unwrap();holder.await.unwrap().unwrap();
    let a=await_recorded_anchor(&rt,&s,&receipt.message_id).await;
    assert_eq!(a.delivery_ack_at_ms,ACK);assert_eq!(rt.metrics()["ledgerEnqueued"],1);assert_eq!(rt.metrics()["ledgerPersisted"],1);assert_eq!(rt.metrics()["ledgerOverflow"],0);
    drop(rt);drop(s);std::fs::remove_file(path).unwrap();
}
#[tokio::test]
async fn existing_sampler_reference_survives_flush_and_never_backdates_known_time() {
    let (s, path) = store();
    let sampler = TofOutcomeRuntime::default();
    assert!(sampler.sample_price(Some(price()), ACK));
    assert!(sampler.reference_at(ACK).is_some());
    sampler.flush(Some(s.clone()), ACK).await.unwrap();
    assert!(sampler.reference_at(ACK).is_some());
    assert!(sampler.reference_at(ACK - 1).is_none());
    assert!(sampler.reference_at(ACK + 5001).is_none());
    drop(sampler);
    drop(s);
    std::fs::remove_file(path).unwrap();
}
#[tokio::test]
async fn successful_receipt_enters_its_own_ledger_without_context_or_behavior_inputs() {
    let (s, path) = store();
    let rt = TraderContextRuntime::default();
    rt.bind_delivery_observer(
        &s,
        Arc::new(|at| {
            Some(ClockedPrice {
                source: "monitor_btc_composite_mid".into(),
                source_at_ms: at - 1000,
                received_at_ms: at - 500,
                price: 100000.0,
            })
        }),
    );
    let signal = inputs::moderate("delivered-source", ACK - 10000, true);
    let receipt = DiscordDeliveryReceipt {
        message_id: "123456789012345001".into(),
        channel_id: "223456789012345678".into(),
        webhook_id: "323456789012345678".into(),
    };
    assert!(trader_context::observe_confirmed_delivery(
        &s,
        &signal,
        &receipt,
        "https://discord.com/api/webhooks/323456789012345678/synthetic-secret",
        ACK - 100,
        ACK,
        &serde_json::json!({"embeds":[]})
    ));
    assert!(rt.schedule_ledger(s.clone(), ACK));
    let a=await_recorded_anchor(&rt,&s,&receipt.message_id).await;
    assert_eq!(a.delivery_ack_at_ms, ACK);
    assert_eq!(a.send_started_at_ms, ACK - 100);
    assert_eq!(a.execution_process_id, None);
    assert_eq!(a.association_status, "context_unavailable");
    assert_eq!(a.reference_price.value, Some(100000.0));
    assert_eq!(a.reference_price.received_at_ms, Some(ACK - 500));
    assert_eq!(
        s.with_connection(|c| Ok(c.query_row(
            "SELECT COUNT(*) FROM contract_trader_context_outcomes",
            [],
            |r| r.get::<_, i64>(0)
        )?))
        .unwrap(),
        3
    );
    for _ in 0..600 {
        if rt.metrics()["ledgerBusy"] != true {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    drop(rt);
    drop(s);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn permanent_receipt_content_errors_do_not_enter_retry_queue() {
    let (s, path) = store();
    let rt = TraderContextRuntime::default();
    rt.bind_delivery_observer(&s, Arc::new(|_| None));
    let signal = inputs::moderate(&"a".repeat(500), ACK - 10000, true);
    let receipt = DiscordDeliveryReceipt {
        message_id: "123456789012345001".into(),
        channel_id: "223456789012345678".into(),
        webhook_id: "323456789012345678".into(),
    };
    assert!(!trader_context::observe_confirmed_delivery(
        &s,
        &signal,
        &receipt,
        "https://discord.com/api/webhooks/323456789012345678/synthetic-secret",
        ACK - 100,
        ACK,
        &serde_json::json!({})
    ));
    assert_eq!(rt.metrics()["ledgerEnqueued"], 0);
    drop(rt);
    drop(s);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn receipt_direction_matches_delivered_absorption_behavior_not_aggressor_side() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
        behavior_process::{
            build_behavior_processes, decorate_behavior_transition, BehaviorProcessTransition,
        },
        types::{ContractWhaleDirection, ContractWhaleStructureInterpretation},
    };
    let (s, path) = store();
    let rt = TraderContextRuntime::default();
    rt.bind_delivery_observer(&s, Arc::new(|_| None));
    let mut rows = [
        inputs::moderate("a", ACK - 70000, false),
        inputs::moderate("b", ACK - 10000, false),
    ];
    for row in &mut rows {
        row.direction = ContractWhaleDirection::Absorption;
        row.classification_v2.structure_interpretation =
            ContractWhaleStructureInterpretation::DownsideAbsorption;
        row.price_move_pct = Some(0.01);
        row.spot_confirmation.direction = "buy".into();
        row.passive_execution=Some(serde_json::from_value(serde_json::json!({"version":"binance_passive_v1","status":"supported","side":"buy","windowSec":60,"assessedAtMs":row.ts,"coverage":1.0,"independentBins":3,"matchedNotionalUsd":2000000.0,"replenishedNotionalUsd":1000000.0,"reasons":[]})).unwrap());
    }
    let process = build_behavior_processes(&rows, ACK - 10000).pop().unwrap();
    assert_eq!(process.behavior, "downside_absorption");
    let transition = BehaviorProcessTransition {
        process,
        transition_key: "local-receipt-fixture".into(),
        fresh_independent_windows: 2,
    };
    let signal = &mut rows[1];
    assert!(decorate_behavior_transition(
        signal,
        &transition,
        ACK - 10000
    ));
    assert!(signal.final_result.starts_with("[行为过程] 偏多"));
    let receipt = DiscordDeliveryReceipt {
        message_id: "123456789012345001".into(),
        channel_id: "223456789012345678".into(),
        webhook_id: "323456789012345678".into(),
    };
    assert!(trader_context::observe_confirmed_delivery(
        &s,
        signal,
        &receipt,
        "https://discord.com/api/webhooks/323456789012345678/synthetic-secret",
        ACK - 100,
        ACK,
        &serde_json::json!({})
    ));
    assert!(rt.schedule_ledger(s.clone(), ACK));
    let a=await_recorded_anchor(&rt,&s,&receipt.message_id).await;
    assert_eq!(a.direction,btc_toxic_flow_monitor_rs::contract_whale_monitor::trader_context::types::Direction::Bullish);
    assert_eq!(a.delivery_ack_at_ms,ACK);assert_eq!(a.send_started_at_ms,ACK-100);
    assert_eq!(rt.metrics()["ledgerEnqueued"],1);assert_eq!(rt.metrics()["ledgerPersisted"],1);assert_eq!(rt.metrics()["ledgerOverflow"],0);
    assert_eq!(s.with_connection(|c|Ok(c.query_row("SELECT COUNT(*) FROM contract_trader_context_outcomes",[],|r|r.get::<_,i64>(0))?)).unwrap(),3);
    drop(rt);
    drop(s);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn large_namespace_receipt_uses_actual_queue_and_keeps_three_pending_horizons() {
    let (s,path)=store();
    s.with_write_connection(|c|{
        repo::initialize(c)?;
        c.execute_batch("CREATE TABLE contract_trader_context_large_fixture(payload BLOB)")?;
        c.execute("INSERT INTO contract_trader_context_large_fixture VALUES(zeroblob(?1))",[192_i64*1024*1024])?;
        assert!(repo::bytes(c)?>=192*1024*1024);
        Ok(())
    }).unwrap();
    let rt=TraderContextRuntime::default();
    rt.bind_delivery_observer(&s,Arc::new(|at|Some(ClockedPrice{
        source:"monitor_btc_composite_mid".into(),source_at_ms:at-1000,
        received_at_ms:at-500,price:100000.0,
    })));
    let signal=inputs::moderate("large-namespace-delivery",ACK-10000,true);
    let receipt=DiscordDeliveryReceipt{message_id:"123456789012345099".into(),channel_id:"223456789012345678".into(),webhook_id:"323456789012345678".into()};
    assert!(trader_context::observe_confirmed_delivery(&s,&signal,&receipt,
        "https://discord.com/api/webhooks/323456789012345678/synthetic-secret",
        ACK-100,ACK,&serde_json::json!({})));
    let anchor=await_recorded_anchor(&rt,&s,&receipt.message_id).await;
    assert_eq!(anchor.delivery_ack_at_ms,ACK);
    let metrics=rt.metrics();
    assert_eq!(metrics["ledgerEnqueued"],1);
    assert_eq!(metrics["ledgerFailures"],0,"successful retries cannot hide failed admission: {metrics}");
    assert_eq!(metrics["ledgerOverBudget"],0,"{metrics}");
    assert_eq!(metrics["ledgerPersisted"],1,"{metrics}");
    assert_eq!(metrics["ledgerOverflow"],0,"{metrics}");
    s.with_connection(|c|{
        let mut statement=c.prepare("SELECT horizon_sec,status,horizon_end_ms FROM contract_trader_context_outcomes WHERE platform='discord' AND message_id=?1 ORDER BY horizon_sec")?;
        let rows=statement.query_map([&receipt.message_id],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(rows,vec![(60,"pending".into(),ACK+60000),(300,"pending".into(),ACK+300000),(900,"pending".into(),ACK+900000)]);
        Ok(())
    }).unwrap();
    drop(rt);drop(s);std::fs::remove_file(path).unwrap();
}
