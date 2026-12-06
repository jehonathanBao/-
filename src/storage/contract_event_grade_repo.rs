use anyhow::Context;
use rusqlite::{params, OptionalExtension};

use crate::contract_whale_monitor::{
    impact_grade::{AssessmentStatus, ContractEventImpactAssessment},
    types::ContractWhaleSignal,
};

use super::SqliteStore;

#[derive(Debug, Clone)]
pub struct ContractEventGradeRepo {
    store: SqliteStore,
}

impl ContractEventGradeRepo {
    pub fn new(store: SqliteStore) -> Self {
        Self { store }
    }

    pub fn upsert_assessment(
        &self,
        assessment: &ContractEventImpactAssessment,
        now_ms: i64,
    ) -> anyhow::Result<()> {
        let reason_codes_json = serde_json::to_string(&assessment.reason_codes)?;
        let evidence_json = serde_json::to_string(&assessment.evidence)?;
        let grade = serde_json::to_string(&assessment.grade)?
            .trim_matches('"')
            .to_string();
        let state = serde_json::to_string(&assessment.state)?
            .trim_matches('"')
            .to_string();
        self.store.with_write_connection(|conn| {
            conn.execute(
                "INSERT INTO contract_event_impact_grades
                 (event_id, grade_version, episode_id, symbol, grade, state, reason_codes_json,
                  evidence_json, assessed_at_ms, discord_sent_at_ms, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, ?10, ?10)
                 ON CONFLICT(event_id, grade_version) DO UPDATE SET
                   episode_id = excluded.episode_id,
                   symbol = excluded.symbol,
                   grade = excluded.grade,
                   state = excluded.state,
                   reason_codes_json = excluded.reason_codes_json,
                   evidence_json = excluded.evidence_json,
                   assessed_at_ms = excluded.assessed_at_ms,
                   discord_sent_at_ms = COALESCE(contract_event_impact_grades.discord_sent_at_ms, excluded.discord_sent_at_ms),
                   updated_at_ms = excluded.updated_at_ms
                 WHERE substr(excluded.grade_version, -length('_volume_timeframe_v1')) != '_volume_timeframe_v1'",
                params![
                    assessment.event_id,
                    assessment.grade_version,
                    assessment.episode_id,
                    assessment.symbol,
                    grade,
                    state,
                    reason_codes_json,
                    evidence_json,
                    assessment.assessed_at_ms,
                    now_ms,
                ],
            )?;
            Ok(())
        })
    }

