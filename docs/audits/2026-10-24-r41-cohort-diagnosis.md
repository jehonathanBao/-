## R40 terminal update — 2026-10-24

The original 1800-second, five-client window has completed. Exact owner/runner handles and runner group are absent. Result: **REJECTED, 9/11 original gates passed**, not a performance acceptance. No unchanged retry or deadline relaxation is authorized by this result.

Context HTTP p95/p99=241.56/545.37ms, 1770 fresh and30 stale of1800; existing behavior1800/1800 fresh, p95/p99=170.28/486.18ms; TOF1800/1800 fresh, p95/p99=146.75/354.28ms. All three HTTP error counts are0. Producer observed p95=1038ms against500ms; maximum1775ms. The1800 client observations are not independent producer cycles. Distinct phase evidence contains359 cutoffs:307 published,52 over_budget.

Distinct phase p95: capacity_preflight591ms (nested inside intake608ms), source325ms, archive_read150ms, snapshot139ms, cohort63ms, queue18ms. Do not sum per-phase percentiles or nested capacity and intake. The complete window supports investigating the remaining exact capacity preflight and source acquisition before adding complexity to the small synthetic serialization loop; it does not prove a replacement is correct or faster.

Independent source checks360/360 recorded,359 valid/1 unknown-error, p99 age upper bound1855ms under the original unknown-as-infinity policy. This passes the specified p99 gate, not an all-valid claim. Sampler deltas718 captured/718 persisted, no added overflow/write errors/timeouts/missing slots. Expired history was never marked fresh. Strategy remains unvalidated and promotionAllowed=false.

Evidence: `.runtime/btc-trader-context-20261024-r40-acceptance/terminal-collection.json`, immutable seven-file `terminal-evidence/`, and derived `terminal-phase-summary.json`. Performance SHA256=7ce7556f8dfb9e98cf639b8b45c3c6401aa8638f432a076780f7cca8d59bc752; distinct phases SHA256=713971003075ae0e60dafcf314ff6b9c1f7064ea66910931dadb88f6a514dd7c.

Build cache/resource repair is independently established: same-source optimized release285.492s, exit0/noOOM, peak6.73GiB; the earlier4GiB limit actually OOMed. Imported deployment does not recompile. This is separate from the failed runtime gates above.

The optional interim report collector has NOT run: independent review identified a cancellation/orphan lifecycle issue in its proposed wrapper. Preserve its prepared inputs and close that issue before execution. Native200% browser acceptance and final report reconciliation remain open.

# R41 cohort-stage investigation (no production change)

R40's original acceptance remains running. This records read-only evidence and a local synthetic experiment; it is not another release, a completed window or proof of500ms performance.

## Constraints

1. Identical source inputs must retain the exact32MiB serialized-byte gate and causal evidence keys; dropping fields or sources cannot manufacture speed.
2. Source acquisition, preparation, reads, calculations and close remain in the same whole causal deadline. Moving expensive work into a different phase does not improve the requested outcome.
3. Wall time combines execution and waiting. A phase label or fast cached HTTP response does not identify its underlying CPU/IO cost without additional evidence.

## Current production observations

At1792791609107, exact owner2734318/start37909813 and runner2734319/start37909837 were live. Partial111.22s/115 requests per route: contextp95=404.62ms, behaviorp99=934.04ms, producerp95=1127ms/max1223ms. Sampling44/44 reconciled, no added overflow/write error/timeout/missing slot. These are partial, repeated client observations, not115 independent producer cycles or terminal acceptance.

One distinct over-budget lastRun cutoff1792791600020 spent source116ms, queue73ms, cohort641ms and price_copy296ms, with no intake/archive work reached. Capacity removal alone therefore does not explain that cycle. Cohort includes full JSON-size serialization, exact fingerprint/hash preparation, identity map, process sorting and member association. Price-copy includes connection/open, read transaction and bounded raw price loading. The phase record alone cannot isolate these components.

At1792791657021 backend cgroup cpu.max was `max 100000`, nr_periods/nr_throttled/throttled_usec all0. CPU pressure some avg10=14.77/full6.60, host4 CPUs/load3.54. Memory current2004545536B against3GiB; memory pressure and all memory.events zero. Thus a configured backend CPU quota and a recorded memory-pressure/OOM event were absent at that observation; general scheduling/host contention is not ruled out.

A subsequent43.761s read-only `/proc/stat` interval recorded0% steal,1.393% IO-wait and24.55% non-idle including IO-wait across the four CPUs. This interval does not prove the absence of short stalls and cannot explain an earlier phase by itself. It does not justify raising resource limits or declaring serialization the dominant cause. Raw start/end/summary files are retained in the R40 acceptance directory; no DB or HTTP request was added.

## Local synthetic size-count experiment

`.runtime/btc-trader-context-20261024-r41-cohort-profile/` reuses the exact compiled R40 release dependencies and public typed integration fixture. Source code's pure causal_fingerprint function is copied exactly and pinned. No production data or network is mounted. The cache target is read-only and its original compile lease is held. The initial failed wrapper did not preserve its stderr and supplies no diagnostic conclusion. A separately logged attempt established a real fixture recursion-limit compile failure; after adding the integration fixture's required512 limit, the probe passed and its exact container was removed. Successful log SHA c8b9c6b22f22ab2449a52db011c0d61e61d8af6d48ffacaccc6964d1d73a0977.

Both alternatives retain the same serde_json serializer and exact key algorithm; one uses the original `to_vec().len()`, the other a count-only Write sink. Exact byte counts and keys matched on all immutable inputs. ABBA observations (milliseconds):

| Sources / serialized bytes | Original complete count+key loop | Count-only alternative |
|---|---|---|
|1 /6073|0.008481,0.0078,0.006721,0.009371|0.006,0.005261,0.00506,0.005|
|200 /1214890|1.649142,1.479111,1.487092,1.547426|1.15926,1.175041,1.507753,1.089264|
|2248 /13657738|21.852676,42.346422,27.488646,21.781611|16.090111,18.352336,28.527753,20.746108|

This synthetic partial-loop result does not reproduce the production641ms phase, uses different hardware, omits its sort/member/SQL/scheduling context, and cannot establish a production speedup. No count-only implementation is shipped on this evidence. Next preserve the full R40 window, reconcile its distinct phases, then measure the actual bounded cohort's cardinality/bytes and per-component work on the server after acceptance ends. Do not add extra DB probes or change the deployed code during the original window.
