> 2026-10-24 后续事实：R49 已实际部署，但预热约 94.5 秒失败，正式 1800 秒验收未开始。已保留失败并通过身份保护回退 R48；数据未回退。下文构建前状态为历史记录。后续候选见 `2026-10-24-r50-cache-contention.md`，尚未通过验收。

# R49 capacity root investigation

> Latest checkpoint: native Linux 47 groups / 1183 tests passed, zero failed/ignored/filtered; release exited successfully. Binary SHA256 `6b9023c66b87d4b8b879a274d7d535070fded2c8b98694fa159d84e2e46e6983`; all 818 compiler files rechecked. Final build cgroup events recorded: max 18571, oom/oom_kill 0, peak 8 GiB (do not infer absence of memory pressure). Server R48 image successfully loaded the candidate dependencies without starting the application; owned loader removed. Package14 SHA256 `20ba0dea9f0350b32f46ec4e571673b5445c088c9e62578d328142ca655fcae1` independently reviewed. R49 prepare is in progress; no activation or runtime acceptance claim. Older checkpoints below are historical.


Problem: enforce the unchanged physical research namespace budget without making each five-second observation traverse historical storage. Success remains the original 1800-second / five-client / eleven-gate runtime acceptance, including producer P95 <=500 ms and no sampler write error.

## Axioms

1. Capacity must cover the same tables and indexes in the transaction that is admitted; omitting allocated pages can admit an actual quota overrun.
2. A read snapshot is immutable until its transaction ends; a later commit cannot truthfully revise an earlier observation or first anchor.
3. Work that reads N historical pages costs at least the page accesses it performs; a result called an aggregate is not proof of constant-time execution.

## Assumptions challenged

| Assumption | Challenge and constraint | Verdict |
|---|---|---|
| More RAM solves latency | R48 has no direct reclaim, yet preflight P95 936 ms; A3 | Rejected as complete remedy |
| Larger pager cache survives commits | External-commit native experiment rereads pages; A2/A3 | Rejected |
| Aggregate DBSTAT is constant time | SQLite still traverses B-trees; A1/A3 | Rejected |
| WAL file size equals active log | SQLite normally reuses allocated WAL space; A1/A2 | Must reproduce physical/live distinction |
| Keeping WAL alive is always faster | R48 helper unavailable=272, and 15-second leases necessarily expire; A2/A3 | Insufficient design |
| A faster approximate count is interchangeable | Hard physical budget requires conservative proof and exact fallback; A1 | Rejected |

## Facts and unresolved items

R48 failed 7/11 gates; immutable original evidence and failures retained. Distinct producer samples: 326; capacity preflight P95 936 ms, max 7287 ms. Current R48 process has no cgroup max/reclaim events, approximately 2.79 GB anonymous / 1.18 GB file cache; CPU quota unthrottled. This is a current observation, not a reconstruction of every failed-window instant.

Main DB is approximately 3.77 GB; many namespace roots are beyond the default 2 GiB SQLite mmap limit. A task-owned synthetic 154 MB namespace shows mmap reducing repeated kernel read copies from ~154 MB to ~4 KiB, but only ~35 to ~19 ms. This does not prove a production fix and cannot justify global mmap activation.

Next tests: inspect actual DBSTAT query plans; reproduce WAL retained allocation and lost helper eligibility; measure same-SQLite namespace query correctness and cost before selecting a minimal repair. No new production code, checkpoint, restart, quota relaxation, grading or notification change has been performed for R49.

## Reproduced defect and reviewed candidate

Native SQLite 3.46.0 on a task-owned fixture: after a large transaction, RESTART and one small update, physical WAL allocation remained 35,267,232 bytes while the current committed log was one frame (4,152 bytes including header). R48 rejected the helper solely because old allocation remained. The actual Rust regression failed with the original R48 helper before implementation.

The R49 candidate samples frame salts only for the optional helper. It validates complete WAL headers and page size, samples a bounded number of frame headers, rejects partial reads/frames, changed headers/length/identity and invalid paths. The binary search conservatively covers the valid prefix present at observation start; stale matching tails may overestimate it. Concurrent append can outpace the sample, including inside already allocated space. This remains periodic observation, not a hard live-log guarantee or a capacity token.

The native capacity repository and VFS proof are byte-identical to R48. They continue to count the whole physical WAL and use exact fallback. The 250 MiB physical quota, 15-second helper age, five-second cooldown, 250 ms maintenance, original observation clocks, independent commit prefixes, ratings and notifications remain unchanged.

Read-only independent review found and closed a P2 metadata/open race: the sampler now uses safe Linux x86-64 O_NOFOLLOW/O_NONBLOCK flags, then verifies regular-file type and inode. Other targets retain the original exact fallback. Deterministic FIFO and symlink replacement tests cover the race without permitting indefinite blocking; the external native test timeout remains active.

Final frozen source revision: `9771fb12ab6542378fb003bc9837fe906a48ce409e7103830584a15ae290dc53`, 818 compiler files. Six focused native Linux tests passed, zero failed/ignored. They include a real producer with retained large allocation, two successful archives and one exact baseline scan; the committed evidence cutoff advances normally. Full 47-group native regression/release is in progress, not yet passed. Fifteen release-control tests passed. Production remains R48 at this checkpoint.

A single bounded production read-only exact count observed 169,558,016 namespace bytes, 516 ms elapsed / 381 ms process CPU, about 161 MB rchar but only 4 KiB physical I/O. That observation supports CPU/kernel-copy cost as a current contributor; it does not reconstruct the entire failed R48 window or prove this helper alone satisfies 500 ms.
