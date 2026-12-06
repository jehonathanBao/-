# Contract Whale Impact Grade V3 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the unstable A/S rating system with one stable, auditable event-grade model in which S requires verified extreme liquidation or extraordinary unique turnover and is reserved for systemic BTC shock episodes comparable to 2020-03-12 and 2025-10-10.

**Architecture:** Separate detector severity, persisted business impact grade, and page-relative rank. A new impact-grade engine evaluates merged lifecycle episodes against a symbol/window/source-profile robust historical baseline, materializes one versioned assessment per event, and becomes the only source consumed by API, UI, Discord, and retention. Existing ratings remain available as legacy evidence during a shadow rollout but cannot trigger V3 alerts or permanent retention.

**Tech Stack:** Rust, Axum, Tokio, Rusqlite/SQLite JSON1, Serde, React/Vitest, Cargo integration tests, Docker Compose.

## Global Constraints

- Preserve read-only/analysis-only trading behavior; this task must not add order execution, signing, or trading actions.
- `severity` remains the detector's operational classification and must not be renamed to A/S.
- `impactGrade` is the stable business grade and must be identical in storage, API, UI, Discord, and retention.
- `relativeRank` is presentation-only and must never control Discord, retention, or impact grade.
- S must fail closed when both live-liquidation evidence and unique-turnover evidence are unavailable.
- Inferred liquidation, dynamic multiple, percentile, price movement, OI, or page-relative rank alone must never produce S.
- Only `ImpactGradeState::Confirmed` may trigger S Discord delivery or permanent retention.
- The same `eventId + gradeVersion` must be idempotent across retries, refreshes, restarts, filters, and pagination.
- Existing user worktree changes must be preserved; stage only files explicitly listed by each task.
- All production reclassification must begin with a dry-run report and require explicit operator approval before database mutation.
- Initial V3 rollout is shadow-only; V2 remains readable for comparison but its B/A/S override is disabled before enabling V3 delivery.

---

## Current-State Evidence and Target Semantics

The production audit on 2026-08-04 found 72 stored BTC S records in seven days, 0 with live liquidation, 0 with suspected liquidation, and 0 with available unique turnover. Their median volume was about 696 BTC and median absolute price movement about 0.146%. A and B had zero records. The current classifier therefore does not form a useful four-level distribution.

Use these business meanings:

| Grade | Meaning | External alert policy | Retention |
|---|---|---|---|
| C | Ordinary detected event | No impact-grade alert | 7 days |
| B | Material local event | Inbox only by default | 90 days |
| A | Rare major event with independent confirmation | Discord eligible after gate | 365 days |
| S | Systemic shock episode with verified extreme liquidation or extraordinary turnover | One confirmed S alert per episode | Permanent |

The following initial configuration is deliberately conservative and is promoted only if the historical replay gate passes:

```toml
[contract_whale_monitor.impact_grade_v3]
enabled = true
shadow_mode = true
grade_version = "cwm_impact_v3"
baseline_lookback_days = 90
baseline_min_samples = 10000
episode_gap_seconds = 900
min_confirmed_sources = 2

[contract_whale_monitor.impact_grade_v3.s]
min_data_quality = 85
min_robust_percentile = 99.95
min_abs_price_move_pct = 2.0
min_live_liquidation_btc = 2500.0
min_live_liquidation_notional_usd = 250000000.0
min_unique_turnover_btc = 20000.0
min_unique_turnover_notional_usd = 1000000000.0

[contract_whale_monitor.impact_grade_v3.a]
min_data_quality = 80
min_robust_percentile = 99.5
min_robust_z = 4.0
min_abs_price_move_pct = 0.5
min_event_volume_btc = 2500.0
min_event_notional_usd = 150000000.0

[contract_whale_monitor.impact_grade_v3.b]
min_data_quality = 70
min_robust_percentile = 99.0
min_robust_z = 2.5
min_abs_price_move_pct = 0.15
min_event_volume_btc = 800.0
min_event_notional_usd = 50000000.0
```

For S, each paired BTC/USD threshold is an OR inside its evidence path: liquidation passes by BTC amount or USD amount; turnover passes by BTC amount or USD amount. All global S gates still apply.

## File Map

**Create:**

