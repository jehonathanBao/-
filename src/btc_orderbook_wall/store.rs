//! Synchronous, module-local persistence. The controller must use spawn_blocking.
//! This module does not enable a collector or send notifications.

use anyhow::{anyhow, ensure, Result};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::{json, Map, Value};
use std::{collections::BTreeSet, path::Path, time::Duration};

const READ_LIMIT: usize = 100;
const QUEUE_TTL_MS: i64 = 60_000;
const RETRY_DELAY_MS: i64 = 5_000;
// Longer than delivery.rs's ten-second HTTP timeout. A crashed claim consumes
// an attempt and becomes eligible again after this lease, subject to the TTL.
const CLAIM_LEASE_MS: i64 = 15_000;
const MAX_ATTEMPTS: i64 = 3;
const MAX_CHECKPOINT_BYTES: usize = 8 * 1024 * 1024;
const MAX_BATCH: usize = 4096;

pub struct WallStore {
    connection: Mutex<Connection>,
    // Scheduling only, never delivery evidence: restart may repeat one bounded
    // scan, but cannot reset the durable attempt/lease/TTL state.
    scan_after: Mutex<Option<(i64, String)>>,
}

impl WallStore {
    pub fn open(path: &Path) -> Result<Self> {
        let open = || -> Result<Self> {
            if path != Path::new(":memory:") {
                if let Some(parent) = path.parent().filter(|path| !path.as_os_str().is_empty()) {
                    std::fs::create_dir_all(parent)?;
                }
            }
            let connection = Connection::open(path)?;
            connection.busy_timeout(Duration::from_secs(2))?;
            connection.execute_batch(
                "PRAGMA journal_mode=WAL;
                 PRAGMA synchronous=FULL;
                 CREATE TABLE IF NOT EXISTS wall_checkpoint (
                     singleton INTEGER PRIMARY KEY CHECK(singleton=1),
                     payload TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS wall_events (
                     event_id TEXT PRIMARY KEY NOT NULL,
                     observed_at_ms INTEGER NOT NULL,
                     payload TEXT NOT NULL,
                     delivery_status TEXT NOT NULL CHECK(delivery_status IN
                         ('not_queued','queued','retry','sent','failed','suppressed','expired')),
                     attempts INTEGER NOT NULL DEFAULT 0 CHECK(attempts BETWEEN 0 AND 3),
                     expires_at_ms INTEGER NOT NULL,
                     next_attempt_ms INTEGER NOT NULL,
                     message_id TEXT,
                     error_code TEXT
                 );
                 CREATE INDEX IF NOT EXISTS wall_events_recent
                     ON wall_events(observed_at_ms DESC, event_id);
                 CREATE INDEX IF NOT EXISTS wall_events_pending
                     ON wall_events(delivery_status, next_attempt_ms, observed_at_ms);
                 CREATE INDEX IF NOT EXISTS wall_events_lifecycle
                     ON wall_events(json_extract(payload, '$.wallId'), observed_at_ms);",
            )?;
            Ok(Self {
                connection: Mutex::new(connection),
                scan_after: Mutex::new(None),
            })
        };
        open().map_err(|_| anyhow!("wall_store_open_failed"))
    }

    pub fn checkpoint(&self) -> Result<Option<String>> {
        self.connection
            .lock()
            .query_row(
                "SELECT payload FROM wall_checkpoint WHERE singleton=1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| anyhow!("wall_store_read_failed"))
    }

    pub fn commit(
        &self,
        checkpoint: &str,
        events: &[Value],
        enqueue: bool,
        now_ms: i64,
    ) -> Result<()> {
        ensure!(
            now_ms >= 0 && events.len() <= MAX_BATCH,
            "wall_store_invalid_input"
        );
        ensure!(
            checkpoint.len() <= MAX_CHECKPOINT_BYTES,
            "wall_store_invalid_checkpoint"
        );
        let parsed: Value = serde_json::from_str(checkpoint)
            .map_err(|_| anyhow!("wall_store_invalid_checkpoint"))?;
        ensure!(parsed.is_object(), "wall_store_invalid_checkpoint");
        // Project only the flat, public event contract. Delivery state and raw
        // frame/config keys from input must not overwrite durable outbox state.
        let events = events.iter().map(clean_event).collect::<Result<Vec<_>>>()?;
        let write = || -> Result<()> {
            let mut connection = self.connection.lock();
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let mut inserted = Vec::new();
            for event in &events {
                let observed = event["observedAtMs"].as_i64().expect("validated timestamp");
                let expires = observed.min(now_ms).saturating_add(QUEUE_TTL_MS);
                let status = if !enqueue {
                    "not_queued"
                } else if now_ms >= expires {
                    "expired"
                } else {
                    "queued"
                };
                let count = transaction.execute(
                    "INSERT INTO wall_events
                         (event_id, observed_at_ms, payload, delivery_status,
                          expires_at_ms, next_attempt_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT(event_id) DO NOTHING",
                    params![
                        event["eventId"].as_str(),
                        observed,
                        serde_json::to_string(&event)?,
                        status,
                        expires,
                        now_ms
                    ],
                )?;
                if count == 1 {
                    inserted.push(event);
                }
            }
            coalesce_unsent(&transaction, &inserted, now_ms)?;
            transaction.execute(
                "INSERT INTO wall_checkpoint(singleton, payload) VALUES (1, ?1)
                 ON CONFLICT(singleton) DO UPDATE SET payload=excluded.payload",
                [checkpoint],
            )?;
            transaction.commit()?;
            Ok(())
        };
        write().map_err(|_| anyhow!("wall_store_commit_failed"))
    }

    pub fn recent(&self, limit: usize) -> Result<Vec<Value>> {
        let read = || -> Result<Vec<Value>> {
            let connection = self.connection.lock();
            let mut statement = connection.prepare(
                "SELECT payload, delivery_status, attempts, message_id, error_code
                 FROM wall_events ORDER BY observed_at_ms DESC, event_id ASC LIMIT ?1",
            )?;
            let rows = statement.query_map([limit.min(READ_LIMIT) as i64], read_row)?;
            rows.map(|row| flatten(row?)).collect()
        };
        read().map_err(|_| anyhow!("wall_store_read_failed"))
    }

    /// Atomically expires old records and claims up to 100 eligible attempts.
    /// This is a mutating outbox dequeue, not a preview/read endpoint. Attempts
    /// are charged before HTTP so they survive a crash, including before finish.
    pub fn pending(&self, now_ms: i64, limit: usize) -> Result<Vec<Value>> {
        self.pending_if(now_ms, limit, |_| true)
    }

    /// Inspect at most 100 due records inside the claim transaction. Rejected
    /// candidates keep their attempt budget and lease unchanged; zero limit
    /// performs expiry maintenance only. The predicate must be synchronous and
    /// must not reenter this store (its connection mutex is held). Empty eligible
    /// scans rotate a local cursor so the same rejected 100 cannot starve row 101.
    pub fn pending_if(
        &self,
        now_ms: i64,
        limit: usize,
        eligible: impl Fn(&Value) -> bool,
    ) -> Result<Vec<Value>> {
        ensure!(now_ms >= 0, "wall_store_invalid_input");
        let limit = limit.min(READ_LIMIT);
        let claim = || -> Result<Vec<Value>> {
            let mut connection = self.connection.lock();
            let mut scan_after = self.scan_after.lock();
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            transaction.execute(
                "UPDATE wall_events SET delivery_status='expired', error_code='queue_expired'
                 WHERE delivery_status IN ('queued','retry') AND expires_at_ms<=?1",
                [now_ms],
            )?;
            transaction.execute(
                "UPDATE wall_events SET delivery_status='failed', error_code='attempts_exhausted'
                 WHERE delivery_status IN ('queued','retry') AND attempts>=?1 AND next_attempt_ms<=?2",
                params![MAX_ATTEMPTS, now_ms],
            )?;
            let select = |after: Option<&(i64, String)>| -> Result<Vec<StoredRow>> {
                let mut statement = transaction.prepare(
                    "SELECT payload, delivery_status, attempts, message_id, error_code
                     FROM wall_events
                     WHERE delivery_status IN ('queued','retry')
                       AND attempts<?1 AND next_attempt_ms<=?2 AND expires_at_ms>?2
                       AND (?3 IS NULL OR (observed_at_ms,event_id)>(?3,?4))
                     ORDER BY observed_at_ms ASC, event_id ASC LIMIT ?5",
                )?;
                let mapped = statement.query_map(
                    params![
                        MAX_ATTEMPTS,
                        now_ms,
                        after.map(|position| position.0),
                        after.map(|position| position.1.as_str()),
                        if limit == 0 { 0 } else { READ_LIMIT as i64 }
                    ],
                    read_row,
                )?;
                Ok(mapped.collect::<rusqlite::Result<Vec<_>>>()?)
            };
            let mut rows = select(scan_after.as_ref())?;
            if rows.is_empty() && scan_after.is_some() && limit > 0 {
                rows = select(None)?;
            }
            let mut claimed = Vec::with_capacity(rows.len());
            let mut last_examined = None;
            for row in rows {
                let attempts = row.2;
                let mut event = flatten(row)?;
                last_examined = Some((
                    event["observedAtMs"].as_i64().expect("validated timestamp"),
                    event["eventId"]
                        .as_str()
                        .expect("validated event ID")
                        .to_owned(),
                ));
                if !eligible(&event) {
                    continue;
                }
                let id = event["eventId"]
                    .as_str()
                    .ok_or_else(|| anyhow!("wall_store_invalid_event"))?;
                transaction.execute(
                    "UPDATE wall_events SET attempts=attempts+1, next_attempt_ms=?1 WHERE event_id=?2",
                    params![now_ms.saturating_add(CLAIM_LEASE_MS), id],
                )?;
                event["attempts"] = json!(attempts + 1);
                claimed.push(event);
                if claimed.len() >= limit {
                    break;
                }
            }
            transaction.commit()?;
            if limit > 0 {
                *scan_after = if claimed.is_empty() {
                    last_examined
                } else {
                    None
                };
            }
            Ok(claimed)
        };
        claim().map_err(|_| anyhow!("wall_store_claim_failed"))
    }

    pub fn finish(
        &self,
        event_id: &str,
        status: &str,
        message_id: Option<&str>,
        safe_error: Option<&str>,
        now_ms: i64,
    ) -> Result<()> {
        ensure!(
            valid_id(event_id) && now_ms >= 0,
            "wall_store_invalid_input"
        );
        ensure!(
            matches!(status, "sent" | "retry" | "failed" | "suppressed"),
            "wall_store_invalid_status"
        );
        ensure!(
            safe_error.is_none_or(valid_error_code),
            "wall_store_invalid_error_code"
        );
        ensure!(
            if status == "sent" {
                message_id.is_some_and(valid_message_id) && safe_error.is_none()
            } else {
                message_id.is_none()
            },
            "wall_store_invalid_receipt"
        );
        let update = || -> Result<()> {
            let mut connection = self.connection.lock();
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let state: Option<(String, i64, i64)> = transaction
                .query_row(
                    "SELECT delivery_status, attempts, expires_at_ms FROM wall_events WHERE event_id=?1",
                    [event_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?;
            ensure!(state.is_some(), "wall_store_missing_event");
            if let Some((previous_status, attempts, expires)) = state {
                // Delayed/duplicate completions cannot resurrect terminal rows
                // or replace their original receipt, including not_queued rows.
                if matches!(previous_status.as_str(), "queued" | "retry") {
                    ensure!(attempts > 0, "wall_store_unclaimed_event");
                    let (status, error) = if status == "retry" && now_ms >= expires {
                        ("expired", Some("queue_expired"))
                    } else if status == "retry" && attempts >= MAX_ATTEMPTS {
                        ("failed", safe_error.or(Some("attempts_exhausted")))
                    } else {
                        (status, safe_error)
                    };
                    transaction.execute(
                        "UPDATE wall_events SET delivery_status=?1, message_id=?2,
                             error_code=?3, next_attempt_ms=?4 WHERE event_id=?5",
                        params![
                            status,
                            message_id,
                            error,
                            now_ms.saturating_add(RETRY_DELAY_MS),
                            event_id
                        ],
                    )?;
                }
            }
            transaction.commit()?;
            Ok(())
        };
        update().map_err(|_| anyhow!("wall_store_finish_failed"))
    }

    /// The controller supplies now_ms - 7 days. Checkpoint is never pruned.
    pub fn prune(&self, before_ms: i64) -> Result<()> {
        self.connection
            .lock()
            .execute(
                "DELETE FROM wall_events WHERE observed_at_ms<?1",
                [before_ms],
            )
            .map(|_| ())
            .map_err(|_| anyhow!("wall_store_prune_failed"))
    }
}

type StoredRow = (String, String, i64, Option<String>, Option<String>);

fn read_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
    ))
}

fn flatten(row: StoredRow) -> Result<Value> {
    let (payload, status, attempts, message_id, error) = row;
    let stored: Value = serde_json::from_str(&payload)?;
    let mut event = clean_event(&stored)?;
    if stored.get("transient").is_some() {
        ensure!(
            stored["transient"] == true
                && stored["endedAtMs"].as_i64().is_some_and(|ended| {
                    stored["observedAtMs"]
                        .as_i64()
                        .is_some_and(|observed| ended >= observed)
                }),
            "wall_store_invalid_record"
        );
        event["transient"] = json!(true);
        event["endedAtMs"] = stored["endedAtMs"].clone();
    }
    ensure!(
        error.as_deref().is_none_or(valid_error_code)
            && message_id.as_deref().is_none_or(valid_message_id),
        "wall_store_invalid_record"
    );
    event["deliveryStatus"] = json!(status);
    event["attempts"] = json!(attempts);
    event["messageId"] = json!(message_id);
    event["errorCode"] = json!(error);
    Ok(event)
}

/// Only a never-claimed initial notification can become a combined observation.
/// This runs in the checkpoint/event transaction, serialized against pending().
fn coalesce_unsent(transaction: &Transaction<'_>, inserted: &[&Value], now_ms: i64) -> Result<()> {
    for ended in inserted
        .iter()
        .filter(|event| event["eventType"] == "disappeared")
    {
        let wall_id = ended["wallId"].as_str().expect("validated wall ID");
        let ended_at = ended["observedAtMs"].as_i64().expect("validated timestamp");
        let initial_id: Option<String> = transaction
            .query_row(
                "SELECT event_id FROM wall_events
             WHERE json_extract(payload, '$.wallId')=?1
               AND json_extract(payload, '$.eventType') IN ('first_observed','threshold_crossed')
               AND delivery_status='queued' AND attempts=0 AND expires_at_ms>?2
               AND observed_at_ms<=?3 AND json_extract(payload, '$.transient') IS NULL
             ORDER BY observed_at_ms ASC, event_id ASC LIMIT 1",
                params![wall_id, now_ms, ended_at],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(initial_id) = initial_id {
            transaction.execute(
                "UPDATE wall_events
                 SET payload=json_set(payload, '$.transient', json('true'), '$.endedAtMs', ?1)
                 WHERE event_id=?2 AND attempts=0 AND delivery_status='queued'",
                params![ended_at, initial_id],
            )?;
        }
    }
    // Also suppress later inserts for a lifecycle already coalesced. The initial
    // record and all previously attempted followups keep their receipt/status.
    let wall_ids: BTreeSet<_> = inserted
        .iter()
        .filter_map(|event| event["wallId"].as_str())
        .collect();
    for wall_id in wall_ids {
        transaction.execute(
            "UPDATE wall_events SET delivery_status='suppressed', error_code='transient_merged'
             WHERE json_extract(payload, '$.wallId')=?1
               AND json_extract(payload, '$.eventType') IN ('increased','reduced','disappeared')
               AND attempts=0 AND delivery_status IN ('queued','retry')
               AND EXISTS (
                   SELECT 1 FROM wall_events AS initial
                   WHERE json_extract(initial.payload, '$.wallId')=?1
                     AND json_extract(initial.payload, '$.transient')=1
                     AND json_extract(initial.payload, '$.eventType') IN ('first_observed','threshold_crossed')
                     AND initial.observed_at_ms<=wall_events.observed_at_ms
               )",
            [wall_id],
        )?;
    }
    Ok(())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && !id.contains("://")
        && !id.contains(['@', '<', '>'])
        && !id.chars().any(char::is_control)
}

fn clean_event(event: &Value) -> Result<Value> {
    ensure!(event.is_object(), "wall_store_invalid_event");
    for key in ["eventId", "wallId"] {
        ensure!(
            event[key].as_str().is_some_and(valid_id),
            "wall_store_invalid_event"
        );
    }
    ensure!(
        matches!(event["side"].as_str(), Some("ask" | "bid"))
            && matches!(
                event["eventType"].as_str(),
                Some(
                    "first_observed"
                        | "threshold_crossed"
                        | "increased"
                        | "reduced"
                        | "disappeared"
                )
            )
            && event["observedAtMs"].as_i64().is_some_and(|time| time >= 0),
        "wall_store_invalid_event"
    );
    let mut cleaned = Map::new();
    for key in ["eventId", "wallId", "eventType", "side", "observedAtMs"] {
        cleaned.insert(key.into(), event[key].clone());
    }
    for key in [
        "price",
        "quantityBtc",
        "previousQuantityBtc",
        "addedQuantityBtc",
        "distancePct",
        "notionalUsd",
    ] {
        let value = &event[key];
        ensure!(
            value.is_null()
                || value.as_f64().is_some_and(|value| {
                    value.is_finite() && (key == "addedQuantityBtc" || value >= 0.0)
                }),
            "wall_store_invalid_event"
        );
        cleaned.insert(key.into(), value.clone());
    }
    let first_seen = &event["firstSeenMs"];
    ensure!(
        first_seen.is_null() || first_seen.as_i64().is_some_and(|time| time >= 0),
        "wall_store_invalid_event"
    );
    cleaned.insert("firstSeenMs".into(), first_seen.clone());
    let quality = &event["quality"];
    ensure!(
        quality.is_null() || matches!(quality.as_str(), Some("known_previous" | "first_observed")),
        "wall_store_invalid_event"
    );
    cleaned.insert("quality".into(), quality.clone());
    Ok(Value::Object(cleaned))
}

fn valid_message_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 20
        && !id.starts_with('0')
        && id.bytes().all(|byte| byte.is_ascii_digit())
        && id.parse::<u64>().is_ok()
}

fn valid_error_code(code: &str) -> bool {
    if code.len() > 64 {
        return false;
    }
    matches!(
        code,
        "webhook_invalid"
            | "client_build_failed"
            | "timeout"
            | "connect_failed"
            | "transport_failed"
            | "delivery_unconfirmed"
            | "delivery_failed"
            | "queue_expired"
            | "attempts_exhausted"
            | "dry_run"
            | "disabled"
            | "transient_merged"
            | "suppressed"
            | "not_applicable"
    ) || code.strip_prefix("http_status_").is_some_and(|status| {
        status.len() == 3
            && status.bytes().all(|byte| byte.is_ascii_digit())
            && status
                .parse::<u16>()
                .is_ok_and(|status| (100..=599).contains(&status))
    })
}
