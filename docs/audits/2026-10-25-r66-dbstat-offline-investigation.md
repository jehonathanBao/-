# R66 offline investigation: remaining producer latency

Scope: evidence and isolated prototypes only. No application dependency, SDK registry, production configuration, memory limit, deadline, quota, grades or notification change. R65 remains deployed; formal acceptance remains pending.

## First-principles constraints

1. Capacity admission needs a valid conservative namespace bound on the current connection and generation: stale authority can undercount bytes, so generation changes cannot simply be ignored.
2. SQL work must respond to its original absolute deadline even if the blocking pool is busy: a timer waiting behind the SQL cannot cancel that SQL.
3. Producer latency includes source capture, queue and every work phase: optimizing capacity alone cannot prove the original500ms target.

## Verified layout and benchmark

One already-completed readonly production layout probe reports210542592namespace bytes,17727488within the first2GiB, DBfile3770359808bytes. The4096page-size value was an explicit assumption, not admission authority. Default SQLite maximum mapping is2147418112bytes; these results do not support blindly enabling mapping as a full solution.

Owned synthetic fixture, native Linux filesystem, exact production-version release static librarySHA bf0ea089bb3c14dae85c833931c9e71aae2f2778f5377ffab8ad6b47968147d9; prototype compiled with identical reported SQLite options. Namespace totals match across all32measurements. Small2MiB SQLite cache and mmap0: settled baseline per-page passes21.197–25.490ms versus aggregate14.976–22.657ms; prototype per-page19.882–22.193ms versus aggregate14.762–26.110ms. Each mode has13747cache misses. First passes are retained, not silently removed from raw evidence. These small experiments show a potential improvement, not a production speed guarantee or sufficient500ms result. Large-cache measurements are not a substitute for external-commit invalidation behavior.

The first prototype checks sqlite3_is_interrupted inside aggregate page/overflow loops. External-thread cancellation responds in about20–23ms, whereas the baseline aggregate takes about2–4seconds on the mounted fixture. However, the application queues its interrupt call through spawn_blocking; a saturated pool can prevent that flag being set. The existing VM progress callback cannot run inside the unmodified aggregate loop. Therefore the first interrupt-only prototype is NOT eligible for application integration.

## Next discriminating experiment

Run an isolated deadline-only callback experiment with no interrupt thread. Preserve baseline failures. Check both page traversal and overflow-chain traversal. Direct inner-loop progress callback invocation changes callback frequency and must remain explicitly experimental; it is not yet a production dependency design. Any selected implementation would additionally require callback semantics, connection ownership, retirement, malformed/overflow fixtures, full regression and measured runtime evidence before deployment.

Evidence: `.runtime/btc-trader-context-20261025-r66-dbstat-prototype/{authority.json,benchmark.json,baseline-bench.log,prototype-bench.log,progress_probe.py}`. No original formal window has been restarted.

## Deadline-only experiment terminal result

`progress-only-result.json` records no asynchronous interrupt at all. On the mounted owned fixture, baseline aggregate returns SQLITE_ROW after2203.974/2100.417ms despite a20ms callback deadline, with0progress callbacks. Baseline per-page is interrupted after25.169/41.602ms. Experimental inner-loop callback aggregate returns SQLITE_INTERRUPT after20.172/20.250ms with218/264callback calls; experimental per-page25.798/31.325ms. This reproduces the missing cancellation boundary and demonstrates an experimental way to reach the existing callback without a free blocking worker. It does not prove bounded I/O, production readiness, overflow coverage or unchanged callback semantics. Raw logs retain the original unused timer fields; the structured report sets unissued-interrupt timestamps to null, since their subtraction is not meaningful.

Prototype sourceSHA d315908b6532b362a34d54b6a357d81d0736ea76b376c0fad5560407d3fb1fc9. SDK upstream bytes were rechecked unchanged. This candidate is still offline and must not be substituted for the admitted R65 SQLite library.

## Overflow, reuse, actual owner and callback cost

An owned32MiB single-blob fixture exercises8192-plus overflow pages. Both per-page and aggregate stop with SQLITE_INTERRUPT at the50th callback; sqlite3_reset returns the interrupt, finalization succeeds, autocommit is restored, SELECT1 succeeds and a subsequent full count agrees with the33591296byte oracle in both modes. This is targeted valid-overflow/error cleanup coverage, not corrupt-file/fuzz coverage.

The disposable standalone Rust project imports byte-identical actual read_deadline.rs (SHA cc8115d3d862d224cc86fbc6fb884cf8355c84cb5dee6453deaac28b08b5c207). With exactly1blocking worker occupied by the SQL itself, baseline aggregate ignores the20ms owner and returns a result after38ms: expected RED0passed/1failed. The experimental library interrupts at20ms, retires the owner, and reuses the connection successfully: GREEN1passed/0failed,8filtered. Both are standalone unoptimized correctness tests, not application regression or production performance gates. The initial launch reported its old cgroup directory missing and continued; the process ended before resource attachment was attempted. Thus this experiment has no whole-run cgroup resource qualification. Network namespace isolation and-j1 were applied; do not present it as the standard bounded native gate.

Small-cache ABBA with a real monotonic callback installed retains all64rows, identical reported compile options and exact byte totals. Baseline per-page median17.2185ms (8samples;max391.423ms retained); experimental aggregate median14.470ms (8samples;range13.225–16.940ms). Baseline aggregate median12.006ms; experimental per-page18.5785ms. Thus the safe-cancellation prototype has real callback cost and only about16%median benefit against the current per-page implementation on this one synthetic input. No production extrapolation is admitted. Raw evidence:progress-benchmark.json,overflow-reuse-result.json,rust-owner-result.json and their logs.

Readonly review identified input-hash and unused-timestamp issues. The input prototype now has a precompile hash assertion; the already-produced result records an explicit post-run provenance recheck, plus object/harness hashes and flags. Raw unused timing fields are preserved but structured values are null. No test failure or cold outlier is removed.

## Decision and next task card

Do not vendor this SQLite prototype or restore aggregate in production on this evidence. It changes general callback scheduling, has incomplete callback/reentrancy/corruption coverage and has not shown enough benefit to meet500ms. The strongest observed overrun remains source649ms+work363ms; capacity-only work cannot remove that source cost. The caller in behavior_read_model.rs passes queued.elapsed as sourceMs, so this number includes its blocking-pool queue, connection open, source/shadow/price reads, graph computation and copies. Existing R65 evidence does not separate those costs. Do not describe649ms as graph CPU or writer-lock time.

Next narrow implementation: add bounded substep durations at these source boundaries, retaining original absolute deadline and actual observed clock; include source queue explicitly, then reconcile the sum with current sourceMs. Add deterministic hook tests that distinguish queue from read/compute delay and preserve error paths. Apply no strategy, grade, push or cohort-selection changes. Use the resulting attribution to choose a measured fix rather than introducing a broad dependency fork. Original500ms and11gates remain unchanged.