    /// Atomically persist one canonical assessment and every lookup alias.
    /// Legacy grade rows are retained for compatibility; the alias table is
    /// the authoritative episode/source/projection identity map.
    pub fn upsert_assessment_with_aliases(
        &self,
        assessment: &ContractEventImpactAssessment,
        aliases: &[(&str, Option<&str>, Option<&str>)],
        now_ms: i64,
    ) -> anyhow::Result<()> {
        let reason_codes_json = serde_json::to_string(&assessment.reason_codes)?;
        let evidence_json = serde_json::to_string(&assessment.evidence)?;
        let grade = serde_json::to_string(&assessment.grade)?
            .trim_matches('"')
            .to_string();
        let state = serde_json::to_string(&assessment.state)?
            .trim_matches('"')
            .to_string();
        self.store.with_transaction(|tx| {
            // Keep exactly one authoritative grade row per episode.  The
            // alias table below is the fan-out index for source/projection
            // identifiers; duplicating grades for every alias would inflate
            // health metrics and allow alert state to diverge.
            tx.execute(
                "INSERT INTO contract_event_impact_grades
                 (event_id, grade_version, episode_id, symbol, grade, state, reason_codes_json,
                  evidence_json, assessed_at_ms, discord_sent_at_ms, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, ?10, ?10)
                 ON CONFLICT(event_id, grade_version) DO UPDATE SET
                   episode_id=excluded.episode_id, symbol=excluded.symbol, grade=excluded.grade,
                   state=excluded.state, reason_codes_json=excluded.reason_codes_json,
                   evidence_json=excluded.evidence_json, assessed_at_ms=excluded.assessed_at_ms,
                   updated_at_ms=excluded.updated_at_ms
                 WHERE substr(excluded.grade_version, -length('_volume_timeframe_v1')) != '_volume_timeframe_v1'",
                params![assessment.event_id, assessment.grade_version, assessment.episode_id,
                    assessment.symbol, grade, state, reason_codes_json, evidence_json,
                    assessment.assessed_at_ms, now_ms],
            )?;
            for (alias, projection_event_id, source_event_id) in aliases {
                let alias = alias.trim();
                if alias.is_empty() { continue; }
                tx.execute(
                    "INSERT INTO contract_event_impact_aliases
                     (alias_id, grade_version, episode_id, projection_event_id, source_event_id, updated_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT(alias_id, grade_version) DO UPDATE SET
                       episode_id=excluded.episode_id, projection_event_id=excluded.projection_event_id,
                       source_event_id=excluded.source_event_id, updated_at_ms=excluded.updated_at_ms",
                    params![alias, assessment.grade_version, assessment.episode_id,
                        projection_event_id, source_event_id, now_ms],
                )?;
            }
            Ok(())
        })
    }

    pub fn get_assessment(
        &self,
        event_id: &str,
        grade_version: &str,
    ) -> anyhow::Result<Option<ContractEventImpactAssessment>> {
        self.store.with_connection(|conn| {
            conn.query_row(
                "SELECT event_id, grade_version, episode_id, symbol, grade, state, reason_codes_json,
                        evidence_json, assessed_at_ms
                   FROM contract_event_impact_grades
                  WHERE event_id = ?1 AND grade_version = ?2",
                params![event_id, grade_version],
                assessment_from_row,
            )
            .optional()
            .context("failed to load contract impact grade")
        })
    }

    /// Resolve an assessment through the event aliases used by the lifecycle
    /// projection.  A displayed lifecycle row can have a newly-computed event
    /// id while its source rows retain the persisted V3 ids.  Looking up the
    /// source payloads here keeps every read path on the same episode grade.
    pub fn get_assessment_for_aliases(
        &self,
        aliases: &[&str],
        grade_version: &str,
    ) -> anyhow::Result<Option<ContractEventImpactAssessment>> {
        self.load_assessments_for_aliases(aliases, grade_version, None)
            .map(|values| {
                values
                    .into_iter()
                    .map(|(value, _)| value)
                    .max_by_key(|value| {
                        (value.assessed_at_ms, grade_rank(value), state_rank(value))
                    })
            })
    }

    /// Two bounded alias expansions surround a single batched source-payload
    /// lookup. The second expansion resolves a persisted lifecycle ID to its
    /// canonical grade; there is no recursive traversal or per-alias query.
    fn load_assessments_for_aliases(
        &self,
        aliases: &[&str],
        grade_version: &str,
        original_signal_id: Option<&str>,
    ) -> anyhow::Result<Vec<(ContractEventImpactAssessment, u8)>> {
        let ids: std::collections::BTreeSet<&str> = aliases
            .iter()
            .map(|alias| alias.trim())
            .filter(|alias| !alias.is_empty())
            .collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let alias_json = serde_json::to_string(&ids)?;
        self.store.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "WITH input_ids(id) AS (SELECT value FROM json_each(?2)),
                 first_map AS (
                    SELECT episode_id, alias_id FROM contract_event_impact_aliases
                    WHERE grade_version = ?1 AND (
                        alias_id IN (SELECT id FROM input_ids)
                        OR episode_id IN (SELECT id FROM input_ids)
                        OR projection_event_id IN (SELECT id FROM input_ids)
                        OR source_event_id IN (SELECT id FROM input_ids))
                 ),
                 initial_ids(id) AS (
                    SELECT id FROM input_ids UNION SELECT episode_id FROM first_map
                    UNION SELECT alias_id FROM first_map
                 ),
                 source_ids(id) AS (
                    SELECT COALESCE(NULLIF(json_extract(payload_json, '$.eventLifecycle.eventId'), ''), signal_id)
                    FROM contract_whale_signals_history
                    WHERE signal_id IN (SELECT id FROM initial_ids)
                 ),
                 expanded_ids(id) AS (
                    SELECT id FROM initial_ids UNION SELECT id FROM source_ids
                 ),
                 second_map AS (
                    SELECT episode_id, alias_id FROM contract_event_impact_aliases
                    WHERE grade_version = ?1 AND (
                        alias_id IN (SELECT id FROM expanded_ids)
                        OR episode_id IN (SELECT id FROM expanded_ids)
                        OR projection_event_id IN (SELECT id FROM expanded_ids)
                        OR source_event_id IN (SELECT id FROM expanded_ids))
                 ),
                 candidate_ids(id) AS (
                    SELECT id FROM expanded_ids UNION SELECT episode_id FROM second_map
                    UNION SELECT alias_id FROM second_map
                 ),
                 original_episodes(id) AS (
                    SELECT episode_id FROM contract_event_impact_aliases
                    WHERE grade_version = ?1 AND alias_id = ?3
                 )
                 SELECT event_id, grade_version, episode_id, symbol, grade, state,
                        reason_codes_json, evidence_json, assessed_at_ms,
                        CASE WHEN event_id = ?3 THEN 2
                             WHEN episode_id IN (SELECT id FROM original_episodes) THEN 1
                             ELSE 0 END
                 FROM contract_event_impact_grades
                 WHERE grade_version = ?1 AND (
                    event_id IN (SELECT id FROM candidate_ids)
                    OR episode_id IN (SELECT id FROM candidate_ids))",
            )?;
            let rows = stmt.query_map(params![grade_version, alias_json, original_signal_id], |row| {
                Ok((assessment_from_row(row)?, row.get::<_, u8>(9)?))
            })?;
            rows.collect::<Result<Vec<_>, _>>().context("failed to resolve contract impact aliases")
        })
    }

    pub fn get_assessment_for_signal(
        &self,
        signal: &ContractWhaleSignal,
        grade_version: &str,
    ) -> anyhow::Result<Option<ContractEventImpactAssessment>> {
        if crate::contract_whale_monitor::volume_grade::is_volume_grade_version(grade_version) {
            if let Some(value) = self.get_assessment(signal.id.trim(), grade_version)? {
                return Ok(crate::contract_whale_monitor::volume_grade::matches_source(
                    &value, signal, false,
                ).then_some(value));
            }
            // Preserve real old snapshots as explicitly old-version history.
            // An invalid present new row must not fall back to another grade.
            let base = grade_version.strip_suffix("_volume_timeframe_v1").unwrap_or(grade_version);
            let legacy = crate::contract_whale_monitor::behavior_grade::canonical_grade_version(&signal.symbol, base);
            return self.get_assessment_for_signal(signal, &legacy);
        }
        if signal.symbol.eq_ignore_ascii_case("BTC") && grade_version.ends_with("_btc_behavior_v1") {
            // Display merging may advance ts while retaining a peak source id.
            // Keep that source's own historical snapshot, never another alias's
            // grade and never one with a cutoff after the displayed row.
            return Ok(self.get_assessment(signal.id.trim(), grade_version)?.filter(|value| {
                value.symbol.eq_ignore_ascii_case("BTC") && value.event_id == signal.id
                    && value.evidence.behavior_rating.as_ref().is_some_and(|rating| {
                        rating.policy_version == crate::contract_whale_monitor::behavior_grade::BTC_BEHAVIOR_GRADE_POLICY
                            && rating.source_event_id == signal.id
                            && rating.causal_cutoff_ms <= signal.ts.saturating_add(1)
                    })
            }));
        }
        let mut aliases = Vec::with_capacity(signal.merged_from.len() + 2);
        aliases.push(signal.event_lifecycle.event_id.as_str());
        aliases.push(signal.id.as_str());
        aliases.extend(signal.merged_from.iter().map(String::as_str));
        let values =
            self.load_assessments_for_aliases(&aliases, grade_version, Some(signal.id.trim()))?;
        Ok(values
            .into_iter()
            .filter(|(value, _)| {
                if value.symbol != signal.symbol {
                    return false;
                }
                match value.evidence.baseline_context.as_ref() {
                    Some(context) => {
                        context.window_sec == signal.window_sec
                            && normalized_profile(&context.threshold_profile)
                                == normalized_profile(&signal.threshold_profile)
                    }
                    None => grade_version != "cwm_impact_v3_5",
                }
            })
            .max_by_key(|(value, direct)| {
                (
                    *direct,
                    value.assessed_at_ms,
                    grade_rank(value),
                    state_rank(value),
                )
            })
            .map(|(value, _)| value))
    }

    /// Resolve only the current source's own canonical assessment. Lifecycle
    /// and merged projection aliases may describe an older peak, so they must
    /// never supply the delivery grade for a later behavior phase.
    pub fn get_assessment_for_source_signal(
        &self,
        signal: &ContractWhaleSignal,
        grade_version: &str,
    ) -> anyhow::Result<Option<ContractEventImpactAssessment>> {
        if crate::contract_whale_monitor::volume_grade::is_volume_grade_version(grade_version) {
            return Ok(self.get_assessment(signal.id.trim(), grade_version)?.filter(|value|
                crate::contract_whale_monitor::volume_grade::matches_source(value, signal, true)
            ));
        }
        if signal.symbol.eq_ignore_ascii_case("BTC") && grade_version.ends_with("_btc_behavior_v1") {
            return Ok(self.get_assessment(signal.id.trim(), grade_version)?.filter(|value| {
                value.symbol.eq_ignore_ascii_case("BTC") && value.event_id == signal.id
                    && value.evidence.behavior_rating.as_ref().is_some_and(|rating| {
                        rating.policy_version == crate::contract_whale_monitor::behavior_grade::BTC_BEHAVIOR_GRADE_POLICY
                            && rating.source_event_id == signal.id
                            && rating.causal_cutoff_ms == signal.ts.saturating_add(1)
                    })
            }));
        }
        let values = self.load_assessments_for_aliases(
            &[signal.id.as_str()],
            grade_version,
            Some(signal.id.trim()),
        )?;
        Ok(values
            .into_iter()
            .filter(|(value, priority)| {
                if *priority == 0 || value.symbol != signal.symbol {
                    return false;
                }
                match value.evidence.baseline_context.as_ref() {
                    Some(context) => {
                        context.window_sec == signal.window_sec
                            && normalized_profile(&context.threshold_profile)
                                == normalized_profile(&signal.threshold_profile)
                    }
                    None => grade_version != "cwm_impact_v3_5",
                }
            })
            .max_by_key(|(value, priority)| {
                (
                    *priority,
                    value.assessed_at_ms,
                    grade_rank(value),
                    state_rank(value),
                )
            })
            .map(|(value, _)| value))
    }

    /// First writer owns this source's new-policy decision permanently. Real
    /// source receipts may be inherited, but no aliased peak can authorize it.
    pub fn freeze_volume_assessment(
        &self,
        source: &ContractWhaleSignal,
        assessment: &ContractEventImpactAssessment,
        now_ms: i64,
    ) -> anyhow::Result<ContractEventImpactAssessment> {
        anyhow::ensure!(crate::contract_whale_monitor::volume_grade::matches_source(assessment, source, true),
            "volume_source_assessment_mismatch");
        let reasons=serde_json::to_string(&assessment.reason_codes)?;
        let evidence=serde_json::to_string(&assessment.evidence)?;
        anyhow::ensure!(evidence.len()<=262144,"volume_assessment_evidence_oversized");
        let inherited_receipt=source.discord_sent.then_some(source.discord_sent_at).flatten()
            .filter(|at|*at>0 && *at<=now_ms);
        self.store.with_write_connection(|conn| {
            conn.execute("INSERT OR IGNORE INTO contract_event_impact_grades
                (event_id,grade_version,episode_id,symbol,grade,state,reason_codes_json,evidence_json,
                 assessed_at_ms,discord_sent_at_ms,created_at_ms,updated_at_ms)
                VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11)",
                params![assessment.event_id,assessment.grade_version,assessment.episode_id,assessment.symbol,
                    assessment.grade.as_str(),assessment.state.as_str(),reasons,evidence,assessment.assessed_at_ms,
                    inherited_receipt,now_ms])?;
            Ok(())
        })?;
        self.get_assessment_for_source_signal(source,&assessment.grade_version)?
            .ok_or_else(||anyhow::anyhow!("volume_frozen_assessment_invalid"))
    }

    pub fn mark_alert_sent(
        &self,
        event_id: &str,
        grade_version: &str,
        sent_at_ms: i64,
    ) -> anyhow::Result<bool> {
        self.store.with_write_connection(|conn| {
            let changed = conn.execute(
                "UPDATE contract_event_impact_grades
                    SET discord_sent_at_ms = COALESCE(discord_sent_at_ms, ?3), updated_at_ms = ?3
                  WHERE event_id = ?1 AND grade_version = ?2 AND discord_sent_at_ms IS NULL",
                params![event_id, grade_version, sent_at_ms],
            )?;
            Ok(changed == 1)
        })
    }

    pub fn alert_already_sent(&self, event_id: &str, grade_version: &str) -> anyhow::Result<bool> {
        self.store.with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM contract_event_impact_grades
                   WHERE event_id=?1 AND grade_version=?2 AND discord_sent_at_ms IS NOT NULL)",
                params![event_id,grade_version],|row|row.get(0),
            )?)
        })
    }

    pub fn mark_episode_alert_sent(
        &self,
        episode_id: &str,
        grade_version: &str,
        sent_at_ms: i64,
    ) -> anyhow::Result<bool> {
        self.store.with_write_connection(|conn| {
            let changed = conn.execute(
                "UPDATE contract_event_impact_grades
                    SET discord_sent_at_ms = COALESCE(discord_sent_at_ms, ?3), updated_at_ms = ?3
                  WHERE episode_id = ?1 AND grade_version = ?2 AND discord_sent_at_ms IS NULL",
                params![episode_id, grade_version, sent_at_ms],
            )?;
            Ok(changed > 0)
        })
    }

    pub fn episode_alert_already_sent(
        &self,
        episode_id: &str,
        _grade_version: &str,
    ) -> anyhow::Result<bool> {
        self.store.with_connection(|conn| {
            conn.query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM contract_event_impact_grades
                     WHERE episode_id = ?1
                       AND discord_sent_at_ms IS NOT NULL
                 )",
                params![episode_id],
                |row| row.get(0),
            )
            .context("failed to check contract impact episode alert status")
        })
    }
}

