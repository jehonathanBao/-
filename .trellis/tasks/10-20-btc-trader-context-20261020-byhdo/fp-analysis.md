# First-principles investigation: completion time and research freshness

Requested by the user after prolonged delivery. The full T0–T9 goal and original acceptance gates remain unchanged. Current research production is R30 source plus R31 one-core quota; R38 backend/frontend stay unchanged. R25 was rejected, R26 remains staged only; do not return to native serializer micro-experiments. Full results and next capacity-only design boundary: `docs/audits/2026-10-23-delivery-delay-root-cause.md`.

R33 checkpoint: native SQLite borrowed-handle feasibility5 Linux tests and single-operation conservative-bound16 Linux tests passed in isolated fixtures; both actual owners terminal and owned containers removed, production identity guards unchanged. These are capacity proof experiments, not serializer work or production quota authorization. First noexec infrastructure failure remains recorded. No production Rust changed. Cross-task cache is deferred; actual file lifetime is tied to the same live connection and a closed SQL sequence, with no raw main/SHM open-close.

Recomputed25-sample whole-path evidence: source+queue+blocking p95867ms (blocking alone625); capacity_preflight p95336 is inside intake. archive_read p95131 is business data and archive_write is0 because intake always deferred. Counterfactually removing all capacity time still yields554ms p95, but contention changes and newly admitted work prevent treating that as a hard bound or performance prediction. Optimize the full admitted path and ledger phases, not only the visible rejection. Preserve complete business input/cutoff/coverage.

Effective R38 build wrapper separates frontend/backend; the older generic helper is not evidence of duplicate actual backend compilation. Actual fixed-image builder removes the container without persisting newly produced target cache, CARGO_INCREMENTAL=0. This is a verified structural limitation, not a measured attribution of the20m58s release compile. Do not change profile/resources/cache without a concrete tested release-control design. No full application rebuild was needed for these narrow R32/R33 experiments.

Latest causal validation: R27 same-code ABBA confirmed quota-induced throttling; R29 correctly rejected/rolled back when a separate startup BUSY defect killed the new worker. R30 removed that unnecessary warm-start writer/scan and covered transient startup/housekeeping failures; actual server194 tests pass. R31 resource-only update passed8 tests and actual activation. Its complete120244ms/25-sample window had25 distinct ticks, maxage3839ms, no added gaps or capture errors/loss, matching unit/source/C8/FD identities and zero new CPU throttling. This validates those two narrow repairs, not full engineering acceptance.

The same window still has context producerp95=867ms, intake24capacity-epoch rejections+1writer_busy, ledgerFailures+24 and historyFailures+4. Do not call the whole problem solved. Next reason from the capacity-only connection: a conservative physical upper bound may replace its unnecessarily broad epoch dependency, while business cutoff evidence, own-growth accounting, original budgets and242/250MiB protection remain. Separately identify which ledger branch fails using deterministic valid-anchor evidence; aggregate counters alone do not identify a branch. No formal acceptance or strategy promotion yet.

## Phase 0: axioms

1. Evidence used to explain or evaluate a signal must have been available at its stated cutoff. Otherwise the result measures future knowledge rather than the delivered monitoring information.
2. Completing work requires actual CPU and I/O time; a wall-clock deadline cannot create either. Budget failure is not repaired merely by changing how failure is labeled.
3. Independent processes sharing an exclusive resource still serialize at that resource. Process separation alone cannot make simultaneous critical sections possible.
4. Original successful receipts, frozen research protocol and notification eligibility are required facts/constraints. Altering them would fail this requested deliverable even if performance improved.

## Phase 1: problem essence and success

Problem: deliver fresh read-only monitoring plus complete auditable forward research without their shared-resource coordination repeatedly exhausting the original service budgets or turning delivery into indefinite micro-optimization.

Success: preserve the exact T0–T9 scope, immutable real-message/protocol identity and B/A/S/C policy; prove sustained freshness before the original1800s/5-client performance window; account for all observed inputs/admissions/rejections/outcomes; retain unknown and pending data; measure actual build/test/deploy stages separately. A small passing benchmark is not completion.

## Phase 2: challenged assumptions

| Assumption | Challenge | Axioms | Decision |
| --- | --- | --- | --- |
| Research must write the same SQLite file as live collection | This is a storage/consumer choice, not the required business output; shared lock and global epoch may be accidental coupling | A1,A3,A4 | Reconsider after tracing all writers/readers and migration consistency |
| Any database epoch change invalidates prepared business inputs | R24 synthetic unrelated commits preserve complete business results; epoch is a broader predicate than relevant input equality | A1,A3 | Reject as a universal business fact; retain current guard until a complete replacement is proven |
|100ms wall-clock write budget plus25% quota always offers adequate CPU | Scheduling delay counts against wall time; R22/R24 and real service have native budget aborts | A2 | Treat as a feasibility condition to measure, not an axiom that algorithms must somehow satisfy |
| Moving serialization to C will solve the whole issue | It does not eliminate a shared writer, native BUSY, capacity refresh or source-query latency | A2,A3 | Cost optimization only; no architectural conclusion from it |
| Full read-set replay is the only alternative to a global epoch | A single writer or separately owned research state may remove the coordination problem instead of proving around it | A1,A3,A4 | Compare designs from actual producer/consumer dependencies |
| Long elapsed delivery time is compiler/build time | Recent server19 experimental tests ran3.347s; elapsed work also includes repeated staging, transport, reviews and failed acceptance | A2 | Verify live build processes and historical stage durations before attribution |
| Passing the next narrow check establishes delivery | Original T9/UI/reconciliation requirements remain unmet | A1,A4 | Reject; work backward from complete operational acceptance |

