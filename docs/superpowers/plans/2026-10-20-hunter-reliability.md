# Hunter Reliability Implementation Plan

**Goal:** Correct delayed discovery windows, dense-history process continuity and shared-writer contention without changing formal alert policy.

**Architecture:** Extend only the discovery tracker retention; load a complete bounded four-hour source cohort; separate read/compute work from serialized writes and batch outcome updates. Preserve real first-known timestamps and explicit unknown outcomes.

**Tech Stack:** Rust, Tokio, rusqlite, existing Python read-only research tools. No new dependency.

## Constraints

No automatic commits, secret/config changes, synthetic live input, execution paths or Discord policy migration. Preserve the dirty workspace. One Cargo process at a time. User's implementation approval covers the preceding assessment and this focused plan; execute inline.

- [ ] Verify current authoritative backend source, production counters and bounded read-only query plans; record the baseline.
- [ ] Add delayed 300s discovery regression tests; demonstrate failure; implement discovery-only bounded retention; verify legacy isolation.
- [ ] Add dense four-hour history regression; demonstrate the 240-row truncation; implement bounded complete source loading and truthful overflow handling.
- [ ] Add regressions for read/compute outside the writer, durable buffered sampling and outcome atomicity; implement shorter writer transactions and timing diagnostics.
- [ ] Add direction-consistent $500 evaluation evidence and run the existing same-budget and case-review analysis without mixing versions or excluding unknowns.
- [ ] Run relevant regression suites and review correctness, time causality, memory/query bounds and notification isolation.
- [ ] Freeze exact reviewed delta over fresh server source; isolated backend verification/build; guarded backend-only deployment and actual runtime checks.
- [ ] Record tested behavior, remaining limits and runtime/prediction evidence separately.