- `src/contract_whale_monitor/impact_grade.rs` — grade types, hard gates, assessment engine, reason codes.
- `src/contract_whale_monitor/impact_baseline.rs` — robust log-volume percentile and MAD z-score.
- `src/contract_whale_monitor/impact_episode.rs` — 15-minute shock episode aggregation and dedupe identity.
- `src/storage/contract_event_grade_repo.rs` — grade assessment persistence and queries.
- `tests/contract_whale_impact_grade_tests.rs` — business boundary and failure-mode tests.
- `tests/contract_whale_impact_grade_persistence_tests.rs` — materialization, idempotency, migration, retention tests.
- `tests/fixtures/contract_whale_impact/ordinary-2026-07.json` — recent false-S negative fixtures exported without secrets.
- `tests/fixtures/contract_whale_impact/btc-2020-03-12.json` — 312 positive anchor.
- `tests/fixtures/contract_whale_impact/btc-2025-10-10.json` — 2025-10-10 positive anchor.
- `scripts/impact-grade-reclassify.ps1` — read-only preview and separately approved apply command.

**Modify:**

- `src/contract_whale_monitor/mod.rs`
- `src/contract_whale_monitor/types.rs`
- `src/contract_whale_monitor/config.rs`
- `src/contract_whale_monitor/detector.rs`
- `src/contract_whale_monitor/event_lifecycle.rs`
- `src/contract_whale_monitor/discord_gate.rs`
- `src/contract_whale_monitor/discord_notifier.rs`
- `src/contract_whale_monitor/persistence.rs`
- `src/core_event/final_store/final_event_store.rs`
- `src/normalization/market_impact.rs`
- `src/storage/mod.rs`
- `src/storage/migrations.rs`
- `src/storage/contract_whale_repo.rs`
- `src/api/contract_event_routes.rs`
- `src/api/contract_whale_routes.rs`
- `config/default.toml`
- `toxic-order-monitor/src/api/contractWhale.js`
- `toxic-order-monitor/src/components/ContractWhaleMonitor.jsx`
- relevant existing Rust and Vitest test files named in the tasks below.

---

### Task 1: Freeze the Business Contract with Failing Tests

**Files:**
- Create: `tests/contract_whale_impact_grade_tests.rs`
- Modify: `tests/contract_whale_monitor_tests.rs`
- Test: `tests/contract_whale_impact_grade_tests.rs`

**Interfaces:**
- Consumes: current `ContractWhaleSignal`, `ContractWhaleEventLifecycle`, and current impact metrics.
- Produces: executable invariants that every later task must satisfy.

- [ ] **Step 1: Add negative and consistency tests before implementation**

```rust
#[test]
fn ordinary_relative_burst_without_liquidation_or_turnover_is_never_s() {
    let event = fixture_event("ordinary-2026-07");
    let assessment = assess_fixture(event);
    assert_ne!(assessment.grade, ContractEventImpactGrade::S);
    assert!(assessment.reason_codes.contains(&"s_hard_evidence_missing".to_string()));
}

#[test]
fn missing_live_liquidation_and_unique_turnover_fail_s_closed() {
    let mut event = synthetic_extreme_event();
    event.live_liquidation_btc = None;
    event.live_liquidation_notional_usd = None;
    event.unique_turnover_btc = None;
    event.unique_turnover_notional_usd = None;
    assert_ne!(assess(event).grade, ContractEventImpactGrade::S);
}

#[test]
fn grade_is_invariant_across_page_cohorts() {
    let event = synthetic_a_event();
    assert_eq!(grade_in_cohort(&event, 10), grade_in_cohort(&event, 100));
}
```

- [ ] **Step 2: Run the new tests and capture the expected failure**

Run: `cargo test --test contract_whale_impact_grade_tests -- --test-threads=1`

Expected: FAIL because `ContractEventImpactGrade` and `assess_fixture` do not exist.

- [ ] **Step 3: Add characterization assertions for the known false-S production shape**

```rust
#[test]
fn production_false_s_shape_is_not_systemic() {
    let event = event_with(975.407, 62_540_360.75, 0.2077, 16.935, 99.5);
    let assessment = assess(event);
    assert!(matches!(assessment.grade, ContractEventImpactGrade::B | ContractEventImpactGrade::C));
}
```

- [ ] **Step 4: Commit only the failing contract tests**

```powershell
git add tests/contract_whale_impact_grade_tests.rs tests/contract_whale_monitor_tests.rs
git commit -m "test: define contract whale impact grade v3 invariants"
```

---

### Task 2: Add Versioned Grade Types and Configuration

**Files:**
- Create: `src/contract_whale_monitor/impact_grade.rs`
- Modify: `src/contract_whale_monitor/mod.rs`
- Modify: `src/contract_whale_monitor/types.rs`
- Modify: `src/contract_whale_monitor/config.rs`
- Modify: `config/default.toml`
- Test: `tests/contract_whale_impact_grade_tests.rs`

