use bacm_anomaly::{
    collector::{self, Control, MarketMessage},
    config::Config,
    core::{Core, Effects},
    db::Db,
    delivery::DeliveryConfig,
    notifications,
    runtime::{self, ApiState, MemoryAction},
    types::Bar,
};
use parking_lot::RwLock;
use std::{
    sync::{atomic::Ordering, Arc},
    time::Duration,
};
use tokio::sync::{mpsc, watch};

#[tokio::main]
async fn main() {
    if std::env::args().any(|v| v == "--healthcheck") {
        let ok = reqwest::Client::new()
            .get("http://127.0.0.1:3011/health")
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .is_ok_and(|r| r.status().is_success());
        std::process::exit(if ok { 0 } else { 1 });
    }
    if let Err(reason) = run().await {
        eprintln!("bacm stopped: {reason}");
        std::process::exit(1)
    }
}
async fn run() -> Result<(), String> {
    let mut config = Config::from_env().map_err(|e| e.to_string())?;
    if !config.data_dir.is_absolute() {
        config.data_dir = std::env::current_dir()
            .map_err(|_| "working_directory_unavailable")?
            .join(&config.data_dir)
    }
    let limits_verified = runtime::quota_verified(&config.data_dir)
        && runtime::memory_limit_verified(config.memory_limit_bytes);
    if config.enabled && config.require_hard_limits && !limits_verified {
        return Err("required_hard_limits_unverified".into());
    }
    if config.discord_enabled && !limits_verified {
        return Err("live_delivery_requires_verified_hard_limits".into());
    }
    let db = Db::open(config.data_dir.clone(), runtime::storage_limits(&config)).await?;
    let mut resources = db.call(|s| s.maintain(collector::now_ms())).await?;
    resources.memory_limit_bytes = config.memory_limit_bytes;
    let delivery = DeliveryConfig::from_env(config.discord_enabled);
    let mode = delivery.mode().to_string();
    let state = Arc::new(RwLock::new(runtime::initial_summary(
        &config, resources, &mode,
    )));
    let (stop_tx, stop_rx) = watch::channel(false);
    let server_state = ApiState {
        summary: state.clone(),
        db: db.clone(),
    };
    let listener = tokio::net::TcpListener::bind(config.bind)
        .await
        .map_err(|_| "http_bind_failed")?;
    let mut server_stop = stop_rx.clone();
    let server = tokio::spawn(async move {
        axum::serve(listener, runtime::router(server_state))
            .with_graceful_shutdown(async move {
                let _ = server_stop.changed().await;
            })
            .await
    });
    let boot = collector::now_ms();
    let control = Arc::new(Control::default());
    let (market_tx, mut market_rx) = mpsc::channel(config.queue_capacity);
    let mut core = Core::new(boot, config.max_symbols);
    core.restore_events(db.call(|s| s.recent_events(1000, None)).await?);
    let collector = if config.enabled {
        Some(tokio::spawn(collector::run(
            config.clone(),
            market_tx,
            control.clone(),
            stop_rx.clone(),
        )))
    } else {
        drop(market_tx);
        None
    };
    let notifier = if config.enabled {
        Some(tokio::spawn(notifications::run(
            db.clone(),
            delivery,
            state.clone(),
            boot,
            stop_rx.clone(),
        )))
    } else {
        None
    };
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_maintain = 0;
    let mut pressure_streak = 0;
    let mut restart = false;
    let mut bars = Vec::<Bar>::with_capacity(256);
    let mut restore_queue = std::collections::VecDeque::<String>::new();
    let mut restored = std::collections::BTreeSet::new();
    let mut last_dropped = 0;
    let shutdown_signal = shutdown();
    tokio::pin!(shutdown_signal);
    loop {
        tokio::select! {
            _=&mut shutdown_signal=>break,
            input=market_rx.recv(),if config.enabled=>{
                let Some(input)=input else{restart=true;break};
                if let MarketMessage::Universe(ref universe)=input {
                    let allowed=universe.iter().map(|s|s.symbol.clone()).collect::<std::collections::BTreeSet<_>>();
                    restored.retain(|s|allowed.contains(s));restore_queue.retain(|s|allowed.contains(s));
                    for symbol in universe {if restored.insert(symbol.symbol.clone()) && restore_queue.len()<1200{restore_queue.push_back(symbol.symbol.clone());}}
                }
                let effects=core.ingest(input);
                persist(&db,&state,&mut bars,effects,&mode,boot).await;
            },
            _=tick.tick()=>{
                let now=collector::now_ms();
                // Bounded gradual restore; seed-only bars never create replay alerts.
                for _ in 0..4 {
                    let Some(symbol)=restore_queue.pop_front()else{break};
                    match db.call(move|s|s.load_bars(&symbol,60,1441)).await {
                        Ok(history)=>for mut bar in history {bar.historical=true;let mut effects=core.ingest(MarketMessage::Bar(bar));effects.bars.clear();persist(&db,&state,&mut bars,effects,&mode,boot).await;},
                        Err(_)=>{state.write().note_storage_error();}
                    }
                }
                persist(&db,&state,&mut bars,core.tick(now),&mode,boot).await;
                flush(&db,&state,&mut bars).await;
                if now-last_maintain>=30_000 {
                    last_maintain=now;
                    match db.call(move|s|s.maintain(now)).await{
                        Ok(mut resources)=>{
                            resources.memory_limit_bytes=config.memory_limit_bytes;
                            let action=runtime::pressure_action(resources.memory_rss_bytes,config.memory_limit_bytes);
                            if matches!(action,MemoryAction::PauseBackfill|MemoryAction::Shed|MemoryAction::Restart){resources.backfill_paused=true;resources.pressure="memory_pressure".into();}
                            if matches!(action,MemoryAction::Shed|MemoryAction::Restart){core.shed_optional();}
                            pressure_streak=if action==MemoryAction::Restart{pressure_streak+1}else{0};
                            control.backfill_paused.store(resources.backfill_paused,Ordering::Relaxed);
                            state.write().resources=resources;
                            let dropped=control.dropped.load(Ordering::Relaxed);
                            runtime::clear_transport_degraded_after_maintenance(&control,last_dropped,market_rx.len(),config.queue_capacity,core.universe_count(),core.last_data_at_ms(),now);
                            last_dropped=dropped;
                            if pressure_streak>=3{restart=true;break}
                        },Err(_)=>{state.write().note_storage_error();control.backfill_paused.store(true,Ordering::Relaxed);}
                    }
                }
                *control.hot.write()=core.hot_symbols(config.hot_symbols);
                let mut summary=state.write();summary.universe_count=core.universe_count();summary.baseline_ready_symbols=core.baseline_ready_symbols();summary.last_data_at_ms=core.last_data_at_ms();
                runtime::update_input_health(&mut summary,&control,market_rx.len());
            }
        }
    }
    let _ = stop_tx.send(true);
    flush(&db, &state, &mut bars).await;
    if let Some(task) = collector {
        let _ = tokio::time::timeout(Duration::from_secs(20), task).await;
    }
    if let Some(task) = notifier {
        let _ = tokio::time::timeout(Duration::from_secs(20), task).await;
    }
    let _ = db.call(|s| s.maintain(collector::now_ms())).await;
    let _ = tokio::time::timeout(Duration::from_secs(5), server).await;
    if restart {
        Err("resource_pressure_or_market_worker_exit".into())
    } else {
        Ok(())
    }
}
async fn flush(db: &Db, state: &Arc<RwLock<runtime::Summary>>, bars: &mut Vec<Bar>) {
    if bars.is_empty() {
        return;
    }
    let batch = std::mem::replace(bars, Vec::with_capacity(256));
    if db.call(move |s| s.put_bars(&batch)).await.is_err() {
        state.write().note_storage_error();
    }
}
async fn persist(
    db: &Db,
    state: &Arc<RwLock<runtime::Summary>>,
    bars: &mut Vec<Bar>,
    effects: Effects,
    mode: &str,
    boot: i64,
) {
    for bar in effects.bars {
        if bar.period_sec == 60 && !state.read().resources.writes_paused {
            bars.push(bar);
            if bars.len() >= 256 {
                flush(db, state, bars).await;
            }
        }
    }
    for mut event in effects.events {
        let now = collector::now_ms();
        let enqueue = event.detection.notification_eligible
            && !event.closed
            && runtime::notification_allowed(boot, event.opened_at_ms, event.updated_at_ms, now)
            && matches!(mode, "live" | "dry_run");
        if enqueue {
            event.notification_state = "pending".into();
            event.notification_reason = "queued".into();
        } else if event.detection.notification_eligible {
            event.notification_state = "suppressed".into();
            event.notification_reason = if event.closed {
                "event_closed"
            } else if !matches!(mode, "live" | "dry_run") {
                mode
            } else {
                "stale_or_previous_run"
            }
            .into();
        }
        if db
            .call(move |s| s.put_event_with_outbox(&event, now, enqueue))
            .await
            .is_err()
        {
            state.write().note_storage_error();
        }
    }
}
async fn shutdown() {
    #[cfg(unix)]
    {
        if let Ok(mut term) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            tokio::select! {_=tokio::signal::ctrl_c()=>{},_=term.recv()=>{}}
        } else {
            let _ = tokio::signal::ctrl_c().await;
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
