# T9 allocator candidate: isolated evidence and release constraints

This supplements the original T0–T9 plan; it does not replace any requirement or performance gate. Candidate status only. No claim of strategy advantage or live performance improvement.

## Evidence and decision

The R35 1800-second acceptance failed producer p95 (959 ms versus 500 ms). Current read-only diagnostics show a large anonymous resident set, but do not establish actual live heap size or allocator fragmentation as the cause. Capacity preflight contributes latency; other phases also vary.

The read-only same-snapshot SQLite probe returned identical namespace counts (107405312 bytes). A larger page cache improved repeated scans but made first scans slower; do not adopt a cache increase from this evidence.

Two isolated allocator ABBA experiments used the same 22-worker synthetic input/checksum. With persistent sequential workers, MALLOC_ARENA_MAX=2 reduced retained RSS from about 800 MiB to 75 MiB. Concurrent workers retained about 455–534 MiB versus default 796 MiB, but after workers exited the candidate retained about 419–428 MiB versus default about 5 MiB. The latter is an explicit counterexample, not an outlier to discard. The one-CPU experiment does not prove multi-core contention behavior or production benefit.

Read-only independent review permits only isolated validation at this point; no outstanding P1/P2 in that limited design. Root Dockerfiles, compose, active container and notification settings remain unchanged.

## Candidate verification

- [x] Build inert image FROM the exact current runtime image with only `ENV MALLOC_ARENA_MAX=2`; no application launch.
- [x] Compare complete image Config, allowing only the added environment entry; require identical filesystem layers, OS and architecture.
- [x] Verify binary hashes and effective allocator setting with a bounded, network-disabled, mount-free shell probe; this probe is not the monitoring application. Both binary hashes are `d9ea343285c1217d3a9b4a78c476db0dd0d965b2ac881f24a78780eda0209819`; the inherited toxic user ran only a shell/sha256sum with read-only filesystem, no capabilities, 64 MiB and 16 PID limits.
- [x] Verify the production container identity, image and PID remain unchanged after the build.
- [x] Before activation, implement a separately reviewed release guard with precisely one allowed environment delta. Keep all unrelated environment values private and unchanged. Do not relax existing R35 invariants in place. A private unique owner label is the only additional container audit metadata; image metadata is unchanged. Strict runtime comparison normalizes only Docker's documented OomKillDisable nil→false default; true remains rejected.
- [x] Preserve exact old container configuration/image for rollback. Verify the final effective application environment privately after activation. R2 is active and healthy on PID 2182708; actual process environment was privately checked. This is an experimental configuration trial, not the accumulated T3/T4/T8 release.
- [ ] Run the original 1800-second acceptance with producer p95 <=500 ms and every original source, sampler, memory and receipt gate unchanged. A fresh restart or one fast request is insufficient.
- [ ] Assess memory trends, allocation contention, pressure increments and regression. Reject/revert if the candidate fails; do not tune the thresholds to pass.

If combined with the accumulated T3/T4/T8 source release, report only the combined release result; do not attribute it solely to allocator configuration. A one-variable runtime trial would be needed for that attribution.

## Artifacts

Under `.runtime/btc-trader-context-20261020/`: `performance-current-readonly.json`, `performance-host-readonly.json`, `performance-cgroup-readonly.json`, `performance-heap-readonly.json`, `capacity-cache-readonly-result.json`, `arena-isolated-result.json`, `arena-concurrent-result.json`, `verify-arena-image.py`, `arena-image-verification.json`.

The candidate image is an isolated artifact, not an activated release. Full T0–T9 completion and natural forward validation remain pending.

## Runtime trial update

