use crate::{
    contract_whale_monitor::{
        config::{contract_whale_runtime_config, ContractWhaleRetentionConfig},
        impact_baseline::{
            build_robust_impact_baseline, score_event_impact, ImpactBaselineKey,
            RobustImpactBaseline,
        },
        impact_episode::{aggregate_shock_episodes, ImpactBucketContribution, ImpactEventFragment},
        impact_grade::{
            assess_contract_impact_episode_for_event, AssessmentStatus,
            ContractEventImpactAssessment, ImpactBaselineContext, IMPACT_BASELINE_POLICY_VERSION,
        },
        impact_window_shadow::attach_window_calibrated_shadow,
        log_events,
        types::{
            ContractFlowBucket, ContractFundingSnapshot, ContractLiquidationBucket,
            ContractOiSnapshot, ContractReferencePriceSnapshot, ContractWhaleSignal,
        },
        LOG_PREFIX, LOG_TARGET,
    },
    normalizers::trade::now_ms,
    storage::{
        contract_event_grade_repo::ContractEventGradeRepo,
        contract_whale_repo::{
            ContractWhaleRepo, ContractWhaleRetentionPruneResult, ContractWhaleSignalQuery,
        },
        storage_health::{RetentionRunHealth, RetentionTableStatus, StorageHealthTracker},
        SqliteStore,
    },
};
use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};

const IMPACT_BASELINE_REUSE_MS: i64 = 5 * 60 * 1_000;
const IMPACT_BASELINE_POPULATION_VERSION: &str = "raw_market_windows_v1";
const MAX_IMPACT_EPISODE_FRAGMENTS: usize = 10_000;
// A global share cutoff makes cross-venue confirmation impossible whenever a
// dominant venue contributes most of the flow. Use a small source-local floor
// instead; the episode still requires directional agreement before promotion.
const MIN_CONFIRMED_SOURCE_VOLUME_BTC: f64 = 0.1;
const MIN_CONFIRMED_SOURCE_TRADES: u64 = 10;
const DAY_MS: i64 = 24 * 60 * 60 * 1_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ImpactMaterializationMode {
    Realtime,
    Maintenance,
}

/// Materialize the V3 assessment beside the legacy signal row. This is kept
/// separate from the legacy payload so shadow rollout and replay remain
/// backward compatible.
pub async fn materialize_contract_whale_impact_grades_nonblocking(
    store: Option<SqliteStore>,
    signals: Vec<ContractWhaleSignal>,
    now_ms: i64,
) -> anyhow::Result<Vec<ContractEventImpactAssessment>> {
    let Some(store) = store else {
        return Ok(Vec::new());
    };
    if signals.is_empty() {
        return Ok(Vec::new());
    }
    tokio::task::spawn_blocking(move || {
        materialize_contract_whale_impact_grades(
            &store,
            &signals,
            now_ms,
            ImpactMaterializationMode::Realtime,
        )
    })
    .await
    .map_err(|error| anyhow::anyhow!("impact grade task failed: {error}"))?
}

/// Recompute the active grade version for a bounded historical signal range.
///
/// Periodic maintenance repairs missing/current-version assessments without
/// erasing confirmed historical evidence that retention has since removed.
/// Notification/outbox delivery is intentionally not part of this path.
pub async fn backfill_contract_whale_impact_grades_nonblocking(
    store: Option<SqliteStore>,
    from_ts: i64,
    to_ts: i64,
    now_ms: i64,
) -> anyhow::Result<(usize, usize)> {
    let Some(store) = store else {
        return Ok((0, 0));
    };
    if from_ts > to_ts {
        return Ok((0, 0));
    }
    tokio::task::spawn_blocking(move || {
        // Reuse only autocommit reads within this synchronous maintenance job.
        // Write arbitration, realtime grading and deadline-owned readers keep
        // their independent connections and original transaction boundaries.
        let store = store.for_maintenance_grade_batch();
        let signals = query_all_contract_whale_signals(
            &store,
            ContractWhaleSignalQuery {
                from_ts: Some(from_ts),
                to_ts: Some(to_ts),
                ..ContractWhaleSignalQuery::default()
            },
        )?;
        let signal_count = signals.len();
        if signal_count == 0 {
            return Ok((0, 0));
        }
        let assessment_count = materialize_contract_whale_impact_grades(
            &store,
            &signals,
            now_ms,
            ImpactMaterializationMode::Maintenance,
        )?
        .len();
        Ok((signal_count, assessment_count))
    })
    .await
    .map_err(|error| anyhow::anyhow!("impact grade backfill task failed: {error}"))?
}

