//! Delivery consumes only durable current-run events. Unknown outcomes are terminal.
use crate::{
    collector::now_ms,
    db::Db,
    delivery::DeliveryConfig,
    runtime::{notification_allowed, Summary},
    storage::{DeliveryRecord, OutboxState},
    types::{Event, Grade},
};
use parking_lot::RwLock;
use std::{collections::BTreeSet, sync::Arc, time::Duration};
use tokio::sync::watch;

pub fn cooldown(event: &Event, records: &[DeliveryRecord], now: i64) -> bool {
    records.iter().any(|r| {
        r.state != "simulated"
            && r.symbol == event.detection.symbol
            && r.grade >= event.peak_grade
            && now.saturating_sub(r.updated_at_ms) < 600_000
    })
}
pub fn hourly_messages(records: &[DeliveryRecord], now: i64) -> usize {
    records
        .iter()
        .filter(|r| now - r.updated_at_ms < 3_600_000 && r.state != "simulated")
        .map(|r| {
            r.message_id
                .clone()
                .unwrap_or_else(|| format!("unknown:{}:{:?}", r.event_id, r.grade))
        })
        .collect::<BTreeSet<_>>()
        .len()
}
pub fn hourly_messages_for_grade(records: &[DeliveryRecord], now: i64, grade: Grade) -> usize {
    let class = records
        .iter()
        .filter(|record| record.grade == grade)
        .cloned()
        .collect::<Vec<_>>();
    hourly_messages(&class, now)
}

pub fn message_budget(grade: Grade) -> usize {
    match grade {
        Grade::A => 12,
        Grade::S => 6,
        _ => 0,
    }
}

fn summary_due(records: &[DeliveryRecord], now: i64, grade: Grade) -> bool {
    records
        .iter()
        .filter(|record| record.grade == grade && record.state != "simulated")
        .map(|record| record.updated_at_ms)
        .max()
        .is_none_or(|last| now.saturating_sub(last) >= 300_000)
}

pub async fn run(
    db: Db,
    delivery: DeliveryConfig,
    summary: Arc<RwLock<Summary>>,
    boot: i64,
    mut stop: watch::Receiver<bool>,
) {
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut pause_until = [0_i64; 2];
    loop {
        tokio::select! {_=stop.changed()=>break,_=tick.tick()=>{}};
        let now = now_ms();
        let mut records = match db.call(|s| s.last_formal_deliveries(1000)).await {
            Ok(v) => v,
            Err(_) => {
                summary.write().note_storage_error();
                continue;
            }
        };
        // Separate grade queues, budgets, summary cadence and failure backoff:
        // an A burst cannot spend or block the S channel's allocation.
        for (class_index, grade) in [Grade::S, Grade::A].into_iter().enumerate() {
            if *stop.borrow() {
                break;
            }
            if now < pause_until[class_index] {
                continue;
            }
            let limited = hourly_messages_for_grade(&records, now, grade) >= message_budget(grade);
            if limited && !summary_due(&records, now, grade) {
                continue;
            }
            let mut items = Vec::new();
            let mut symbols = BTreeSet::new();
            let mut group: Option<(String, String)> = None;
            // Claims (including stale entries) and each outbound batch are bounded.
            for _ in 0..10 {
                let before = if grade == Grade::A && !limited && group.is_none() {
                    Some(now - 30_000)
                } else {
                    None
                };
                let matching = if limited { None } else { group.clone() };
                let item = match db
                    .call(move |s| {
                        s.claim_filtered(
                            now,
                            Some(grade),
                            before,
                            matching.as_ref().map(|v| v.0.as_str()),
                            matching.as_ref().map(|v| v.1.as_str()),
                        )
                    })
                    .await
                {
                    Ok(Some(value)) => value,
                    Ok(None) => break,
                    Err(_) => {
                        summary.write().note_storage_error();
                        break;
                    }
                };
                let event = &item.event;
                let fresh = if limited {
                    event.opened_at_ms >= boot
                        && event.updated_at_ms >= event.opened_at_ms
                        && event.updated_at_ms <= now
                        && now.saturating_sub(event.updated_at_ms) <= 300_000
                } else {
                    notification_allowed(boot, event.opened_at_ms, event.updated_at_ms, now)
                };
                let reason = if !fresh {
                    Some("stale_or_previous_run")
                } else if event.closed
                    || !event.detection.notification_eligible
                    || event.detection.grade != Grade::S
                {
                    Some("notification_ineligible")
                } else if cooldown(event, &records, now)
                    || !symbols.insert(event.detection.symbol.clone())
                {
                    Some("symbol_cooldown")
                } else {
                    None
                };
                if let Some(reason) = reason {
                    let id = item.id;
                    if db
                        .call(move |s| s.finish(id, OutboxState::Failed, None, reason, now))
                        .await
                        .is_err()
                    {
                        summary.write().note_storage_error();
                    }
                    continue;
                }
                if group.is_none() {
                    group = Some((
                        event.detection.kind.clone(),
                        event.detection.direction.clone(),
                    ));
                }
                items.push(item);
                if grade == Grade::S && !limited {
                    break;
                }
            }
            if items.is_empty() {
                continue;
            }
            let events = items
                .iter()
                .map(|item| item.event.clone())
                .collect::<Vec<_>>();
            let result = delivery.send(&events).await;
            if !matches!(
                result.state,
                OutboxState::Delivered | OutboxState::Simulated
            ) {
                pause_until[class_index] = now_ms() + 60_000;
            }
            for item in items {
                let state = result.state;
                let receipt = result.message_id.clone();
                let reason = result.reason.clone();
                if db
                    .call(move |s| s.finish(item.id, state, receipt.as_deref(), &reason, now_ms()))
                    .await
                    .is_err()
                {
                    summary.write().note_storage_error();
                }
            }
            // A pending lower-grade row must see an S receipt from this same tick.
            // On uncertainty, stop dispatching until the durable state can be read.
            records = match db.call(|store| store.last_formal_deliveries(1000)).await {
                Ok(value) => value,
                Err(_) => {
                    summary.write().note_storage_error();
                    break;
                }
            };
        }
    }
}
