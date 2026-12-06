# Contract strategy practicality fixes — Implementation Plan

> For agentic workers: use subagent-driven-development, sequential task implementation and independent review. User approval is the request “帮我修复优化” following the strategy review. Do not commit automatically.

**Goal:** Resolve confirmed monitoring correctness and misleading decision semantics, improve bounded read availability and independent risk evidence, preserving read-only behavior and existing grade subscriptions.

**Architecture:** Small changes to the existing Rust projections, risk gates and React displays. Reuse stored episodes and observed metrics; never invent structure, timestamps, account identities or profitable backtests. No new execution paths, new alert periods, or threshold broadening without validation.

**Tech Stack:** Rust 2021/Cargo, Tokio/Axum/SQLite; React 19, Vite 7, npm/Vitest.

## Global Constraints

- `readOnly=true`, `executionEnabled=false`; do not enable trading or deploy automatically.
- BTC/ETH C remains display-only. Altcoin Discord remains S-only. Canonical event importance is separate from direction quality.
- Preserve prior dirty changes. Baseline lives at `D:/DevWorkspaces/Documents/有毒订单监控-rs/.runtime/strategy-fix-20261004/baseline`; compare this task against that baseline, not HEAD alone.
- Current branch `codex/main-force-behavior-v4` is already a development branch. Do not commit, reset, clean, or replace the checkout.
- Rust builds/tests run sequentially with `-j 1`; record red and green evidence. Do not expose credentials or send synthetic Discord messages.
- Use current public metric lineage and explicit unknown/stale states. No historical replay as fresh evidence, no execution controls.
- Empirical profitability and natural Discord receipt remain independent acceptance stages, not claims from passing tests.

### Task 1: Direction/reference semantics

Files: `src/contract_whale_monitor/trading/bias.rs`, `trading/mod.rs`; `toxic-order-monitor/src/components/ContractWhaleMonitor.jsx`; related Rust and Vitest regression tests.

Interfaces: keep current response fields and wire compatibility; `derive_market_bias(&[ContractWhaleTradingSetup]) -> MarketBiasSnapshot` and reference price constructors. Display confidence as rule/evidence strength, never empirical win probability.

- [x] Add tests first for equal and near-equal opposing scores -> NEUTRAL/0, weak dominant evidence -> confidence below existing 35 floor, single setup score=70/confidence=70 -> no artificial 100.

```rust
let result = derive_market_bias(&[
    ContractWhaleTradingSetup { direction_bias: "BULLISH_BIAS".into(), score: 80, confidence: 80, ..Default::default() },
    ContractWhaleTradingSetup { direction_bias: "BEARISH_BIAS".into(), score: 80, confidence: 80, ..Default::default() },
]);
assert_eq!(result.market_bias, "NEUTRAL");
assert_eq!(result.confidence, 0);
```

- [x] Observe red; implement a neutral band when the absolute directional score gap / total <= 0.10, otherwise multiply that relative gap by score-weighted input rule confidence. No minimum confidence floor. Reasons identify rule evidence and state this is not win rate.
- [x] Test nonfinite/nonpositive anchors and price moves; choose finite positive anchor or return unavailable/default reference. Keep estimates honestly labelled as reference risk bands and heuristic boundaries, with no claim of measured absorption/support.
- [x] UI rule strengths render `/100`, label rule/evidence strength; reference bands clearly say estimated and require confirmation. Add one focused display regression.
- [x] Run `cargo test -j 1 --lib contract_whale_monitor::trading -- --test-threads=1`, relevant route tests, and `npm test -- --run src/tests/ContractWhaleMonitor.test.jsx`.
- [x] Generate task-only diff and independent review; resolve material findings before completion.

### Task 2: Economic directional gate and honest prediction provenance

Files: `src/contract_whale_monitor/impact_v4_2_gate.rs`, `impact_gate_calibration_tests.rs`, `impact_v4_2.rs`; relevant prediction/UI tests if a consumer uses provenance strings.

Interfaces: append serialized net-edge diagnostics with defaults for old persisted payloads; preserve episode cutoff, dedupe, coverage and daily budget. Keep event-tape notifications independent of economic directional gating.

- [x] Add red fixtures with enough eligible independent outcomes: 100% +1bps but 15bps cost, 60% small wins/40% large losses, invalid costs, and genuinely positive payoff after cost.
- [x] Calculate weighted net outcomes using a finite nonnegative declared cost. Require positive weighted net mean and median in addition to existing counts/accuracy/quality/coverage. If not satisfied, return an explicit `net_edge_not_established` or invalid-cost reason and never allow canary to override it.
- [x] Version gate state so old opens cannot survive changed criteria; retain delivery budget across versions. Persist and expose net statistics as observational, not executed PnL or OOS validation.
- [x] Rename `historical_validated` provenance to `historical_observed`; mark model-only probabilities as uncalibrated rather than win rates. Do not set production-ready true or fabricate walk-forward validation.
- [x] Run targeted calibration/gate tests sequentially, then review task-only diff.

### Task 3: Event read contention and scope clarity

Files: `src/api/contract_event_projection_runtime.rs`, `contract_event_routes.rs`, `contract_whale_routes.rs`; associated tests; frontend API scope preservation and global diagnostic labels if consumed.

Interfaces: preserve fresh/stale/unavailable states and existing projection keys. Expose global scope explicitly on global diagnostic endpoints; do not claim symbol filtering if not implemented.

