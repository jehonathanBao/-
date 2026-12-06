# Order-flow behavior implementation plan

The user approved implementation of `docs/audits/2026-10-18-orderflow-main-force-scientific-review.md` with “修复实现”. Execute in the existing `codex/main-force-behavior-v4` feature checkout; preserve its dirty baseline using `.runtime/orderflow-behavior-implementation-20261018/before/`. No commits, deployment, configuration changes, trading, or synthetic notifications.

## Design and acceptance

Retain anonymous execution hypotheses, separate observed behavior from future opportunity, and retain uncalibrated/shadow semantics. Fix production data paths rather than assigning new letters. Reuse current detectors and storage, introducing small pure modules for continuous market validation and phase outcomes. Current alert channels, C suppression, altcoin S-only, and read-only execution boundaries remain.

- [x] Correct outcome status: price availability and directional applicability are independent; unknown direction with real prices retains unsigned outcomes and never enters a directional calibration cohort.
- [x] Give persistent execution its own price-response contract, using closed-window evidence and declared volatility thresholds rather than the legacy 60% extreme-tape classification. Preserve missing/contradictory-source gates.
- [x] Produce sampled forced-flow candidates from matching flow/liquidation windows in the actual producer, with source-owned evidence; never fabricate forced volume from OI or price moves.
- [x] Add continuous, timestamped market-path validation of existing processes. Freeze observed ranges before subsequent confirmation/invalidations; missing/stale paths suppress present-tense direction. Breakout-failure labels require an observed break and later reentry. Historical grades remain immutable.
- [x] Correct actor/position wording and legacy liquidity labels; add bounded handling of out-of-order trade/book observations and distinguish observed activity-slot coverage from feed completeness.
- [x] Persist immutable first-observed/confirmed/delivered phase anchors and suppressed candidates. Evaluate 1/5/15 minute sampled paths from the phase time, retaining pending/unknown/no-direction separately. Use a named public reference source; never substitute event VWAP for a later anchor or backfill delivered phases.
- [x] Provide an offline, read-only comparison entrypoint with explicit time splits, episode/label-overlap handling, simple volume/momentum controls, and all candidate denominators. No predictive promotion based on unit tests or historical reclassification.
- [x] Integrate the evidence into read-only API/UI; use existing layouts and no execution buttons. Run targeted RED/GREEN tests, relevant Rust regressions, frontend tests/build, and independent final review. Record exact evidence and remaining forward-validation limits.

Local engineering gates completed: Rust 733/733 (317 library plus 416 integration), frontend 157/157 plus final component rerun 24/24, Python comparison 8/8, and frontend build. See `docs/audits/2026-10-18-orderflow-behavior-implementation.md` for logs, scope and limitations. Component ablation and independent future/holdout validation remain research work; the new chain stays shadow/unvalidated. No server deployment was performed.

Subsequent explicit user authorization to sync was completed as `orderflow-behavior-20261018-r2`. Production verification exposed and corrected the BTC-PERP input mismatch using an actual rolling-flow regression. The final server matrix passed 733 tests; frontend 162 tests and 37 unchanged static assets were verified, and two live samples proved natural ledger writes and advancing trade/price sources. See `docs/audits/2026-10-18-orderflow-behavior-server-sync.md`. This does not promote predictive validity.

## Test protocol

For each task, first add concrete positive/negative counterexamples, run the existing test runner and preserve the failing output. Implement only the required behavior, then rerun. Include moderate persistent imbalance with real price acceptance, no-price/flat/adverse prices, real producer liquidation reachability, stale/future/duplicate/overlapping sources, continuous invalidation without a new whale print, no breakout without a prior boundary crossing, immutable phase anchors, restart/idempotence, and missing-price/no-direction distinctions.

Rust: `cargo test -j 1 --lib` plus affected named integration targets, serial test threads for time-sensitive SQLite/API tests. Frontend: existing `npm test -- --run <targets>` then build; broaden to its existing full gate when integrated. Use the installed MSVC environment and single build job. No live exchange/private-account test or Discord message is needed.

## Execution

Use fresh bounded implementer/reviewer subtasks where helpful, with file ownership and baseline diff packages. Shared Rust builds are serialized. Review findings are fixed before acceptance. Full live forward validation requires future natural samples and is explicitly separate from engineering completion.