fn materialize_contract_whale_impact_grades(
    store: &SqliteStore,
    signals: &[ContractWhaleSignal],
    now_ms: i64,
    mode: ImpactMaterializationMode,
) -> anyhow::Result<Vec<ContractEventImpactAssessment>> {
    let config = contract_whale_runtime_config();
    let grade_repo = ContractEventGradeRepo::new(store.clone());
    let mut fragments_by_baseline =
        std::collections::BTreeMap::<String, Vec<ImpactEventFragment>>::new();
    let mut history_ranges =
        std::collections::BTreeMap::<String, (String, u64, String, i64, i64)>::new();
    for signal in signals {
        let profile = if signal.threshold_profile.trim().is_empty() {
            "default".to_string()
        } else {
            signal.threshold_profile.clone()
        };
        let key_string = format!(
            "{}:{}:{}",
            signal.symbol.to_ascii_uppercase(),
            signal.window_sec,
            profile
        );
        let current_fragment = impact_fragment_from_signal(signal);
        let entry = fragments_by_baseline.entry(key_string.clone()).or_default();
        if !entry
            .iter()
            .any(|fragment| fragment.event_id == current_fragment.event_id)
        {
            entry.push(current_fragment);
        }
        history_ranges
            .entry(key_string)
            .and_modify(|range| {
                range.3 = range.3.min(signal.ts);
                range.4 = range.4.max(signal.ts);
            })
            .or_insert((
                signal.symbol.clone(),
                signal.window_sec,
                profile,
                signal.ts,
                signal.ts,
            ));
    }

    // Materialization runs on a scan batch, while an episode can span several
    // scans. Pull one bounded neighbor range into each batch so the configured
    // gap is effective even when input signals arrive out of order. Do not
    // recursively expand this range: a long stream of unrelated events would
    // otherwise make one bad episode abort grading for the entire batch.
    let gap_ms = config
        .impact_grade_v3
        .episode_gap_seconds
        .saturating_mul(1_000);
    for (key, (symbol, window_sec, profile, min_ts, max_ts)) in &history_ranges {
        let entry = fragments_by_baseline.entry(key.clone()).or_default();
        let mut known_event_ids = entry
            .iter()
            .map(|fragment| fragment.event_id.clone())
            .collect::<std::collections::HashSet<_>>();
        let query_from = min_ts.saturating_sub(gap_ms);
        let query_to = max_ts.saturating_add(gap_ms);
        let history = query_all_contract_whale_signals(
            store,
            ContractWhaleSignalQuery {
                symbol: Some(symbol.clone()),
                window_sec: Some(*window_sec),
                threshold_profile: Some(profile.clone()),
                from_ts: Some(query_from),
                to_ts: Some(query_to),
                ..ContractWhaleSignalQuery::default()
            },
        )?;
        for historical_signal in history {
            let historical_fragment = impact_fragment_from_signal(&historical_signal);
            if known_event_ids.insert(historical_fragment.event_id.clone()) {
                entry.push(historical_fragment);
            }
        }
        if entry.len() > MAX_IMPACT_EPISODE_FRAGMENTS {
            tracing::warn!(
                target: LOG_TARGET,
                key,
                count = entry.len(),
                max = MAX_IMPACT_EPISODE_FRAGMENTS,
                "impact grade neighbor range truncated"
            );
            entry.truncate(MAX_IMPACT_EPISODE_FRAGMENTS);
        }
    }

    let mut assessments = Vec::with_capacity(signals.len());
    for (key, fragments) in fragments_by_baseline {
        let Some((symbol, window_sec, profile, _, _)) = history_ranges.get(&key) else {
            continue;
        };
        // Raw enrichment changes evidence, not episode membership (time,
        // direction and anchor price). Partition the lightweight fragments
        // first so a historical batch never loads the raw gaps between events.
        let mut episodes = aggregate_shock_episodes(
            fragments.clone(),
            config.impact_grade_v3.episode_gap_seconds,
        );
        episodes.sort_by_key(|episode| episode.start_time_ms);
        let mut fragments_by_id = fragments
            .into_iter()
            .map(|fragment| (fragment.event_id.clone(), fragment))
            .collect::<std::collections::HashMap<_, _>>();
        let (Some(first), Some(last)) = (episodes.first(), episodes.last()) else {
            continue;
        };
        let baseline_lookback_days = config
            .impact_grade_v3
            .baseline_lookback_days
            .min(config.retention.flow_1s_days.max(1));
        let mut baseline_batch = ImpactBaselineBatch::new(
            ImpactBaselineKey {
                symbol: symbol.to_ascii_uppercase(),
                window_sec: *window_sec,
                threshold_profile: format!("{profile}:{IMPACT_BASELINE_POPULATION_VERSION}"),
            },
            baseline_lookback_days,
            config.impact_grade_v3.baseline_min_samples_for_window(*window_sec),
            first.start_time_ms,
            last.start_time_ms,
        );
        for mut episode in episodes {
            let mut episode_fragments = episode
                .source_event_ids
                .iter()
                .filter_map(|id| fragments_by_id.remove(id))
                .collect::<Vec<_>>();
            enrich_impact_fragments_with_raw_evidence(
                store,
                symbol,
                *window_sec,
                &mut episode_fragments,
            )?;
            let mut enriched = aggregate_shock_episodes(
                episode_fragments,
                config.impact_grade_v3.episode_gap_seconds,
            );
            anyhow::ensure!(
                enriched.len() == 1,
                "raw evidence changed episode membership"
            );
            episode = enriched.remove(0);
            let previous_delivery_at = inherited_impact_delivery_at(
                store, &episode.source_event_ids, &episode.episode_id,
            )?;
            episode.episode_id = scoped_impact_episode_id(
                &episode.episode_id, symbol, *window_sec, profile,
            );
            // Each episode owns its causal cutoff, even in a multi-day backfill.
            let snapshot = baseline_batch.for_episode(store, episode.start_time_ms, now_ms)?;
            // The baseline population contains per-window signal volumes, so
            // rank the comparable peak-window statistic. Episode-wide unique
            // turnover remains the absolute materiality/hard-evidence input.
            let robust_score = snapshot
                .baseline
                .as_ref()
                .and_then(|baseline| score_event_impact(episode.peak_window_volume_btc, baseline));
            episode.robust_percentile = robust_score.map(|score| score.percentile);
            episode.robust_z = robust_score.map(|score| score.robust_z);
            episode.baseline_sample_count = snapshot.sample_count;
            episode.baseline_context = Some(ImpactBaselineContext {
                window_sec: *window_sec,
                threshold_profile: profile.clone(),
                required_samples: config.impact_grade_v3.baseline_min_samples_for_window(*window_sec),
                lookback_from_ms: snapshot.from_ms,
                lookback_to_ms: snapshot.to_ms,
                policy_version: IMPACT_BASELINE_POLICY_VERSION.into(),
            });
            let mut episode_assessment = assess_contract_impact_episode_for_event(
                &episode,
                &episode.episode_id,
                &config,
                now_ms,
            );
            // The cutoff is permanently owned by this event. Future samples
            // cannot mature an old event; only recovered pre-event evidence can.
            // Enough observations with a degenerate distribution is a data
            // problem, not a request to keep collecting more future samples.
            if episode_assessment.status == AssessmentStatus::BaselineInsufficient
                && snapshot.sample_count >= config.impact_grade_v3.baseline_min_samples_for_window(*window_sec)
            {
                episode_assessment.status = AssessmentStatus::EvidenceMissing;
                episode_assessment.reason_codes = vec![
                    "evidence_missing".into(), "baseline_distribution_degenerate".into(),
                ];
            }
            if episode_assessment.status == AssessmentStatus::BaselineInsufficient {
                let historical_cutoff = now_ms
                    .saturating_sub(config.retention.flow_1s_days.max(1).saturating_mul(DAY_MS));
                let (status, reason) = if episode.start_time_ms < historical_cutoff {
                    (
                        AssessmentStatus::HistoricalBaselineUnavailable,
                        "historical_baseline_unavailable",
                    )
                } else {
                    (AssessmentStatus::BaselineWarmingUp, "baseline_warming_up")
                };
                episode_assessment.status = status;
                if !episode_assessment
                    .reason_codes
                    .iter()
                    .any(|code| code == reason)
                {
                    episode_assessment
                        .reason_codes
                        .insert(0, reason.to_string());
                }
            }
            // Use this episode's existing causal population only. The shadow
            // result is diagnostic evidence and never replaces the canonical
            // grade, delivery state or episode identity.
            attach_window_calibrated_shadow(
                &mut episode_assessment,
                &episode,
                &config,
                snapshot.baseline.as_ref(),
                now_ms,
            );
            let mut alias_specs: Vec<(String, Option<String>, Option<String>)> = Vec::new();
            alias_specs.push((episode.episode_id.clone(), None, None));
            for event_id in &episode.source_event_ids {
                alias_specs.push((
                    event_id.clone(),
                    Some(episode.episode_id.clone()),
                    Some(event_id.clone()),
                ));
            }
            let borrowed_specs = alias_specs
                .iter()
                .map(|(alias, projection, source)| {
                    (alias.as_str(), projection.as_deref(), source.as_deref())
                })
                .collect::<Vec<_>>();
            if mode == ImpactMaterializationMode::Maintenance {
                let raw_cutoff = retention_cutoff_ms(now_ms, config.retention.flow_1s_days);
                // Even a partially pruned event can still pass evidence gates
                // with a falsely small turnover. Preserve its prior confirmation
                // in maintenance; realtime grading remains fully recomputable.
                let event_raw_expired = episode
                    .start_time_ms
                    .saturating_sub((*window_sec as i64).saturating_mul(1_000))
                    < raw_cutoff;
                // A baseline lookback crossing retention does not prove event
                // evidence loss: e.g. recent complete raw with a zero-MAD
                // population must still be allowed to invalidate confirmation.
                if !persist_maintenance_impact_assessment(
                    store,
                    &episode_assessment,
                    &borrowed_specs,
                    event_raw_expired,
                    now_ms,
                )? {
                    if let Some(cached) = grade_repo.get_assessment(
                        &episode_assessment.event_id,
                        &episode_assessment.grade_version,
                    )? {
                        episode_assessment = cached;
                    }
                }
            } else {
                grade_repo.upsert_assessment_with_aliases(
                    &episode_assessment,
                    &borrowed_specs,
                    now_ms,
                )?;
            }
            // Changing a rating namespace must not reset a real delivery
            // receipt. This records an existing receipt, never a new delivery.
            if let Some(sent_at) = previous_delivery_at {
                store.with_write_connection(|conn| {
                    conn.execute(
                        "UPDATE contract_event_impact_grades
                            SET discord_sent_at_ms = COALESCE(discord_sent_at_ms, ?3)
                          WHERE episode_id = ?1 AND grade_version = ?2",
                        rusqlite::params![episode_assessment.episode_id, episode_assessment.grade_version, sent_at],
                    )?;
                    Ok(())
                })?;
            }
            for event_id in episode.source_event_ids.clone() {
                let mut assessment = episode_assessment.clone();
                assessment.event_id = event_id;
                assessments.push(assessment);
            }
            // Keep the canonical episode assessment in the return value when
            // no source lifecycle ID was available. Normal production rows
            // always have at least one source ID, but this preserves a stable
            // fallback for replay/import callers.
            if episode.source_event_ids.is_empty() {
                assessments.push(episode_assessment);
            }
        }
    }
    // BTC's main letters are source-owned behavior snapshots. Legacy episodes
    // remain intact as independent market-importance diagnostics and receipts.
    let market_indices = assessments.iter().enumerate()
        .filter(|(_,v)|v.grade_version==config.impact_grade_v3.grade_version)
        .map(|(index,v)|(v.event_id.clone(),index)).collect::<std::collections::HashMap<_,_>>();
    // A historical run can span months: retain only one bounded source cutoff,
    // not one 201-row cache for every timestamp in that entire run.
    let mut behavior_history: Option<(i64,Vec<ContractWhaleSignal>)> = None;
    for source in signals.iter().filter(|s| s.symbol.eq_ignore_ascii_case("BTC")) {
        if mode == ImpactMaterializationMode::Maintenance {
            let version=super::behavior_grade::canonical_grade_version("BTC",&config.impact_grade_v3.grade_version);
            if let Some(previous)=grade_repo.get_assessment_for_source_signal(source,&version)? {
                if previous.status==AssessmentStatus::Graded {
                    // Successfully assessed source snapshots do not acquire
                    // future context during periodic multi-month maintenance.
                    assessments.push(previous);
                    continue;
                }
            }
        }
        let Some(market) = market_indices.get(&source.id).map(|index|assessments[*index].clone()) else { continue; };
        if behavior_history.as_ref().map(|(cutoff,_)|*cutoff)!=Some(source.ts) {
            // Generic display decoding repairs old profile snapshots and can
            // change active sources. Causal grading consumes original payloads,
            // exactly like the behavior read model, without display decoration.
            let rows = store.with_connection(|conn| {
                let mut statement=conn.prepare("SELECT payload_json FROM contract_whale_signals_history
                    WHERE market_type='perp' AND symbol='BTC' AND ts>=?1 AND ts<=?2
                    ORDER BY ts DESC,signal_id DESC LIMIT 201")?;
                let values=statement.query_map(rusqlite::params![source.ts.saturating_sub(14_400_000),source.ts],
                    |row|row.get::<_,String>(0))?;
                values.map(|row|Ok(serde_json::from_str::<ContractWhaleSignal>(&row?)?))
                    .collect::<anyhow::Result<Vec<_>>>()
            })?;
            behavior_history = Some((source.ts,rows));
        }
        let mut context = behavior_history.as_ref().expect("source cutoff loaded").1.clone();
        let raw_source = if mode == ImpactMaterializationMode::Maintenance {
            // Maintenance's generic history inputs have display repairs too.
            // Both the source and its context must use original payloads.
            let Some(raw)=context.iter().find(|row|row.id==source.id && row.ts==source.ts).cloned() else {continue;};
            raw
        } else {
            context.extend(signals.iter().filter(|s| s.symbol.eq_ignore_ascii_case("BTC")
                && s.ts <= source.ts).cloned());
            source.clone()
        };
        let mut value = super::behavior_grade::assess_btc_behavior_grade(&market, &raw_source, &context, now_ms);
        let aliases = [(source.id.as_str(), None, Some(source.id.as_str()))];
        if mode == ImpactMaterializationMode::Maintenance {
            let expired = source.ts.saturating_sub(source.window_sec as i64 * 1_000)
                < retention_cutoff_ms(now_ms, config.retention.flow_1s_days);
            if !persist_maintenance_impact_assessment(store, &value, &aliases, expired, now_ms)? {
                if let Some(previous) = grade_repo.get_assessment(&source.id, &value.grade_version)? {
                    value = previous;
                }
            }
        } else {
            grade_repo.upsert_assessment_with_aliases(&value, &aliases, now_ms)?;
        }
        // Only copy an actual source receipt, never an older episode's aliased
        // marker. Version changes cannot create a new external delivery.
        if source.discord_sent {
            if let Some(sent_at) = source.discord_sent_at.filter(|at| *at > 0) {
                grade_repo.mark_alert_sent(&source.id, &value.grade_version, sent_at)?;
            }
        }
        assessments.push(value);
    }
    let volume_assessments=super::volume_grade_runtime::materialize_volume_grades(
        store,signals,&assessments,now_ms,mode==ImpactMaterializationMode::Realtime,
    )?;
    assessments.extend(volume_assessments);
    Ok(assessments)
}

fn scoped_impact_episode_id(id: &str, symbol: &str, window_sec: u64, profile: &str) -> String {
    let identity = serde_json::json!([
        "cwm-impact-scope-v1", symbol.to_ascii_uppercase(), window_sec, profile, id,
    ]).to_string();
    format!("episode-{:x}", Sha256::digest(identity.as_bytes()))
}

fn inherited_impact_delivery_at(
    store: &SqliteStore,
    source_ids: &[String],
    legacy_episode_id: &str,
) -> anyhow::Result<Option<i64>> {
    let mut ids = source_ids.to_vec();
    ids.push(legacy_episode_id.to_string());
    let ids_json = serde_json::to_string(&ids)?;
    store.with_connection(|conn| {
        Ok(conn.query_row(
            "WITH raw_ids(id) AS (SELECT value FROM json_each(?1)),
             ids(id) AS (
                SELECT id FROM raw_ids UNION
                SELECT json_extract(payload_json, '$.eventLifecycle.eventId')
                  FROM contract_whale_signals_history
                 WHERE signal_id IN (SELECT id FROM raw_ids)
             ),
             episode_ids(id) AS (
                SELECT id FROM ids UNION
                SELECT episode_id FROM contract_event_impact_aliases
                 WHERE alias_id IN (SELECT id FROM ids)
                    OR source_event_id IN (SELECT id FROM ids)
             )
             SELECT MIN(sent_at) FROM (
                SELECT discord_sent_at_ms AS sent_at FROM contract_event_impact_grades
                 WHERE event_id IN (SELECT id FROM episode_ids)
                    OR episode_id IN (SELECT id FROM episode_ids)
                UNION ALL
                SELECT discord_sent_at AS sent_at FROM contract_whale_signals_history
                 WHERE signal_id IN (SELECT id FROM raw_ids) AND discord_sent = 1
             )",
            [ids_json], |row| row.get(0),
        )?)
    })
}

/// A maintenance write must arbitrate against live writes inside the same
/// transaction as its aliases. A read-then-unconditional-upsert loses the race.
fn persist_maintenance_impact_assessment(
    store: &SqliteStore,
    assessment: &ContractEventImpactAssessment,
    aliases: &[(&str, Option<&str>, Option<&str>)],
    evidence_expired: bool,
    now_ms: i64,
) -> anyhow::Result<bool> {
    store.with_transaction(|tx| {
        let changed = tx.execute(
            "INSERT INTO contract_event_impact_grades
             (event_id, grade_version, episode_id, symbol, grade, state, reason_codes_json,
              evidence_json, assessed_at_ms, discord_sent_at_ms, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, ?10, ?10)
             ON CONFLICT(event_id, grade_version) DO UPDATE SET
               episode_id=excluded.episode_id, symbol=excluded.symbol, grade=excluded.grade,
               state=excluded.state, reason_codes_json=excluded.reason_codes_json,
               evidence_json=excluded.evidence_json, assessed_at_ms=excluded.assessed_at_ms,
               updated_at_ms=excluded.updated_at_ms
             WHERE contract_event_impact_grades.assessed_at_ms <= excluded.assessed_at_ms
               AND NOT (?11 AND contract_event_impact_grades.state = 'confirmed')",
            rusqlite::params![
                assessment.event_id, assessment.grade_version, assessment.episode_id,
                assessment.symbol, assessment.grade.as_str(), assessment.state.as_str(),
                serde_json::to_string(&assessment.reason_codes)?,
                serde_json::to_string(&assessment.evidence)?, assessment.assessed_at_ms,
                now_ms, evidence_expired,
            ],
        )?;
        let alias_updated_at = if changed == 0 {
            let (persisted_episode, assessed_at, updated_at): (String, i64, i64) = tx.query_row(
                "SELECT episode_id, assessed_at_ms, updated_at_ms
                   FROM contract_event_impact_grades WHERE event_id = ?1 AND grade_version = ?2",
                rusqlite::params![assessment.event_id, assessment.grade_version],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
            // A newer realtime write invalidates this candidate's alias
            // membership. Only repair aliases for the same retained episode;
            // attach their timestamp to the persisted assessment, not this run.
            if assessed_at > assessment.assessed_at_ms || persisted_episode != assessment.episode_id {
                return Ok(false);
            }
            updated_at
        } else {
            now_ms
        };
        for (alias, projection, source) in aliases {
            if alias.trim().is_empty() {
                continue;
            }
            tx.execute(
                "INSERT INTO contract_event_impact_aliases
                 (alias_id, grade_version, episode_id, projection_event_id, source_event_id, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(alias_id, grade_version) DO UPDATE SET
                   episode_id=excluded.episode_id, projection_event_id=excluded.projection_event_id,
                   source_event_id=excluded.source_event_id, updated_at_ms=excluded.updated_at_ms
                 WHERE ?7 AND contract_event_impact_aliases.updated_at_ms <= excluded.updated_at_ms",
                rusqlite::params![alias.trim(), assessment.grade_version, assessment.episode_id,
                    projection, source, alias_updated_at, changed != 0],
            )?;
        }
        Ok(changed != 0)
    })
}

struct ImpactBaselineSnapshot {
    baseline: Option<RobustImpactBaseline>,
    sample_count: usize,
    from_ms: i64,
    to_ms: i64,
}

/// At most one indexed raw scan per profile per materialization. Retain only
/// one sorted baseline as episodes are visited chronologically, not one copy
/// of the 14-day distribution for every historical episode.
struct ImpactBaselineBatch {
    key: ImpactBaselineKey,
    lookback_days: i64,
    required_samples: usize,
    from_ms: i64,
    to_ms: i64,
    windows: Option<Vec<(i64, f64)>>,
    cached: Option<(i64, ImpactBaselineSnapshot)>,
    #[cfg(test)]
    raw_scans: usize,
    #[cfg(test)]
    raw_sort_operations: i32,
    #[cfg(test)]
    raw_fullscan_steps: i32,
    #[cfg(test)]
    builds: usize,
}

impl ImpactBaselineBatch {
    fn new(
        key: ImpactBaselineKey,
        lookback_days: i64,
        required_samples: usize,
        first_start_ms: i64,
        last_start_ms: i64,
    ) -> Self {
        let (from_ms, _) =
            impact_baseline_time_range(lookback_days, key.window_sec, first_start_ms);
        let (_, to_ms) = impact_baseline_time_range(lookback_days, key.window_sec, last_start_ms);
        Self {
            key,
            lookback_days,
            required_samples,
            from_ms,
            to_ms,
            windows: None,
            cached: None,
            #[cfg(test)]
            raw_scans: 0,
            #[cfg(test)]
            raw_sort_operations: 0,
            #[cfg(test)]
            raw_fullscan_steps: 0,
            #[cfg(test)]
            builds: 0,
        }
    }

    fn for_episode(
        &mut self,
        store: &SqliteStore,
        start_ms: i64,
        now_ms: i64,
    ) -> anyhow::Result<&ImpactBaselineSnapshot> {
        let (from_ms, to_ms) =
            impact_baseline_time_range(self.lookback_days, self.key.window_sec, start_ms);
        if self
            .cached
            .as_ref()
            .is_none_or(|(cutoff, _)| *cutoff != to_ms)
        {
            let snapshot = match load_reusable_impact_baseline(
                store,
                &self.key,
                from_ms,
                to_ms,
                self.required_samples,
            )?
            .filter(|snapshot| snapshot.from_ms == from_ms && snapshot.to_ms == to_ms)
            {
                Some(snapshot) => snapshot,
                None => {
                    let window_ms = (self.key.window_sec as i64).saturating_mul(1_000);
                    anyhow::ensure!(window_ms > 0, "impact baseline window must be positive");
                    if self.windows.is_none() {
                        self.windows = Some(store.with_connection(|conn| {
                            let mut stmt = conn.prepare(
                                "SELECT ts_bucket,
                                        MAX(buy_volume_btc, 0.0) + MAX(sell_volume_btc, 0.0)
                                   FROM contract_flow_1s
                                  WHERE symbol = ?1 AND market_type = 'perp'
                                    AND ts_bucket >= ?2 AND ts_bucket <= ?3
                                  ORDER BY ts_bucket ASC",
                            )?;
                            let rows = stmt.query_map(
                                rusqlite::params![self.key.symbol, self.from_ms, self.to_ms],
                                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?)),
                            )?;
                            let mut windows = Vec::new();
                            let mut current: Option<(i64, f64)> = None;
                            for row in rows {
                                let (ts, volume) = row?;
                                // Match SQLite's integer alignment and clamped
                                // per-row volumes. All venues share one sum;
                                // reject nonfinite sums only after the window.
                                let aligned = (ts / window_ms) * window_ms;
                                if let Some((current_ts, total)) = current.as_mut() {
                                    if *current_ts == aligned {
                                        *total += volume;
                                        continue;
                                    }
                                    if total.is_finite() && *total > 0.0 {
                                        windows.push((*current_ts, *total));
                                    }
                                }
                                current = Some((aligned, volume));
                            }
                            if let Some((ts, total)) = current {
                                if total.is_finite() && total > 0.0 {
                                    windows.push((ts, total));
                                }
                            }
                            #[cfg(test)]
                            {
                                self.raw_sort_operations +=
                                    stmt.get_status(rusqlite::StatementStatus::Sort);
                                self.raw_fullscan_steps +=
                                    stmt.get_status(rusqlite::StatementStatus::FullscanStep);
                            }
                            Ok(windows)
                        })?);
                        // The raw cursor and connection are closed before any
                        // baseline/progress write. Memory is one accumulator
                        // plus O(aligned windows), never O(raw seconds/venues).
                        #[cfg(test)]
                        {
                            self.raw_scans += 1;
                        }
                    }
                    let windows = self.windows.as_ref().expect("raw windows loaded once");
                    let begin = windows.partition_point(|(ts, _)| *ts < from_ms);
                    let end = windows
                        .partition_point(|(ts, _)| ts.saturating_add(window_ms - 1) <= to_ms);
                    // Only complete, aligned, nonoverlapping market windows
                    // wholly inside this episode's lookback are admissible.
                    let samples = &windows[begin.min(end)..end];
                    let baseline = build_robust_impact_baseline(
                        self.key.clone(),
                        samples.iter().map(|(_, volume)| *volume),
                        self.required_samples,
                    );
                    #[cfg(test)]
                    {
                        self.builds += 1;
                    }
                    if let Some(baseline) = baseline.as_ref() {
                        persist_impact_baseline(store, baseline, now_ms, from_ms, to_ms)?;
                    }
                    ImpactBaselineSnapshot {
                        baseline,
                        sample_count: samples.len(),
                        from_ms,
                        to_ms,
                    }
                }
            };
            // Reuse must also publish its actual population range. Otherwise
            // a good baseline can coexist indefinitely with stale zero progress.
            persist_impact_baseline_progress(
                store,
                &self.key,
                snapshot.sample_count,
                self.required_samples,
                snapshot.from_ms,
                snapshot.to_ms,
                snapshot.baseline.is_some(),
                now_ms,
            )?;
            self.cached = Some((to_ms, snapshot));
        }
        Ok(&self.cached.as_ref().expect("episode baseline cached").1)
    }
}

fn query_all_contract_whale_signals(
    store: &SqliteStore,
    mut query: ContractWhaleSignalQuery,
) -> anyhow::Result<Vec<ContractWhaleSignal>> {
    const PAGE_SIZE: usize = 500;
    let mut signals = Vec::new();
    query.limit = PAGE_SIZE;
    query.offset = 0;
    loop {
        let page = store.query_contract_whale_signals(&query)?;
        let page_len = page.len();
        let next_cursor = page.last().map(|signal| (signal.ts, signal.id.clone()));
        signals.extend(page);
        if page_len < PAGE_SIZE {
            break;
        }
        let Some((cursor_ts, cursor_signal_id)) = next_cursor else {
            break;
        };
        query.cursor_ts = Some(cursor_ts);
        query.cursor_signal_id = Some(cursor_signal_id);
    }
    Ok(signals)
}

fn impact_baseline_time_range(
    lookback_days: i64,
    window_sec: u64,
    episode_start_ms: i64,
) -> (i64, i64) {
    // Round only backwards: episodes within a bucket share a reproducible,
    // strictly causal population. Never round a historical cutoff up to now.
    let to_ms = episode_start_ms
        .saturating_sub((window_sec as i64).saturating_mul(1_000))
        .div_euclid(IMPACT_BASELINE_REUSE_MS)
        * IMPACT_BASELINE_REUSE_MS;
    let from_ms = to_ms.saturating_sub(lookback_days.saturating_mul(24 * 60 * 60 * 1_000));
    (from_ms, to_ms)
}

fn enrich_impact_fragments_with_raw_evidence(
    store: &SqliteStore,
    symbol: &str,
    window_sec: u64,
    fragments: &mut [ImpactEventFragment],
) -> anyhow::Result<()> {
    let window_ms = (window_sec as i64).saturating_mul(1_000);
    let Some(from_ts) = fragments
        .iter()
        .map(|fragment| fragment.start_time_ms.saturating_sub(window_ms))
        .min()
    else {
        return Ok(());
    };
    let to_ts = fragments
        .iter()
        .map(|fragment| fragment.end_time_ms)
        .max()
        .unwrap_or(from_ts);
    let flow_buckets = store.list_contract_flow_buckets_between(symbol, from_ts, to_ts)?;
    let liquidation_buckets =
        store.list_contract_liquidation_buckets_between(symbol, from_ts, to_ts)?;

    for fragment in fragments {
        let fragment_from = fragment.start_time_ms.saturating_sub(window_ms);
        // Both repository queries are ordered by timestamp. Restrict each
        // fragment to its local slice instead of rescanning the whole backfill.
        let flow_begin = flow_buckets.partition_point(|bucket| bucket.ts_bucket < fragment_from);
        let flow_end = flow_buckets
            .partition_point(|bucket| bucket.ts_bucket.saturating_add(999) <= fragment.end_time_ms);
        let flow_buckets = &flow_buckets[flow_begin.min(flow_end)..flow_end];
        let liq_begin =
            liquidation_buckets.partition_point(|bucket| bucket.ts_bucket < fragment_from);
        let liq_end = liquidation_buckets
            .partition_point(|bucket| bucket.ts_bucket.saturating_add(999) <= fragment.end_time_ms);
        let liquidation_buckets = &liquidation_buckets[liq_begin.min(liq_end)..liq_end];
        let fresh_sources = flow_buckets
            .iter()
            .filter(|bucket| {
                bucket.ts_bucket >= fragment.end_time_ms.saturating_sub(5_000)
                    && bucket.ts_bucket.saturating_add(999) <= fragment.end_time_ms
                    && bucket.trade_count > 0
                    && bucket.buy_notional_usd.is_finite()
                    && bucket.sell_notional_usd.is_finite()
                    && bucket.buy_notional_usd + bucket.sell_notional_usd > 0.0
            })
            .map(|bucket| bucket.exchange.to_ascii_lowercase())
            .collect::<std::collections::BTreeSet<_>>();
        fragment
            .confirmed_sources
            .retain(|source| fresh_sources.contains(source));
        let fragment_flow_buckets = flow_buckets
            .iter()
            .filter(|bucket| {
                bucket.ts_bucket >= fragment_from
                    && bucket.ts_bucket.saturating_add(999) <= fragment.end_time_ms
            })
            .map(|bucket| ImpactBucketContribution {
                identity: format!(
                    "{}:{}:{}",
                    bucket.symbol.to_ascii_uppercase(),
                    bucket.exchange.to_ascii_lowercase(),
                    bucket.ts_bucket
                ),
                source: bucket.exchange.to_ascii_lowercase(),
                volume_btc: bucket.buy_volume_btc.max(0.0) + bucket.sell_volume_btc.max(0.0),
                net_volume_btc: (bucket.buy_volume_btc.is_finite()
                    && bucket.sell_volume_btc.is_finite()
                    && bucket.buy_volume_btc >= 0.0
                    && bucket.sell_volume_btc >= 0.0)
                    .then_some(bucket.buy_volume_btc - bucket.sell_volume_btc),
                notional_usd: bucket.buy_notional_usd.max(0.0) + bucket.sell_notional_usd.max(0.0),
            })
            .collect::<Vec<_>>();
        if !fragment_flow_buckets.is_empty() {
            let mut volume_by_source = std::collections::BTreeMap::<String, f64>::new();
            for bucket in &fragment_flow_buckets {
                *volume_by_source.entry(bucket.source.clone()).or_default() += bucket.volume_btc;
            }
            fragment.confirmed_sources = volume_by_source
                .into_iter()
                .filter(|(source, volume)| {
                    *volume >= MIN_CONFIRMED_SOURCE_VOLUME_BTC && fresh_sources.contains(source)
                })
                .map(|(source, _)| source)
                .collect();
            // Persist the deduplicated market-window turnover whenever the
            // detector did not provide trader-level turnover.  Keeping this
            // value explicit prevents the production path from silently
            // dropping all turnover evidence before grading.
            if fragment.unique_turnover_btc.is_none() {
                let turnover_btc = fragment_flow_buckets
                    .iter()
                    .map(|bucket| bucket.volume_btc.max(0.0))
                    .sum::<f64>();
                if turnover_btc > 0.0 {
                    fragment.unique_turnover_btc = Some(turnover_btc);
                }
            }
            if fragment.unique_turnover_notional_usd.is_none() {
                let turnover_usd = fragment_flow_buckets
                    .iter()
                    .map(|bucket| bucket.notional_usd.max(0.0))
                    .sum::<f64>();
                if turnover_usd > 0.0 {
                    fragment.unique_turnover_notional_usd = Some(turnover_usd);
                }
            }
        }
        fragment.flow_buckets = fragment_flow_buckets;
        fragment.liquidation_buckets = liquidation_buckets
            .iter()
            .filter(|bucket| {
                bucket.ts_bucket >= fragment_from
                    && bucket.ts_bucket.saturating_add(999) <= fragment.end_time_ms
            })
            .map(|bucket| ImpactBucketContribution {
                identity: format!(
                    "{}:{}:{}",
                    bucket.symbol.to_ascii_uppercase(),
                    bucket.exchange.to_ascii_lowercase(),
                    bucket.ts_bucket
                ),
                source: bucket.exchange.to_ascii_lowercase(),
                volume_btc: bucket.long_liq_btc.max(0.0) + bucket.short_liq_btc.max(0.0),
                net_volume_btc: None,
                notional_usd: bucket.liq_notional_usd.max(0.0),
            })
            .collect();
    }
    Ok(())
}

fn impact_fragment_from_signal(signal: &ContractWhaleSignal) -> ImpactEventFragment {
    // A lifecycle/process can span several windows. A durable source row is
    // the authoritative fragment identity; process IDs are lookup fallbacks.
    let event_id = if signal.id.trim().is_empty() {
        signal.event_lifecycle.event_id.clone()
    } else {
        signal.id.clone()
    };
    let mut active_sources = signal.active_contract_sources.clone();
    if active_sources.is_empty() {
        active_sources = signal
            .active_sources
            .contract
            .iter()
            .filter(|source| {
                source.enabled
                    && source.status.eq_ignore_ascii_case("active")
                    && source.market_type
                        == crate::contract_whale_monitor::types::ContractWhaleMarketType::Perp
            })
            .map(|source| source.exchange.clone())
            .collect();
    }
    let active_sources = active_sources
        .into_iter()
        .map(|source| source.to_ascii_lowercase())
        .collect::<std::collections::HashSet<_>>();
    let mut confirmed_sources = signal
        .exchanges
        .iter()
        .filter(|source| active_sources.contains(&source.exchange.to_ascii_lowercase()))
        .filter(|source| {
            source.total_volume_btc >= MIN_CONFIRMED_SOURCE_VOLUME_BTC
                && source.trade_count >= MIN_CONFIRMED_SOURCE_TRADES
        })
        .map(|source| source.exchange.to_ascii_lowercase())
        .collect::<Vec<_>>();
    confirmed_sources.sort();
    confirmed_sources.dedup();
    let liquidation_btc =
        signal.liquidation_long_btc.max(0.0) + signal.liquidation_short_btc.max(0.0);
    let liquidation_btc = (liquidation_btc > 0.0).then_some(liquidation_btc);
    let liquidation_usd =
        (signal.liquidation_notional_usd > 0.0).then_some(signal.liquidation_notional_usd);
    let unique_turnover_btc = signal.event_lifecycle.unique_turnover_btc;
    let unique_turnover_usd = unique_turnover_btc.and_then(|volume| {
        signal
            .current_market_price_usd
            .or(signal.order_price_usd)
            .filter(|price| price.is_finite() && *price > 0.0)
            .map(|price| volume * price)
    });
    let start_time_ms = if signal.event_lifecycle.start_time > 0 {
        signal.event_lifecycle.start_time
    } else {
        signal.ts
    };
    let end_time_ms = signal
        .event_lifecycle
        .last_update_time
        .max(signal.ts)
        .max(start_time_ms);
    ImpactEventFragment {
        event_id,
        symbol: signal.symbol.clone(),
        start_time_ms,
        end_time_ms,
        total_volume_btc: signal
            .event_lifecycle
            .peak_window_volume_btc
            .max(signal.total_volume_btc),
        total_notional_usd: signal.total_notional_usd.max(0.0),
        net_volume_btc: signal.net_volume_btc,
        unique_turnover_btc,
        unique_turnover_notional_usd: unique_turnover_usd,
        live_liquidation_btc: liquidation_btc,
        live_liquidation_notional_usd: liquidation_usd,
        peak_abs_price_move_pct: signal.price_move_pct.map(f64::abs),
        peak_abs_oi_change_pct: signal.oi_change_pct.map(f64::abs),
        confirmed_sources,
        data_quality: signal.data_quality,
        robust_percentile: None,
        robust_z: None,
        baseline_sample_count: 0,
        anchor_price: signal
            .current_market_price_usd
            .or(signal.order_price_usd)
            .or_else(|| {
                (signal.total_volume_btc > 0.0)
                    .then_some(signal.total_notional_usd / signal.total_volume_btc)
            }),
        flow_buckets: Vec::new(),
        liquidation_buckets: Vec::new(),
    }
}

fn persist_impact_baseline(
    store: &SqliteStore,
    baseline: &RobustImpactBaseline,
    computed_at_ms: i64,
    lookback_from_ms: i64,
    lookback_to_ms: i64,
) -> anyhow::Result<()> {
    let sorted_samples_json = serde_json::to_string(&baseline.sorted_log_samples)?;
    store.with_write_connection(|conn| {
        conn.execute(
            "INSERT INTO contract_event_impact_baselines
             (symbol, window_sec, threshold_profile, computed_at_ms, lookback_from_ms,
              lookback_to_ms, sample_count, median_log_volume, mad_log_volume, sorted_samples_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(symbol, window_sec, threshold_profile) DO UPDATE SET
               computed_at_ms = excluded.computed_at_ms,
               lookback_from_ms = excluded.lookback_from_ms,
               lookback_to_ms = excluded.lookback_to_ms,
               sample_count = excluded.sample_count,
               median_log_volume = excluded.median_log_volume,
               mad_log_volume = excluded.mad_log_volume,
                sorted_samples_json = excluded.sorted_samples_json
             WHERE excluded.lookback_to_ms > contract_event_impact_baselines.lookback_to_ms
                OR (excluded.lookback_to_ms = contract_event_impact_baselines.lookback_to_ms
                    AND excluded.computed_at_ms >= contract_event_impact_baselines.computed_at_ms)",
            rusqlite::params![
                baseline.key.symbol.as_str(),
                baseline.key.window_sec as i64,
                baseline.key.threshold_profile.as_str(),
                computed_at_ms,
                lookback_from_ms,
                lookback_to_ms,
                baseline.sample_count as i64,
                baseline.median_log_volume,
                baseline.mad_log_volume,
                sorted_samples_json,
            ],
        )?;
        Ok(())
    })
}

fn persist_impact_baseline_progress(
    store: &SqliteStore,
    key: &ImpactBaselineKey,
    sample_count: usize,
    required_samples: usize,
    lookback_from_ms: i64,
    lookback_to_ms: i64,
    ready: bool,
    updated_at_ms: i64,
) -> anyhow::Result<()> {
    store.with_write_connection(|conn| {
        conn.execute(
            "INSERT INTO contract_event_impact_baseline_progress
             (symbol, window_sec, threshold_profile, sample_count, required_samples,
              lookback_from_ms, lookback_to_ms, ready, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(symbol, window_sec, threshold_profile) DO UPDATE SET
               sample_count = excluded.sample_count,
               required_samples = excluded.required_samples,
               lookback_from_ms = excluded.lookback_from_ms,
               lookback_to_ms = excluded.lookback_to_ms,
               ready = excluded.ready,
                updated_at_ms = excluded.updated_at_ms
             WHERE excluded.lookback_to_ms > contract_event_impact_baseline_progress.lookback_to_ms
                OR (excluded.lookback_to_ms = contract_event_impact_baseline_progress.lookback_to_ms
                    AND excluded.updated_at_ms >= contract_event_impact_baseline_progress.updated_at_ms)",
            rusqlite::params![
                key.symbol,
                key.window_sec as i64,
                key.threshold_profile,
                sample_count as i64,
                required_samples as i64,
                lookback_from_ms,
                lookback_to_ms,
                i64::from(ready),
                updated_at_ms,
            ],
        )?;
        Ok(())
    })
}

fn load_reusable_impact_baseline(
    store: &SqliteStore,
    key: &ImpactBaselineKey,
    requested_from_ms: i64,
    requested_to_ms: i64,
    min_samples: usize,
) -> anyhow::Result<Option<ImpactBaselineSnapshot>> {
    store.with_connection(|conn| {
        let row = conn
            .query_row(
                "SELECT lookback_from_ms, lookback_to_ms, sample_count,
                        median_log_volume, mad_log_volume, sorted_samples_json
                   FROM contract_event_impact_baselines
                  WHERE symbol = ?1 AND window_sec = ?2 AND threshold_profile = ?3",
                rusqlite::params![key.symbol, key.window_sec as i64, key.threshold_profile],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, f64>(3)?,
                        row.get::<_, f64>(4)?,
                        row.get::<_, String>(5)?,
                    ))
                },
            )
            .optional()?;
        let Some((stored_from_ms, stored_to_ms, sample_count, median, mad, samples_json)) = row
        else {
            return Ok(None);
        };
        if stored_to_ms > requested_to_ms
            || requested_to_ms.saturating_sub(stored_to_ms) > IMPACT_BASELINE_REUSE_MS
            || stored_from_ms.abs_diff(requested_from_ms) > IMPACT_BASELINE_REUSE_MS as u64
            || sample_count < min_samples as i64
            || !median.is_finite()
            || !mad.is_finite()
            || mad <= 0.0
        {
            return Ok(None);
        }
        let sorted_log_samples: Vec<f64> = serde_json::from_str(&samples_json)?;
        if sorted_log_samples.len() != sample_count as usize
            || sorted_log_samples.iter().any(|sample| !sample.is_finite())
            || !sorted_log_samples
                .windows(2)
                .all(|window| window[0] <= window[1])
        {
            return Ok(None);
        }
        Ok(Some(ImpactBaselineSnapshot {
            from_ms: stored_from_ms,
            to_ms: stored_to_ms,
            sample_count: sample_count as usize,
            baseline: Some(RobustImpactBaseline {
                key: key.clone(),
                sample_count: sample_count as usize,
                median_log_volume: median,
                mad_log_volume: mad,
                sorted_log_samples,
            }),
        }))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContractWhalePersistenceOutcome {
    pub attempted: bool,
    pub succeeded: bool,
    pub written: usize,
}

impl ContractWhalePersistenceOutcome {
    fn skipped() -> Self {
        Self {
            attempted: false,
            succeeded: false,
            written: 0,
        }
    }

    fn success(written: usize) -> Self {
        Self {
            attempted: true,
            succeeded: true,
            written,
        }
    }

    fn failed() -> Self {
        Self {
            attempted: true,
            succeeded: false,
            written: 0,
        }
    }
}

pub async fn flush_contract_flow_buckets_nonblocking(
    store: Option<SqliteStore>,
    buckets: Vec<ContractFlowBucket>,
) -> ContractWhalePersistenceOutcome {
    flush_contract_flow_buckets_owned(store, buckets, ()).await
}

pub(crate) async fn flush_contract_flow_buckets_owned<T: Send + 'static>(
    store: Option<SqliteStore>,
    buckets: Vec<ContractFlowBucket>,
    owner: T,
) -> ContractWhalePersistenceOutcome {
    if buckets.is_empty() {
        return ContractWhalePersistenceOutcome::success(0);
    }
    let Some(store) = store else {
        tracing::warn!(
            target: LOG_TARGET,
            event = log_events::BUCKET_FLUSHED,
            "{} bucket flush skipped: sqlite store unavailable",
            LOG_PREFIX
        );
        return ContractWhalePersistenceOutcome::skipped();
    };

    let count = buckets.len();
    let mut per_symbol = std::collections::BTreeMap::<String, usize>::new();
    for bucket in &buckets {
        *per_symbol.entry(bucket.symbol.clone()).or_default() += 1;
    }
    let symbol_breakdown = per_symbol
        .into_iter()
        .map(|(symbol, rows)| format!("{symbol}:{rows}"))
        .collect::<Vec<_>>()
        .join(",");
    match tokio::task::spawn_blocking(move || {
        let _owner = owner;
        store.upsert_contract_flow_buckets(&buckets)
    }).await {
        Ok(Ok(written)) => {
            tracing::info!(
                target: LOG_TARGET,
                event = log_events::BUCKET_FLUSHED,
                bucket_count = count,
                written = written,
                symbols = symbol_breakdown.as_str(),
                "{} bucket flushed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::success(written)
        }
        Ok(Err(error)) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                bucket_count = count,
                error = %error,
                "{} bucket flush failed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::failed()
        }
        Err(error) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                bucket_count = count,
                error = %error,
                "{} bucket flush task failed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::failed()
        }
    }
}

pub async fn flush_contract_liquidation_buckets_nonblocking(
    store: Option<SqliteStore>,
    buckets: Vec<ContractLiquidationBucket>,
) -> ContractWhalePersistenceOutcome {
    if buckets.is_empty() {
        return ContractWhalePersistenceOutcome::success(0);
    }
    let Some(store) = store else {
        tracing::warn!(
            target: LOG_TARGET,
            event = log_events::BUCKET_FLUSHED,
            "{} liquidation bucket flush skipped: sqlite store unavailable",
            LOG_PREFIX
        );
        return ContractWhalePersistenceOutcome::skipped();
    };

    let count = buckets.len();
    match tokio::task::spawn_blocking(move || store.upsert_contract_liquidation_buckets(&buckets))
        .await
    {
        Ok(Ok(written)) => {
            tracing::info!(
                target: LOG_TARGET,
                event = log_events::BUCKET_FLUSHED,
                bucket_count = count,
                written = written,
                "{} liquidation bucket flushed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::success(written)
        }
        Ok(Err(error)) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                bucket_count = count,
                error = %error,
                "{} liquidation bucket flush failed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::failed()
        }
        Err(error) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                bucket_count = count,
                error = %error,
                "{} liquidation bucket flush task failed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::failed()
        }
    }
}

