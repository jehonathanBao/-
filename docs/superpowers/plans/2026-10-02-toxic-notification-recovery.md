# Toxic notification recovery implementation plan

**Goal:** Repair the missing live evidence path for existing short-toxic rules; handle TOF alert calibration separately according to the user's pending preference.

**Architecture:** Add a bounded, read-only closed-hour source for the existing BTC structural detector. Preserve raw OHLC and quantities without creating a synthetic rolling FlowWindow. The canonical fusion builder consumes that source and verifies it together with fresh live inputs. Existing notification routing, thresholds and delivery controls remain in force.

**Tech Stack:** Rust, Tokio, Reqwest, existing Axum state and Discord gate, offline Linux build.

## Constraints

- Source baseline: live `orderflow-sparse-20260927`; work in `.runtime/toxic-evidence-20261002-r3/source`.
- Do not publish unrelated dirty-checkout files or commit.
- BTC Binance closed-hour source only, with no user URL, credentials, trading or execution capability.
- No startup replay, synthetic Discord test or historic notification.
- Keep hourly Delta threshold 2000 BTC and short-toxic score/confidence/quality gates 80/70/70.
- Await the user's choice before changing TOF alert policy.

## Task 1: Closed-hour evidence

Files: `src/toxicity/closed_hour_evidence.rs`, `src/toxicity/mod.rs`.

- [x] Write a failing parser/real-field regression and rejection cases.
- [x] Verify failure, then implement strict parsing: interval endpoints, closure/freshness/session boundary, finite prices, OHLC consistency, volumes/quotes/counts.
- [x] Generate the existing OneHourDeltaBuy/SellDominant type with true candle time and fields; preserve missing markout as missing.
- [x] Add a single-candle cache with bounded fixed-origin GET, timeout, lifecycle reset, and no old-timestamp refresh.
- [x] Test stale, future, startup, missing, malformed and low-Delta inputs.

## Task 2: Canonical integration

Files: `src/app.rs`, `src/toxicity/toxic_signal_quality.rs`, `src/api/toxic_quality_scorecard_routes.rs`, `tests/toxic_signal_fusion_tests.rs`.

- [x] Start/stop the source with monitoring and read it through AppState.
- [x] Append validated hourly active evidence before structural/fusion evaluation.
- [x] Validate source identity and source-linked fields. Continue requiring fresh market/trade/book inputs; never award full multi-venue quality to a Binance-only hour.
- [x] Replace the artificial one-hour FlowWindow end-to-end fixture with real-format closed-hour evidence plus the normal 5-second window.
- [x] Verify existing high-score routes and reject stale/foreign/missing dependencies without relaxing gates.

## Task 3: TOF policy (pending preference)

- [x] Separate direct TOF from fusion; inspect runtime flags, current inputs and retained VPIN buckets.
- [x] Confirm lowering only the absolute VPIN cutoff does not resolve the joint-condition mismatch in available samples.
- [ ] If the user selects calibration, fix exact flow/withdrawal/sweep confirmation boundaries and test them before enabling that policy. Otherwise preserve existing strict rules.

## Task 4: Verify and release

- [x] Run targeted RED/GREEN checks and relevant full existing regressions on Windows and Linux: 325 passed on each platform.
- [x] Request independent code review and resolve important findings.
- [x] Package a fixed source manifest and build offline with bounded resources.
- [x] Verify source/config/container identity, preserve rollback image, activate only the backend.
- [x] Check health/readiness and fresh market data. The new source observed the first post-start closed hour at 19:00:10. Twelve rounds of gate/API diagnostics plus a post-hour read had no natural candidate; actual delivery remains unverified.
- [x] Record activation and distinguish engineering verification from natural Discord delivery evidence in the audit. TOF policy remains pending the user's choice.
