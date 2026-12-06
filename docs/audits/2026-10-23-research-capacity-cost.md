# Research capacity cost and bounded correction

## R24 actual changed-epoch replay-cost result: insufficient writer margin

No production module changed. The fixed ten-file cost-only protocol`773947f4249fec8e11cfcfb82353cc622d76225ae1f065814d0cb7d79adcf8c9` used six unchanged R23 sources pinned by`41c8acc8d17502c5bcdcecd34c9c4a2f659d95043eae340f8116445dae985115`. Local14 tests passed with1Linux skip; server14 passed/no skips/10.778s. Independent review approved only this frozen fixture replay-then-raise path, not generic SQL safety, production read-set authority or a release.

The first20s dispatch transport timed out. Authoritative reconciliation at1792761278364 found no intents/records, no matching owner/supervisor/probe/launcher and0 completed trials. Only after this missing-handle evidence did the control actually start supervisor2520000/owner2520019. Both are terminal, supervisor exit0; all4 predeclared trials ran, all units terminal/absent and every fixture logical digest restored. All actual R23 source/unit/C8 and original backend/frontend guards remained unchanged and healthy. No candidateDML was attempted and no research/receipt data was written. A successful supervisor is not a successful performance result.

| Trial | Sources | Result | Preparation ms | Writer transition+replay ms | Writer CPU ms | Replay ms | Replay CPU ms |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | 8 | replay complete, forced rollback | 571.683 | 82.178 | 13.933 | 12.269 | 12.269 |
| 1 | 8 | replay complete, forced rollback | 458.555 | 88.372 | 21.476 | 87.302 | 20.405 |
| 2 | 64 | replay complete, forced rollback | 726.534 | 94.095 | 23.054 | 90.780 | 19.737 |
| 3 | 64 | preparation budget failure | unavailable | unavailable | unavailable | unavailable | unavailable |

The failed fourth trial recorded1037.4ms internally/1039.600ms externally, admission_prepare after capacity_read354.4ms and path_prepare499.8ms; it remains in the denominator. All4 candidates attempted zeroDML. Complete successful captures held29queries/2923rows/116181encoded bytes at8 sources and32queries/2979rows/151918bytes at64. Synchronous fixture external commits5.984/8.795/10.666ms are included in preparation and reported separately, not treated as production latency. Cleanup0.316–0.639ms. Every measurement includes capture, type encoding, native budget callbacks and real quota scheduling; it is not an uninstrumented cost estimate.

The three completed writer transitions already consumed82–94ms of the unchanged100ms budget, without admission/paper writes or durable COMMIT. Prior full-body diagnostics independently measured roughly20–25ms writerCPU. These observations do not establish that their sum fits100ms; this Python per-value encoder cannot justify production implementation. Do not discard the fourth failure, rerun the unchanged protocol, relax the budget or start formal acceptance. Revalidation also cannot solve nativeSQLITE_BUSY.

Next cost investigation, pending review: use a C implementation to encode the complete immutable primitive result tuple with explicit type/float-bit preservation, rather than Python struct packing each value. A possible prototype is dumps-only protocol5 serialization, with exact primitive validation and no deserialization; it is not deployed or accepted. Any alias-dependent false mismatch must remain a refusal. A changed encoder would require a separately frozen experiment and safety/cost review. Evidence: R24/period-result.json, period-observations.jsonl, replay-cost-summary.json, execution-review.md and dispatch-state-reconciliation.json.

## Current R23 release and failed sustained freshness

The independently reviewed four-source/24-input package `6a675b788c6d0ec10a68b1907ba59dfa8fc1bb30aa050e1b979fa2a05fc48840` passed all182 server tests with no skips in49.202s. Dispatched once, owner2508571/child2508572 actually terminated exit0 at1792759713014, durable journalhealthy; workerPID2508945. Sources match the frozen manifest; original safe-FD R16 bytes are the recovery target, with the newly installed module quarantined on recovery. R38 identities, unit71fd..., immutable protocolC8, resource limits and deadlines remained unchanged. Release-runner SHA256 `2445b38546fe1f14cab50f0e2865a88fea7eb8e48878c5a81589abeda360ef31`.