fn grade_rank(assessment: &ContractEventImpactAssessment) -> u8 {
    match assessment.grade {
        crate::contract_whale_monitor::impact_grade::ContractEventImpactGrade::C => 0,
        crate::contract_whale_monitor::impact_grade::ContractEventImpactGrade::B => 1,
        crate::contract_whale_monitor::impact_grade::ContractEventImpactGrade::A => 2,
        crate::contract_whale_monitor::impact_grade::ContractEventImpactGrade::S => 3,
    }
}

fn state_rank(assessment: &ContractEventImpactAssessment) -> u8 {
    match assessment.state {
        crate::contract_whale_monitor::impact_grade::ImpactGradeState::EvidenceInsufficient => 0,
        crate::contract_whale_monitor::impact_grade::ImpactGradeState::Provisional => 1,
        crate::contract_whale_monitor::impact_grade::ImpactGradeState::Confirmed => 2,
    }
}

fn normalized_profile(profile: &str) -> &str {
    if profile.trim().is_empty() {
        "default"
    } else {
        profile.trim()
    }
}

fn assessment_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ContractEventImpactAssessment> {
    let grade: String = row.get(4)?;
    let state: String = row.get(5)?;
    let reason_codes_json: String = row.get(6)?;
    let evidence_json: String = row.get(7)?;
    let reason_codes: Vec<String> = serde_json::from_str(&reason_codes_json)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
    Ok(ContractEventImpactAssessment {
        event_id: row.get(0)?,
        grade_version: row.get(1)?,
        episode_id: row.get(2)?,
        symbol: row.get(3)?,
        grade: serde_json::from_str(&format!("\"{grade}\""))
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?,
        state: serde_json::from_str(&format!("\"{state}\""))
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?,
        reason_codes: reason_codes.clone(),
        assessed_at_ms: row.get(8)?,
        evidence: serde_json::from_str(&evidence_json)
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?,
        status: AssessmentStatus::from_parts(&state, &reason_codes),
    })
}
