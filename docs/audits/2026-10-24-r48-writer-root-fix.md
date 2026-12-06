# R48 writer performance root fix

> Terminal result: R48 v2 original 1800-second window REJECTED, 4/11 gates passed. Owner and runner ended; runtime identity and input hashes verified. Raw seven evidence files downloaded with SHA256 checks; original evaluator independently recomputed the rejection. Producer P95 1432 ms (target 500), context stale 340/1790, behavior stale 120/1790, captured=persisted=718, writeErrors=3 and writeTimeouts=3, two skipped cycles. HTTP context P95 574.59 ms / P99 1869.96 ms. No acceptance or promotion claim.
>
> 326 distinct observed producer cycles: capacity_preflight P95 936 ms / max 7287 ms; archive_read P95 259 ms; source P95 412 ms. These phase percentiles overlap and must not be summed. Final WAL helper counters: opened=4, released=4, unavailable=272, active=0, peakObservedWalBytes=34360832, lastEndReason=wal_size. This establishes that the bounded helper was unavailable repeatedly and capacity checks remain expensive; it does not establish every unavailable cause. Physical WAL allocation versus logical live frames must be distinguished before changing the helper; no threshold increase or same-version rerun is justified by this result.


> Acceptance correction: the first R48 harness stopped before warmup because its embedded warmup hash still named the old output. Failure artifacts are retained; no performance window ran. The corrected v2 harness verifies all readiness pins, exact frozen evaluator bytes and probe-only output change. It is actually running under owner PID 2939868 / startTicks 40974457, runner PID 2939869 / startTicks 40974463, protocol SHA c676844c7a8891547a77fb3c556969c327fb7666bb62191c002fff17c284c02d. Readiness passed on three consecutive real snapshots; full 1800-second result remains pending.


> Live checkpoint: R48 activated successfully. Actual PID 2937222 / startTicks 40951748, binary and health source match the tested artifact; readOnly=true. New original-protocol acceptance launched under owner PID 2938953 / startTicks 40965527, protocol SHA e470c17de53a0a34a43e7167c327833d7e63f5893337294c96f6c2fde496c9ff. No terminal result yet; acceptance pending. No recurring automation was created.


## Proven contributors

R45 original acceptance failed 4 of 11 gates. The old 5172 ms writer lock cannot be retrospectively split into its inner stages. The existing failure remains authoritative.

The same-process 3 to 4 GiB resource trial eliminated observed direct reclaim in the bounded comparison; producer latency still exceeded 500 ms. Resource pressure is a contributor, not a complete explanation.

The native SQLite 3.46 experiment falsified the proposed 192 MiB pager-cache remedy: an external commit still caused a roughly 154 MB reread. R47 was not deployed. The real producer regression reproduced two exact capacity scans across two jobs and an external commit/checkpoint.

## Narrow repair

R48 retains the WAL generation using a separate read-only snapshot. Capacity authority stays on the original connection and proof path; the helper grants no quota. Retention has a 15-second observed age limit, 32 MiB observed WAL threshold, 250 ms idle maintenance, and 5-second cooldown. These are observational bounds, not a hard size guarantee during active work. Missing helper support falls back to the existing exact proof.

Five bounded monotonic stage measurements preserve failure and panic evidence. Grading, Discord policy, research collection, first observation anchors and history are unchanged.

## Verified engineering evidence

Native Linux: 47 groups, 1177 passed, zero failed/ignored/filtered; release built and all 817 source hashes rechecked. Binary SHA256: `15db2337fc8507bdddc174a470b586074f0a30e0deb9d9301252d88e9bdcc0be`. Source revision: `57558d400e828bf83c33d5b250e88be3bf9ba819077059363f8ce11124a568d2`. Original runtime image loader passed. Server image built: `sha256:6d6865cbc66f58288cf6ee467a378621ab1a43ae26d515ddaf66606a56dd9116`. These facts do not establish runtime acceptance.

The compiler ran in an independent native WSL distribution using pinned SDK layers; Docker Desktop remains faulty and was not factory-reset. Final compiler cgroup memory-events were unavailable after distro exit; no clean-OOM claim is made.

## Runtime and remaining acceptance

The running-resource baseline is explicitly 4 GiB RAM / 5 GiB RAM plus swap, not the old 3/4 GiB baseline. Future compose recreation must preserve the reviewed resource setting. No automatic shrink is authorized by this evidence.

Activation and the unchanged 1800-second, five-client, five-second, eleven-gate acceptance must be checked using their actual terminal evidence. Producer P95 remains required to be at most 500 ms. A short sample or healthy deployment is not a pass. The broader T0-T9 delivery and 28-day strategy validation remain pending/unvalidated.