The original passive120319ms/25-sample window at1792759742472–1792759862498 FAILED freshness:17 distinct ticks, age125–29225ms,4 ages>10s, gaps1188→1189 and overflow0. No read errors; all actual FD/source/unit/protocol/worker-command checks passed with stable PID. Activation-to1792759905255 diagnostics retained19 transient failures (both native SQLITE_BUSY and preparation_changed_after_begin) and5 budget failures, including commit validation and native write interruption. These are not solely window counts. Improvement in the synthetic heavy workload did not establish sustained production liveness. Keep the complete failed window; do not rerun unchanged or start the formal1800s window.

A single passive public context request returned200/fresh (232.044ms, snapshot age6793ms) with18 expired cases and2 available historical Binance-perp paths. This is limited production wiring evidence, not present directional support, performance acceptance or additional venue coverage. See R23/public-context-runtime.json.

Next design review: avoid unrelated-commit starvation only by validating the complete bounded business query read set after BEGIN IMMEDIATE and before DML on the conservative fast-WAL path. Exact-capacity fallback must retain whole-epoch equality. Replayed query results must include absence, phantoms, orderedLIMIT selections, late/deleted prices and all research eligibility/health/protocol state. Revalidation cost itself must fit the original budget; no allowance is inferred until isolated correctness and same-quota evidence exist. This proposal is not implemented or activated.

## Actual R13 cost evidence

The R14 v2 diagnostic used the same CPUQuota25%, MemoryMax256MiB, Nice10 and UID999 as the research worker. Its reviewed connection cannot commit. Server152 synthetic tests passed for pinned inputs `0072824a83d21575818e2e7cdeb156277458e139d284dd6e307f5f991109e2e3` before dispatch. Actual owner2458697 / child2458717 finished; child exit0, childTerminal/unitTerminal true, transient unit absent, R13 worker and R38 backend/frontend identities unchanged and healthy. No production sources, service limits, database or protocol were restored or reset.

All three attempts stopped before commit. `capacity_read` took802.2/1794.7/1103.1ms. The first attempt reached writer acquisition but was rejected by `preparation_changed_after_begin`; the others exhausted the1000ms preparation budget. First/second refresh cost1793.5/1779.3ms. These are instrumented diagnostic observations, not an accepted performance window or proof of strategy quality. The owner exiting0 does not mean the worker completed a tick.

Independent read-only physical observation at1792752792950: namespace exact snapshot125616128 bytes; whole WAL86643632 bytes. Their sum212259760 bytes is below the unchanged242MiB intake boundary253755392 bytes. This is a short-lived observation, not a reusable allowance or assertion about later database size.

## Narrow correction design and verification

The extra64MiB WAL threshold in `read_view` forced a complete namespace scan even when the existing conservative upper bound already proved capacity below242MiB. Independent review confirmed that this threshold itself did not limit WAL growth, cache age or memory and added no separate capacity guarantee.

Remove only that scan trigger and its internal constructor parameter. The full current same-generation WAL remains in the bound. Equality with or excess over the242MiB intake limit still selects exact fallback; exact242–250MiB permits maintenance only, and exact>250MiB refuses work. Retain actual FD/schema/age/generation checks, all before/after-BEGIN epoch equality, final guarded commit,1000ms total/100ms writer budgets, quota and source/notification policies. No semantic-readset relaxation is part of this change.

Verification sequence:

1. Real temporary SQLite WAL>64MiB with safe upper must avoid a second dbstat scan. Original code produced RED `safe upper rescanned namespace`; candidate passes.
2. Retain large conservative upper but small exact namespace fallback; check exact intake/maintenance/hard boundaries and equality of upper/intake. Retain existing external growth/shrink, WAL replacement, FD, schema, expiry, forbidden write and budget rollback tests.
3. Freeze candidate with all relevant tests, independently review, run on server fixtures, then measure the same full worker with forced rollback under the actual quota.
4. Only after useful diagnostic evidence, stage a guarded source-only research release with exact recovery evidence. Formal1800s acceptance remains unstarted until sustained service freshness and the original gates allow it. Natural28d effects remain pending/unvalidated.

