# R32 Maintenance Write Lease Implementation Plan

> **For agentic workers:** Use executing-plans and test-driven-development; obtain independent review before release. No automatic commit.

**Goal:** Reduce repeated connection initialization inside the existing synchronous grading backfill without changing its results, transaction boundaries, realtime arbitration or notification policy.

**Architecture:** One private job clone holds separate read and write slots. Each write still acquires and releases the original writer mutex and commits its own original transaction. Only successful autocommit connections may survive an operation; failures, panic and unfinished transactions close before unlock, preserving original return values. The clone cannot escape its blocking job; deadline/research/realtime paths retain fresh connections.

**Tech Stack:** Rust, rusqlite, Tokio, existing frozen Cargo dependencies.

## Global Constraints

- Read-only public monitoring; no accounts, trading, execution buttons or new feeds.
- BTC B candidate / A-S independently confirmed / C no new push; ETH unchanged, alt S-only.
- Preserve prior failed windows; R31 remains rejected. No gate relaxation, stitched windows or chance reruns.
- No resource/configuration/dependency/other-service changes. Root alone runs Cargo and deployment.
- Actual 20-second attribution: 925 opens, 272 directly from maintenance persistence. Shared materialize callers cannot all be attributed to maintenance.
- Source scope: sqlite.rs, writer_diagnostics.rs, persistence.rs, one focused sqlite test module. No generic connection pool or generation-cache redesign.

### Task 1: Freeze parent and demonstrate missing behavior

- [x] Read-only verify live R31 identity and stopped observer; archive exact parent files.
- [x] Add test-only total successful connection counter; retain existing read counter meaning.
- [x] Run actual backfill with many independently seeded episodes and require at most one read plus one write connection per job. Preserve genuine failing log before implementation.

### Task 2: Implement the audited private job lease

- [x] Add job constructor used only by backfill; separate nonblocking write slot, busy fallback and poison discard.
- [x] Share lifecycle plumbing for the two existing ordinary write methods, preserving SQL, callback/commit error propagation and close-before-unlock on failure.
- [x] Retain only Ok plus autocommit. Bare callback Ok with an open transaction must still return Ok after close rollback, as before.
- [x] Add truthful retained_beyond_unlock diagnostic; no invented per-operation close time. Existing normal/research entrypoints unchanged.
- [x] Run focused RED/GREEN and same-input complete persisted-row comparisons; verify a second job opens a new connection.

### Task 3: Verify failure, isolation and realtime races

- [x] Exercise bare-write partial prefix, transaction rollback, deferred-constraint commit failure, panic and unfinished-transaction success; require discarded connections and truthful close diagnostics.
- [x] Interleave actual independent realtime writes between lease operations; preserve newer grade/receipt arbitration and original transaction boundaries.
- [x] Check busy-slot fallback, query-only reads, original realtime/deadline/research isolation and real job-exit connection close.
- [x] Independent review, fix findings, then run existing serial 47-group suite once final source is frozen.

### Task 4: Consolidated deployment and acceptance

- [x] Review scoped release/rollback evidence and scripts before one build. Verify current R31 parent and historical failure hashes.
- [x] Run exact frozen server tests and build; activate only after passing artifacts and rollback checks.
- [ ] Run unchanged readiness and one independent 1800-second formal window. Stop only on reviewed irreversible failure, preserve partial failure.
- [ ] Only after accepted window: collect evidence, actual production UI QA, complete documentation and mark goal complete. Forward strategy effectiveness remains unvalidated until natural data matures.