## Phase 3: authoritative ground truths

GT1. Original taskbook section9 requires500ms producer p95/1second budget,1800s HTTP/source checks and exact notification compatibility; neither original taskbook nor implementation plan specifies25% CPU. The quota is an engineering deployment choice, independently confirmed by review.

GT2. At1792762346427 the actual research unit hadcpu.max25000/100000, PID2508945/NRestarts0, Nice10,256MiB memory. Since its start,2289 of4076 quota periods had throttled, totaling160358892us. This is cumulative resource evidence, not proof each failed attempt had that exact cause.

GT3. The same live sample had4 logical CPUs,35.44% busy over2seconds and4.58GB available memory; no cargo/rustc/linker process was present. CPU pressure and I/O pressure were significant. At1792762475342, a3second disk sample measured write await8.02ms and average queue3.61 on the DB device. A spare-CPU snapshot does not eliminate disk or scheduling contention.

GT4. Actual R23 source/unit/FD identities were valid, but the complete120s freshness observation failed (max29225ms,4/25 beyond10s). The failure log includes both broad epoch rejections and nativeBUSY/budget failures. A serialization optimization cannot by itself prove all these failure paths are repaired.

GT5. Last R38 build began1792735346889 and ended1792738467472, about52minutes including its service build/test stages; release compilation log separately reports20m58s. That job is terminal. The current20-test R26 staging took3.380s and no trial ran. Prolonged current delivery is therefore not one compiler process still running. Isolated Rust build config uses1.5CPU/4.5GB and cached reviewed dependencies; do not assume an unrelated Dockerfile/cache pattern caused the delay.

## Phase 4: derivation and selected experiment

GT1+GT2+A2 => separate the business deadline from the inherited quota. Keep100ms writer/1000ms total and all original acceptance gates; test whether the same complete R23 work is feasible with a one-core burst ceiling.100% quota is one core, not unrestricted use of the4-core host.

GT3+A3 => do not simply raise production quota from a short idle snapshot. Preserve Nice10, memory/I/O restrictions and a serial instance, compare on isolated same-input disk fixtures, retain live-service guards, then require a separately reviewed reversible unit-only release and actual sampling/HTTP evidence before accepting it.

GT4+A1 => do not weaken epoch/capacity/source/receipt checks to force a green result. If quota does not materially change full-worker completion, it is not a sufficient repair; investigate the remaining lock/I/O path. Do not add a new optimistic protocol or migrate databases before this simpler discriminating experiment.

GT5+A4 => stop unnecessary Rust/frontend rebuilds during Python/service-only diagnosis. Reuse exact verified production source/artefact identities, but never reuse a test as proof of changed code. Track build, stage, review and runtime gates separately. Earlier failure to distinguish deployment choices from business requirements prolonged micro-optimization and review; this is a process error to correct, not a model-capability issue.

The one selected experiment is R27: same frozen R23 worker in both arms, CPU25%/100% inABBA order at8and64sources; identical100ms CPU period, fixtures,1000/100ms clocks, Nice10, memory/I/O settings. Whole worker reaches guarded COMMIT then forces rollback; no durable commit or production data writes. Protocol`5b41339216b477f8fde24aabf8cdaf60b1daa1df35352b4f2d23268627593243`. Every failure remains in the denominator. R26 native serialization work is staged only and not dispatched.

## Phase 5: validation status and stress test

- Traceability: each architecture decision above is tied toGT1–GT5 and the axioms.
- Completeness of the proposed test: covers the resource-feasibility hypothesis and guards existing service identity, but cannot by itself prove shared-live-DB or end-to-end acceptance.
- Honesty: phases0–4 are complete; causal validation and actual repair are pending. Do not mark this task orT9 complete from a design or fixture result.
- Inversion/pre-mortem: raising quota could merely move contention to disk, increase collector latency, or hide an epoch-starvation defect. If the same phase fails at100%, if sampling errors/drops grow, or if the original runtime gates fail, reject the claim of sufficient repair and keep the negative evidence. Never change freshness thresholds, counters or receipt history to make it pass.

FP progress:0 frame complete;1 essence complete;2 assumption audit complete;3 facts refreshed;4 discriminating design complete;5 actual causal validation/repair still in progress. No broad migration or gate relaxation is authorized by this analysis.