Evidence directory: `.runtime/btc-trader-context-research-20261023-r14-profile-v2/`. Implementation and candidate measurement are not production acceptance. R13 remains deployed until a separately verified release actually switches it.

## R15 candidate diagnostic

Candidate inputs `eaed6c933de60b120b6d4189f8091302090e4e22c3b00933fe6ae618c586da0c` passed155 actual server fixture tests and independent review. Helper SHA `3b04c5c7a035aaa1947cb4fda358d619c163c356cde1b9d52cb023f6cd42df8a`; capacity test SHA `0777fdd21e991dc8c245b9264f05479066b6d19383defbafd829306d3761a7b2`.

Actual owner2462284 / child2462304 finished at1792753116638: exit0, childTerminal/unitTerminal true, unitAbsent true, runtimeUnchangedHealthy true. Same CPU25%/Memory256MiB/Nice10/UID999 limits. All3 attempts reached guarded commit and were forcibly rolled back, `persistedByDiagnostic=false`. Tick elapsed190.6/101.6/92.1ms; capacity_read1.9/1.4/1.1ms; remaining writer budgets16.6/22.9/28.1ms. First refresh689.5ms remains a separate periodic cost. No per-tick namespace scan occurred after refresh.

These sequential live observations use different market instants, not identical-input performance A/B. All3 happened to have zero new source/current candidates, so they do not establish loaded admission throughput. They support staging the narrow fix; sustained health and the original full runtime gates still need actual evidence. See `.runtime/btc-trader-context-research-20261023-r15-capacity-profile/observations.jsonl`.

R16 release staging restores only the known safe-FD R13 source baseline on failure, with its active-state policy preserved. A restored R13 may still fail fresh-health acceptance; recovery failure must remain visible. No rollback can restore R10, reset the protocol, revert the database or manufacture receipts.


## R16 actual deployment and negative sustained evidence

R16 inputs `e7ee894e44426c3b66a020818fe411d76cd92ba02ef92d4fcc5c9d60c608ef85` passed164 server tests and independent final deployment review. Actual activation2464780/2464782 exited0 at1792753462807; journal healthy. Helper matches candidate3b04..., worker/report-export unchanged. Active workerPID2465029 with no restart; R38 backend/frontend unchanged and healthy.

Full120400ms/25sample passive observation: ages243–24320ms;13 distinct successful ticks; gaps1029→1034; overflow0. All FD/source/unit/protocol checks true and PID stable. Sustained freshness FAILED. Saved `sustained-health-120s.json` is not replaced or extended into a passing window. No formal1800s run started or gate relaxed.

Actual unit resource sample: cpu.max25000/100000, MemoryCurrent15708160, no memory high/max/OOM events, IOWeight10 and IOSchedulingClass2/priority4. Short5s sample added171598CPUus and336533throttledus; I/O pressure was low during that sample. CPU scheduling is a candidate explanation, not proven attribution for the earlier5s refresh or every failed writer. Existing busy scheduling already uses1s versus normal5s.

Next investigation must associate failures with stage CPU/wall/throttle deltas, ancestor quota and I/O. A smaller-period comparison must be isolated, forced-rollback and use predeclared nonempty identical fixtures with due work; it cannot justify changing production from three empty live attempts. Related-readset validation remains separate and must preserve phantom/order/absence, exact capacity fallback and refreshed writer-state checks. Keep all original acceptance thresholds and current notification policies.

## R17 live sampling and R18 preflight failure

