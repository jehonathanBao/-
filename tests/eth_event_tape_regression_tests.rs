mod support;
use btc_toxic_flow_monitor_rs::{
    contract_whale_monitor::{
        discord::contract_event_hidden_reason,
        event_lifecycle::{project_contract_whale_event_lifecycle, ContractWhaleLifecycleClock},
        types::ContractWhaleSignal,
    },
    storage::{contract_whale_repo::{ContractWhaleRepo, ContractWhaleDiscordOutboxStatus}, SqliteStore},
};

fn signal(symbol: &str, start: i64, ts: i64) -> ContractWhaleSignal {
    serde_json::from_value(serde_json::json!({
        "id":format!("cwm-process:{symbol}:{start}:{}",ts+1),"ts":ts,"symbol":symbol,
        "windowSec":300,"signalType":"aggressive_buy","direction":"buy","severity":"medium","score":70,
        "totalVolumeBtc":20000,"netVolumeBtc":8000,"totalNotionalUsd":60000000,
        "dominance":0.4,"mainExchange":"binance","exchanges":[],"dataQuality":100,
        "discordEligible":false,"discordWouldSend":false,"discordSent":false,"discordReason":"pending",
        "finalResult":"test","readOnly":true,"analysisOnly":true,"executionEnabled":false,
        "eventQuality":{"valid":true,"qualityScore":90},
        "sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":300,"observedBins":5,
          "expectedBins":5,"baselineBins":100,"coverage":1.0,"alignedBinFraction":1.0,
          "netParticipation":0.4,"anomalyPercentile":99.0,"status":"candidate",
          "attribution":"persistent_buy_pressure_unattributed","processId":format!("cwm-process:{symbol}:{start}")}
    })).unwrap()
}

#[test]
fn sustained_minute_updates_are_one_process_with_peak_and_latest_snapshots() {
    for symbol in ["BTC", "ETH"] {
        let first = signal(symbol, 1_000_000, 1_000_000);
        let mut next = signal(symbol, 1_000_000, 1_060_000);
        next.total_volume_btc = 15000.0;
        let events = project_contract_whale_event_lifecycle(vec![first, next], ContractWhaleLifecycleClock::Replay { replay_now_ms:1_060_000 });
        assert_eq!(events.len(), 1);
        let event = &events[0];
        assert_eq!(event.event_lifecycle.event_id, format!("cwm-process:{symbol}:1000000"));
        assert_eq!(event.event_lifecycle.start_time, 1_000_000);
        assert_eq!(event.event_lifecycle.last_update_time, 1_060_000);
        assert_eq!(event.event_lifecycle.peak_window_volume_btc, 20000.0);
        assert_eq!(event.event_lifecycle.latest_window_volume_btc, 15000.0);
        assert_eq!(event.event_lifecycle.volume_accumulated, 20000.0);
    }
}

#[test]
fn distinct_process_ids_are_not_merged_even_inside_legacy_thirty_second_window() {
    let events = project_contract_whale_event_lifecycle(vec![signal("ETH",1_000_000,1_000_000),signal("ETH",1_010_000,1_010_000)], ContractWhaleLifecycleClock::Replay{replay_now_ms:1_010_000});
    assert_eq!(events.len(),2);
}

#[test]
fn process_delivery_survives_reopen_without_overlapping_source_aliases() {
    let store = support::temp_store("eth-process-delivery");
    let first = signal("ETH",1_000_000,1_000_000);
    store.upsert_contract_whale_signals(&[first.clone()]).unwrap();
    assert_eq!(store.enqueue_contract_whale_event_tape(&[first.clone()],1_000_000).unwrap(),1);
    store.finish_contract_whale_discord_outbox(&first.id,ContractWhaleDiscordOutboxStatus::Sent,None,Some(1_000_100),None).unwrap();
    let reopened = SqliteStore::open(store.path().to_str().unwrap()).unwrap();
    for ts in [1_060_000,1_120_000] {
        let next = signal("ETH",1_000_000,ts);
        reopened.upsert_contract_whale_signals(&[next.clone()]).unwrap();
        assert_eq!(reopened.enqueue_contract_whale_event_tape(&[next],ts).unwrap(),0);
    }
    assert!(reopened.claim_contract_whale_discord_outbox(20,1_200_000).unwrap().is_empty());
}

