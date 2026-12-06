# R33 Single-Cycle Cohort Implementation Plan

> **For agentic workers:** Use executing-plans and test-driven-development. Root owns Cargo and release. Obtain independent review; no automatic commit.

**Goal:** Implement the already approved T1 reuse of bounded immutable inputs without recomputing the same causal fingerprints or cloning full source/process payloads between the compatibility projection and trader context.

**Architecture:** One private, per-cycle owned cohort retains exact source order and complete causal fingerprints/keys. The historical builder and context consume the same immutable allocation. Source preparation, handoff and context remain inside the original source-start deadline; no work or metric is moved outside the measured producer. No cross-cycle cache, reusable connection or new persistence queue.

**Tech Stack:** Existing Rust, Arc, serde_json and sha2 dependencies; existing blocking-worker boundary.

## Global Constraints

- Original T0–T9 taskbook remains authoritative; this is an equivalent T1 performance correction under existing implementation authorization.
- Public read-only monitoring; BTC B candidate / A-S independently confirmed / C no new push; ETH unchanged; alt S-only.
- Original complete 4h cohort, 2248 combined rows, 32MiB reserialized-structure limit, exact identity conflict semantics and all case member/knownAt constraints remain.
- Preserve boot-scoped BEV vs full-horizon display distinction. Reuse BEV processes only under the original exact source/fingerprint comparison, including original order and conservative write-time invalidation.
- Compare full fingerprint strings, not hashes alone. Keys are derived internally from immutable sources; callers cannot supply an arbitrary row/key association.
- Durable intake, quota checks, firstObserved time/price, research capture, baseline/archive writes and failure semantics remain on their existing path.
- Preserve original inherited 1sec deadline, 500ms producer gate, 15sec expiry and all formal workload/gates. Failed R30/R31/R32 windows remain failed.
- No resources, dependencies, configurations, other services or database schema changes. No source edits during Cargo/build/formal.

## Evidence and alternatives

- R32 actual formal rejected at610.10sec: 5 stale context responses; producer p95 1023ms. Lossless244/244 sampler and source123/123 fresh do not make the run accepted.
- Measured failure phases vary across source, cohort, capacity and archive. Immutable reuse is supported by direct duplicate-call evidence, not a claim that it alone will reach500ms.
- Two bounded post-failure20sec read-only host samples show no CPU quota throttling, OOM, VM steal or sustained target I/O pressure. They are not equivalent to the earlier load window and cannot rule out transient infrastructure latency.
- Independent reviewer recommends per-cycle immutable reuse first. Asynchronous intake/archive is rejected for this patch: it could hide research backlog or unknown new cohorts behind a fresh old display. Connection reuse is rejected for this patch: existing deadline cancellation can race a later operation.

### Task 1: Freeze parent and reproduce duplicate work

- [x] Archive exact current parent source files and SHA256 before app edits; retain R32 failure and host observation hashes.
- [x] Add test-only identity-derivation/clone witnesses, then exercise the real source-read → context handoff with production-equivalent cohort inputs. Require one identity preparation and no whole-cohort/process clone; retain genuine RED output.
- [ ] Keep a test adapter for the original algorithm so complete process/context and persisted rows can be compared on the same input.

### Task 2: Single-cycle immutable reuse

- [x] Introduce a private owned cohort with exact source order, full fingerprint/key association and original cutoff. Keep per-source context validation and byte serialization at their original context phase; do not let context-only rejection reject the compatibility display.
- [x] Add an internal builder entrypoint that consumes prepared original identities; public existing builder behavior is unchanged.
- [x] Preserve the distinct fingerprint in behavior_process.rs for adapted legacy copies. Only execution_process.rs original-evidence fingerprint derivation may reuse the prepared value.
- [x] Hand off Arc-backed sources and processes. Legacy metadata retains its original formal row slice and execution contents; no boot/full-horizon substitution.
- [x] Context standalone schedule retains validation; prepared handoff verifies its cutoff and keeps original end/source elapsed in metrics.

### Task 3: Equivalence and measured go/no-go

- [ ] Full2248-row and exact byte-boundary comparisons; complete fingerprints, processes, context and all persisted rows, not selected fields.
- [ ] Cover preboot histories, conflicting same IDs, late middle member, missing member, knownAt=cutoff and expired source/handoff deadline. Preserve existing forced-write-defer and recovery tests.
- [x] Test mutation-sensitive identity decorations and immutable-source ownership; no caller can forge a key.
- [ ] Measure interleaved same-input cost and eliminated derivation/clone counts. Initial single-pair debug comparison saves35ms (530240→495171us), with4496→2248 derivations and identical full source/process/key/byte results; this alone does NOT justify release. Repeated interleaved/actual-production comparison remains unproven.
- [ ] Independent review and existing relevant focused groups, then one frozen full47-group suite if release is justified.

### Task 4: Consolidated server verification only if justified

- [ ] Review exact scoped release/source/rollback scripts against actual live R32 parent; preserve all failed windows.
- [ ] One server build/tests, strict readiness and unchanged1800sec formal window. No chance reruns.
- [ ] Only after real PASS: collector/admission evidence, actual production UI QA, delivery records and complete T0–T9 requirements audit. Natural strategy evidence remains pending/unvalidated as applicable.

## Actual checkpoint

- Focused RED: genuine original-source allocation mismatch; initial compile-only fixture failure retained separately.
- Focused GREEN2:4passed/0failed, full2248cohort13,644,250canonicalbytes. GREEN1 was a compile-only Cow getter mismatch, fixed through existing key() getter; no dependency/toolchain change.
- Existing runtime isolation18 + queue7 passed on the same source. These include original member admission, real write deferral/recovery, source/clock/budget expiry and writer isolation. They do not replace new Prepared-path complete context/namespace A/B or exact32MiB boundaries.
- Real-input read capture timed out in SSH transport at90sec; no sample accepted. A subsequent read-only process check found zero remaining python3-u- candidates. No unchanged rerun, fake actual-data benchmark or success claim.
- No R33 server upload/build/activation/formal acceptance. Further cost attribution must precede deciding another expensive release; live R32 remains rejected for T9.