The first R17 sampler's output observation timed out; no replacement was launched until the actual original stdin process was confirmed absent. The revised sampler persisted its result before retrieval. Actual sampler2471078 exited0:301 samples across30s, no sample errors, stable production researchPID2465029. Its own quota is25000/100000; system.slice has no tighter CPU quota and no memory-pressure limit. A native BUSY attempt's403.5ms tick was bracketed by427ms with116.1ms process CPU,284.9ms runnable wait and262.6ms cgroup throttling; read/write bytes did not advance. These are sampling brackets, not exact stage attribution or proof that all delays come from throttling. Saved `r17-stage-cost-lab/live-stage-counters.json` and `live-correlation.json` remain diagnostic evidence only.

R18 protocol `62cf47d3ad29e67fcd8464ab52d7318b4459a89a6d3ea6a9377b216bb52211bf` passed6 server tests and independent technical review, then was dispatched exactly once. Actual supervisor2479523 / owner2479593 are terminal. Owner exited1 before creating `period-run-intent.json` or fixtures:0/8 predeclared trials executed. Its old failure record contains only `OperationalError`; the exact native code and cause cannot be recovered. The only SQLite operation before that intent is the read-only protocol guard, but a later successful guard does not establish the earlier error subtype. Do not classify this as a failed measured performance window or as a proven query timeout.

The supervisor's final checks confirm all8 fixture units absent, childTerminal true and runtimeUnchangedHealthy true. No production period/source/service mutation occurred. R18 failure evidence is preserved in `.runtime/btc-trader-context-research-20261023-r18-period-bounded/`; no unchanged redispatch is allowed.

R19 is a new diagnostic revision with numeric SQLite error codes and fixed-source stack locations, excluding SQL, parameters, messages and locals. Its independent owner deadline180s and exact owned-unit cleanup remain. Only the diagnostic protocol query's cooperative progress deadline changes200→1000ms, outside all measured worker clocks; this is not a hard1s wall guarantee. Actual worker total1000ms/write100ms, CPU25%, limits, pin equality and the same eight nonempty matched trials remain. Server8 fixture/guard/supervisor tests passed; this staging result does not mean that trials ran or that production freshness passed.

## R19 invalid fixture initialization and R20 correction

R19 protocol `23d8d7923c42e36f5053de5fa91dedc888cd4ad6d98061a23f60633ed4ff4886` was dispatched once. Actual supervisor2483364 / owner2483403 are terminal. All8 launch attempts exited1 before measurement at `capacity_wal_header_incomplete`; no probe reached the worker tick. The initializer's identical-value UPDATE could leave the freshly copied database's WAL empty. Every failed attempt remains in the denominator: each workload/period group has2 predeclared,0 measured,0 reached-commit. All8 fixture logical digests unchanged, owned units terminal, production guard unchanged/healthy. Outer exit0 means safe orchestration completed, not performance passed.

R20 keeps the failed R19 pack and corrects only synthetic setup. Before any owned connection or timing, the keeper makes two real fixture commits (`last_work_ms+1`, then `-1`), restoring the full logical digest while materializing a valid WAL. The keeper remains open until after the owned connection closes. A real closed-seed/reopened-file regression reproduces the old header error and passes with the correction. Actual server9 tests passed3.260s and independent execution review has noP1/P2. Protocol `8d24ca2e34477cf51a8de7e21abf814df887c892a66437222c818ab773d11f92`; production helper/worker, eight workloads and true1000/100ms clocks stay fixed. This is diagnostic setup, not a deployed fix or accepted performance result.

## R20 measured negative period comparison

Actual supervisor2485592 / owner2485612 exited0; all8 units terminal, production unchanged/healthy and every full logical digest unchanged. All8 structured measurements are present and the initial raw file plus logical inputs match within each workload. Each fixture has2881 price points and6 mixed60s/900s due jobs.

| Source rows | CPU period | Predeclared / measured | Reached forced rollback at commit |
| --- | --- | --- | --- |
| 8 | 100ms | 2 / 2 | 1 |
| 8 | 10ms | 2 / 2 | 0 |
| 64 | 100ms | 2 / 2 | 0 |
| 64 | 10ms | 2 / 2 | 0 |