pub async fn persist_contract_oi_snapshots_nonblocking(
    store: Option<SqliteStore>,
    snapshots: Vec<ContractOiSnapshot>,
) -> ContractWhalePersistenceOutcome {
    if snapshots.is_empty() {
        return ContractWhalePersistenceOutcome::success(0);
    }
    let Some(store) = store else {
        tracing::warn!(
            target: LOG_TARGET,
            event = log_events::BUCKET_FLUSHED,
            "{} oi snapshot flush skipped: sqlite store unavailable",
            LOG_PREFIX
        );
        return ContractWhalePersistenceOutcome::skipped();
    };

    let count = snapshots.len();
    match tokio::task::spawn_blocking(move || store.upsert_contract_oi_snapshots(&snapshots)).await
    {
        Ok(Ok(written)) => {
            tracing::info!(
                target: LOG_TARGET,
                event = log_events::BUCKET_FLUSHED,
                snapshot_count = count,
                written,
                "{} oi snapshot flush success",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::success(written)
        }
        Ok(Err(error)) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                snapshot_count = count,
                error = %error,
                "{} oi snapshot flush failed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::failed()
        }
        Err(error) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                snapshot_count = count,
                error = %error,
                "{} oi snapshot flush task failed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::failed()
        }
    }
}

pub async fn persist_contract_funding_snapshots_nonblocking(
    store: Option<SqliteStore>,
    snapshots: Vec<ContractFundingSnapshot>,
) -> ContractWhalePersistenceOutcome {
    if snapshots.is_empty() {
        return ContractWhalePersistenceOutcome::success(0);
    }
    let Some(store) = store else {
        tracing::warn!(
            target: LOG_TARGET,
            event = log_events::BUCKET_FLUSHED,
            "{} funding snapshot flush skipped: sqlite store unavailable",
            LOG_PREFIX
        );
        return ContractWhalePersistenceOutcome::skipped();
    };

    let count = snapshots.len();
    match tokio::task::spawn_blocking(move || store.upsert_contract_funding_snapshots(&snapshots))
        .await
    {
        Ok(Ok(written)) => {
            tracing::info!(
                target: LOG_TARGET,
                event = log_events::BUCKET_FLUSHED,
                snapshot_count = count,
                written,
                "{} funding snapshot flush success",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::success(written)
        }
        Ok(Err(error)) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                snapshot_count = count,
                error = %error,
                "{} funding snapshot flush failed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::failed()
        }
        Err(error) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                snapshot_count = count,
                error = %error,
                "{} funding snapshot flush task failed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::failed()
        }
    }
}

