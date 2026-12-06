# Anonymous Behavior Hunter Implementation Plan

**Goal:** Add independent two-sided passive discovery and causal online case histories to the BTC read-only monitor.

**Architecture:** Keep formal V1 ownership. New side evidence feeds the existing V2 shadow process; the observation worker persists immutable source snapshots, bounded passive diagnostics and case transitions. Existing read API exposes optional blocks and the UI renders their freshness independently.

**Tech Stack:** Rust, Tokio, SQLite, React, Vitest; no new dependencies.

## Constraints

No trade execution, new Discord routing, automatic commit, credential/config edits, synthetic live samples or blanket dirty-workspace deployment. Server baseline is active R5. Only one Cargo process at a time. Existing user changes are preserved.

## Tasks

- [x] Write failing balanced-flow passive tests; implement side evidence, independent carrier factory and source-volume reconciliation. Preserve legacy passive contract tests.
- [x] Write failing separated-window and A→B→A tests; implement V2 temporal continuity and immutable online case transitions. No future or preboot observations.
- [x] Integrate discovery in the single observation worker, with independent minute progress, immutable source insertion and bounded diagnostics. Verify retries, disabled flags and read-only GET.
- [x] Add optional strict frontend projections and Chinese hunter diagnostics/case timeline. Test empty, malformed, bilateral and expired data.
- [x] Run relevant regression suites, builds and focused correctness/security/performance review; repair findings.
- [x] Freeze approved deltas over fresh authoritative source: R5→R6c major features, then fresh947-file R6c→R6d exact6-file corrective delta. Server854 backend/270 frontend PASS, optimized build and guarded activation PASS; natural60s paired windows advance at99.8% coverage, source/cases observed; browser screenshot saved.
- [x] Record engineering, initial runtime rejection and final natural pairing evidence separately from unvalidated prospective directional efficacy in the audit report.

Primary files: `passive_execution.rs`, new `passive_discovery.rs`, `detector.rs`, `execution_process.rs`, new `hunter_case_ledger.rs`, new `hunter_observer.rs`, `behavior_evaluation_runtime.rs`, `app.rs`, `monitor_usefulness_routes.rs`; existing usefulness frontend plus focused new hunter component/tests. Test with `cargo test -j 1 --test passive_discovery_tests`, `--test contract_execution_continuity_tests`, `--test hunter_case_ledger_tests`, `--test hunter_observer_tests`, and the related existing behavior/passive/API suites. Frontend uses `npm test -- --run <selected tests>` and `npm run build`.