Seven attempts exhausted the unchanged writer100ms budget at `write_rows`. Their measured writerCPU21.470–26.855ms and writer wall100.048–119.068ms include instrumentation; the successful writer used14.814ms CPU/wall. A smaller period did not improve completion and must not be deployed from this evidence. These tiny, instrumented fixtures lack historical backlog and backend contention, so they establish neither production throughput nor strategy benefit. Saved `r20-period-wal/period-summary.json` is the complete8-trial result; no unchanged experiment retry.

One complete8-source tick repeated the protocol query51 times, admissions reads166 times and transaction statements102 times. R21 targets redundant per-admission protocol/JSON/SQL work while retaining every candidate, actual admission clock, expiry, dynamic direction-cluster/daily/dedupe checks and strict epoch proof. Public `admit` remains unchanged. Prepared facts errors are deferred past the original unused-input gates; measurement contract stays lazy. RETURNING is fully exhausted and closed before savepoint release.

An actual persistent SQLite progress interrupt exposed a cleanup defect: ROLLBACK itself could be interrupted, leaving `in_transaction=true`. R21 clears the handler only in owned `abort`, after existing connection/FD validation and before rollback. Actual old-code regression failed with nativeSQLITE_INTERRUPT; candidate passes, including full tick health/admission/paper rollback. This does not disable the work-budget handler during computation.

Candidate20-file pin `890b6ff0e7c8c344e948158606c797e85646bda11a8d29607815072e5cce0818`: worker`ea82bf5e99ecf36b0d207b6a6ba1e297ed3c75c020a7f6c0cd8396502027a24d`, helper`337255b16a056855be642899f1a020e43ac60b1b7706dcfc8c5f0f6ae34b05a0`. Local160 tests ran156pass/4explicitLinuxskips. Complete old/new8/64-source tick tables match under a fixed functional clock; real `ProfiledRollbackOnly` reaches commit and rolls back all changes. These are correctness checks, not performance acceptance. R21's newly frozen eight-trial baseline/candidate comparison includes preparation cost under the original100ms CPU period and1000/100ms limits. Production remains R16 until a separate actual release.

## R21 actual A/B: partial improvement, heavy admission still fails

The initial staging test payload failed Python parsing before executing tests because of an incorrectly escaped newline; no test process or experiment ran from that payload. The already uploaded exact pack was then verified and tested through a corrected test-only entry, without recreating the directory or redispatching an experiment. Server11 fixture/functional/supervisor tests passed5.852s and all160 candidate regression tests passed14.337s, with no skips. Source/dependency pins were verified before and after. Independent execution review found noP1/P2 for protocol`5e4151fb762d6eb3c55813e1301e872aa3cbbb8cf5fbafc5c80000e3d7b0e94a`.

Dispatched once: actual supervisor2492380 / owner2492400 are terminal0; all8 trials measured, all owned units terminal, every fixture logical digest unchanged, both initial file and logical inputs identical within workload. Actual worker/helper fingerprints match the intended variant. Production remained unchanged and healthy by the exact identity/protocol guard.

| Source rows | Variant | Predeclared / measured | Reached guarded commit |
| --- | --- | --- | --- |
| 8 | Baseline | 2 / 2 | 0 |
| 8 | Candidate | 2 / 2 | 1 |
| 64 | Baseline | 2 / 2 | 0 |
| 64 | Candidate | 2 / 2 | 0 |

All7 failures remain in the denominator as writer-budget aborts. The successful candidate tick214.134ms includes writer94.163ms,15.432ms writerCPU and76.486ms throttling. One64-source candidate also spent76.8ms in the pre-BEGIN recheck; it cannot be described as a pure SQL-body cost failure. Candidate protocol reads fell to1 per attempt; its64-source aborted bodies processed127/153 RETURNING rows versus approximately16–41 baseline admission attempts, but neither completed the full heavy workload. This demonstrates removal of repeated work, not sustained freshness or accepted throughput. It is the combined admission/cleanup candidate, not an isolated SQL-only causal estimate.