pub async fn persist_contract_reference_prices_nonblocking(
    store: Option<SqliteStore>,
    snapshots: Vec<ContractReferencePriceSnapshot>,
) -> ContractWhalePersistenceOutcome {
    if snapshots.is_empty() {
        return ContractWhalePersistenceOutcome::success(0);
    }
    let Some(store) = store else {
        return ContractWhalePersistenceOutcome::skipped();
    };
    let count = snapshots.len();
    match tokio::task::spawn_blocking(move || store.upsert_contract_reference_prices(&snapshots))
        .await
    {
        Ok(Ok(written)) => {
            tracing::info!(
                target: LOG_TARGET,
                event = log_events::BUCKET_FLUSHED,
                snapshot_count = count,
                written,
                "{} Binance reference-price snapshot flush success",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::success(written)
        }
        Ok(Err(error)) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                error = %error,
                "{} Binance reference-price snapshot flush failed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::failed()
        }
        Err(error) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                error = %error,
                "{} Binance reference-price snapshot task failed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::failed()
        }
    }
}

pub async fn persist_contract_whale_signal_nonblocking(
    store: Option<SqliteStore>,
    signal: ContractWhaleSignal,
) -> ContractWhalePersistenceOutcome {
    tracing::info!(
        target: LOG_TARGET,
        event = log_events::SIGNAL_GENERATED,
        signal_id = signal.id.as_str(),
        persist_attempt = true,
        "{} signal persistence attempt",
        LOG_PREFIX
    );
    let Some(store) = store else {
        tracing::warn!(
            target: LOG_TARGET,
            event = log_events::SIGNAL_GENERATED,
            signal_id = signal.id.as_str(),
            persist_attempt = false,
            persist_skip_reason = "sqlite_store_unavailable",
            "{} signal persistence skipped: sqlite store unavailable",
            LOG_PREFIX
        );
        return ContractWhalePersistenceOutcome::skipped();
    };

    let signal_id = signal.id.clone();
    match tokio::task::spawn_blocking(move || store.upsert_contract_whale_signal(&signal)).await {
        Ok(Ok(())) => {
            tracing::info!(
                target: LOG_TARGET,
                event = log_events::SIGNAL_GENERATED,
                signal_id = signal_id.as_str(),
                persist_success = true,
                "{} signal persistence success",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::success(1)
        }
        Ok(Err(error)) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                signal_id = signal_id.as_str(),
                persist_success = false,
                error = %error,
                "{} signal persistence failed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::failed()
        }
        Err(error) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                signal_id = signal_id.as_str(),
                persist_success = false,
                error = %error,
                "{} signal persistence task failed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::failed()
        }
    }
}

pub async fn persist_contract_whale_signals_nonblocking(
    store: Option<SqliteStore>,
    signals: Vec<ContractWhaleSignal>,
) -> ContractWhalePersistenceOutcome {
    if signals.is_empty() {
        return ContractWhalePersistenceOutcome::success(0);
    }
    let signal_count = signals.len();
    let symbols = signals
        .iter()
        .map(|signal| signal.symbol.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join(",");
    tracing::info!(
        target: LOG_TARGET,
        event = log_events::SIGNAL_GENERATED,
        signal_count,
        symbols = symbols.as_str(),
        persist_attempt = true,
        "{} signal batch persistence attempt",
        LOG_PREFIX
    );
    let Some(store) = store else {
        tracing::warn!(
            target: LOG_TARGET,
            event = log_events::SIGNAL_GENERATED,
            signal_count,
            symbols = symbols.as_str(),
            persist_attempt = false,
            persist_skip_reason = "sqlite_store_unavailable",
            "{} signal batch persistence skipped: sqlite store unavailable",
            LOG_PREFIX
        );
        return ContractWhalePersistenceOutcome::skipped();
    };

    match tokio::task::spawn_blocking(move || store.upsert_contract_whale_signals(&signals)).await {
        Ok(Ok(written)) => {
            tracing::info!(
                target: LOG_TARGET,
                event = log_events::SIGNAL_GENERATED,
                signal_count,
                symbols = symbols.as_str(),
                persist_success = true,
                written,
                "{} signal batch persistence success",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::success(written)
        }
        Ok(Err(error)) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                signal_count,
                symbols = symbols.as_str(),
                persist_success = false,
                error = %error,
                "{} signal batch persistence failed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::failed()
        }
        Err(error) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                signal_count,
                symbols = symbols.as_str(),
                persist_success = false,
                error = %error,
                "{} signal batch persistence task failed",
                LOG_PREFIX
            );
            ContractWhalePersistenceOutcome::failed()
        }
    }
}

pub fn spawn_contract_whale_retention_task(
    store: Option<SqliteStore>,
    retention: ContractWhaleRetentionConfig,
    storage_health: StorageHealthTracker,
) {
    const INITIAL_RETENTION_DELAY_SECS: u64 = 30;
    let Some(store) = store else {
        return;
    };
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        return;
    };
    handle.spawn(async move {
        tracing::info!(
            target: LOG_TARGET,
            event = log_events::RETENTION_PRUNED,
            flow_1s_days = retention.flow_1s_days,
            oi_raw_days = retention.oi_raw_days,
            funding_raw_days = retention.funding_raw_days,
            liquidation_days = retention.liquidation_days,
            reference_price_days = retention.reference_price_days,
            aggregate_context_days = retention.aggregate_context_days,
            signals_days = retention.signals_days,
            impact_b_days = retention.impact_b_days,
            initial_delay_seconds = INITIAL_RETENTION_DELAY_SECS,
            "{} retention task scheduled",
            LOG_PREFIX
        );
        tokio::time::sleep(std::time::Duration::from_secs(INITIAL_RETENTION_DELAY_SECS)).await;
        prune_contract_whale_retention_nonblocking(
            store.clone(),
            retention.clone(),
            now_ms(),
            storage_health.clone(),
        )
        .await;
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(60 * 60));
        interval.tick().await;
        loop {
            interval.tick().await;
            prune_contract_whale_retention_nonblocking(
                store.clone(),
                retention.clone(),
                now_ms(),
                storage_health.clone(),
            )
            .await;
        }
    });
}