#[test]
fn existing_legacy_sent_process_suppresses_new_delivery() {
    let store = support::temp_store("eth-legacy-process");
    let first=signal("ETH",1_000_000,1_000_000);
    store.upsert_contract_whale_signals(&[first.clone()]).unwrap();
    store.enqueue_contract_whale_discord_outbox(&[first.clone()],1_000_000).unwrap();
    store.finish_contract_whale_discord_outbox(&first.id,ContractWhaleDiscordOutboxStatus::Sent,None,Some(1_000_100),None).unwrap();
    let next=signal("ETH",1_000_000,1_060_000);
    store.upsert_contract_whale_signals(&[next.clone()]).unwrap();
    assert_eq!(store.enqueue_contract_whale_event_tape(&[next],1_060_000).unwrap(),0);
}

#[test]
fn eth_without_canonical_evidence_is_hidden_even_with_huge_snapshot() {
    let s=signal("ETH",1_000_000,1_000_000);
    assert!(contract_event_hidden_reason(&s,20000.0).is_some());
    let btc=signal("BTC",1_000_000,1_000_000);
    assert_eq!(contract_event_hidden_reason(&btc,500.0),None);
}

fn evidenced(usd: f64, percentile: f64) -> ContractWhaleSignal {
    let mut value=serde_json::to_value(signal("ETH",1_000_000,1_000_000)).unwrap();
    value["eventLifecycle"]=serde_json::json!({"uniqueTurnoverAvailable":true,"uniqueTurnoverNotionalUsd":usd});
    value["impactGradeVersion"]=serde_json::json!("cwm_impact_v3_5");
    value["impactEvidence"]=serde_json::json!({"dataQuality":100,"confirmedSourceCount":2,
      "baselineSampleCount":10000,"robustPercentile":percentile,
      "baselineContext":{"windowSec":300,"thresholdProfile":"three_exchange","requiredSamples":100,
      "lookbackFromMs":0,"lookbackToMs":999999,"policyVersion":"window_population_7d_v1"},
      "materialityPolicy":{"policyVersion":"symbol_materiality_v1","symbol":"ETH","nativeBtcFallback":false}});
    serde_json::from_value(value).unwrap()
}

#[test]
fn eth_visibility_boundaries_use_unique_usd_and_robust_percentile() {
    for (usd,pct,reason) in [
        (39_999_999.0,95.0,Some("eth_below_unique_turnover_threshold")),
        (40_000_000.0,94.999,Some("eth_below_robust_percentile_threshold")),
        (40_000_000.0,95.0,None),(40_000_001.0,95.001,None)] {
        assert_eq!(contract_event_hidden_reason(&evidenced(usd,pct),20000.0),reason);
    }
}

#[test]
fn eth_mismatched_or_invalid_grade_evidence_fails_closed() {
    for case in 0..5 {
        let mut s=evidenced(40_000_000.0,95.0);
        let e=s.impact_evidence.as_mut().unwrap();
        match case {
            0=>e.baseline_context.as_mut().unwrap().window_sec=60,
            1=>e.materiality_policy.as_mut().unwrap().symbol="BTC".into(),
            2=>e.robust_percentile=Some(f64::NAN),
            3=>e.robust_percentile=Some(f64::INFINITY),
            _=>e.baseline_context=None,
        }
        assert!(contract_event_hidden_reason(&s,20000.0).is_some(),"case {case}");
    }
}

#[test]
fn invalid_eth_visibility_configuration_is_rejected() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::config::load_contract_whale_runtime_config_from_settings;
    for (key,value) in [("eth_min_unique_turnover_usd",-1.0),("eth_min_unique_turnover_usd",0.0),
        ("eth_min_unique_turnover_usd",f64::INFINITY),("eth_min_robust_percentile",101.0),
        ("eth_min_robust_percentile",-1.0),("eth_min_robust_percentile",f64::NAN)] {
        let cfg=config::Config::builder().set_override(format!("contract_whale_monitor.event_tape_visibility.{key}"),value).unwrap().build().unwrap();
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(||load_contract_whale_runtime_config_from_settings(&cfg))).is_err());
    }
}