- [x] Read runtime scheduling and capture safe read timings/error codes; reproduce cold requests sharing two worker slots and duplicate waiter coalescing.
- [x] Scheduling diagnosis corrected: existing semaphore already queues keys and coalesces waiters. Retain its limits; do not implement a redundant queue or raise the timeout/concurrency to hide cost. Current read-only profiles: BTC cold requests time out at 4s, ETH ~3.2-3.4s; indexed flow/OI queries take tens of milliseconds; repeated canonical-grade resolver queries cost ~430ms for 30 source rows, and the projection resolves the same source again after final-event construction.
- [x] Add a red regression for request-local canonical assessment reuse across signal/final-event stages. Reuse only an exact identity including grade version, symbol, original signal ID, lifecycle ID, merged aliases, window and threshold profile; never share across requests or trust stale source grades. Retain canonical direct-origin precedence and fail-closed unavailable results. Verify that changed windows/profiles/aliases do not share results.
- [x] Implement the bounded request-local reuse and safe stage timing instrumentation; preserve 30s fresh TTL, 300s stale TTL, 4s budget, two running jobs and no side effects from GET. Keep existing concurrency/coalescing tests; report live timeout recovery as unverified until released and sampled.
- [x] Add explicit `scope=global` / scope metadata for handlers that ignore symbol, preserve it through frontend API extraction, and label the global gate/diagnostic panel as a global summary instead of implying it belongs only to the selected asset. Describe cohort OPEN as sample/economic eligibility, with actual alerts still subject to the shared daily budget and independent delivery gates. Preserve symbol-separated item payloads. Avoid a broad database rewrite.
- [x] Run projection runtime and HTTP regression tests. Validate busy/timeout/stale preservation, cancellation and no unbounded queue.
- [x] Review the task-only diff.

### Task 4: Independent TOF evidence and short-toxic explanations

Files: `src/api/discord_notification_routes.rs`, `src/runtime/tof_metrics.rs`, toxic evidence diagnostics; focused tests and operator documentation.

Interfaces: keep thresholds VPIN=70, relative VPIN=90, TOF=75, existing bucket/freshness/quality/dedupe. Distinguish trade hazard from observed book hazard through current metric-specific lineage.

- [x] Add red test: raw+relative VPIN alone cannot count as two independent evidence families. Add positive/negative cases using valid, stale and unavailable book metrics.
- [x] Require trade anomaly (absolute or relative VPIN at its existing threshold) plus separately observed book risk. Reuse current short-toxic evidence thresholds: depth withdrawal >=60, or spread widening score >=55 / spread >=5bps. Require metric-specific observed/calculated-from-observed, available, fresh, alert-eligible lineage and valid values. The existing spread score is normalized absolute spread, not measured change against a historical baseline: describe it as observed wide spread, not a measured expansion rate. TOF >=75 remains a composite risk reason, never independent confirmation of its own trade inputs. Document exact conditions.
- [x] Retain real closed-hour freshness. Add an explicit diagnostic explaining hour context absent/expired and why squeeze score 79 is display-only at the current gate; do not promote new 5m/15m high-risk alerts without validated rules.
- [x] Run relevant TOF notification/quality tests; do not send test messages. Review task-only diff.

### Task 5: Honest liquidation proxy and altcoin burst/data semantics

Files: `src/liquidation_cascade_predictor.rs`, associated tests/UI; `services/alt-anomaly/src/engine.rs`, `collector.rs`, `runtime.rs`, related tests and notifications only if necessary.

Interfaces: preserve read-only liquidation API and S-only alt eligibility. A missing measured depth baseline remains unknown, not manufactured gap=0/fresh confidence.

- [x] Add red regression showing active side fraction is not a volume spike and book imbalance is not measured depth loss. Make API feature basis explicit and avoid forecasting calibrated probabilities from those substitutes.
- [x] Use existing observed depth-withdrawal inputs when causally available; otherwise mark proxy fields unavailable/unsupported, without inventing thresholds or source data.
- [x] Confirm/test the already-present `market_wide` machine-readable flag, preserving S grade eligibility; do not duplicate it. Ensure historical loss counters do not falsely imply current continuous loss: expose explicit cumulative loss scope and current freshness/backpressure/unknown-completeness diagnostics based on actual collector observations. Do not clear unresolved degradation without evidence of recovered window completeness.
- [x] Maintain existing budgets, durable dedupe and unknown delivery behavior. No new notification class or routing endpoint.
- [x] Run relevant liquidation/alt tests and review task-only diff.

### Task 6: Integration verification and release artifact

- [x] Complete finite reference-price and honest estimate semantics in the live desk's independent intelligence builders (`signal_compression.rs`, `opportunity.rs`, `liquidity.rs`) identified during Task 1; share finite helpers where appropriate and test the actual live paths. Do not leave fixes isolated to the alternative trading endpoint.
- [x] Run relevant backend safety, grade routing, projection, economic gate, TOF and liquidation tests sequentially; frontend targeted tests and `npm run build`.
- [x] Run targeted rustfmt on changed Rust files and `cargo check -j 1`. Preserve unrelated formatting and existing failures with evidence.
- [x] Produce one broad review package against the saved baseline and obtain independent review. Fix material issues and rerun only affected checks.
- [x] Write final audit recording changed behavior, red/green results, unresolved empirical validation and rollout/rollback scope. Prepare concrete release files without deploying until deployment authorization applies.

No task includes creating a profitable strategy by assertion. New shorter-period signals, structural entry rules and multi-venue expansion remain research tasks requiring separate frozen rules and shadow validation.