pub async fn prune_contract_whale_retention_nonblocking(
    store: SqliteStore,
    retention: ContractWhaleRetentionConfig,
    now_ms: i64,
    storage_health: StorageHealthTracker,
) -> Option<ContractWhaleRetentionPruneResult> {
    let flow_cutoff = retention_cutoff_ms(now_ms, retention.flow_1s_days);
    let oi_raw_cutoff = retention_cutoff_ms(now_ms, retention.oi_raw_days);
    let funding_raw_cutoff = retention_cutoff_ms(now_ms, retention.funding_raw_days);
    let liquidation_cutoff = retention_cutoff_ms(now_ms, retention.liquidation_days);
    let reference_price_cutoff = retention_cutoff_ms(now_ms, retention.reference_price_days);
    let aggregate_context_cutoff = retention_cutoff_ms(now_ms, retention.aggregate_context_days);
    let signal_cutoff = retention_cutoff_ms(now_ms, retention.signals_days);
    let impact_b_cutoff = retention_cutoff_ms(now_ms, retention.impact_b_days);
    let started_at = std::time::Instant::now();
    match tokio::task::spawn_blocking(move || {
        store.prune_contract_whale_retention(
            flow_cutoff,
            oi_raw_cutoff,
            funding_raw_cutoff,
            liquidation_cutoff,
            reference_price_cutoff,
            aggregate_context_cutoff,
            signal_cutoff,
            impact_b_cutoff,
        )
    })
    .await
    {
        Ok(Ok(result)) => {
            for table_result in &result.table_results {
                match table_result.status {
                    RetentionTableStatus::Ok => tracing::info!(
                        target: LOG_TARGET,
                        table = table_result.table.as_str(),
                        time_column = table_result.time_column.as_str(),
                        status = table_result.status.as_str(),
                        deleted = table_result.deleted_rows,
                        duration_ms = table_result.duration_ms,
                        "{} retention table result",
                        LOG_PREFIX
                    ),
                    RetentionTableStatus::Skipped => tracing::warn!(
                        target: LOG_TARGET,
                        table = table_result.table.as_str(),
                        time_column = table_result.time_column.as_str(),
                        status = table_result.status.as_str(),
                        reason = table_result.reason.as_deref().unwrap_or("unknown"),
                        duration_ms = table_result.duration_ms,
                        "{} retention table skipped",
                        LOG_PREFIX
                    ),
                    RetentionTableStatus::Error => tracing::warn!(
                        target: LOG_TARGET,
                        table = table_result.table.as_str(),
                        time_column = table_result.time_column.as_str(),
                        status = table_result.status.as_str(),
                        error_kind = table_result.error_kind.as_deref().unwrap_or("unknown"),
                        error = table_result.error.as_deref().unwrap_or("unknown"),
                        duration_ms = table_result.duration_ms,
                        "{} retention table failed",
                        LOG_PREFIX
                    ),
                }
            }
            let total_deleted_rows = result.flow_1s_deleted
                + result.liquidation_deleted
                + result.oi_deleted
                + result.funding_deleted
                + result.reference_price_deleted
                + result.oi_1m_deleted
                + result.funding_1m_deleted
                + result.percentile_deleted
                + result.signal_deleted
                + result.impact_grade_deleted
                + result.v4_outcome_deleted
                + result.v4_forecast_deleted
                + result.ordinary_archive_deleted;
            tracing::info!(
                target: LOG_TARGET,
                event = log_events::RETENTION_PRUNED,
                flow_cutoff_ts = result.flow_cutoff_ts,
                oi_raw_cutoff_ts = result.oi_raw_cutoff_ts,
                funding_raw_cutoff_ts = result.funding_raw_cutoff_ts,
                liquidation_cutoff_ts = result.liquidation_cutoff_ts,
                reference_price_cutoff_ts = result.reference_price_cutoff_ts,
                aggregate_context_cutoff_ts = result.aggregate_context_cutoff_ts,
                signal_cutoff_ts = result.signal_cutoff_ts,
                flow_1s_deleted = result.flow_1s_deleted,
                liquidation_deleted = result.liquidation_deleted,
                oi_deleted = result.oi_deleted,
                funding_deleted = result.funding_deleted,
                reference_price_deleted = result.reference_price_deleted,
                oi_1m_deleted = result.oi_1m_deleted,
                funding_1m_deleted = result.funding_1m_deleted,
                percentile_deleted = result.percentile_deleted,
                signal_deleted = result.signal_deleted,
                impact_grade_deleted = result.impact_grade_deleted,
                v4_outcome_deleted = result.v4_outcome_deleted,
                v4_forecast_deleted = result.v4_forecast_deleted,
                ordinary_archive_deleted = result.ordinary_archive_deleted,
                ordinary_signals_archived = result.ordinary_signals_archived,
                permanent_signals_archived = result.permanent_signals_archived,
                total_deleted_rows = total_deleted_rows,
                failed_tables = result
                    .table_results
                    .iter()
                    .filter(|entry| entry.status == RetentionTableStatus::Error)
                    .count(),
                skipped_tables = result
                    .table_results
                    .iter()
                    .filter(|entry| entry.status == RetentionTableStatus::Skipped)
                    .count(),
                protected_impact_a_s_count = result.protected_impact_a_s_count,
                duration_ms = started_at.elapsed().as_millis() as u64,
                "{} retention pruned",
                LOG_PREFIX
            );
            storage_health.record_contract_whale_retention(
                RetentionRunHealth {
                    ok: result
                        .table_results
                        .iter()
                        .all(|entry| entry.status != RetentionTableStatus::Error),
                    total_deleted_rows,
                    failed_tables: result
                        .table_results
                        .iter()
                        .filter(|entry| entry.status == RetentionTableStatus::Error)
                        .map(|entry| entry.table.clone())
                        .collect(),
                    skipped_tables: result
                        .table_results
                        .iter()
                        .filter(|entry| entry.status == RetentionTableStatus::Skipped)
                        .map(|entry| entry.table.clone())
                        .collect(),
                    error: None,
                    duration_ms: Some(started_at.elapsed().as_millis() as u64),
                    finished_at_ms: Some(now_ms),
                },
                result.wal_checkpoint.clone(),
            );
            storage_health.refresh_now();
            Some(result)
        }
        Ok(Err(error)) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                error = %error,
                "{} retention prune failed",
                LOG_PREFIX
            );
            storage_health.record_contract_whale_retention(
                RetentionRunHealth {
                    ok: false,
                    total_deleted_rows: 0,
                    failed_tables: Vec::new(),
                    skipped_tables: Vec::new(),
                    error: Some(error.to_string()),
                    duration_ms: Some(started_at.elapsed().as_millis() as u64),
                    finished_at_ms: Some(now_ms),
                },
                None,
            );
            storage_health.refresh_now();
            None
        }
        Err(error) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                error = %error,
                "{} retention prune task failed",
                LOG_PREFIX
            );
            storage_health.record_contract_whale_retention(
                RetentionRunHealth {
                    ok: false,
                    total_deleted_rows: 0,
                    failed_tables: Vec::new(),
                    skipped_tables: Vec::new(),
                    error: Some(error.to_string()),
                    duration_ms: Some(started_at.elapsed().as_millis() as u64),
                    finished_at_ms: Some(now_ms),
                },
                None,
            );
            storage_health.refresh_now();
            None
        }
    }
}

fn retention_cutoff_ms(now_ms: i64, retention_days: i64) -> i64 {
    let safe_days = retention_days.max(1);
    now_ms.saturating_sub(safe_days.saturating_mul(24 * 60 * 60 * 1000))
}

#[cfg(test)]
mod impact_materialization_tests {
    use super::*;
    use crate::contract_whale_monitor::impact_grade::{ContractEventImpactGrade, ImpactGradeState};
    use crate::contract_whale_monitor::types::{
        ContractLiquidationBucket, ContractWhaleMarketType, ContractWhaleSourceRole,
    };