No R21 activation or unchanged A/B retry is permitted from this result. Preserve the negative pack and production R16. Next design must reduce per-candidate crossings while retaining the complete bounded intake, all rejection denominators, dynamic actual-clock cluster/UTC-budget semantics, full/truncated-key conflict behavior, original source/commit expiry and strict epoch/schema/authorizer protection. Any read-phase admission-state reuse must be justified by that existing whole-snapshot equality and tested against full old/new rows, native interrupts and backend concurrency before another candidate is frozen. Merely shortening the period, weakening deadlines or dropping candidates remains excluded. Formal1800s acceptance is still unstarted.

## R22 bounded admission state and unprofiled A/B

The read phase copies requested full/truncated-key existence through indexed PK joins, plus relevant accepted rows covering the current/possible next UTC day and the prior HORIZON tail. Future accepted rows count for the original daily cap but enter cluster tests only at their timestamp. Copies are bounded; unsupported key collation/layout or overflow is explicit unavailable. The unchanged complete epoch/schema check still protects every copied fact before writer authority. Each actual INSERT rowcount determines state updates and paper creation, so additional UNIQUE/CHECK ignores cannot consume a predicted acceptance. The tick-only optimized path uses the existing whole-tick rollback scope; public/isolated admission savepoints and original paper statement order remain. All failures discard state; a strengthened local suffix test also reopens a transaction before rejecting old-state reuse.

Server11 functional/fixture/supervisor checks and171 full regression tests passed, no skips. Complete8/64-source old/new functional tables match; the actual rollback-only connection leaves every table unchanged. Independent execution review found noP1/P2 for protocol`9a5368eaf95098e2b6c3f8075322fa7126ef778c30a32e9bc5ba0f573a938071`, candidate22-file pin`7c1a7abcd8ef2b6ba7e52eff47bff04b93f26add8c4687896a98e797acdc88bb`. This frozen pack precedes only the nonbehavioral strengthening of the local suffix-state assertion.

Both arms disable per-statement SQL profiling, retaining the reviewed parser/forced-rollback connection, real stage observations and CPU/wall/cgroup counters. `sqlProfileEnabled=false`, SQL counters are null. R21's per-statement clocks/classification may materially inflate this small budget; do not stitch R21/R22 into a causal comparison or call absent counts zero work.

Actual supervisor2501332 / owner2501352 are terminal0; all8 trials measured, all units terminal, matched initial files/logical inputs, expected variant hashes and complete rollback verified. Production source/unit/protocol/identities unchanged; backend/frontend container health remained healthy. Research sustained freshness is not asserted by that guard.

| Source rows | Variant | Predeclared / measured | Reached guarded commit |
| --- | --- | --- | --- |
| 8 | Baseline | 2 / 2 | 2 |
| 8 | Candidate | 2 / 2 | 1 |
| 64 | Baseline | 2 / 2 | 0 |
| 64 | Candidate | 2 / 2 | 2 |

Candidate heavy ticks560.003/450.561ms, writer97.169/94.684ms and writerCPU22.672/20.123ms. The light candidate failure remains in the denominator: internal recorded elapsed382.7ms, final_capacity242.5ms, then commit_validation rejects expired writer authority. External measured tick1730.019ms includes cleanup; writer333.488ms/55.192ms CPU. This is an observed mixed result with limited headroom, not accepted stability, a hard timeout guarantee, durable-commit timing or strategy evidence. No period/quota/deadline/whole-epoch gate changed.

Independent review permits source-only staging and guarded release preparation of this useful heavy-workload candidate, with actual R16 safe-FD recovery and all negative evidence retained. R23 four-source staging includes the new module in install/hash/recovery scope; newly created recovery files are quarantined, not replayed into the database. Source-only technical release must be separately reviewed. Its actual sustained freshness must pass before any central rebind or original1800s formal window. At this record, production remains R16 and R23 is not activated.