**Interfaces:**
- Produces: `ContractEventImpactGrade`, `ImpactGradeState`, `ImpactGradeEvidence`, `ContractEventImpactAssessment`, and `ContractWhaleImpactGradeConfig`.

- [ ] **Step 1: Define the serialized grade contract**

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ContractEventImpactGrade { C, B, A, S }

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpactGradeState { EvidenceInsufficient, Provisional, Confirmed }

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractEventImpactAssessment {
    pub event_id: String,
    pub grade_version: String,
    pub grade: ContractEventImpactGrade,
    pub state: ImpactGradeState,
    pub reason_codes: Vec<String>,
    pub assessed_at_ms: i64,
    pub evidence: ImpactGradeEvidence,
}
```

- [ ] **Step 2: Add typed evidence instead of free-form JSON decisions**

```rust
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactGradeEvidence {
    pub data_quality: u8,
    pub confirmed_source_count: usize,
    pub robust_percentile: Option<f64>,
    pub robust_z: Option<f64>,
    pub abs_price_move_pct: Option<f64>,
    pub live_liquidation_btc: Option<f64>,
    pub live_liquidation_notional_usd: Option<f64>,
    pub unique_turnover_btc: Option<f64>,
    pub unique_turnover_notional_usd: Option<f64>,
    pub oi_change_pct: Option<f64>,
    pub baseline_sample_count: usize,
}
```

- [ ] **Step 3: Load and validate the exact config values in Global Constraints**

Validation must reject non-finite/negative values, require `A percentile < S percentile`, require `B percentile < A percentile`, and clamp neither invalid production values nor sample counts silently.

- [ ] **Step 4: Run type/config tests**

Run: `cargo test --test contract_whale_impact_grade_tests config -- --test-threads=1`

Expected: PASS for valid defaults and PASS for rejection of inverted/NaN thresholds.

- [ ] **Step 5: Commit**

```powershell
git add src/contract_whale_monitor/impact_grade.rs src/contract_whale_monitor/mod.rs src/contract_whale_monitor/types.rs src/contract_whale_monitor/config.rs config/default.toml tests/contract_whale_impact_grade_tests.rs
git commit -m "feat: add versioned contract event impact grade model"
```

---

### Task 3: Implement a Stable Robust Historical Baseline

**Files:**
- Create: `src/contract_whale_monitor/impact_baseline.rs`
- Modify: `src/contract_whale_monitor/mod.rs`
- Modify: `src/storage/migrations.rs`
- Modify: `src/storage/contract_whale_repo.rs`
- Test: `tests/contract_whale_impact_grade_tests.rs`

**Interfaces:**
- Produces: `ImpactBaselineKey`, `RobustImpactBaseline`, `RobustImpactScore`, and `score_event_impact`.

- [ ] **Step 1: Define a baseline key that cannot mix incompatible markets**

```rust
pub struct ImpactBaselineKey {
    pub symbol: String,
    pub window_sec: u64,
    pub threshold_profile: String,
}