The prior paragraph describes the initial isolated-image stage. R1 activation was rejected before the application started because the Docker create API normalized HostConfig.OomKillDisable from null to false. Automatic rollback restored the original container and verified readiness. The failure, stopped rejected container and private journal are retained; R1 is not counted as an accepted deployment. The exact normalization is explicit in [Moby adaptContainerSettings](https://github.com/moby/moby/blob/master/daemon/daemon_unix.go); no other host configuration is normalized.

R2 uses separate journal and container names. Fifteen unit/fault-injection tests pass, including lost create response, foreign-owner rejection, known-owned wrong-config recovery, and diagnostic disk-write failure not blocking recovery. Independent review closed the P2 findings before activation. R2 activation succeeded, with exact environment/runtime/source/network/other-service checks and actual process setting verification; see `arena-runtime-r2-activation.json` and `arena-runtime-r2-review.json`.

The acceptance runner was independently reviewed at SHA256 `70d3d094b47b09457f17544b3cbdf02851c23fa59406f07259e46b58299c4d56`. The original R35 probe bytes differ only in the output filename, proven by reversible byte replacement and fixed hashes. It retains 1800 seconds, five clients every five seconds and all original gate values. Before starting measurements it performs the original 90-second/last-three-fresh readiness validation and rechecks image/container/PID. Additional 30-second memory/pressure observation uses bounded records and a single final file writer; observer failure is incomplete evidence, never success. Four observer tests pass.

Runner PID 2183773 was dispatched and subsequently verified alive by its actual `/proc` command line. At that observation readiness was still running and the formal performance output did not yet exist. This is a verified wait, not a completed window. Do not overwrite/restart this window on a transient observation failure. `arena-performance-dispatch.json`, `arena-performance-progress.json` and the frozen `arena-acceptance-protocol.json` hold the evidence. No source/configuration changes or additional diagnostic load during the formal window.

### Formal window and postprocessor update

Strict readiness subsequently passed. The same owned process was verified alive with an actual partial output at 345.46 seconds; producer p95=1531 ms. This is above the original 500 ms threshold and supplies no evidence of a solved performance problem. The full 1800-second window is still running; do not publish a final verdict or restart the window to select a favorable result.

Pure local postprocessing is now implemented in `arena_acceptance_verdict.py` with a read-only existing-process collector. Seven tests pass, including exact equality with all eleven original R35 verdict gates and failure cases for partial data, missing producer/identity, protocol drift and source-quantile helper tampering. The first added guard tests failed before the guard existed, then passed after implementation. Independent review closed one P2: the postprocessor now pins the existing protocol's raw SHA, exact five-file scope and original p99 helper SHA before importing its code. This did not modify the running protocol or probe. Final verdict requires actual terminal-process evidence and finished output; experimental memory/identity gates are separate and cannot offset an original failure. Review/hash evidence is in `arena-postprocessor-review.json`.

Local release preparation also reconciled eighteen T4 files against eleven checkpoint documents, with no missing files or unmatched current hashes after explicitly handling both legacy `raw` and current `raw_sha256` schemas. `t4-release-source-inventory.json` is only a T4 inventory, not a complete release manifest or proof of deployed coverage. The initial inventory draft's apparent two unmatched files was a parser schema issue, not a source defect.

## Final experimental verdict: rejected and rolled back

The owned runner exited after the full 1800-second window. `arena-acceptance-final.json` records **accepted=false**, preserving every original taskbook gate. Producer p95 was 2734 ms (limit 500); context/behavior p95 were 664.27/499.36 ms (limit 300), with stale results, expired-at-receipt readings and sampler write errors/timeouts. There were 717 captured and 717 persisted new observations, zero overflow/missing slots, but two write errors and two timeouts; eventual reconciliation does not excuse these failures. Ledger failures also increased by eleven; do not infer eleven lost receipts without reconciliation.

The independent memory observer completed sixty samples with stable target identity and no OOM events; memory.current ranged from about 436 MiB initially to 1420 MiB finally, maximum about 1496 MiB. This trial's lower resident memory does not establish a net improvement or a causal explanation for latency. Do not retain this allocator setting solely for memory savings.

R2 was rolled back after terminal-probe verification; the original container/configuration is healthy again and no observations database was reverted. `arena-runtime-r2-rollback.json` records success. The rejected candidate is stopped and retained for evidence; no repeated unchanged window or alternative threshold was used. Original R35 itself remains a performance-rejected baseline, so rollback is restoration, not a fix.

After rollback an ephemeral host-owned, query-only SQLite connection ran a bounded same-snapshot namespace-read comparison with mmap disabled/enabled. All four counts were exactly 110133248 bytes; timings were 266.151/119.263/103.526/112.974 ms. Python SQLite capped the requested 4 GiB mapping at 2147418112 bytes. The final disabled scan was already about as fast as mapped scans, so cache warmup confounds a claimed mmap benefit. No production mmap/cache setting was adopted. Artifact: `mmap-capacity-readonly-result.json`. This is not a benchmark of the bundled Rust SQLite version.

Current full local release tests also completed during the window: 47 exact targets /1128 tests, all passing with zero ignored/filtered and frozen source hashes unchanged; frontend 7 files /125 tests and build passed, source unchanged. See `t4-full-release-regression-attribution.json` and `t4-frontend-release-result.json`. These do not imply server deployment of the accumulated features or runtime acceptance.