#[test]
fn unique_usd_counts_raw_buckets_once_for_overlapping_process_updates() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{event_lifecycle::enrich_lifecycle_unique_turnover,types::ContractFlowBucket};
    let mut events=project_contract_whale_event_lifecycle(vec![signal("ETH",1_000_000,1_000_000),signal("ETH",1_000_000,1_060_000)],ContractWhaleLifecycleClock::Replay{replay_now_ms:1_060_000});
    let bucket=ContractFlowBucket{symbol:"ETH".into(),exchange:"binance".into(),ts_bucket:990_000,buy_volume_btc:10000.0,sell_volume_btc:5000.0,buy_notional_usd:30_000_000.0,sell_notional_usd:15_000_000.0,trade_count:100,..Default::default()};
    enrich_lifecycle_unique_turnover(&mut events,&[bucket.clone(),bucket],&Default::default());
    assert_eq!(events.len(),1);
    let v=serde_json::to_value(&events[0].event_lifecycle).unwrap();
    assert_eq!(v["uniqueTurnoverNotionalUsd"],45_000_000.0);
    assert_eq!(events[0].event_lifecycle.unique_turnover_btc,Some(15000.0));
}

#[test]
fn incompatible_or_malformed_processes_never_merge() {
    for case in 0..4 {
        let first=signal("ETH",1_000_000,1_000_000);
        let mut next=signal("ETH",1_000_000,1_010_000);
        match case {
            0=>next.direction=btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleDirection::Sell,
            1=>next.symbol="BTC".into(),
            2=>next.sustained_flow.as_mut().unwrap().process_id=Some("arbitrary-id".into()),
            _=>next.sustained_flow.as_mut().unwrap().process_id=Some("cwm-process:ETH:999999999".into()),
        }
        let events=project_contract_whale_event_lifecycle(vec![first,next],ContractWhaleLifecycleClock::Replay{replay_now_ms:1_010_000});
        assert_eq!(events.len(),2,"case {case}");
    }
}

#[test]
fn projecting_an_already_grouped_process_keeps_latest_and_earliest_snapshots() {
    let first=signal("ETH",1_000_000,1_000_000);
    let mut next=signal("ETH",1_000_000,1_060_000);
    next.total_volume_btc=15000.0;
    let clock=ContractWhaleLifecycleClock::Replay{replay_now_ms:1_060_000};
    let once=project_contract_whale_event_lifecycle(vec![first,next],clock);
    let twice=project_contract_whale_event_lifecycle(once,clock);
    assert_eq!(twice[0].event_lifecycle.start_time,1_000_000);
    assert_eq!(twice[0].event_lifecycle.last_update_time,1_060_000);
    assert_eq!(twice[0].event_lifecycle.latest_window_volume_btc,15000.0);
}

#[test]
fn winning_process_snapshot_keeps_its_canonical_source_id() {
    let first=signal("ETH",1_000_000,1_000_000);
    let mut next=signal("ETH",1_000_000,1_060_000);
    next.total_volume_btc=25000.0;
    let expected=next.id.clone();
    let events=project_contract_whale_event_lifecycle(vec![first.clone(),next],ContractWhaleLifecycleClock::Replay{replay_now_ms:1_060_000});
    assert_eq!(events[0].id,expected);
    assert!(events[0].merged_from.contains(&first.id));
}

#[test]
fn same_process_survives_a_projection_gap_but_not_the_four_hour_bound() {
    let first=signal("ETH",1_000_000,1_000_000);
    for (gap,count) in [(300_000,1),(14_400_000,2)] {
        let next=signal("ETH",1_000_000,1_000_000+gap);
        let events=project_contract_whale_event_lifecycle(vec![first.clone(),next],ContractWhaleLifecycleClock::Replay{replay_now_ms:1_000_000+gap});
        assert_eq!(events.len(),count);
    }
}

#[test]
fn legacy_sent_receipt_wins_over_pending_without_rewriting_old_deliveries() {
    let store=support::temp_store("eth-legacy-sent-wins");
    let pending=signal("ETH",1_000_000,1_000_000);
    let sent=signal("ETH",1_000_000,1_060_000);
    let next=signal("ETH",1_000_000,1_120_000);
    store.upsert_contract_whale_signals(&[pending.clone(),sent.clone(),next.clone()]).unwrap();
    store.enqueue_contract_whale_discord_outbox(&[pending.clone(),sent.clone()],1_060_000).unwrap();
    store.finish_contract_whale_discord_outbox(&sent.id,ContractWhaleDiscordOutboxStatus::Sent,None,Some(1_060_100),None).unwrap();
    assert_eq!(store.enqueue_contract_whale_event_tape(&[next.clone()],1_120_000).unwrap(),0);
    let rows=store.list_contract_whale_signals("ETH",None,100).unwrap();
    let later=rows.iter().find(|r|r.id==next.id).unwrap();
    assert!(later.discord_sent);
    assert_eq!(later.discord_sent_at,Some(1_060_100));
    store.with_connection(|conn| {
        let receipt:(String,i64)=conn.query_row("SELECT status,sent_at FROM contract_whale_discord_outbox WHERE signal_id=?1",[&sent.id],|r|Ok((r.get(0)?,r.get(1)?)))?;
        assert_eq!(receipt,("sent".into(),1_060_100));
        let status:String=conn.query_row("SELECT status FROM contract_whale_discord_outbox WHERE signal_id=?1",[&pending.id],|r|r.get(0))?;
        assert_eq!(status,"pending");
        Ok(())
    }).unwrap();
}