pub struct RobustImpactScore {
    pub percentile: f64,
    pub robust_z: f64,
    pub sample_count: usize,
}
```

- [ ] **Step 2: Implement log-volume median/MAD scoring**

Use only finite positive samples. Compute `ln(volume)`, median, median absolute deviation, and `robust_z = (ln_current - median) / (1.4826 * MAD)`. Compute a continuous empirical percentile from the sorted sample vector. Return `None` when fewer than 10,000 samples exist or MAD is non-finite/zero.

- [ ] **Step 3: Add baseline storage keyed by symbol/window/profile**

```sql
CREATE TABLE IF NOT EXISTS contract_event_impact_baselines (
  symbol TEXT NOT NULL,
  window_sec INTEGER NOT NULL,
  threshold_profile TEXT NOT NULL,
  computed_at_ms INTEGER NOT NULL,
  lookback_from_ms INTEGER NOT NULL,
  lookback_to_ms INTEGER NOT NULL,
  sample_count INTEGER NOT NULL,
  median_log_volume REAL NOT NULL,
  mad_log_volume REAL NOT NULL,
  sorted_samples_json TEXT NOT NULL,
  PRIMARY KEY(symbol, window_sec, threshold_profile)
);
```

- [ ] **Step 4: Prove query invariance and heavy-tail stability**

Tests must assert that adding/removing unrelated page rows does not change the score and that one extreme outlier does not materially move median/MAD.

- [ ] **Step 5: Run and commit**

Run: `cargo test --test contract_whale_impact_grade_tests baseline -- --test-threads=1`

Expected: PASS.

```powershell
git add src/contract_whale_monitor/impact_baseline.rs src/contract_whale_monitor/mod.rs src/storage/migrations.rs src/storage/contract_whale_repo.rs tests/contract_whale_impact_grade_tests.rs
git commit -m "feat: add robust historical impact baseline"
```

---

### Task 4: Aggregate Shock Episodes Before Grading

**Files:**
- Create: `src/contract_whale_monitor/impact_episode.rs`
- Modify: `src/contract_whale_monitor/event_lifecycle.rs`
- Modify: `src/contract_whale_monitor/mod.rs`
- Test: `tests/contract_whale_impact_grade_tests.rs`

**Interfaces:**
- Consumes: merged lifecycle signals and raw-flow/liquidation buckets.
- Produces: `ContractImpactEpisode` with a deterministic `episode_id`.

- [ ] **Step 1: Define the episode accumulator**

```rust
pub struct ContractImpactEpisode {
    pub episode_id: String,
    pub symbol: String,
    pub start_time_ms: i64,
    pub end_time_ms: i64,
    pub source_event_ids: Vec<String>,
    pub unique_turnover_btc: Option<f64>,
    pub total_notional_usd: f64,
    pub live_liquidation_btc: Option<f64>,
    pub live_liquidation_notional_usd: Option<f64>,
    pub peak_abs_price_move_pct: Option<f64>,
    pub peak_abs_oi_change_pct: Option<f64>,
    pub confirmed_sources: Vec<String>,
    pub data_quality: u8,
}
```

- [ ] **Step 2: Merge adjacent events using a 900-second gap**

Events merge only when symbol matches and the next start time is no more than 900 seconds after the current end time. Deduplicate flow by raw bucket identity and liquidation by exchange/order identity; never sum overlapping 5s/15s/60s window totals.

- [ ] **Step 3: Make episode identity deterministic**

Set `episode_id = sha256("cwm-impact-episode:v3:{symbol}:{first_source_event_id}")`. A restart or replay must generate the same ID.

- [ ] **Step 4: Test long-crash aggregation and duplicate-window resistance**

One 30-minute cascade containing overlapping windows must produce one episode, one unique-turnover total, and one future S notification identity.

- [ ] **Step 5: Run and commit**

Run: `cargo test --test contract_whale_impact_grade_tests episode -- --test-threads=1`

Expected: PASS.

```powershell
git add src/contract_whale_monitor/impact_episode.rs src/contract_whale_monitor/event_lifecycle.rs src/contract_whale_monitor/mod.rs tests/contract_whale_impact_grade_tests.rs
git commit -m "feat: aggregate contract whale shock episodes"
```

---

### Task 5: Implement the Fail-Closed Grade Engine

**Files:**
- Modify: `src/contract_whale_monitor/impact_grade.rs`
- Modify: `src/contract_whale_monitor/detector.rs`
- Modify: `src/normalization/market_impact.rs`
- Test: `tests/contract_whale_impact_grade_tests.rs`

**Interfaces:**
- Produces: `assess_contract_impact_episode(episode, baseline, config, now_ms)`.

- [ ] **Step 1: Encode S as a hard-evidence AND confirmation gate**

```rust
let live_liquidation_extreme = evidence.live_liquidation_btc.is_some_and(|v| v >= cfg.s.min_live_liquidation_btc)
    || evidence.live_liquidation_notional_usd.is_some_and(|v| v >= cfg.s.min_live_liquidation_notional_usd);
let unique_turnover_extreme = evidence.unique_turnover_btc.is_some_and(|v| v >= cfg.s.min_unique_turnover_btc)
    || evidence.unique_turnover_notional_usd.is_some_and(|v| v >= cfg.s.min_unique_turnover_notional_usd);
let s_confirmed = (live_liquidation_extreme || unique_turnover_extreme)
    && evidence.data_quality >= cfg.s.min_data_quality
    && evidence.confirmed_source_count >= cfg.min_confirmed_sources
    && evidence.robust_percentile.is_some_and(|p| p >= cfg.s.min_robust_percentile)
    && evidence.abs_price_move_pct.is_some_and(|p| p >= cfg.s.min_abs_price_move_pct);