    struct Fixture(SqliteStore);

    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "cwm-causal-baseline-{}.sqlite",
                uuid::Uuid::new_v4()
            ));
            let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
            store.migrate().unwrap();
            Self(store)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.0.path());
        }
    }

    fn signal_at(id: &str, ts: i64) -> ContractWhaleSignal {
        serde_json::from_value(serde_json::json!({
            "id": id, "ts": ts, "symbol": "BTC", "windowSec": 60,
            "signalType": "aggressive_buy", "direction": "buy", "severity": "high",
            "score": 90, "totalVolumeBtc": 3000.0, "netVolumeBtc": 2000.0,
            "totalNotionalUsd": 300000000.0, "dominance": 0.8,
            "priceMovePct": 0.7, "mainExchange": "binance", "exchanges": [],
            "dynamicMultiple": null, "dataQuality": 90, "thresholdProfile": "binance_only",
            "discordEligible": false, "discordSent": false, "discordReason": "test",
            "finalResult": "test", "readOnly": true, "analysisOnly": true,
            "executionEnabled": false,
            "eventLifecycle": {"eventId": id, "startTime": ts, "lastUpdateTime": ts}
        }))
        .unwrap()
    }

    fn baseline_key() -> ImpactBaselineKey {
        ImpactBaselineKey {
            symbol: "BTC".into(),
            window_sec: 60,
            threshold_profile: format!("binance_only:{IMPACT_BASELINE_POPULATION_VERSION}"),
        }
    }

    fn seed_windows(store: &SqliteStore, end: i64, count: usize) {
        seed_sized_windows(store, end, count, 60);
    }

    fn seed_sized_windows(store: &SqliteStore, end: i64, count: usize, window_sec: u64) {
        let buckets = (0..count)
            .map(|i| {
                let volume = 10.0 + (i % 100) as f64;
                ContractFlowBucket {
                    ts_bucket: end - (count - i) as i64 * window_sec as i64 * 1_000,
                    exchange: "binance".into(),
                    symbol: "BTC".into(),
                    market_type: ContractWhaleMarketType::Perp,
                    source_role: ContractWhaleSourceRole::Primary,
                    product_id: None,
                    buy_volume_btc: volume,
                    sell_volume_btc: 0.0,
                    buy_notional_usd: volume * 100_000.0,
                    sell_notional_usd: 0.0,
                    trade_count: 10,
                    max_single_trade_btc: volume,
                    vwap: Some(100_000.0),
                }
            })
            .collect::<Vec<_>>();
        store.upsert_contract_flow_buckets(&buckets).unwrap();
    }

    #[test]
    fn rating_policy_long_windows_have_reachable_requirements() {
        for (window, required) in [(300, 2016), (900, 672), (3600, 168)] {
            let fixture = Fixture::new();
            let mut signal = signal_at("long-window", 30 * DAY_MS);
            signal.window_sec = window;
            seed_sized_windows(&fixture.0, signal.ts - 3_600_000, required, window);
            materialize_contract_whale_impact_grades(
                &fixture.0, &[signal.clone()], signal.ts, ImpactMaterializationMode::Realtime,
            ).unwrap();
            let (actual, minimum, ready): (usize, usize, bool) = fixture.0.with_connection(|conn| {
                Ok(conn.query_row(
                    "SELECT sample_count, required_samples, ready FROM contract_event_impact_baseline_progress WHERE window_sec = ?1",
                    [window as i64], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )?)
            }).unwrap();
            assert_eq!(actual, required, "actual observations for {window}s");
            assert_eq!(minimum, required, "reachable requirement for {window}s");
            assert!(ready, "seven-day population can build the {window}s baseline");
        }
    }

    #[test]
    fn rating_policy_warming_up_preserves_observed_sample_count() {
        let fixture = Fixture::new();
        let mut signal = signal_at("warming", 30 * DAY_MS);
        signal.window_sec = 900;
        seed_sized_windows(&fixture.0, signal.ts - 3_600_000, 600, 900);
        let values = materialize_contract_whale_impact_grades(
            &fixture.0, &[signal.clone()], signal.ts, ImpactMaterializationMode::Realtime,
        ).unwrap();
        assert_eq!(values[0].evidence.baseline_sample_count, 600,
            "observed samples must not disappear when the baseline is not ready");
    }

    #[test]
    fn rating_identity_separates_windows_sharing_one_process() {
        let fixture = Fixture::new();
        let mut short = signal_at("raw-short", 30 * DAY_MS);
        short.event_lifecycle.event_id = "shared-process".into();
        let mut long = signal_at("raw-long", short.ts);
        long.event_lifecycle.event_id = "shared-process".into();
        long.window_sec = 300;
        let values = materialize_contract_whale_impact_grades(
            &fixture.0, &[short.clone(), long.clone()], short.ts, ImpactMaterializationMode::Realtime,
        ).unwrap();
        let episodes = values.iter().map(|value| &value.episode_id)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(episodes.len(), 4, "two diagnostic and two source-owned behavior assessments must stay separate");
        let configured=contract_whale_runtime_config().impact_grade_v3.grade_version;
        assert_eq!(values.iter().filter(|v|v.grade_version==configured).count(),2);
        assert_eq!(values.iter().filter(|v|v.evidence.behavior_rating.is_some()).count(),2);
        let repo = ContractEventGradeRepo::new(fixture.0.clone());
        for signal in [&short, &long] {
            let value = repo.get_assessment_for_signal(signal,
                &contract_whale_runtime_config().impact_grade_v3.grade_version).unwrap().unwrap();
            assert_eq!(value.evidence.baseline_context.unwrap().window_sec, signal.window_sec);
        }
        materialize_contract_whale_impact_grades(
            &fixture.0, &[long.clone(), short.clone()], short.ts+1, ImpactMaterializationMode::Maintenance,
        ).unwrap();
        let count: usize = fixture.0.with_connection(|conn| Ok(conn.query_row(
            "SELECT COUNT(*) FROM contract_event_impact_grades", [], |row| row.get(0),
        )?)).unwrap();
        assert_eq!(count, 4, "reversed replay does not create or replace another scope");
    }

    #[test]
    fn rating_identity_preserves_a_real_legacy_delivery_receipt() {
        let fixture = Fixture::new();
        let signal = signal_at("already-sent-source", 30 * DAY_MS);
        let mut previous = seed_confirmed(&fixture.0, &signal, signal.ts-1000);
        previous.grade_version = "cwm_impact_v3_4".into();
        previous.event_id = "legacy-episode".into();
        previous.episode_id = previous.event_id.clone();
        let repo = ContractEventGradeRepo::new(fixture.0.clone());
        repo.upsert_assessment_with_aliases(&previous, &[(&signal.id, None, Some(&signal.id))], signal.ts-1000).unwrap();
        assert!(repo.mark_episode_alert_sent(&previous.episode_id, &previous.grade_version, signal.ts-500).unwrap());
        let values = materialize_contract_whale_impact_grades(
            &fixture.0, &[signal.clone()], signal.ts, ImpactMaterializationMode::Maintenance,
        ).unwrap();
        assert!(repo.episode_alert_already_sent(&values[0].episode_id, &values[0].grade_version).unwrap());
        let updated: i64 = fixture.0.with_connection(|conn| Ok(conn.query_row(
            "SELECT updated_at_ms FROM contract_event_impact_grades WHERE event_id=?1 AND grade_version=?2",
            [&values[0].episode_id, &values[0].grade_version], |row| row.get(0),
        )?)).unwrap();
        assert!(updated >= signal.ts, "inheriting an old receipt must not regress write time");
    }

    fn seed_confirmed(
        store: &SqliteStore,
        signal: &ContractWhaleSignal,
        assessed_at: i64,
    ) -> ContractEventImpactAssessment {
        let config = contract_whale_runtime_config();
        let mut episode =
            aggregate_shock_episodes(vec![impact_fragment_from_signal(signal)], 120).remove(0);
        episode.episode_id = scoped_impact_episode_id(
            &episode.episode_id, &signal.symbol, signal.window_sec, &signal.threshold_profile,
        );
        episode.baseline_context = Some(ImpactBaselineContext {
            window_sec: signal.window_sec, threshold_profile: signal.threshold_profile.clone(),
            required_samples: config.impact_grade_v3.baseline_min_samples_for_window(signal.window_sec),
            lookback_from_ms: 0, lookback_to_ms: signal.ts-1,
            policy_version: IMPACT_BASELINE_POLICY_VERSION.into(),
        });
        episode.robust_percentile = Some(99.7);
        episode.robust_z = Some(5.0);
        episode.baseline_sample_count = 20_000;
        episode.confirmed_sources = vec!["binance".into(), "bitfinex".into(), "okx".into()];
        let assessment = assess_contract_impact_episode_for_event(
            &episode,
            &episode.episode_id,
            &config,
            assessed_at,
        );
        assert_eq!(assessment.state, ImpactGradeState::Confirmed);
        assert_eq!(assessment.grade, ContractEventImpactGrade::A);
        ContractEventGradeRepo::new(store.clone())
            .upsert_assessment_with_aliases(
                &assessment,
                &[(signal.id.as_str(), None, Some(signal.id.as_str()))],
                assessed_at,
            )
            .unwrap();
        assessment
    }

    #[test]
    fn causal_batch_baseline_is_owned_by_each_episode_not_the_oldest_fragment() {
        let fixture = Fixture::new();
        let recent = signal_at("recent", 30 * DAY_MS);
        let old = signal_at("old", DAY_MS);
        seed_windows(&fixture.0, recent.ts - 600_000, 10_000);
        let result = materialize_contract_whale_impact_grades(
            &fixture.0,
            &[recent.clone(), old.clone()],
            recent.ts,
            ImpactMaterializationMode::Realtime,
        )
        .unwrap();
        assert_eq!(
            result
                .iter()
                .find(|a| a.event_id == old.id)
                .unwrap()
                .evidence
                .baseline_sample_count,
            0,
            "later raw windows must not leak into old events"
        );
        let recent_assessment = result.iter().find(|a| a.event_id == recent.id).unwrap();
        assert_eq!(
            recent_assessment.evidence.baseline_sample_count, 10_000,
            "an old unrelated episode must not erase the recent episode's causal baseline"
        );
        // Future observations cannot change a delayed/replayed event's baseline.
        seed_windows(&fixture.0, recent.ts + DAY_MS, 1000);
        let replay = materialize_contract_whale_impact_grades(
            &fixture.0,
            &[old, recent.clone()],
            recent.ts + DAY_MS,
            ImpactMaterializationMode::Realtime,
        )
        .unwrap();
        let replay = replay.iter().find(|a| a.event_id == recent.id).unwrap();
        assert_eq!(replay.evidence.baseline_sample_count, 10_000);
        assert_eq!(
            replay.evidence.robust_z,
            recent_assessment.evidence.robust_z
        );
    }

    #[test]
    fn historical_baseline_and_progress_writes_cannot_regress_newer_observation_time() {
        let fixture = Fixture::new();
        let key = baseline_key();
        let baseline =
            build_robust_impact_baseline(key.clone(), (1..=10_000).map(f64::from), 10_000).unwrap();
        persist_impact_baseline(&fixture.0, &baseline, 100, 1000, 2000).unwrap();
        persist_impact_baseline_progress(&fixture.0, &key, 10_000, 10_000, 1000, 2000, true, 100)
            .unwrap();
        persist_impact_baseline(&fixture.0, &baseline, 200, 0, 1000).unwrap();
        persist_impact_baseline_progress(&fixture.0, &key, 0, 10_000, 0, 1000, false, 200).unwrap();
        // Equal observation cutoffs still reject an older in-flight computation.
        persist_impact_baseline(&fixture.0, &baseline, 50, 1000, 2000).unwrap();
        persist_impact_baseline_progress(&fixture.0, &key, 0, 10_000, 1000, 2000, false, 50)
            .unwrap();
        fixture.0.with_connection(|conn| {
            let baseline: (i64, i64) = conn.query_row(
                "SELECT lookback_to_ms, computed_at_ms FROM contract_event_impact_baselines", [],
                |r| Ok((r.get(0)?, r.get(1)?)))?;
            let progress: (i64, i64, i64, i64) = conn.query_row(
                "SELECT lookback_to_ms, updated_at_ms, sample_count, ready FROM contract_event_impact_baseline_progress", [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
            assert_eq!(baseline, (2000, 100));
            assert_eq!(progress, (2000, 100, 10_000, 1));
            Ok(())
        }).unwrap();
    }

    #[test]
    fn reused_ready_baseline_repairs_stale_historical_progress() {
        let fixture = Fixture::new();
        let signal = signal_at("reuse", 30 * DAY_MS + 60_000);
        let to = 30 * DAY_MS;
        let from = to - 14 * DAY_MS;
        let key = baseline_key();
        let baseline =
            build_robust_impact_baseline(key.clone(), (1..=10_000).map(f64::from), 10_000).unwrap();
        persist_impact_baseline(&fixture.0, &baseline, signal.ts, from, to).unwrap();
        persist_impact_baseline_progress(&fixture.0, &key, 0, 10_000, 0, DAY_MS, false, signal.ts)
            .unwrap();
        materialize_contract_whale_impact_grades(
            &fixture.0,
            &[signal.clone()],
            signal.ts,
            ImpactMaterializationMode::Realtime,
        )
        .unwrap();
        fixture.0.with_connection(|conn| {
            let progress: (i64, i64, i64) = conn.query_row(
                "SELECT sample_count, ready, lookback_to_ms FROM contract_event_impact_baseline_progress", [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            assert_eq!(progress, (10_000, 1, to));
            Ok(())
        }).unwrap();
    }

    #[tokio::test]
    async fn r32_maintenance_batch_bounds_schema_opens_and_preserves_confirmed_receipts() {
        let fixture = Fixture::new();
        let mut originals = Vec::new();
        for index in 0..8 {
            let signal = signal_at(
                &format!("session-expired-{index}"),
                DAY_MS + index * 120_000,
            );
            fixture.0.upsert_contract_whale_signal(&signal).unwrap();
            let original = seed_confirmed(&fixture.0, &signal, signal.ts + 1000);
            ContractEventGradeRepo::new(fixture.0.clone())
                .mark_alert_sent(
                    &original.event_id,
                    &original.grade_version,
                    signal.ts + 2000,
                )
                .unwrap();
            // Compare the actual persisted record before/after maintenance,
            // rather than an in-memory float before JSON's existing roundtrip.
            originals.push(
                ContractEventGradeRepo::new(fixture.0.clone())
                    .get_assessment(&original.event_id, &original.grade_version)
                    .unwrap()
                    .unwrap(),
            );
        }
        let before = fixture.0.read_connection_open_count();
        let all_before = fixture.0.connection_open_count();
        let counts = backfill_contract_whale_impact_grades_nonblocking(
            Some(fixture.0.clone()),
            0,
            30 * DAY_MS,
            30 * DAY_MS,
        )
        .await
        .unwrap();
        let opens = fixture.0.read_connection_open_count() - before;
        let all_opens = fixture.0.connection_open_count() - all_before;
        assert_eq!(counts.0, 8);
        assert!(counts.1 >= 8);
        assert!(
            opens <= 2,
            "one maintenance batch initialized {opens} ordinary read schemas"
        );
        assert_eq!(all_opens, 2, "one maintenance job initialized {all_opens} total read/write connections");
        eprintln!("R32 actual backfill: events={} read_connections={opens} total_connections={all_opens}",counts.0);
        let repo = ContractEventGradeRepo::new(fixture.0.clone());
        for original in originals {
            let retained = repo
                .get_assessment(&original.event_id, &original.grade_version)
                .unwrap()
                .unwrap();
            assert_eq!(
                serde_json::to_value(retained).unwrap(),
                serde_json::to_value(&original).unwrap()
            );
            assert!(repo
                .alert_already_sent(&original.event_id, &original.grade_version)
                .unwrap());
        }
    }

    #[tokio::test]
    async fn r32_maintenance_reuse_matches_legacy_grades_aliases_baselines_and_cutoffs() {
        let legacy = Fixture::new();
        let candidate = Fixture::new();
        let now = 30 * DAY_MS;
        for store in [&legacy.0, &candidate.0] {
            seed_windows(store, now - 600_000, 10_020);
            for (index, symbol) in [(0, "BTC"), (1, "BTC"), (2, "ETH")] {
                let mut signal = signal_at(&format!("same-input-{index}"), now - index * 180_000);
                signal.symbol = symbol.into();
                signal.discord_sent = index == 0;
                signal.discord_sent_at = (index == 0).then_some(signal.ts + 10);
                store.upsert_contract_whale_signal(&signal).unwrap();
            }
        }
        let query = ContractWhaleSignalQuery {
            from_ts: Some(0),
            to_ts: Some(now),
            ..ContractWhaleSignalQuery::default()
        };
        let signals = query_all_contract_whale_signals(&legacy.0, query).unwrap();
        let legacy_before=legacy.0.connection_open_count();
        let legacy_reads_before=legacy.0.read_connection_open_count();
        let expected = materialize_contract_whale_impact_grades(
            &legacy.0,
            &signals,
            now,
            ImpactMaterializationMode::Maintenance,
        )
        .unwrap();
        let legacy_writes=legacy.0.connection_open_count()-legacy_before
            -(legacy.0.read_connection_open_count()-legacy_reads_before);
        let candidate_before=candidate.0.connection_open_count();
        let candidate_reads_before=candidate.0.read_connection_open_count();
        let counts = backfill_contract_whale_impact_grades_nonblocking(
            Some(candidate.0.clone()),
            0,
            now,
            now,
        )
        .await
        .unwrap();
        assert_eq!(counts, (signals.len(), expected.len()));
        let candidate_writes=candidate.0.connection_open_count()-candidate_before
            -(candidate.0.read_connection_open_count()-candidate_reads_before);
        assert!(legacy_writes>1,"same-input baseline did not exercise repeated writes");
        assert_eq!(candidate_writes,1);
        eprintln!("R32 same-input write connections: legacy={legacy_writes} candidate={candidate_writes}");
        let compare_rows=|| {
        for table in [
            "contract_event_impact_grades",
            "contract_event_impact_aliases",
            "contract_event_impact_baselines",
            "contract_event_impact_baseline_progress",
        ] {
            let dump = |store: &SqliteStore| {
                store
                    .with_connection(|c| {
                        let mut statement =
                            c.prepare(&format!("SELECT * FROM {table} ORDER BY 1,2,3"))?;
                        let columns = statement.column_count();
                        let rows = statement.query_map([], |row| {
                            (0..columns)
                                .map(|index| row.get::<_, rusqlite::types::Value>(index))
                                .collect::<rusqlite::Result<Vec<_>>>()
                        })?;
                        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
                    })
                    .unwrap()
            };
            let expected = dump(&legacy.0);
            assert!(
                !expected.is_empty(),
                "same-input fixture did not exercise {table}"
            );
            assert_eq!(expected, dump(&candidate.0), "maintenance changed {table}");
        }
        };
        compare_rows();
        // Compare each pass against the same pass of the original path. A
        // second maintenance run has its own original updated_at behavior.
        let repeated=materialize_contract_whale_impact_grades(&legacy.0,&signals,now,ImpactMaterializationMode::Maintenance).unwrap();
        assert_eq!(repeated.len(),expected.len());
        let next_before=candidate.0.connection_open_count();
        let next_reads_before=candidate.0.read_connection_open_count();
        assert_eq!(backfill_contract_whale_impact_grades_nonblocking(Some(candidate.0.clone()),0,now,now).await.unwrap(),counts);
        assert_eq!(candidate.0.connection_open_count()-next_before
            -(candidate.0.read_connection_open_count()-next_reads_before),1,"next job reused prior job's write connection");
        compare_rows();
    }

    #[test]
    fn r32_lease_observes_interleaved_realtime_grade_and_preserves_newer_alias_and_receipt() {
        let fixture=Fixture::new();
        let signal=signal_at("r32-realtime-race",30*DAY_MS);
        let initial=seed_confirmed(&fixture.0,&signal,signal.ts);
        let job=fixture.0.for_maintenance_grade_batch();
        let aliases=[(signal.id.as_str(),None,Some(signal.id.as_str()))];
        let mut stale=initial.clone();stale.assessed_at_ms+=10;
        assert!(persist_maintenance_impact_assessment(&job,&stale,&aliases,false,signal.ts+10).unwrap());
        // Actual realtime repository transaction and receipt update occur
        // between two maintenance transactions using the same cached writer.
        let newer=seed_confirmed(&fixture.0,&signal,signal.ts+1000);
        let repo=ContractEventGradeRepo::new(fixture.0.clone());
        repo.mark_alert_sent(&newer.event_id,&newer.grade_version,signal.ts+2000).unwrap();
        assert!(!persist_maintenance_impact_assessment(&job,&stale,
            &[("r32-stale-new-alias",None,Some(signal.id.as_str()))],false,signal.ts+3000).unwrap());
        assert!(repo.get_assessment_for_aliases(&["r32-stale-new-alias"],&newer.grade_version).unwrap().is_none());
        let retained=repo.get_assessment(&newer.event_id,&newer.grade_version).unwrap().unwrap();
        assert_eq!(serde_json::to_value(retained).unwrap(),serde_json::to_value(newer.clone()).unwrap());
        assert!(repo.alert_already_sent(&newer.event_id,&newer.grade_version).unwrap());
        fixture.0.with_connection(|c| {
            let value:(i64,i64)=c.query_row("SELECT assessed_at_ms,discord_sent_at_ms FROM contract_event_impact_grades WHERE event_id=?1 AND grade_version=?2",
                rusqlite::params![newer.event_id,newer.grade_version],|r|Ok((r.get(0)?,r.get(1)?)))?;
            assert_eq!(value,(signal.ts+1000,signal.ts+2000));Ok(())
        }).unwrap();
        drop(job);
    }

    #[tokio::test]
    async fn maintenance_preserves_confirmed_current_version_when_raw_history_expired() {
        let fixture = Fixture::new();
        let signal = signal_at("expired", DAY_MS);
        fixture.0.upsert_contract_whale_signal(&signal).unwrap();
        let original = seed_confirmed(&fixture.0, &signal, signal.ts + 1000);
        let repo = ContractEventGradeRepo::new(fixture.0.clone());
        repo.mark_alert_sent(
            &original.event_id,
            &original.grade_version,
            signal.ts + 2000,
        )
        .unwrap();
        backfill_contract_whale_impact_grades_nonblocking(
            Some(fixture.0.clone()),
            0,
            30 * DAY_MS,
            30 * DAY_MS,
        )
        .await
        .unwrap();
        let retained = repo
            .get_assessment(&original.event_id, &original.grade_version)
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::to_value(&retained).unwrap(),
            serde_json::to_value(&original).unwrap()
        );
        assert!(repo
            .alert_already_sent(&original.event_id, &original.grade_version)
            .unwrap());
    }

    #[test]
    fn realtime_still_downgrades_when_evidence_is_unavailable() {
        let fixture = Fixture::new();
        let signal = signal_at("realtime", DAY_MS);
        let original = seed_confirmed(&fixture.0, &signal, signal.ts + 1000);
        materialize_contract_whale_impact_grades(
            &fixture.0,
            &[signal],
            30 * DAY_MS,
            ImpactMaterializationMode::Realtime,
        )
        .unwrap();
        let retained = ContractEventGradeRepo::new(fixture.0.clone())
            .get_assessment(&original.event_id, &original.grade_version)
            .unwrap()
            .unwrap();
        assert_eq!(
            retained.status,
            AssessmentStatus::HistoricalBaselineUnavailable
        );
        assert_ne!(retained.state, ImpactGradeState::Confirmed);
    }

    #[test]
    fn review_recent_event_does_not_keep_confirmation_on_unrelated_baseline_loss() {
        for equal_baseline in [true, false] {
            let fixture = Fixture::new();
            let now = 30 * DAY_MS;
            let signal = signal_at("recent-baseline-loss", now - 60_000);
            // The event's raw range is retained; only its baseline lookback starts
            // before retention. That is not proof the event evidence expired.
            let (_, cutoff) = impact_baseline_time_range(14, 60, signal.ts);
            if equal_baseline {
                seed_windows(&fixture.0, cutoff, 10_000);
                fixture
                    .0
                    .with_transaction(|tx| {
                        tx.execute("UPDATE contract_flow_1s SET buy_volume_btc = 10", [])?;
                        Ok(())
                    })
                    .unwrap();
            }
            fixture.0.with_transaction(|tx| {
            for second in 1..=60 {
                tx.execute(
                    "INSERT INTO contract_flow_1s
                     (ts_bucket, exchange, symbol, market_type, source_role,
                      buy_volume_btc, sell_volume_btc, buy_notional_usd, sell_notional_usd, trade_count)
                     VALUES (?1, 'binance', 'BTC', 'perp', 'primary', 10, 0, 1000000, 0, 10)",
                    [signal.ts - second * 1000],
                )?;
            }
            Ok(())
        }).unwrap();
            let original = seed_confirmed(&fixture.0, &signal, signal.ts + 1000);
            materialize_contract_whale_impact_grades(
                &fixture.0,
                &[signal],
                now,
                ImpactMaterializationMode::Maintenance,
            )
            .unwrap();
            let actual = ContractEventGradeRepo::new(fixture.0.clone())
                .get_assessment(&original.event_id, &original.grade_version)
                .unwrap()
                .unwrap();
            assert_eq!(actual.status, if equal_baseline {
                AssessmentStatus::EvidenceMissing
            } else {
                AssessmentStatus::BaselineWarmingUp
            });
            if equal_baseline {
                assert!(actual.reason_codes.iter().any(|reason| reason == "baseline_distribution_degenerate"));
                assert!(actual.evidence.baseline_sample_count >= 10_000);
            }
            assert_ne!(actual.state, ImpactGradeState::Confirmed);
            assert_eq!(actual.assessed_at_ms, now);
        }
    }

    #[test]
    fn review_preserved_assessment_repairs_missing_aliases_without_repointing_existing() {
        let fixture = Fixture::new();
        let signal = signal_at("missing-alias", DAY_MS);
        let original = seed_confirmed(&fixture.0, &signal, signal.ts + 1000);
        let repo = ContractEventGradeRepo::new(fixture.0.clone());
        repo.mark_alert_sent(
            &original.event_id,
            &original.grade_version,
            signal.ts + 2000,
        )
        .unwrap();
        fixture
            .0
            .with_transaction(|tx| {
                tx.execute("DELETE FROM contract_event_impact_aliases", [])?;
                tx.execute(
                    "INSERT INTO contract_event_impact_aliases
                 (alias_id, grade_version, episode_id, updated_at_ms)
                 VALUES ('moved-source', ?1, 'newer-episode', ?2)",
                    rusqlite::params![original.grade_version, 20 * DAY_MS],
                )?;
                Ok(())
            })
            .unwrap();
        let mut stale = original.clone();
        stale.assessed_at_ms = 30 * DAY_MS;
        assert!(!persist_maintenance_impact_assessment(
            &fixture.0,
            &stale,
            &[
                (
                    signal.id.as_str(),
                    Some(&original.episode_id),
                    Some(&signal.id)
                ),
                (
                    "moved-source",
                    Some(&original.episode_id),
                    Some("moved-source")
                ),
            ],
            true,
            30 * DAY_MS,
        )
        .unwrap());
        let aliases = fixture
            .0
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                "SELECT alias_id, episode_id FROM contract_event_impact_aliases ORDER BY alias_id"
            )?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                Ok(rows)
            })
            .unwrap();
        assert_eq!(
            aliases,
            vec![
                (signal.id.clone(), original.episode_id.clone()),
                ("moved-source".into(), "newer-episode".into()),
            ]
        );
        let retained = repo
            .get_assessment(&original.event_id, &original.grade_version)
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::to_value(retained).unwrap(),
            serde_json::to_value(&original).unwrap()
        );
        assert!(repo
            .alert_already_sent(&original.event_id, &original.grade_version)
            .unwrap());
    }

    #[test]
    fn review_newer_realtime_assessment_does_not_accept_stale_alias_proposals() {
        let fixture = Fixture::new();
        let signal = signal_at("newer-grade-alias", 30 * DAY_MS);
        let original = seed_confirmed(&fixture.0, &signal, signal.ts + 1000);
        fixture
            .0
            .with_transaction(|tx| {
                tx.execute("DELETE FROM contract_event_impact_aliases", [])?;
                Ok(())
            })
            .unwrap();
        let mut stale = original.clone();
        stale.assessed_at_ms = signal.ts;
        assert!(!persist_maintenance_impact_assessment(
            &fixture.0,
            &stale,
            &[(signal.id.as_str(), None, Some(&signal.id))],
            false,
            signal.ts,
        )
        .unwrap());
        let repo = ContractEventGradeRepo::new(fixture.0.clone());
        assert!(
            repo.get_assessment_for_aliases(&[&signal.id], &original.grade_version)
                .unwrap()
                .is_none(),
            "a newer realtime write invalidates stale alias membership"
        );
        assert_eq!(
            repo.get_assessment(&original.event_id, &original.grade_version)
                .unwrap()
                .unwrap()
                .assessed_at_ms,
            original.assessed_at_ms
        );
    }

    #[test]
    fn review_baseline_raw_scan_has_no_sqlite_sort_and_retains_only_window_sums() {
        let fixture = Fixture::new();
        fixture
            .0
            .with_transaction(|tx| {
                tx.execute_batch(
                    "WITH RECURSIVE seconds(ts) AS (
                   SELECT 0 UNION ALL SELECT ts + 1000 FROM seconds WHERE ts < 11999000
                 )
                 INSERT INTO contract_flow_1s
                 (ts_bucket, exchange, symbol, market_type, source_role,
                  buy_volume_btc, sell_volume_btc, buy_notional_usd, sell_notional_usd, trade_count)
                 SELECT ts, 'binance', 'BTC', 'perp', 'primary', 2, -1, 200000, 0, 1 FROM seconds;
                 INSERT INTO contract_flow_1s
                 (ts_bucket, exchange, symbol, market_type, source_role,
                  buy_volume_btc, sell_volume_btc, buy_notional_usd, sell_notional_usd, trade_count)
                 SELECT ts_bucket, 'okx', symbol, market_type, source_role,
                        -1, 3, 0, 300000, 1 FROM contract_flow_1s WHERE exchange = 'binance';",
                )?;
                Ok(())
            })
            .unwrap();
        let start = 12_060_000;
        let mut batch = ImpactBaselineBatch::new(baseline_key(), 14, 10_000, start, start);
        let snapshot = batch.for_episode(&fixture.0, start, start).unwrap();
        assert_eq!(snapshot.sample_count, 200);
        assert!(snapshot.baseline.is_none());
        let windows = batch.windows.as_ref().unwrap();
        assert_eq!(windows.len(), 200);
        assert!(windows.iter().all(|(_, volume)| *volume == 300.0));
        assert_eq!(batch.raw_scans, 1);
        assert_eq!(
            batch.raw_fullscan_steps, 0,
            "raw population must use the symbol/time index"
        );
        assert_eq!(
            batch.raw_sort_operations, 0,
            "raw population must use index order, not a temp B-tree"
        );
    }

    #[test]
    fn review_window_folding_matches_grouped_population_and_complete_boundaries() {
        let fixture = Fixture::new();
        let start = 30 * DAY_MS + 60_000;
        let (from, to) = impact_baseline_time_range(14, 60, start);
        fixture.0.with_transaction(|tx| {
            // Insert deliberately out of order, including two venues at the
            // same second, non-perp/other-symbol rows and zero/nonfinite sums.
            for (ts, exchange, symbol, market, buy, sell) in [
                (to, "binance", "BTC", "perp", 999.0, 0.0),
                (to - 60_000, "okx", "BTC", "perp", -3.0, 7.0),
                (from - 1000, "binance", "BTC", "perp", 999.0, 0.0),
                (from, "binance", "BTC", "perp", 1.0, 2.0),
                (from + 59_000, "binance", "BTC", "perp", 4.0, -2.0),
                (to - 60_000, "binance", "BTC", "perp", 2.0, 3.0),
                (to - 59_000, "binance", "BTC", "spot", 999.0, 0.0),
                (to - 59_000, "binance", "ETH", "perp", 999.0, 0.0),
                (from + 60_000, "binance", "BTC", "perp", -1.0, -1.0),
                (from + 120_000, "binance", "BTC", "perp", f64::INFINITY, 0.0),
                (from + 121_000, "binance", "BTC", "perp", 1.0, 0.0),
            ] {
                tx.execute(
                    "INSERT INTO contract_flow_1s
                     (ts_bucket, exchange, symbol, market_type, source_role,
                      buy_volume_btc, sell_volume_btc, buy_notional_usd, sell_notional_usd, trade_count)
                     VALUES (?1, ?2, ?3, ?4, 'primary', ?5, ?6, 0, 0, 1)",
                    rusqlite::params![ts, exchange, symbol, market, buy, sell],
                )?;
            }
            Ok(())
        }).unwrap();
        let grouped = fixture
            .0
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT (ts_bucket / 60000) * 60000 AS aligned_window,
                        SUM(MAX(buy_volume_btc, 0.0) + MAX(sell_volume_btc, 0.0)) AS volume
                   FROM contract_flow_1s WHERE symbol = 'BTC' AND market_type = 'perp'
                    AND ts_bucket >= ?1 AND ts_bucket <= ?2
                  GROUP BY aligned_window HAVING volume > 0.0 ORDER BY aligned_window",
                )?;
                let rows = stmt
                    .query_map([from, to], |row| {
                        Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                Ok(rows
                    .into_iter()
                    .filter(|(_, volume)| volume.is_finite())
                    .collect::<Vec<_>>())
            })
            .unwrap();
        let mut batch = ImpactBaselineBatch::new(baseline_key(), 14, 10_000, start, start);
        let snapshot = batch.for_episode(&fixture.0, start, start).unwrap();
        assert_eq!(
            snapshot.sample_count, 2,
            "the window starting at cutoff is incomplete"
        );
        assert!(snapshot.baseline.is_none());
        assert_eq!(batch.windows.as_ref().unwrap(), &grouped);
        assert_eq!(grouped, vec![(from, 7.0), (to - 60_000, 12.0), (to, 999.0)]);
    }

    #[test]
    fn baseline_batch_scans_raw_once_and_reuses_only_the_same_causal_bucket() {
        let fixture = Fixture::new();
        let recent = 30 * DAY_MS + 60_000;
        let old = DAY_MS;
        seed_windows(&fixture.0, recent - 600_000, 10_000);
        let mut batch = ImpactBaselineBatch::new(baseline_key(), 14, 10_000, old, recent + 5000);
        assert_eq!(
            batch
                .for_episode(&fixture.0, old, recent)
                .unwrap()
                .sample_count,
            0
        );
        assert_eq!(
            batch
                .for_episode(&fixture.0, recent, recent)
                .unwrap()
                .sample_count,
            10_000
        );
        assert_eq!(
            batch
                .for_episode(&fixture.0, recent + 5000, recent)
                .unwrap()
                .sample_count,
            10_000
        );
        assert_eq!(
            batch.raw_scans, 1,
            "many event cutoffs must not repeat a 14-day raw scan"
        );
        assert_eq!(
            batch.builds, 2,
            "one distribution per causal time bucket, including empty buckets"
        );
    }

    #[test]
    fn persisted_previous_bucket_cannot_change_the_current_bucket_population() {
        let fixture = Fixture::new();
        let start = 30 * DAY_MS + 60_000;
        let cutoff = 30 * DAY_MS;
        seed_windows(&fixture.0, cutoff, 10_001);
        let key = baseline_key();
        let previous =
            build_robust_impact_baseline(key.clone(), (1..=10_000).map(f64::from), 10_000).unwrap();
        persist_impact_baseline(
            &fixture.0,
            &previous,
            start,
            cutoff - 60_000 - 14 * DAY_MS,
            cutoff - 60_000,
        )
        .unwrap();
        let mut batch = ImpactBaselineBatch::new(key, 14, 10_000, start, start);
        assert_eq!(
            batch
                .for_episode(&fixture.0, start, start)
                .unwrap()
                .sample_count,
            10_001,
            "same-bucket replay must not depend on a previously processed different cutoff"
        );
    }

    #[tokio::test]
    async fn maintenance_repairs_current_version_without_copying_an_old_version_confirmation() {
        let fixture = Fixture::new();
        let mut signal = signal_at("old-version", DAY_MS);
        // Persist a real source snapshot so loading this modern signal retains
        // its profile instead of correctly treating it as an unknown legacy row.
        signal.active_sources.eligible_contract_sources = vec!["binance".into()];
        fixture.0.upsert_contract_whale_signal(&signal).unwrap();
        let original = seed_confirmed(&fixture.0, &signal, signal.ts + 1000);
        fixture
            .0
            .with_transaction(|tx| {
                tx.execute(
                    "UPDATE contract_event_impact_grades SET grade_version = 'previous-version'",
                    [],
                )?;
                tx.execute(
                    "UPDATE contract_event_impact_aliases SET grade_version = 'previous-version'",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        backfill_contract_whale_impact_grades_nonblocking(
            Some(fixture.0.clone()),
            0,
            30 * DAY_MS,
            30 * DAY_MS,
        )
        .await
        .unwrap();
        let repo = ContractEventGradeRepo::new(fixture.0.clone());
        assert_eq!(
            repo.get_assessment(&original.event_id, "previous-version")
                .unwrap()
                .unwrap()
                .state,
            ImpactGradeState::Confirmed
        );
        assert_eq!(
            repo.get_assessment(&original.event_id, &original.grade_version)
                .unwrap()
                .unwrap()
                .status,
            AssessmentStatus::HistoricalBaselineUnavailable
        );
        let outbox: i64 = fixture
            .0
            .with_connection(|conn| {
                Ok(conn.query_row(
                    "SELECT COUNT(*) FROM contract_whale_discord_outbox",
                    [],
                    |row| row.get(0),
                )?)
            })
            .unwrap();
        assert_eq!(outbox, 0);
    }

    #[test]
    fn maintenance_allows_a_real_downgrade_with_available_current_evidence() {
        let fixture = Fixture::new();
        let signal = signal_at("fresh-correction", 30 * DAY_MS);
        seed_windows(&fixture.0, signal.ts - 600_000, 10_000);
        seed_windows(&fixture.0, signal.ts + 59_000, 1);
        let mut confirmation = fixture
            .0
            .list_contract_flow_buckets_between("BTC", signal.ts - 1000, signal.ts)
            .unwrap()
            .remove(0);
        confirmation.exchange = "bitfinex".into();
        fixture
            .0
            .upsert_contract_flow_buckets(&[confirmation])
            .unwrap();
        let original = seed_confirmed(&fixture.0, &signal, signal.ts - 1000);
        let now = signal.ts + 1000;
        materialize_contract_whale_impact_grades(
            &fixture.0,
            &[signal],
            now,
            ImpactMaterializationMode::Maintenance,
        )
        .unwrap();
        let retained = ContractEventGradeRepo::new(fixture.0.clone())
            .get_assessment(&original.event_id, &original.grade_version)
            .unwrap()
            .unwrap();
        assert_eq!(retained.state, ImpactGradeState::Confirmed);
        assert_eq!(retained.grade, ContractEventImpactGrade::C);
        assert_eq!(retained.assessed_at_ms, now);
    }

    #[test]
    fn long_windows_remain_below_10000_without_overlapping_sample_inflation() {
        let fixture = Fixture::new();
        let cutoff = 30 * DAY_MS;
        seed_windows(&fixture.0, cutoff, 20_160);
        for (window_sec, expected_samples) in [(300, 4032), (900, 1344)] {
            let mut key = baseline_key();
            key.window_sec = window_sec;
            let start = cutoff + window_sec as i64 * 1000;
            let mut batch = ImpactBaselineBatch::new(key, 14, 10_000, start, start);
            let snapshot = batch.for_episode(&fixture.0, start, start).unwrap();
            assert_eq!(snapshot.sample_count, expected_samples);
            assert!(
                snapshot.baseline.is_none(),
                "10,000 remains a hard requirement"
            );
        }
    }

    #[test]
    fn maintenance_preserves_confirmation_when_only_part_of_event_raw_evidence_expired() {
        let fixture = Fixture::new();
        let now = 30 * DAY_MS;
        let signal = signal_at("partially-pruned", 16 * DAY_MS + 30_000);
        let key = baseline_key();
        let baseline = build_robust_impact_baseline(
            key,
            (1..=10_000).map(|i| 10.0 + f64::from(i % 100)),
            10_000,
        )
        .unwrap();
        let (from, to) = impact_baseline_time_range(14, 60, signal.ts);
        persist_impact_baseline(&fixture.0, &baseline, signal.ts, from, to).unwrap();
        seed_windows(&fixture.0, signal.ts + 59_000, 1);
        let mut confirmation = fixture
            .0
            .list_contract_flow_buckets_between("BTC", signal.ts - 1000, signal.ts)
            .unwrap()
            .remove(0);
        confirmation.exchange = "bitfinex".into();
        fixture
            .0
            .upsert_contract_flow_buckets(&[confirmation])
            .unwrap();
        let original = seed_confirmed(&fixture.0, &signal, signal.ts + 1000);
        materialize_contract_whale_impact_grades(
            &fixture.0,
            &[signal],
            now,
            ImpactMaterializationMode::Maintenance,
        )
        .unwrap();
        let retained = ContractEventGradeRepo::new(fixture.0.clone())
            .get_assessment(&original.event_id, &original.grade_version)
            .unwrap()
            .unwrap();
        assert_eq!(
            retained.grade, original.grade,
            "partial retention must not look like a smaller real event"
        );
        assert_eq!(retained.assessed_at_ms, original.assessed_at_ms);
    }

    #[test]
    fn raw_evidence_queries_do_not_load_days_between_unrelated_episodes() {
        let fixture = Fixture::new();
        let gap_ts = 25 * DAY_MS;
        seed_windows(&fixture.0, gap_ts + 60_000, 1);
        fixture
            .0
            .with_transaction(|tx| {
                tx.execute_batch(
                    "ALTER TABLE contract_flow_1s RENAME TO test_raw_flow;
                 CREATE VIEW contract_flow_1s AS
                 SELECT ts_bucket, exchange, symbol, market_type, source_role, product_id,
                        buy_volume_btc, sell_volume_btc, buy_notional_usd, sell_notional_usd,
                        trade_count, max_single_trade_btc,
                        CASE WHEN ts_bucket = 2160000000 THEN json('invalid-test-gap')
                             ELSE vwap END AS vwap
                   FROM test_raw_flow;",
                )?;
                Ok(())
            })
            .unwrap();
        // Baseline aggregation may read the gap's volume. Episode evidence
        // must never materialize its vwap/raw record: it belongs to neither event.
        let result = materialize_contract_whale_impact_grades(
            &fixture.0,
            &[
                signal_at("before-gap", 20 * DAY_MS),
                signal_at("after-gap", 30 * DAY_MS),
            ],
            30 * DAY_MS,
            ImpactMaterializationMode::Maintenance,
        );
        assert!(
            result.is_ok(),
            "unrelated multi-day raw range was loaded: {result:?}"
        );
    }

    #[tokio::test]
    async fn maintenance_must_not_overwrite_a_newer_realtime_assessment() {
        let fixture = Fixture::new();
        let now = 30 * DAY_MS;
        let signal = signal_at("concurrent", now);
        seed_windows(&fixture.0, now - 600_000, 10_000);
        seed_windows(&fixture.0, now + 59_000, 1);
        let mut confirmation = fixture
            .0
            .list_contract_flow_buckets_between("BTC", now - 1000, now)
            .unwrap()
            .remove(0);
        confirmation.exchange = "bitfinex".into();
        fixture
            .0
            .upsert_contract_flow_buckets(&[confirmation])
            .unwrap();
        fixture.0.upsert_contract_whale_signal(&signal).unwrap();
        let original = seed_confirmed(&fixture.0, &signal, now + 1000);
        backfill_contract_whale_impact_grades_nonblocking(Some(fixture.0.clone()), now, now, now)
            .await
            .unwrap();
        let retained = ContractEventGradeRepo::new(fixture.0.clone())
            .get_assessment(&original.event_id, &original.grade_version)
            .unwrap()
            .unwrap();
        assert_eq!(retained.assessed_at_ms, original.assessed_at_ms);
    }

    #[test]
    fn raw_flow_and_liquidation_buckets_are_loaded_and_deduplicated_per_episode() {
        let path = std::env::temp_dir().join(format!(
            "cwm-impact-raw-evidence-{}-{}.sqlite",
            std::process::id(),
            now_ms()
        ));
        let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
        store.migrate().unwrap();
        store
            .upsert_contract_flow_buckets(&[
                ContractFlowBucket {
                    ts_bucket: 1_000_000,
                    exchange: "binance".to_string(),
                    symbol: "BTC".to_string(),
                    market_type: ContractWhaleMarketType::Perp,
                    source_role: ContractWhaleSourceRole::Primary,
                    product_id: Some("BTCUSDT".to_string()),
                    buy_volume_btc: 10.0,
                    sell_volume_btc: 20.0,
                    buy_notional_usd: 1_000_000.0,
                    sell_notional_usd: 2_000_000.0,
                    trade_count: 2,
                    max_single_trade_btc: 20.0,
                    vwap: Some(100_000.0),
                },
                ContractFlowBucket {
                    ts_bucket: 1_000_000,
                    exchange: "bitfinex".to_string(),
                    symbol: "BTC".to_string(),
                    market_type: ContractWhaleMarketType::Perp,
                    source_role: ContractWhaleSourceRole::Confirmation,
                    product_id: Some("tBTCF0:USTF0".to_string()),
                    buy_volume_btc: 5.0,
                    sell_volume_btc: 5.0,
                    buy_notional_usd: 500_000.0,
                    sell_notional_usd: 500_000.0,
                    trade_count: 2,
                    max_single_trade_btc: 5.0,
                    vwap: Some(100_000.0),
                },
            ])
            .unwrap();
        store
            .upsert_contract_liquidation_buckets(&[ContractLiquidationBucket {
                ts_bucket: 1_000_000,
                exchange: "binance".to_string(),
                symbol: "BTC".to_string(),
                long_liq_btc: 2.0,
                short_liq_btc: 1.0,
                liq_notional_usd: 300_000.0,
                order_count: 2,
                max_single_liq_btc: 2.0,
                vwap: Some(100_000.0),
            }])
            .unwrap();
        let window_volumes = store
            .list_contract_flow_window_volumes_between("BTC", 15, 900_000, 1_010_000)
            .unwrap();
        assert_eq!(window_volumes, vec![40.0]);

        let mut fragments = vec![fragment("event-1"), fragment("event-2")];
        enrich_impact_fragments_with_raw_evidence(&store, "BTC", 15, &mut fragments).unwrap();
        assert_eq!(fragments[0].flow_buckets.len(), 2);
        assert_eq!(fragments[0].liquidation_buckets.len(), 1);

        let episodes = aggregate_shock_episodes(fragments, 900);
        assert_eq!(episodes.len(), 1);
        assert_eq!(episodes[0].total_volume_btc, 40.0);
        assert_eq!(episodes[0].total_notional_usd, 4_000_000.0);
        assert_eq!(episodes[0].unique_turnover_btc, Some(40.0));
        assert_eq!(
            episodes[0].confirmed_sources,
            vec!["binance".to_string(), "bitfinex".to_string()]
        );
        assert_eq!(episodes[0].live_liquidation_btc, Some(3.0));
        assert_eq!(episodes[0].live_liquidation_notional_usd, Some(300_000.0));

        let mut stale = fragment("stale-evidence");
        stale.end_time_ms += 10_000;
        enrich_impact_fragments_with_raw_evidence(
            &store,
            "BTC",
            15,
            std::slice::from_mut(&mut stale),
        )
        .unwrap();
        assert!(
            stale.confirmed_sources.is_empty(),
            "old volume is not a fresh source confirmation"
        );

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn baseline_cutoff_precedes_the_earliest_episode_fragment() {
        let fragments = vec![fragment("later"), {
            let mut earlier = fragment("earlier");
            earlier.start_time_ms = 900_000;
            earlier
        }];
        let episode = aggregate_shock_episodes(fragments, 900).remove(0);
        let (from_ms, to_ms) = impact_baseline_time_range(90, 15, episode.start_time_ms);
        assert_eq!(to_ms, 600_000);
        assert!(to_ms <= episode.start_time_ms - 15_000);
        assert_eq!(to_ms.saturating_sub(from_ms), 90 * 24 * 60 * 60 * 1_000);
    }

    #[test]
    fn recent_persisted_baseline_is_reused_without_future_leakage() {
        let path = std::env::temp_dir().join(format!(
            "cwm-impact-baseline-reuse-{}-{}.sqlite",
            std::process::id(),
            now_ms()
        ));
        let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
        store.migrate().unwrap();
        let key = ImpactBaselineKey {
            symbol: "BTC".to_string(),
            window_sec: 15,
            threshold_profile: "binance_bitfinex".to_string(),
        };
        let baseline =
            build_robust_impact_baseline(key.clone(), (1..=10).map(f64::from), 10).unwrap();
        let stored_from = 1_000_000;
        let stored_to = 2_000_000;
        persist_impact_baseline(&store, &baseline, 2_000_100, stored_from, stored_to).unwrap();

        let reused = load_reusable_impact_baseline(
            &store,
            &key,
            stored_from + 60_000,
            stored_to + 60_000,
            10,
        )
        .unwrap();
        assert_eq!(reused.unwrap().sample_count, 10);
        assert!(
            load_reusable_impact_baseline(&store, &key, stored_from - 1, stored_to - 1, 10,)
                .unwrap()
                .is_none()
        );

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rating_materialization_persists_shadow_without_changing_canonical_or_delivery() {
        let fixture = Fixture::new();
        let mut signal = signal_at("rating-shadow-source", 30 * DAY_MS);
        signal.window_sec = 300;
        seed_sized_windows(&fixture.0, signal.ts - 3_600_000, 2500, 300);
        let fresh = ContractFlowBucket {
            ts_bucket: signal.ts - 1000,
            exchange: "binance".into(), symbol: "BTC".into(),
            market_type: ContractWhaleMarketType::Perp,
            source_role: ContractWhaleSourceRole::Primary, product_id: None,
            buy_volume_btc: 500.0, sell_volume_btc: 100.0,
            buy_notional_usd: 50_000_000.0, sell_notional_usd: 10_000_000.0,
            trade_count: 100, max_single_trade_btc: 1.0, vwap: Some(100_000.0),
        };
        let mut fresh_confirmation = fresh.clone();
        fresh_confirmation.exchange = "bitfinex".into();
        fresh_confirmation.source_role = ContractWhaleSourceRole::Confirmation;
        fixture.0.upsert_contract_flow_buckets(&[fresh, fresh_confirmation]).unwrap();
        let result = materialize_contract_whale_impact_grades(
            &fixture.0, &[signal.clone()], signal.ts, ImpactMaterializationMode::Realtime,
        ).unwrap();
        assert_eq!(result.len(), 2);
        assert!(result.iter().any(|v|v.evidence.behavior_rating.is_some()));
        let version=contract_whale_runtime_config().impact_grade_v3.grade_version;
        let canonical = result.iter().find(|v|v.grade_version==version).unwrap();
        let shadow = canonical.evidence.shadow_assessment.as_ref().expect("saved shadow diagnostic");
        assert_eq!(shadow.status, "evaluated", "the real materialization path must evaluate, not merely attach a blocked stub: {:?}", shadow.reason_codes);
        assert!(!shadow.promotion_allowed);
        assert_eq!(shadow.source_window_sec, Some(300));
        assert_eq!(shadow.causal_cutoff_ms, canonical.evidence.baseline_context.as_ref().map(|c|c.lookback_to_ms));
        let repo = ContractEventGradeRepo::new(fixture.0.clone());
        let saved = repo.get_assessment_for_aliases(&[&signal.id], &canonical.grade_version).unwrap().unwrap();
        assert_eq!(saved.grade, canonical.grade);
        assert_eq!(saved.state, canonical.state);
        assert_eq!(saved.reason_codes, canonical.reason_codes);
        // Compare the stored JSON contract after the same decoding boundary.
        // serde_json's default float parser may round the last IEEE-754 bit.
        let expected_evidence: serde_json::Value = serde_json::from_str(
            &serde_json::to_string(&canonical.evidence).unwrap(),
        ).unwrap();
        assert_eq!(serde_json::to_value(&saved.evidence).unwrap(), expected_evidence);
        assert!(!repo.episode_alert_already_sent(&canonical.episode_id, &canonical.grade_version).unwrap());
    }

    fn fragment(event_id: &str) -> ImpactEventFragment {
        ImpactEventFragment {
            event_id: event_id.to_string(),
            symbol: "BTC".to_string(),
            start_time_ms: 1_000_000,
            end_time_ms: 1_005_000,
            total_volume_btc: 999.0,
            total_notional_usd: 99_900_000.0,
            net_volume_btc: 100.0,
            unique_turnover_btc: None,
            unique_turnover_notional_usd: None,
            live_liquidation_btc: None,
            live_liquidation_notional_usd: None,
            peak_abs_price_move_pct: Some(1.0),
            peak_abs_oi_change_pct: Some(1.0),
            confirmed_sources: vec!["binance".to_string(), "bitfinex".to_string()],
            data_quality: 90,
            robust_percentile: None,
            robust_z: None,
            baseline_sample_count: 0,
            anchor_price: Some(100_000.0),
            flow_buckets: Vec::new(),
            liquidation_buckets: Vec::new(),
        }
    }
}