#[tokio::test]
async fn last_send_gate_blocks_legacy_pending_sibling_of_sent_process() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::discord_notifier::{notify_contract_whale_event_tape,ContractWhaleDiscordSettings,ContractWhaleDiscordCooldownStore};
    let store=support::temp_store("eth-last-send-receipt");
    let sent=signal("BTC",1_000_000,1_000_000);
    let pending=signal("BTC",1_000_000,1_060_000);
    store.upsert_contract_whale_signals(&[sent.clone(),pending.clone()]).unwrap();
    store.enqueue_contract_whale_discord_outbox(&[sent.clone(),pending.clone()],1_060_000).unwrap();
    store.finish_contract_whale_discord_outbox(&sent.id,ContractWhaleDiscordOutboxStatus::Sent,None,Some(1_000_100),None).unwrap();
    let result=notify_contract_whale_event_tape(&ContractWhaleDiscordSettings::dry_run_for_tests(),&pending,Some(store),&ContractWhaleDiscordCooldownStore::new(),999999).await;
    assert_eq!(result.reason,"duplicate");
    assert!(!result.sent);
}

#[test]
fn nonfinite_unique_usd_is_missing_and_never_uses_huge_snapshot_fallback() {
    for amount in [None,Some(f64::NAN),Some(f64::INFINITY),Some(-1.0)] {
        let mut s=evidenced(40_000_000.0,95.0);
        s.total_notional_usd=1_000_000_000.0;
        s.event_lifecycle.unique_turnover_notional_usd=amount;
        assert_eq!(contract_event_hidden_reason(&s,20000.0),Some("eth_unique_turnover_evidence_missing"));
    }
}

#[test]
fn all_admitted_grades_and_zero_price_response_keep_visibility() {
    for grade in ["C","B","A","S","UNRATED"] {
        let mut s=evidenced(40_000_000.0,95.0);
        s.impact_level=Some(grade.into());
        s.price_move_pct=Some(0.0);
        assert_eq!(contract_event_hidden_reason(&s,20000.0),None);
        assert_eq!(s.impact_level.as_deref(),Some(grade));
    }
}

#[test]
fn process_timestamp_is_not_parsed_as_a_window_length() {
    use btc_toxic_flow_monitor_rs::core_event::final_store::final_event_store::{build_volume_display_meta,VolumeDisplayContext};
    let s=signal("ETH",1_000_000,1_000_000);
    let meta=build_volume_display_meta(&s,&[s.id.clone()],VolumeDisplayContext::ContractEventStream);
    assert_eq!(meta.merged_windows_sec,vec![300]);
}

#[test]
fn event_tape_config_loads_valid_custom_thresholds() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::config::load_contract_whale_runtime_config_from_settings;
    let cfg=config::Config::builder()
        .set_override("contract_whale_monitor.event_tape_visibility.eth_min_unique_turnover_usd",50_000_000.0).unwrap()
        .set_override("contract_whale_monitor.event_tape_visibility.eth_min_robust_percentile",97.0).unwrap().build().unwrap();
    let loaded=load_contract_whale_runtime_config_from_settings(&cfg);
    assert_eq!(loaded.event_tape_visibility.eth_min_unique_turnover_usd,50_000_000.0);
    assert_eq!(loaded.event_tape_visibility.eth_min_robust_percentile,97.0);
}

#[tokio::test]
async fn last_send_refresh_rejects_stale_payload_grade_missing_from_persisted_store() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::discord_notifier::{notify_contract_whale_event_tape,ContractWhaleDiscordSettings,ContractWhaleDiscordCooldownStore};
    let s=evidenced(40_000_000.0,95.0);
    let result=notify_contract_whale_event_tape(&ContractWhaleDiscordSettings::dry_run_for_tests(),&s,
        Some(support::temp_store("eth-last-send-canonical")),&ContractWhaleDiscordCooldownStore::new(),999999).await;
    assert_eq!(result.reason,"eth_robust_percentile_evidence_missing");
    assert!(!result.sent);
}