```

- [ ] **Step 2: Encode A and B without allowing relative evidence alone**

A requires robust percentile/z, data quality, price movement, and either its absolute BTC or USD event floor. B uses its own lower floors. Evidence-insufficient cases return C with `ImpactGradeState::EvidenceInsufficient`.

- [ ] **Step 3: Remove the false z-score alias**

Stop passing `dynamic_multiple` as `impact_z_score`. Keep the legacy value only in `legacyImpactScore` during shadow comparison; V3 uses `RobustImpactScore::robust_z`.

- [ ] **Step 4: Add explicit reason codes**

Every assessment must include ordered codes such as `s_live_liquidation_extreme`, `s_unique_turnover_extreme`, `s_price_confirmation`, `a_historical_outlier`, `baseline_insufficient`, and `s_hard_evidence_missing`.

- [ ] **Step 5: Run boundaries and commit**

Run: `cargo test --test contract_whale_impact_grade_tests grade -- --test-threads=1`

Expected: PASS for exact below/equal/above thresholds, NaN, infinity, missing evidence, and stale evidence.

```powershell
git add src/contract_whale_monitor/impact_grade.rs src/contract_whale_monitor/detector.rs src/normalization/market_impact.rs tests/contract_whale_impact_grade_tests.rs
git commit -m "feat: enforce fail-closed contract impact grades"
```

---

### Task 6: Materialize One Idempotent Grade per Event and Version

**Files:**
- Create: `src/storage/contract_event_grade_repo.rs`
- Modify: `src/storage/mod.rs`
- Modify: `src/storage/migrations.rs`
- Modify: `src/contract_whale_monitor/persistence.rs`
- Create: `tests/contract_whale_impact_grade_persistence_tests.rs`

**Interfaces:**
- Produces: `ContractEventGradeRepo::upsert_assessment`, `get_assessment`, `list_assessments`, and `mark_alert_sent`.

- [ ] **Step 1: Add the materialized assessment table**

```sql
CREATE TABLE IF NOT EXISTS contract_event_impact_grades (
  event_id TEXT NOT NULL,
  grade_version TEXT NOT NULL,
  episode_id TEXT NOT NULL,
  symbol TEXT NOT NULL,
  grade TEXT NOT NULL CHECK(grade IN ('C','B','A','S')),
  state TEXT NOT NULL CHECK(state IN ('evidence_insufficient','provisional','confirmed')),
  reason_codes_json TEXT NOT NULL,
  evidence_json TEXT NOT NULL,
  assessed_at_ms INTEGER NOT NULL,
  discord_sent_at_ms INTEGER,
  created_at_ms INTEGER NOT NULL,
  updated_at_ms INTEGER NOT NULL,
  PRIMARY KEY(event_id, grade_version)
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_contract_event_impact_episode_version
ON contract_event_impact_grades(episode_id, grade_version);
```

- [ ] **Step 2: Use an atomic upsert that cannot duplicate alerts**

An update may replace evidence and grade while provisional. After a row becomes confirmed S and `discord_sent_at_ms` is set, replay must not clear the timestamp or produce another eligible send.

- [ ] **Step 3: Add restart and concurrency tests**

Run 20 concurrent upserts for one event/version and assert one row. Reopen SQLite and replay the event, then assert the same `episode_id`, grade, and send marker.

- [ ] **Step 4: Run and commit**

Run: `cargo test --test contract_whale_impact_grade_persistence_tests -- --test-threads=1`

Expected: PASS.

```powershell
git add src/storage/contract_event_grade_repo.rs src/storage/mod.rs src/storage/migrations.rs src/contract_whale_monitor/persistence.rs tests/contract_whale_impact_grade_persistence_tests.rs
git commit -m "feat: persist versioned contract event impact grades"
```

---

### Task 7: Make API and UI Consume One Grade; Rename Page Rank

**Files:**
- Modify: `src/core_event/final_store/final_event_store.rs`
- Modify: `src/api/contract_event_routes.rs`
- Modify: `src/api/contract_whale_routes.rs`
- Modify: `toxic-order-monitor/src/api/contractWhale.js`
- Modify: `toxic-order-monitor/src/components/ContractWhaleMonitor.jsx`
- Modify: `tests/contract_whale_routes_tests.rs`
- Modify: `toxic-order-monitor/src/tests/ContractWhaleApi.test.js`
- Modify: `toxic-order-monitor/src/tests/ContractWhaleMonitor.test.jsx`

**Interfaces:**
- Consumes: persisted `ContractEventImpactAssessment`.
- Produces: top-level `impactGrade`, `impactGradeState`, `impactGradeVersion`, `impactGradeReasons`, `impactGradeEvidence`, and `relativeRank`.

- [ ] **Step 1: Remove page-cohort values from the business grade fields**

`build_final_events_from_contract_whale_signals` may still calculate page-relative statistics, but must expose them only as:

```json
{
  "relativeRank": {
    "cohortSize": 10,
    "percentile": 81.3,
    "zScore": 0.81,
    "multiple": 1.29,
    "label": "PAGE OUTLIER RANK"
  }
}
```

- [ ] **Step 2: Flatten the persisted grade identically on every endpoint**

The contract-events list, final-events endpoint, history endpoint, websocket payload, and detail modal must return the same grade/version/reasons for a matching event ID.

- [ ] **Step 3: Change UI copy**

Display `S / SYSTEMIC SHOCK`, `A / MAJOR IMPACT`, `B / MATERIAL EVENT`, or `C / ORDINARY EVENT`. Show relative rank separately as `同页相对强度`, never adjacent as an alternate grade.

- [ ] **Step 4: Add query-invariance tests**

Fetch one event with limits 10, 50, and 100 and with/without direction filters; assert exact equality of grade, state, version, and reasons.

- [ ] **Step 5: Run and commit**

Run: `cargo test --test contract_whale_routes_tests impact_grade -- --test-threads=1`

Run: `npm test -- --run ContractWhaleApi.test.js ContractWhaleMonitor.test.jsx`

Working directory for npm: `toxic-order-monitor`

Expected: PASS.

```powershell
git add src/core_event/final_store/final_event_store.rs src/api/contract_event_routes.rs src/api/contract_whale_routes.rs toxic-order-monitor/src/api/contractWhale.js toxic-order-monitor/src/components/ContractWhaleMonitor.jsx tests/contract_whale_routes_tests.rs toxic-order-monitor/src/tests/ContractWhaleApi.test.js toxic-order-monitor/src/tests/ContractWhaleMonitor.test.jsx
git commit -m "feat: unify contract event impact grade presentation"
```

---

### Task 8: Gate Discord on Confirmed V3 A/S and Dedupe S Episodes

**Files:**
- Modify: `src/contract_whale_monitor/discord_gate.rs`
- Modify: `src/contract_whale_monitor/discord_notifier.rs`
- Modify: `src/contract_whale_monitor/config.rs`
- Modify: `config/default.toml`
- Modify: `tests/contract_whale_discord_notifier_tests.rs`

**Interfaces:**
- Consumes: materialized V3 assessment.
- Produces: one Discord decision per `episode_id + grade_version + grade`.

- [ ] **Step 1: Disable the V2 B/A/S medium override in production configuration**

Set `contract_whale_monitor.discord.impact_level_push_enabled = false`. Existing severity High/Critical/S behavior remains available.

- [ ] **Step 2: Add a V3 gate**

```rust
pub fn impact_grade_v3_discord_eligible(a: &ContractEventImpactAssessment) -> bool {
    a.state == ImpactGradeState::Confirmed
        && matches!(a.grade, ContractEventImpactGrade::A | ContractEventImpactGrade::S)
        && a.evidence.data_quality >= 80
}
```

For S, require at least one hard reason code: `s_live_liquidation_extreme` or `s_unique_turnover_extreme`.

- [ ] **Step 3: Make the Discord card evidence-first**

The title must show direction and grade. The body must show live liquidation, unique turnover, price movement, OI change, sources, grade reasons, grade version, and whether the state is provisional or confirmed. Missing values render as `证据不可用`, not zero.

- [ ] **Step 4: Add dedupe tests**

Assert one S episode generates one send across lifecycle updates, replay, restart, and page refresh. Assert Medium+legacy-S no longer bypasses the gate.

- [ ] **Step 5: Run and commit**

Run: `cargo test --test contract_whale_discord_notifier_tests -- --test-threads=1`

Expected: PASS.

```powershell
git add src/contract_whale_monitor/discord_gate.rs src/contract_whale_monitor/discord_notifier.rs src/contract_whale_monitor/config.rs config/default.toml tests/contract_whale_discord_notifier_tests.rs
git commit -m "feat: gate Discord on confirmed impact grade v3"
```

---

### Task 9: Correct Retention and Add Safe Reclassification

**Files:**
- Modify: `src/storage/contract_whale_repo.rs`
- Modify: `src/contract_whale_monitor/persistence.rs`
- Create: `scripts/impact-grade-reclassify.ps1`
- Modify: `tests/contract_whale_persistence_tests.rs`
- Modify: `tests/contract_whale_impact_grade_persistence_tests.rs`

**Interfaces:**
- Consumes: confirmed V3 grade table.
- Produces: preview/apply reclassification report and grade-aware retention.

- [ ] **Step 1: Change permanent retention to confirmed V3 S only**

Legacy A/S must not remain permanent merely because `payload_json.impactLevel` contains A or S. Retain V3 A for 365 days, B for 90 days, C for 7 days, and confirmed V3 S permanently.

- [ ] **Step 2: Implement a read-only preview command**

```powershell
New-Item -ItemType Directory -Force -Path './artifacts' | Out-Null
./scripts/impact-grade-reclassify.ps1 -DatabasePath ./data/btc-toxic-flow.sqlite -Mode Preview -GradeVersion cwm_impact_v3 -OutputPath ./artifacts/impact-grade-v3-preview.json
```

Preview output must include total rows, old/new grade matrix, rows that lose permanent protection, estimated reclaimable bytes, missing-evidence count, and SHA-256 of the report.

- [ ] **Step 3: Make mutation separately explicit**

```powershell
$impactPreviewPath = './artifacts/impact-grade-v3-preview.json'
$impactBackupPath = './data/backups/btc-toxic-flow.pre-impact-v3.sqlite'
$impactPreview = Get-Content -Raw $impactPreviewPath | ConvertFrom-Json
Copy-Item -LiteralPath './data/btc-toxic-flow.sqlite' -Destination $impactBackupPath
./scripts/impact-grade-reclassify.ps1 -DatabasePath ./data/btc-toxic-flow.sqlite -Mode Apply -GradeVersion cwm_impact_v3 -ApprovedReportHash $impactPreview.reportSha256 -BackupPath $impactBackupPath
```

The script must refuse Apply when the report hash does not match, the database path is absent, or a backup path is not provided and verified.

- [ ] **Step 4: Test retention and rollback safety**

Tests must show legacy false-S expires under normal retention, confirmed V3 S survives, A expires after 365 days, and replay does not delete the only evidence row needed by a confirmed S assessment.

- [ ] **Step 5: Run and commit**

Run: `cargo test --test contract_whale_persistence_tests retention -- --test-threads=1`

Run: `cargo test --test contract_whale_impact_grade_persistence_tests retention -- --test-threads=1`

Expected: PASS.

```powershell
git add src/storage/contract_whale_repo.rs src/contract_whale_monitor/persistence.rs scripts/impact-grade-reclassify.ps1 tests/contract_whale_persistence_tests.rs tests/contract_whale_impact_grade_persistence_tests.rs
git commit -m "fix: retain only confirmed systemic impact events permanently"
```

---

### Task 10: Build Historical Anchor Fixtures and Calibration Gate

**Files:**
- Create: `tests/fixtures/contract_whale_impact/ordinary-2026-07.json`
- Create: `tests/fixtures/contract_whale_impact/btc-2020-03-12.json`
- Create: `tests/fixtures/contract_whale_impact/btc-2025-10-10.json`
- Modify: `tests/contract_whale_impact_grade_tests.rs`
- Modify: `src/contract_whale_monitor/replay.rs`

**Interfaces:**
- Produces: deterministic replay evidence for threshold promotion.

- [ ] **Step 1: Normalize fixture schema**

Each fixture contains UTC timestamps, raw trade-flow buckets, liquidation buckets with source labels, OI snapshots, price path, source coverage, and expected episode labels. It must not contain credentials, webhook URLs, tokens, or private account data.

- [ ] **Step 2: Add positive-anchor assertions**

Both 2020-03-12 and 2025-10-10 must produce at least one confirmed S episode with a hard evidence reason and no more than one S Discord identity per continuous episode.

- [ ] **Step 3: Add negative-anchor assertions**

All audited July/August ordinary fixtures with no live liquidation and no unique-turnover evidence must produce no S. The known 975.407 BTC sample must be B or C.

- [ ] **Step 4: Add distribution acceptance**

On the ordinary fixture set, S count must be zero. A must be rarer than B, and every A must contain an absolute floor plus independent confirmation. Do not promote thresholds solely to hit a target percentage.

- [ ] **Step 5: Run and commit**

Run: `cargo test --test contract_whale_impact_grade_tests historical -- --test-threads=1`

Expected: PASS.

```powershell
git add tests/fixtures/contract_whale_impact tests/contract_whale_impact_grade_tests.rs src/contract_whale_monitor/replay.rs
git commit -m "test: calibrate impact grades against systemic BTC episodes"
```

---

### Task 11: Add Operational Metrics, Shadow Comparison, and Alerts

**Files:**
- Modify: `src/contract_whale_monitor/types.rs`
- Modify: `src/api/contract_whale_routes.rs`
- Modify: `toxic-order-monitor/src/components/ContractWhaleMonitor.jsx`
- Modify: relevant status API tests.

**Interfaces:**
- Produces: V2/V3 comparison counters and operator-visible health.

- [ ] **Step 1: Add counters**

Expose daily counts by V3 grade/state, V2-to-V3 confusion matrix, missing hard-evidence count, baseline sample count/age, S candidate count, confirmed S count, and Discord dedupe count.

- [ ] **Step 2: Add drift alarms**

Mark grade health degraded when baseline is stale, sample count is below 10,000, V3 S lacks a hard reason, or confirmed S exceeds three episodes in seven days without an operator-tagged incident window.

- [ ] **Step 3: Add an operator comparison panel**

Show legacy grade, V3 shadow grade, grade reasons, and evidence availability. The panel is read-only and must clearly label V2 as legacy.

- [ ] **Step 4: Run status/UI tests and commit**

Run: `cargo test --test status_api_tests -- --test-threads=1`

Run: `npm test -- --run ContractWhaleMonitor.test.jsx`

Working directory for npm: `toxic-order-monitor`

Expected: PASS.

```powershell
git add src/contract_whale_monitor/types.rs src/api/contract_whale_routes.rs toxic-order-monitor/src/components/ContractWhaleMonitor.jsx tests/status_api_tests.rs toxic-order-monitor/src/tests/ContractWhaleMonitor.test.jsx
git commit -m "feat: expose impact grade v3 shadow diagnostics"
```

---

### Task 12: Full Verification, Staged Rollout, and Rollback

**Files:**
- Modify only if validation exposes defects in files already listed above.

**Interfaces:**
- Produces: release evidence and rollback decision.

- [ ] **Step 1: Run complete local verification**

```powershell
cargo fmt --all -- --check
cargo check --all-targets
cargo test --lib -- --test-threads=1
cargo test --test contract_whale_impact_grade_tests -- --test-threads=1
cargo test --test contract_whale_impact_grade_persistence_tests -- --test-threads=1
cargo test --test contract_whale_monitor_tests -- --test-threads=1
cargo test --test contract_whale_routes_tests -- --test-threads=1
cargo test --test contract_whale_discord_notifier_tests -- --test-threads=1
npm test -- --run
npm run build
```

Run npm commands from `toxic-order-monitor`. Expected: all commands exit 0.

- [ ] **Step 2: Deploy shadow mode only**

Keep `impact_grade_v3.shadow_mode=true`, V3 Discord disabled, and V2 impact override disabled. Restart backend and verify container health, API response consistency, grade diagnostics, and zero new V2 false-S impact pushes.

- [ ] **Step 3: Observe at least seven complete days**

Acceptance requires no grade changes from filter/limit variations, no S without hard evidence, no duplicate S episode identity, healthy baselines, and reviewed V2/V3 comparison output.

- [ ] **Step 4: Generate and approve the reclassification preview**

Back up the SQLite database, run Preview, archive the report/hash, and review every row proposed as confirmed S plus a sample of A/B/C downgrades.

- [ ] **Step 5: Enable V3 A delivery first**

Set V3 A delivery enabled while keeping S delivery shadow-only for 24 hours. Verify dedupe, evidence card content, and error/retry metrics.

- [ ] **Step 6: Enable confirmed V3 S delivery**

Enable only after historical anchors pass and the seven-day shadow gate is accepted. Keep the feature flag available for immediate rollback.

- [ ] **Step 7: Rollback boundary**

Rollback sets V3 delivery off and restores API display to the last persisted V3 assessment; it must not restore V2 impact-based Discord override or delete V3 tables. Database mutation rollback restores the verified pre-apply backup.

- [ ] **Step 8: Final commit and release evidence**

```powershell
git status --short
git diff --check HEAD~1
git log --oneline -12
```

Expected: only known user changes remain unstaged, no whitespace errors, and one reviewable commit per task.

---

## Final Acceptance Gate

- [ ] 2020-03-12 positive anchor produces confirmed S.
- [ ] 2025-10-10 positive anchor produces confirmed S.
- [ ] The audited 975.407 BTC / zero-liquidation / 0.2077% event is not S.
- [ ] No event becomes S when both live liquidation and unique turnover are unavailable.
- [ ] Inferred liquidation alone never produces S.
- [ ] Same event has identical grade across list, detail, history, websocket, pagination, and filters.
- [ ] Page-relative rank is visibly separate and cannot control Discord or retention.
- [ ] S card displays hard evidence and one deterministic episode identity.
- [ ] One episode sends at most one confirmed S notification.
- [ ] Only confirmed V3 S is permanent; legacy false-S is eligible for normal retention.
- [ ] Reclassification is preview-first, hash-approved, backed up, and recoverable.
- [ ] Full Rust and frontend validation passes.
- [ ] Production rollout begins in shadow mode and has a tested feature-flag rollback.

## Explicit Non-Goals

- No automated trading or order execution.
- No account-level exchange credentials or private endpoints.
- No AI/LLM override of deterministic hard S gates.
- No page-relative ranking used as a risk or alert decision.
- No direct production database rewrite without preview, backup, report hash, and operator approval.
