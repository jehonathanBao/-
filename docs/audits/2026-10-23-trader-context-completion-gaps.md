## R40 期中报表已实际生成并核对 — 2026-10-24

这是原窗口终态之后的一次只读期中观察，不替代最终工程验收。报表仍明确runtimeAccepted=false、finalAcceptanceReport=false、unvalidated、promotionAllowed=false。原R40性能拒绝结果没有被改写，未再次启动原样测试窗口。

独立审查提出的采集器父超时后遗留report子进程问题，已用真实Linux grandchild复现（RED），并通过独立session/process group、保留未回收leader到TERM/KILL结束、取消信号处理及独立GNU timeout兜底修复。隔离Linux10项测试全部通过、无跳过，审查关闭P2。没有修改生产Rust/前端/评级/通知资格。

在原C8协议及运行版本/研究PID守卫下执行既有report CLI：数据库mode=ro/query_only，前后来源守卫通过，没有发送消息。严格10文件/8MiB传输实际获得10文件、2153962字节；本地重新核对文件摘要与JSON/CSV语义。真实回执1/5/15m表3行、真实分层6行、paper horizon45行及案例审计7684行均可读，实际与模拟时钟没有混用。

本次报告内真实消息2条、独立案例2个，其中1个可评价、1个unknown、0个pending。可评价案例没有达到15分钟顺向先达500美元；只有1例且独立日不足，不能由此推断系统总体效果。发送时实际附加新上下文的消息数为0，不用后来重建上下文补入该子集。模拟比较另表，费用/可执行价格缺失，因此利润为空。自然28日尚未成熟，readiness=pending_28_natural_days；coverage完整性仍未证明，缺口和未知保留分母。不能宣称策略优势或迁移评级。

证据目录：`.runtime/btc-trader-context-20261024-r40-report/`。原输入SHA4b1fbfe4db25327fee0a506fb620982ddbe4d09f0d07f55afd0d5eec45d81bc6；GREEN日志SHA31a16e9e6b5522ae14ced5f59dfc46b1f95d208ba5b3a37ab892e770544a2330；实际report.json SHA739610ee9692719b34af91ea0b92c0f56f89c0d8b5941269787852a1b9a9ea61。原始十文件保存在observed-interim/，采集摘要interim-summary.json，独立JSON/CSV核对semantic-reconciliation.json。

工程仍未完成：原新上下文fresh门与producer500ms门失败、原生200%界面验收尚待实际操作、最终工程验收报告仍不能签通过。下一个性能修复应依据R42真实namespace扫描及源读取证据，同时处理全周期必要工作；不能只把扫描耗时改到别的阶段。

## R40 terminal update — 2026-10-24

The original 1800-second, five-client window has completed. Exact owner/runner handles and runner group are absent. Result: **REJECTED, 9/11 original gates passed**, not a performance acceptance. No unchanged retry or deadline relaxation is authorized by this result.

Context HTTP p95/p99=241.56/545.37ms, 1770 fresh and30 stale of1800; existing behavior1800/1800 fresh, p95/p99=170.28/486.18ms; TOF1800/1800 fresh, p95/p99=146.75/354.28ms. All three HTTP error counts are0. Producer observed p95=1038ms against500ms; maximum1775ms. The1800 client observations are not independent producer cycles. Distinct phase evidence contains359 cutoffs:307 published,52 over_budget.

Distinct phase p95: capacity_preflight591ms (nested inside intake608ms), source325ms, archive_read150ms, snapshot139ms, cohort63ms, queue18ms. Do not sum per-phase percentiles or nested capacity and intake. The complete window supports investigating the remaining exact capacity preflight and source acquisition before adding complexity to the small synthetic serialization loop; it does not prove a replacement is correct or faster.

Independent source checks360/360 recorded,359 valid/1 unknown-error, p99 age upper bound1855ms under the original unknown-as-infinity policy. This passes the specified p99 gate, not an all-valid claim. Sampler deltas718 captured/718 persisted, no added overflow/write errors/timeouts/missing slots. Expired history was never marked fresh. Strategy remains unvalidated and promotionAllowed=false.

Evidence: `.runtime/btc-trader-context-20261024-r40-acceptance/terminal-collection.json`, immutable seven-file `terminal-evidence/`, and derived `terminal-phase-summary.json`. Performance SHA256=7ce7556f8dfb9e98cf639b8b45c3c6401aa8638f432a076780f7cca8d59bc752; distinct phases SHA256=713971003075ae0e60dafcf314ff6b9c1f7064ea66910931dadb88f6a514dd7c.

Build cache/resource repair is independently established: same-source optimized release285.492s, exit0/noOOM, peak6.73GiB; the earlier4GiB limit actually OOMed. Imported deployment does not recompile. This is separate from the failed runtime gates above.

The optional interim report collector has NOT run: independent review identified a cancellation/orphan lifecycle issue in its proposed wrapper. Preserve its prepared inputs and close that issue before execution. Native200% browser acceptance and final report reconciliation remain open.

## 2026-10-24 current checkpoint: R40 deployed; new runtime acceptance pending

R40 is now active and independently inspected: backend f200386e028181753a6908650cce5ecb5f56bd5185ab59e2ac1a19bf72c54773, image0fb041690d9b26bea3e998e3afe3d23f1e28ec8d9548fe885af68f5dd56c406f, PID2731431, actual /proc executable SHA7a109295e57a177cac132d50211842ce697453935f7cf1cb5aeabbb69625ba43. Complete Linux47 groups/1158 and Windows571 regressions pass. Actual release owner285.492s; server imported the binary without recompilation. Exact source, private configuration, other services and network guards pass; frontend PID2363244 and researchPID2551029/restarts0 remain unchanged. R39 is retained for recovery; observation DB was not reverted. See the R40 operation-capacity plan for failed resource attempts and successful artifact evidence.

The next original30min acceptance pack is independently reviewed, protocol3fc26aa7f0734d843c6d09861a43dca2d5f710b6880977b53083930e2b779656 / launcher ed667865099e64501b2d56b54dd977ee2717e10998ef471bde2395cad3e671d4. All original eleven gates remain unchanged. Current warmup-byte P2 was reproduced and fixed before dispatch; local21 tests18 pass/3 Linux-only skip, then actual Linux7 ownership/warmup tests pass without skips. Native200% UI, terminal runtime reconciliation, report/actual-receipt audit and final T0–T9 requirement audit remain open. Natural28day strategy evidence remains pending/unvalidated. The R39 entries below are historical, including their rejected runtime evidence; they are not the current running target.

## 2026-10-24 historical checkpoint: R39 active; full runtime acceptance rejected

The original full1800s window is now terminal and rejected:8/11 gates passed, but context freshness, existing-behavior freshness and producerp95 failed. Producerp95=1101ms,context85/1800 stale,behavior10/1800 stale. Public price360/360 valid,p99age2039ms,sampling718/718 with zero added write/loss errors. Owner/runner actual processes and owned group are absent; frozen inputs/target/research guards verified. Whole-cycle analysis shows even removing entire intake+archive_write leaves an optimistic572ms p95 floor. See `2026-10-24-r39-runtime-window.md` and the immutable terminal evidence directory. No unchanged retry or completion claim. The earlier dispatch checkpoint below is retained as history.

This entry supersedes the older current headings below; their failures remain historical evidence. R39 backend container `d4987ed586ec5cd560362fb166ca4efcfa06c496fddd0a7aaa982f62eb4a9676`, PID2673415, binary `583c68da608b5148e89757adaf58c7359485bf2068411d63a5c2c2ac7c8d76c5` is active. The full original backend matrix passed47 groups/1147 tests; optimized artifact owner completed588.803s. Frontend and research worker identities were preserved. These are engineering/deployment results, not full acceptance.

One original1800s/five-client window was dispatched at1792785903251, protocol `f94ad6cc8b52399fe241da28fbccba13b3379bb9d44c5690b685d8ab58c9421e`; launcher `ca1343b7a043ae3fb6f546efc650b8d46aa5c01bd79e8749afb6e43bd5ba2541`. Readiness passed after25.6s/three consecutive fresh observations, retaining earlier stale/unavailable observations. At1792785977773 both owner2696007/startTicks37353843 and runner2696008/startTicks37353851 were independently live in /proc; partial performance output existed. No terminal result or runtime-identity proof existed yet. All eleven original gates remain unproven. Do not redeploy during this locked window, restart on an observation timeout, or interpret partial results as acceptance.

Evidence: `.runtime/btc-trader-context-20261024-r39-acceptance/dispatch-verified.json`, `continuation-observation.json`, `process-live-verification.json`; current build/history/ledger audits hold the preceding causal evidence. Remaining work includes terminal full-window reconciliation, native200% UI and production screenshots, report/actual-receipt reconciliation and final requirement audit. Natural28day evidence remains pending/unvalidated and cannot authorize rating or notification promotion.

## Current production R30/R31: research freshness repaired; overall acceptance still open

R30 fixes the proven startup BEGIN IMMEDIATE/BUSY exit on an already initialized DB; actual Linux194 tests pass. R31 raises only the research CPUQuota25%→100%, independently shown to remove scheduler throttling. Actual terminal apply0, worker2551029, source0dee..., unit1eb..., unchanged C8/R38 identities. Full120244ms/25 samples:25 distinct ticks, maxage3839ms, no new gaps/overflow,48/48 observations reconciled, no added capture drops/write errors/timeouts/slots. All sources/unit/protocol/FD guards pass. This closes the short research freshness sub-gate only.

Overall still fails original acceptance: context producerp95=867ms, intake deferred25/25 (24capacity_preflight_changed,1writer_busy), writeSkipped/ledgerFailures each+24, behavior historyFailures+4. Exact branch of ledger failures remains unknown. Formal1800s/5clients, UI200%, report/receipt reconciliation and final taskbook audit remain open. Next evaluate a strict Rust capacity-only conservative bound and deterministic anchor-phase evidence. Full causal record and actual release/observation identities: `docs/audits/2026-10-23-delivery-delay-root-cause.md`. Never retry an unchanged failed window or weaken gates. The following entries are historical.

## Historical R23; activation succeeded, sustained freshness FAILED

R24 fixture-only cost investigation is now terminal and does not change production: supervisor2520000/owner2520019 exit0;4/4 predeclared observations,3 replay completions and1 preparation-budget failure retained. The completed writer transition/replays82.178/88.372/94.095ms leave insufficient demonstrated margin for the real writer body under100ms. Source/unit/protocol/runtime guards, fixture digests and zero candidateDML all verified. Server14 diagnostic tests passed/no skips. No production read-set authority or formal window is approved; next work must reduce/validate the replay representation cost before implementing a production optimistic protocol. See the capacity-cost audit and R24 frozen results; do not retry the unchanged failed observation or change deadlines.

R23 four-source release was dispatched once: owner2508571/child2508572 reached actual terminal exit0 at1792759713014, journal `healthy`, workerPID2508945. The same frozen24-input package passed actual server182 tests/no skips (49.202s), inputSHA256 `6a675b788c6d0ec10a68b1907ba59dfa8fc1bb30aa050e1b979fa2a05fc48840`. Final independent release/recovery review found noP1/P2 and approved only one activation plus the original120s passive observation. Before/after sources, unchanged unit/C8 protocol and true SQLite main/WAL/SHM descriptors were verified. Backend/frontend remain the original healthy R38 identities; CPU25%, Memory256MiB, Nice10, network isolation and1000/100ms budgets unchanged. No DB rollback, protocol reset or notification-policy change.

The complete120319ms/25-sample window at1792759742472–1792759862498 FAILED:17 distinct successful ticks, age125–29225ms,4 samples above10s, gaps1188→1189, overflow0. No observer errors; all source/unit/protocol/FD/worker-command checks true and PID stable. Through1792759905255 the service had19 fixed transient failures (actual SQLite BUSY plus after-BEGIN preparation changes) and5 budget failures. These counts cover the activation-to-inspection interval, not only the120s window. Do not retry the unchanged window or start formal1800s acceptance from activation success. The next architectural review concerns complete relevant-read-set validation under the fast conservative WAL capacity bound; exact fallback must keep full epoch equality. No such relaxation is implemented or deployed.

One additional public GET returned200/fresh at232.044ms, snapshot age6793ms. It contained18 expired cases and2 available historical Binance-perp price responses (24/24 and23/24 native slots). This supplies limited real production path evidence, not fresh directional support, cross-venue coverage or T4/T9 acceptance. Evidence: `.runtime/btc-trader-context-research-20261023-r23/` release review, activation records, sustained-health, post-sustain runtime check and public-context-runtime. Formal runtime bindings remain R9/fail-closed; full UI/native200%, report/receipt reconciliation and final requirement audit remain open.

## Historical R16 production; R23 staging before its actual activation

R22 frozen protocol9a5368.../candidate22-file pin7c1a7a... passed actual server171 full and11 functional checks, no skips, plus independent execution review. Read-phase bounded state remains protected by unchanged whole-epoch/schema checks; writer uses actual INSERT witnesses and original dynamic clock/eligibility rules. Native/suffix failures roll back the whole tick and discard state. Public admission/savepoint behavior and paper ordering stay unchanged.

Actual unprofiled fixed-input A/B is mixed: baseline8-source2/2 versus candidate1/2; baseline64-source0/2 versus candidate2/2. Every one of8 measurements and failures remains present, all diagnostic writes rolled back, source/unit/protocol/backend/frontend identities unchanged. The light candidate failure's internal382.7ms versus external1730.019ms including cleanup is retained; candidate heavy writers94.684/97.169ms provide limited margin. These support further guarded verification, not stable performance acceptance. R23 stages four sources with the new module explicitly installed/hashed/recovered, retains actual safe-FD R16 as recovery, and has not switched production. No formal window or gate relaxation. See `docs/audits/2026-10-23-research-capacity-cost.md`.

## Historical R21 candidate: partial improvement, not deployed

R20's actual predeclared8-trial nonempty identical-input experiment measured every trial and retained all failures. Smaller CPU periods did not improve completion:100ms period1/4 reached guarded commit versus10ms0/4;7 writer-budget failures. Every diagnostic change rolled back and production identities/limits remained unchanged. No period change is justified. R18 aborted before fixtures with unknown OperationalError; R19 had0 valid measurements due to an empty fixtureWAL. Both failed packs remain preserved rather than reused as passing results.

R21 candidate removes repeated protocol/JSON work from writer admission and combines dynamic eligibility SQL while preserving all policies, boundaries and strict epoch checks. Native interrupt regression additionally fixes cleanup-only progress cancellation before owned rollback, after identity validation. Server11 functional/fixture/supervisor tests and160 candidate tests all PASS, no skips; old/new complete8/64-source functional rows match and the actual rollback-only connection leaves every table unchanged. Frozen candidate pin890b6ff0... and protocol5e4151... passed independent execution review.

Actual R21 supervisor2492380 / owner2492400 terminal0, all8 measured and every input/digest/variant/production guard verified. At8 sources baseline0/2 versus candidate1/2 reached commit; at64 sources both0/2. All7 remaining attempts are writer-budget aborts. Repeated protocol reads are reduced to1 and more candidate rows can be processed before timeout, but the full heavy workload still fails. This is not performance acceptance and R21 was not activated. The next design reduces per-candidate database crossings while retaining full intake/denominators and dynamic clock/eligibility semantics under the unchanged strict snapshot equality. See the complete result and caveats in `docs/audits/2026-10-23-research-capacity-cost.md`.

Formal1800s acceptance and central binding update remain blocked by unproven sustained research freshness. UI200%, report/receipt reconciliation and final requirement audit remain open. No completion claim, protocol reset, notification-policy change or strategy promotion is authorized by these tests.

## Current override: R16 capacity scan correction activated; sustained freshness FAILED

R16 owned activation owner2464780/child2464782 reached terminal exit0 at1792753462807; journal healthy, workerPID2465029, NRestarts0. Inputs `e7ee894e44426c3b66a020818fe411d76cd92ba02ef92d4fcc5c9d60c608ef85`; all21 frozen files verified. Actual server164 tests PASS; local164 ran with160 pass and4 explicit Linux skips. Only capacity helper changed in the three-file production manifest: `3b04c5c7a035aaa1947cb4fda358d619c163c356cde1b9d52cb023f6cd42df8a`. Worker and report-export bytes, unit71fd..., original protocolC8 and R38 backend/frontend stayed unchanged. Recovery restores the safe-FD R13 baseline, never R10; no database rollback or protocol reset.

The independent64MiB WAL scan trigger was removed; whole same-generation WAL upper,242/250MiB bounds, FD/schema/age/epoch and guarded100ms/1000ms budgets remain. Actual same-quota forced-rollback R15 diagnostic reached commit3/3 at190.6/101.6/92.1ms with capacity_read1.9/1.4/1.1ms, but all3 had zero new candidates. This closes the measured repeated-scan defect, not sustained runtime acceptance.

Full passive120400ms/25sample window at1792753515549–1792753635550 FAILED freshness:13 distinct ticks, health age243–24320ms, gaps1029→1034, overflow0. Every source/unit/protocol/FD check true, stable active PID. Actual service still shows native BUSY, after-BEGIN preparation changes and budget failures, including writer276ms and refresh5005ms. Current resource evidence: cpu.max25000/100000, no memory high/max/OOM events, IOWeight10, observed I/O pressure low in the short sample. This does not yet attribute every slow attempt to throttling. Busy retries already sleep1s, normal5s; do not diagnose them as a5s busy retry.

No unchanged-window retry or formal1800s acceptance has started. Central runtime/collector bindings intentionally remain R9/fail-closed until liveness is actually repaired; UI/native200%, real report and notification reconciliation remain open. Next step: associate per-stage CPU/wall/throttle/ancestor limits and use predefined nonempty same-input forced-rollback comparisons before changing period or readset semantics. No gate or notification policy was relaxed. See `docs/audits/2026-10-23-research-capacity-cost.md` and `.runtime/btc-trader-context-research-20261023-r16/`.

## Current override: R13 lock repair activated; sustained research acceptance remains open

R13 actual owned activation owner2442448/child2442449 reached terminal exit0 at1792750267737, with journal `healthy`, original protocolC8 unchanged and no database rollback. Approved inputs `dfe03c47bb1d3089a98b210e1ce8d78c7d5a9f5bddf5b08f7f1aad4f10210e53`; worker9e515a5c.../helperab7b97c1... match the frozen three-file manifest. Actual server full161 tests PASS; local161 ran with157 pass and4 explicitly skipped Linux cases. Tests and deployment are not performance acceptance.

The raw main/SHM open/close was removed. A single controlled SQLite connection owns main/WAL/SHM lifetime; Linux proof binds its attributable FD/device/inode/path, rather than a helper-owned descriptor. Refresh uses a closed read-only transaction on that same connection. Connection identity loss exits74 before SQL cleanup; failed state restoration exits75 and cannot reuse a published proof. Default open remains `mode=rw`. Recovery restores only the three source files and leaves the known-bad R10 baseline stopped.

Actual post-activation snapshots at1792750267372 and1792750359513 showed external health advancing, all three real SQLite FDs current (main559814/WAL600617/SHM600618), unchanged unit/protocol, PID2442955 stable between those snapshots. Startup had one automatic service restart; no fatal identity/restore code observed in the fixed-code journal summary. Backend/frontend IDs/images remained unchanged and healthy. Complete passive120108ms/25samples at1792750433443–1792750553444: all FD/source/unit/protocol checks true, PIDstable,14 distinct ticks, health age1394–12025ms, gaps947→954, overflow0 unchanged. Sustained≤10s freshness therefore FAILED. Preparation conflicts and read/write budget failures remain; no deadline/quota/protocol was changed and no formal1800s window has started. Evidence: R13 `sustained-health-120s.json` plus safe diagnostics.

R11 andR12 were never activated. R11 full server160 had7 child-import failures caused by inherited cwd; R12 fixed that and retained one real-clock100ms timeout in a functional ordering test. R13 fixes only that test's clock and adds a deterministic +101ms writer-deadline/full-rollback counterexample; actual production100ms/1000ms budgets remain unchanged and need independent runtime evidence. All failed snapshots/results remain preserved. See `docs/audits/2026-10-23-research-sqlite-lock-repair.md` and `.runtime/btc-trader-context-research-20261023-r13/`.

Post-window diagnostic also recorded refresh69363.3ms/6538.0ms (cooperative5s budget overshot), so the next step must measure full refresh/read/write costs under the unchanged quota, not merely remove epoch equality. Current resource samples show~106.1MB memory without OOM/reclaim/major faults, historical CPU throttling and IO wait; they do not prove one exclusive cause. The independent review permits considering complete relevant-read-set validation only on a proven fast WAL bound; exact fallback must retain epoch equality and first-come/absence/price/health facts must be revalidated. Detailed next steps and evidence are in the repair audit. No active build or acceptance-window process remains; R13 research service continues running, goal remains active/unaccepted.

## Historical containment: R10 research stopped after verified orphan WAL/SHM P1

R10 PID2423004 actually held deleted SQLite WAL inode600618 and SHM600619 while the current paths referred to inode600620/600621. Its internal previous-health timestamp advanced beyond the health visible to an independent host reader. The helper checked its own retained descriptors, not the actual SQLite connection's WAL. Prior static proof approval and the 150 passing tests therefore do not establish safe capacity authority or durable cross-process visibility.

Only the research unit was stopped after privately preserving both orphan descriptors (forensics only, not a consistent snapshot; no database restore or checkpoint). Actual MainPID became0 and the process disappeared. Backend/frontend identities and healthy status were unchanged. Evidence: `.runtime/btc-trader-context-research-20261023-r10/{sqlite-fd-identity,orphan-containment}.json`. The research service must remain stopped until a deterministic Linux cross-process lock/visibility regression and replacement connection-identity proof pass independent review and actual runtime verification.

Root-cause hypothesis: raw main-database `os.close` in the capacity helper cancels the process's SQLite POSIX locks, bypassing SQLite VFS deferred-close bookkeeping. SQLite documents this in howtocorrupt.html section2.2. The specific external process that unlinked the original WAL has not been identified. Do not treat a helper-owned FD as proof of the SQLite connection's WAL, replay the preserved orphan files, or loosen existing acceptance thresholds. R11 synthetic-only reproducer is in progress. Formal R38 acceptance has not started; T0–T9 remain incomplete.

Exports raw hash changed from1a0e9e... to16a7d6... during R9 staging; verified newline-only with unchanged AST, not identical raw bytes. R9/R10 historical activation/test records below are superseded by this containment status.

## Historical: R9 activated; sustained freshness failed

R9 three-source research release is activated: owned runner2413892/child2413893 actual terminal exit0, durable statehealthy, root worker1861682374ca21181515eed684119db2a6dd5e51548a5c4932b1128e27cc493a and capacity helpered4433006312bb5afc2e3b8de4b20921f044ec066b2c76a66b73a13ff9ba2526 match manifest. Exports unchanged. Inputs63069e262a5fbb410de9669457708d68e0f4a63a6c43cfe89de8f59b5c930fcd; unit71fd... and original protocolc8ab... unchanged; no DB rollback. Actual local146 and staged-server146 tests PASS, independent code/recovery reviews no P1/P2.

The helper uses exact namespace baseline + whole same-generation WAL + exclusive transaction own-positive-used-page growth; issued read/write objects are one-use authorities. Same-connection preparation epoch/schema/total_changes must survive RO→IMMEDIATE. Closed action authorization rejects REINDEX/DDL/outer transaction escape; guarded commit measures after all body writes and checks expiry. Post-COMMIT cleanup cannot relabel success. Near-limit or large WAL uses an exact same-RO-view fallback; intake can stop while existing maintenance continues. A separately logged refresh has a five-second cooperative deadline, not a hard wall-clock guarantee; normal tick1000ms/write100ms and CPU25%/Memory256MiB/Nice10 stay unchanged.

Isolated same-quota full-worker diagnostic reached forced rollback at commit7/8, tick85.7–214.9ms; one external preparation change correctly aborted. No diagnostic write persisted and no receipt was synthesized. This justified activation, not sustained acceptance.

Actual passive120145ms/25samples:17 distinct successful ticks, PID2414078 stable, all source/unit/protocol checks true, but final health age14389ms; allAgesWithin10s=false, gaps932→934. Service therefore remains NOT accepted for sustained freshness. Since activation through subsequent inspection:33 transient_database_busy and5 budget_unavailable; refresh durations693–3318ms. Next distinguish lock acquisition vs optimistic preparation conflicts and read/write budget phases; do not loosen freshness or retry unchanged activation. Evidence `.runtime/btc-trader-context-research-20261023-r9/{activation-observation,sustained-health-120s,live-failure-classification}.json` and integration-lab worker-quota-diagnostic.jsonl.

The reviewed R9 seven-file acceptance binding has local22 PASS and immutable map697b52939587411bb9b5da9e7e4593ba5996102d7e8bb8a254d0639a01998f95. Server copy of all seven new hashes completed, but the extra server unit run failed because oldR35 test fixtures were absent in central. Keep that failure as packaging evidence; run fixtures in isolated test space, never fabricate formal acceptance files. Formal R38 window has NOT started; old-source binding upload cannot simply be rerun because central now contains the new map. Backend/frontend R38 remain unchanged. Natural28d and T9 remain incomplete/unvalidated.

## Earlier override: isolated WAL identity primitive tested, no capacity authority yet

Production passive20x1s header observation used noSQLitepin/writes:2generations, sameinode andsame40759192bytephysicalfile. Thussizealone cannotvalidateproof; cachecanhaveusefulsame-generation intervals butavailabilityunproven.

Review rejected long-RO-pin-as-guarantee: readmark0 permitsrestart; firstspill/commit mayrestartafterlock; lazy30s/64MiB thresholds are nothardTTL/WALcaps. Design note corrected. Revisedcandidate uses closedbaselineROsnapshot +retainedreadonlyFD; fastreadprepare then BEGINIMMEDIATE with sameconnectionepoch/schema/totalchanges equality and after-lockfile/generationvalidation; oneTX ownusedpagesgrowthbound, postcommitgenerationchange discardsreuse. Fullcontract stillunderreview.

Newexperimental scripts/trader_context_capacity.py reads two32-byteheaders only, validatesmagic/version/pagesize/checksum andfd/pathidentity/generation/length; maskederrors.5syntheticrealSQLite/tempfile checks PASS including readmark0restart,TRUNCATErestart,identicalheaderreplacement,corruption/partialheader,partialtail andshrink. Module is NOT worker-integrated and is NOT capacityallowauthority. ActualREDmissingmodule then full122tests(including existing117)PASS retained .runtime/btc-trader-context-research-20261023-r9-proof-lab/. Independentprimitive andtransition-contract reviewrequested. No uploadorproductionchanges; noformalwindow. R7restored researchstillnotaccepted.

## Current override: stop timeout route, evaluate structural capacity proof

Actual samequota forcedrollback2s diagnostic8/8 rejected (6budget,2BUSY_SNAPSHOT; no writes retained). This rejects further timebudget scaling as the next fix. No productionbudgetdefaultchanged. Database/WAL readonlyfacts3770359808/38472592bytes, journalWAL,page4096,auto_vacuum0.

Read existing Rust ArchiveBudgetProof first: sameconnection epoch proof cannotbe borrowed crossconnection. A boundedreadonly-baseline +whole-WAL conservative growthproof is now a design under independentreview, NOT code/result: .runtime/btc-trader-context-research-20261023-r8/capacity-baseline-design.md. Must prove same-generation pagegrowth, snapshot/stat ordering, ownDMLglobalpagebound, invalidation andboundedpin/WALlimits; never use stale exactbytes or approximate namespacefree space. No compressed data migration or cooperative namespace triggers introduced. R7 filesrestored, researchsustainedhealth/T9 remainunproven, noformalwindowstarted.

## Current override: R8 activation rejected; classified cause is budget, not busy

Scheduler-only R8 actualmainloop RED old5secvs1sec; local andactualserver117PASS, independentreview noP1/P2 and tickAST identicalR7. Before sources nowR7 worker/helper, serververified. Ownedactivation2393469 exited1, journalrecovery_failed. Actualroot twofiles verified restoredR7; serviceactive but heartbeatstale. Preservebackup/journal; noDBrollback/protocolreset.

R8 startup scheduleVersionbusy_retry_v2 actualjournal at1792743035283; observed5budget_unavailable and0transient_database_busy. This disproves shortBUSYdelay as the present fix. Fullnamespace readonlyaggregate now351.5ms unrestricted, total119541760bytes: first_observations84439040,snapshots14610432,prices8409088,current4988928; ~114MiBtotal/~80.5MiBfirstobservations. At25%CPU1sec preparation budget may be physicallyinsufficient; need explicit boundedreadphase resourcecontract review or furtherstructuralcost reduction. Evidence .runtime/btc-trader-context-research-20261023-r8/{failure-classification,capacity-breakdown}.json. No unchangedactivationretry.

R38 sevenfileR8 acceptancebindings22tests/exactdiffreview passed, uploaded+hashverified, formalwindowstillnotstarted. Backend/frontendR38 unchanged. Next design review requested before morecode; preserve originalbackend500ms/1sec andall11formal1800sgates. Do not claim researchhealth/stability orfinishT9.

## Current override: R7 active, sustained research freshness not accepted

R7 actualactivation ownedPID2389167 exit0, durable statehealthy and new tick. Unit unchanged, database not reverted, unvalidated retained. Actual staged116 tests PASS, fullsourcepins verified; worker6ccd48eb0753f86258c98772c7a063143fd9e1f556a5baf7263c14235c0b3fc5. Actualquota diagnostic8attempts:3 reachedforcedrollbackcommit,2budget,3busy; not acceptance.

Passive45s/10samples shows4distinct successfulticks, lastage24.431s; allAgesWithin10s=false. Admissions1215->1407; statuses papercomplete45/unknown45 unchanged in this interval. This disproves sustained freshness despite successful activation. Do not start formal1800s based on a one-time healthy record.

Backlog bounded query found oldest unrecorded observed1792596181835, recent10s sources0, prior60s only256source_universe admissions. Thus historical backlog is real, but current evidence does NOT prove a fresh source was excluded; do not invent fresh candidate delivery/missing alerts. New-R7 runtime/collector bindings7files have reviewed exactdiff and22tests; uploaded+serverhashverified; formalnotstarted. Next consider classified BUSY retry interval (singleinstance1s minimum after failure,5s success) while budget/schema/protocol failures retainnormalinterval; version actual schedule change and evaluate sustained coverage/CPU, nointernaltransaction retry or protocolreset.

## Current override: R7 candidate preparation and commit expiry implemented locally

Candidate/source parsing, component policies, context facts, closed baselines, legacy anchors now prepare in the pinned read phase before firstDML, with original bounded row limits. Prepared universe rows remain observations, actual admissions use real elapsed clock. Source10s/context expiry and15s observed-age limits are checked at admission; expiry during inserts rolls back entiretick before commit. Trigger-origin DML denied; unsupported main/temp research FK schemas rejected before prepare, addressing same-connection stale-preparation P2. External WAL snapshot upgrade conflict remains failclosed.

Actual previous-step RED for candidate-in-writer and research-trigger input rewrite retained; current hardening31 and full staged116 PASS. Synthetic same-input fixedclock comparison against stagedR6 matches all8research tables (including23admissions,42paper,84short,unknown miss), canonical JSON compared. This is bounded fixture equivalence, not wholemarket/strategy validation. Evidence .runtime/btc-trader-context-research-20261023-r7-candidate/. Freshness changes intentionally reject cases expiring during preparation/commit. Independent review requested; no candidate upload/activation or formalwindow yet. Research total1000ms is an explicit changed internal contract; writer100/resources/backend gates unchanged.

## Current override: R7 development read-phase step, not released

Local Python worker now uses equivalent aggregate namespace queries and computes bounded due6 path outcomes/JSON and fixed-window miss labels in the same pinned read snapshot before firstDML. Due jobs cannot include currenttick new admissions because their clocks are in the future; historical miss prior cutoff precedes this tick's new actual admission clock. Original per-targetSQL update predicates remain pending-only. Actual oldR6+newtest RED proves path evaluation previously heldwriter; current hardening27/allbehavior94/stagedfull112 PASS. Evidence .runtime/btc-trader-context-research-20261023-r7-development/. Increment sent for independent review.

Candidate resource contract explicitly changes internal research total budget250->1000ms, writer still100ms included in total; CPU25%/Memory256M/Nice10 unchanged. This is not an unchanged-budget claim and does not alter backend500ms/1sec or formal1800s11gates. Candidate preparation is NOT yet fully outsidewriter: source/current/baseline computations and actual-clock expiry revalidation remain next work. No upload/activation/formalwindow. Preserve R6 failedactivation and actualquota negative evidence; current local passing tests do not prove service health or T9 acceptance.

## Current override: read-cost equivalence experiment completed; no budget change deployed

R6 actualquota diagnostic with tick budget_ms=1000 (forced rollback only, default unchanged) also failed3/3: writer100ms exceeded at914.1/707.0/698.0ms total. Therefore raising total timeout alone does not repair service. Evidence readphase-budget-diagnostic.json.

Independent design review recommends explicit research resource-contract revision only alongside single-snapshot readonly preparation + SQL-only short commit, no new background tasks/cross-connection cache/batch reduction, same external WAL/trigger/capacity failclosed gates and actual-service evidence. Such total research preparation budget revision must be disclosed; original backend500ms/1sec and formal1800s11gates remain unchanged.

Actual Python SQLite same-snapshot readonly comparison underCPU25%,Memory256M,Nice10,UID999: legacy nonresearch dbstat789.1/709.1ms wall,190.8/183.5ms CPU; aggregate510.3/591.9ms wall,134.4/142.9ms CPU. All4 exact bytes114446336 equal; persistedfalse. aggregate saves cost but does NOT meet250ms or independently repair writer phase. Evidence aggregate-cost-diagnostic.json. Next implementation must remove path evaluation/candidate preparation from writer and retest real limits, with prior failing versions retained. No unchanged activation retry/formal acceptance window started.

## Current override: actual constrained worker root cause reproduced

Read-only unit inspection confirms research CPUQuota25%,MemoryMax256MiB,Nice10,UID/GID999,PrivateNetwork/ProtectSystemstrict. Isolated transient diagnostic reproduced these CPU/memory/network/filesystem limits and dropped to UID/GID999 after importing the pinned R6 candidate; commit was overridden to force rollback. All3 attempts SQLITE_INTERRUPT before any DML: elapsed300.6/251.7/411.1ms; trace shows full non-research capacity scan consumes remaining250ms wall budget underquota. Last sample pre-read16.5ms then capacity interrupted276.3ms. Overshoot includes OS quota scheduling/progress callback granularity; no budget was changed and nothing persisted. Evidence .runtime/btc-trader-context-research-20261023-r6/service-budget-probe.json and service-limits.json.

This disproves standalone timing as service readiness. No unchanged R6 activation retry. Runtime11gates remain unchanged/notstarted. Need resourcebounded capacity/read-phase design and measured service acceptance; design review requested before further code. R38 frontend/backend deployment remains previously accepted, research/T9 still incomplete.

## Current override: R6 research activation rejected

R6 preactivation source/input/runtime guards passed; reviewed worker/input hashes remain4bbf26676a8655287b109a61b8482cfe4c81b561faf174087733011abda14006 /658eae3a954571a078f17e4415579dee7601abd185ffcdc751568752bdc2dc0a. Actual staged111 tests passed; static review closed trigger/FK capacity escape using DML authorizer.

Actual R6 activation ownedPID2380722 exited1; journal recovery_failed. Lifecycle evidence proves stop/start succeeded quickly, candidate fresh-health45s check failed, old sources then restored and restarted; restored health also stale. Sources match exact before hashes. This contradicts research-service acceptance, despite unrestricted rollback-only diagnostics reaching commit. Do not rerun unchanged activation or start formal1800s window. Next investigation must explain actual service execution/limits versus standalone diagnostic. No DB/protocol reset or real-message simulation occurred.

R38 frontend/backend already activated successfully (unchanged). Runtime/collector research bindings updated locallyR5->R6 with derived pins only;12runner/verdict+10collector tests PASS, independent exact-byte review noP1/P2. These revised tools are not yet uploaded or run. Task remains incomplete.

## Current override: R38 activated; research R5 rejected; capacity repair under review

R38 final build exited 0 for both services. Final backend log SHA256 c927e371984639e2fb9868d309998887ca6b4847e31cbe816ac60b86c8bf938f attributes 47 groups/1131 passing tests. Backend image 369da0240353b417642d37338688def44de5cd560a6129bd97653f420a192b92 (binary 0716a0c9e3059e1c3e6b7783c16a88fd0ea71015171f5b013e3f1273ec5a6c79) and frontend 812141e0e7e90fbf78484128ba3e693892b70c35927fc9ebbbc8f306f5eac800 activated, healthy; activation exit 0. Immutable old image references verified immediately before switch. Existing deployment guards passed.

R5 research activation exited 1; durable journal recovery_failed. Root worker files verified restored to before hashes, unit active but DB heartbeat stale. Do not call research healthy or start formal acceptance. No database rollback or protocol reset. Preserve R5 logs/journal/backups.

Three rollback-only old-worker probes consistently stopped at full-namespace dbstat under 100ms writer deadline; an independent complete read took ~158ms. Candidate Python fix moves the unchanged non-research partition into the same read snapshot before writer acquisition, then counts research-owned tables/indexes before/after writes. Total250ms/write100ms and exact242/250MiB limits retained. Snapshot upgrade conflicts roll back. Old-code deterministic130ms scan regression RED; current hardening25 and staged full110 PASS. Candidate actual-server forced-rollback probes: commit reached201.6/211.7ms total, writer28.9/28.8ms; one SQLITE_BUSY_SNAPSHOT227ms, all persisted=false. Evidence .runtime/btc-trader-context-research-20261023-r6-diagnostic/. This is diagnostic only: independent review, frozen research release/recovery handling and actual service acceptance remain pending. Formal1800s R38 window has not started. Natural28day evidence remains pending/unvalidated.

## R38 服务器47组1131项已核对通过，正式程序构建仍运行

当前服务器 compile-backend.log 的完整测试阶段已由固定82f...日志校验器逐目标严格解析：47组1131 passed，failed/ignored/measured/filtered均0，perTargetCountsVerified=true；此前R34双视图、非空coupled evidence、idle ledger及新增提交后超时反例均本轮通过。实际证据 server-test-phase-verification.json，日志快照 SHA `a8a9e91dd5676a36481aa5a858959796fb5e7e8c5348f2a1e22089f96823d3c2`。

这只是测试阶段快照，不能当作最终build日志或release完成。实际构建仍存活，正在 cargo release 编译，尚无build-job-result、无activation标记。仍须最终exit0、最终日志/源守卫及镜像内binary哈希匹配，才能推进切换；之后还有R5健康、原1800秒窗口与完整UI/通知/报告闭环。

## R38 验收工具已暂存并逐字节核对（窗口未启动）

将独立复核过的 R38 九文件及三个冻结共享模块暂存 central 运行目录；已有同哈希共享文件保持原样，仅上传缺失项。另向 R38 work 追加两个已审日志/报告校验模块，不进入冻结 backend-context 或生产源码。远端重新核对全部14文件 raw SHA、普通文件及非符号链接；uploadedHashesVerified=true，实际 r38-acceptance-started 标记不存在，runtimeStarted=false。见 r38-runtime-staged-verification.json。

同次实际/proc检查确认 build runner PID2334056 仍存活且命令匹配，前端镜像812141...已构建，后端编译持续推进、尚无终态。未改 Rust 冻结源、未另开 Cargo、未 activation 或研究worker启用。仍须 build terminal0及逐目标测试、实际产物与新鲜基线、R38/R5身份健康、预热后才能启动1800秒原门槛窗口。

## R38 前端产物与 R5 服务端暂存测试完成，后端仍构建

最新实际进程检查：R38 build runner PID2334056 存活且命令匹配；前端7文件130项测试通过并完成构建，候选镜像 `sha256:812141e0e7e90fbf78484128ba3e693892b70c35927fc9ebbbc8f306f5eac800`。后端 cargo/rustc 实际活跃、尚无 build-job-result，仍冻结所有 Rust 输入，不启动其他 Cargo，不激活。

R5 18文件已上传独立暂存目录；先核 inputs0119... 与17文件、R38三publisher/manifest哈希，再实际执行107项服务端隔离测试：exit0、3.641秒总用时、2.503秒套件，源哈希前后相同、workerActivated=false。原服务、数据库协议不变；新worker仍须R38真实上线后按身份与health守卫启用。

R38运行验收工具9文件已从审过的R37派生并独立复核，无P1/P2；实际22项本地测试通过。唯一逻辑以外差异为版名/R5 pins/contract与lib556计数；探针文本相对原R35仅输出名称变化，原11门槛和完整28日协议不变。固定contract SHA `f9b3de7a5c636cf8a6fc2e8337e337ea9f9465f0ca43300bd47af421b76c0afd`。未上传或启动正式验收，静态复核不代替实际build、activation、R5健康与预热证据。

## R38 全量本地通过，实际 prepare 完成、隔离构建已启动

原47组完整回归实际 exit0、1131 passed（lib556+integration575），585.703秒，所有目标逐项归属校验通过、源码运行前后及上传前仍与冻结一致。账本局部21项/确定性RED证据保留；不替代正式生产性能验收。

activation静态复核发现的恢复后守卫P2已由真实rollback调用反例复现（四漂移RED），最小修复为旧服务health后、成功记录前重新check_after(recovery=True)，保留exact-before源码检查。6项scope tests通过，独立复核闭合；实际R35两ref均完整sha256，执行切换前仍须fresh核不可变ref。R38 sync raw SHA `c13c7dfb76c8f976e5a4c2f8fe3c4442be4dcca95f61a5e7a9f59fdf6794fb61`。

R5研究源17项未变，仅publisher pin相应更新；当前inputs SHA `0119db1bbe350b8a8d8123ec308fac8a535f21733762d4952323ac44d9506fcf`，107项再次通过，独立复核无P1/P2，尚未上传或启用。

R38八项上传字节与清单哈希核对通过；实时R35 source/runtime/config/others/network基线及immutable refs核查通过。实际prepare exit0，29项、backend/frontend两服务、private backups留服务器，alt/research更新均false。随后新鲜guard再次通过、确认无其他Cargo，启动串行隔离构建 PID2334056；已通过/proc确认进程存活及remote-build-runner.py命令匹配。尚无build-job-result，未activation。此前R37及diagnostic1失败原件保留；不原样重跑它们。

仍待服务器完整测试与产物、对应研究worker启用、正式1800秒原门槛、生产UI/通知回执/报告逐项闭环。此前投影失败归因及整体性能不因本地绿色自动消失。

## R5/R38 前向研究绑定准备完成（未启用）

为避免旧 R4/R37 入口用于新候选，已生成 R5/R38 绑定：17项中16项与 R4 逐字节相同，入口仅三处 WORK/PUBLISHER/REVISION 变更；新 inputs SHA `88dcb974b880419c70da9984a573231b08437ca713f58c36b91f4a2068e3bf26`。107项本地测试实际通过，源哈希前后相同，独立复核无 P1/P2。

尚未上传或激活；仍必须对应 R38 真实上线后，验证镜像/容器身份、原服务单元及新鲜健康 tick。原 worker、数据库与原28日协议均未改，不能将入口测试通过作为研究已启用或策略通过。

## R38 范围准备与复核完成，尚待完整门禁

R38 本地发布包29项=R37原28项+behavior_current_projection_tests.rs的失败诊断。新增项 before 由实时 R35 root 源 SHA 与 R37 before snapshot 双核一致；其余 before 基线沿用且实时 guard 通过。实际增量仅账本 terminal-prefix 清理及两份诊断测试；前端5项范围、其他服务、研究worker和配置范围不变。

5项 scope tests实际通过；独立复核 manifest/approved/tar 路径全集、普通文件、LF源码哈希及八项脚本/归档 raw SHA 完全匹配，无 P1/P2。复核仅授权在本地完整门禁通过、冻结源未变、服务端 prepare 重新通过基线守卫后进行隔离构建，不含 activation。

当前原47组本地完整回归 session82362仍运行，实际 compiler 进程持续推进；未上传、未prepare、未build R38，R37与diagnostic1失败记录全部保留。正式性能与此前投影失败归因仍未闭环，不提前签工程完成。

## 账本边界修复 GREEN 完成，完整后端回归已启动

真实 RED 的“已提交首项仍排队”已由最小清理边界修复消除。完整 write_isolation_tests 模块实际 exit0，21 passed / 535 filtered，2.73 秒；包含原 idle_ledger 失败项、提交后超时前缀、写预算、容量扫描不占写锁、历史/失效编辑及不可变回执相关回归。独立静态复核无 P1/P2；不代表服务器或正式性能通过。

与 R37 全量门禁冻结源相比，实际仅三个文件变化：两份失败诊断测试及 trader_context/runtime.rs 最小账本修复。已冻结当前输入并启动原47 targets全量（预期 lib556+integration575=1131），唯一 Cargo session82362，日志 ledger-postcommit-full.log；尚未返回结果。R37 历史失败继续保留，未重启它的构建/验收，也未切换线上服务。此前两个投影失败仍需独立闭环，账本修复不冒充其根因。

## 账本提交后超时：确定性 RED 与最小本地修复

服务器 diagnostic1 已实际终止：exit101，554 passed / 1 failed，283.18 秒；原 R37 两个失败本轮均通过，但新增暴露 idle_ledger 的已提交队列未清理缺陷，不能据此恢复发布。完整日志 SHA `6ba6b058e44454b8d835baacb3664d75b3664dbb5f2f27069d2f906619cc4b35`，后置 source/runtime/other-services guard 通过。

独立核查确定 record_anchor_with_status 的 Written/Overflow 已先 COMMIT、Duplicate 已存在；随后整批末尾 deadline 仍可报错，旧代码只在整批 write_ok 时清 handled，故持久化计数1而已提交项仍排队。新增真实事务反例在首条提交后跨过原100ms期限，确认 DB 原始不可变 anchor 与 60/300/900 三条 pending、第二条尚未提交，再在“队列应仅保留第二条”处实际失败（RED exit101）。不是扩大等待时间得到的通过。

本地最小修复仅将已返回 terminal 状态的 handled 键清理移到整批 write_ok 条件外，仍在 writer 调用返回后执行；未处理后缀保留，初始化成功条件、失败计数、idle、原预算及通知门禁不变。完整 write_isolation_tests GREEN 模块 session17702 正在编译；独立复核待返，尚无 GREEN/全量/服务器通过结论，未部署。

## R37 同条件服务器诊断已启动（独立目录，禁止部署）

诊断入口三项 P2 均修复并经独立复核，无剩余 P1/P2。异常结果写入测试实际通过（1 test / 2 subcases）；不是生产执行证明。已核对上传字节 SHA 后启动一次 diagnostic-only PID 2317411，随后 `/proc` 命令实际匹配 run_diagnostic.py，compile.log 显示正在编译。目录 `.runtime/btc-trader-context-20261023-r37-diagnostic1`，固定入口 SHA `9cfe50c79afe2d37a6949bec2d5f038942affe8921fad9973511478f9886dfde`。

当前唯一 Cargo 位于此诊断容器；本地 Cargo 已结束。诊断继承失败版 1.5CPU/4500m/1GiB tmpfs，完整 lib555 顺序执行，仅两份测试增补失败指标，原断言和预算不变。源在独立 stage 冻结，R37 失败输入保持原样；不编译正式release、不生成候选镜像、不切换服务。结果未返回，仍待实际 lastRun/写入/时钟诊断，不认定根因，不恢复发布资格。

## R37 诊断测试本地完成，服务器同条件诊断待复核

仅增加失败诊断后的本地 `cargo test --locked --offline -j 1 --lib --all-features r34_ -- --test-threads=1` 实际 exit0，4 passed、551 filtered，11.19 秒（编译 1m27s）。这不是完整回归，也没有复现服务器两失败，不能据此宣布修复。唯一 local Cargo session60872 已终止；未启动其他 Cargo。

已准备独立 `.runtime/btc-trader-context-20261023-r37-diagnostic1`：拟复制冻结 R37 服务端输入，仅叠加两个诊断测试文件，保持原断言与预算、1.5CPU/4500m/1GiB tmpfs、全库555项顺序执行；不编译正式release、不改生产源、不切换服务。脚本已语法校验，等待独立复核，尚未上传/运行。

正式验收执行器的两项 P2 复核已闭合，但 R37 构建已拒绝，仍禁止执行正式验收；不得将执行器审查通过作为上线资格。

## R37 服务器测试拒绝与验收执行器修复（禁止上线）

R37 runner PID 2298647 已实际终止，build-job-result exitCode=1：前端构建成功，后端 lib 553 passed / 2 failed，284.17 秒。完整日志保存在 `.runtime/btc-trader-context-20261023-r37/failed-server-backend.log`，SHA `5a48bbcc59bf6928e0d2668fcfd01b319d9d872cd1c0e7224336900b55054042`。失败为两视图定时刷新及非空 preboot context 证据对等；后者实际差异为 current_snapshot_archive_status_unconfirmed 与 research_persistence_deferred_no_new_case_admission。尚未认定根因，禁止直接改时间门槛、删除字段或原样重跑。

服务器 guard 实际核实无 activation、原 R35 backend/UI R4 均健康、源与运行配置/其他服务保持基线；见 failed-build-baseline-verification.json。没有启动新的 Cargo 或正式验收窗口。

本地新增正式验收 runner 后，独立审查发现启动信号清理空窗与相对等待累积采样漂移两项 P2。先复现（1 failure/1 missing-interface error），再改为只置取消标志的信号处理、handle 建立后进入统一清理、绝对采样时刻/截止、查询受剩余预算约束；7 项测试通过，含真实子进程创建后取消回收与每次采样耗时 1 秒反例。尚未上传或实际执行，等待复核。

## R37 正式验收判定接线增量（仍未实际运行）

新增纯判定器 `r37_runtime_verdict.py` 与 5 项测试：要求原始性能文件 SHA、固定协议、完整 1800 秒单窗口、探针真实退出记录、原预热规则、前后端身份 61 次观测无间断且前后覆盖，以及源/运行配置检查。按原 11 门槛判定；保留原始 probe 字节，另产带 target/window/protocol 绑定的性能副本，供最终收集器核对。合成通过样本仅用于包装校验，旧 R35 真实失败样本仍明确拒绝。实际 runner 尚待实现与复核，未生成真实运行通过结论。

R37 probe 和 warmup 由原脚本仅替换唯一输出名称派生，数据采样、查询、周期、门槛均未改。服务器 PID 2298647 本轮再次核实存活、命令匹配，后端已结束测试编译并开始逐项执行测试；未激活新版本。

## R37 固定运行协议与批次校验（本地测试完成，实际运行未开始）

收集器当前 10 项测试通过。固定 `r37-runtime-contract.json` SHA 为 `64670262f1003673bc1241b1c3a5dba93633dc0b2119e94d970ba4ee3b0f8a2a`，保持 1800 秒、5 客户端、5 秒周期、API p95/p99 300/800ms、producer p95 500ms、budget 1000ms 与 source p99 未知计无穷规则。收集器要求 acceptance 与 performance 的协议、目标容器身份、起止窗口/探针 PID 相同，并绑定性能原始字节；协议变更、目标/窗口替换新增反例通过。runner/verdict 仍须从真实终止探针产生这些字段，未将合成测试当作运行成功。

最后远端核实构建 PID 2298647 存活且命令匹配，cargo PID 2302132 及新 rustc 子进程仍活跃，无终止结果。独立复核已请求，未激活版本。

## R37 报告证据绑定增量（未完成上线）

本轮收集器 8 项本地测试通过，新增验收原始性能文件 SHA 前置绑定，以及原始真实 28 天研究协议 SHA/完整内容校验；远端导出前查询只读数据库，导出后和本地接收前均核对协议。拒绝另一份同样满足性能门槛的替换文件，以及另一份自洽但不同的研究协议。测试使用隔离合成样本，不构成实际运行验收。

本轮服务器只读查询确认协议 SHA 为 `c8ab123a9ba45c93e9669fc15613802e0cfdd2e7bd7dec1efdec6a76a6bccdca`，start/end 为 1792526944938 / 1794946144938，与最初真实报告完全一致。R37 构建 PID 2298647 的实际进程仍存活且命令匹配，前端已构建，后端结果未返回；不重启构建，不改冻结源码，不激活版本。仍待固定 R37 运行协议与 target/window 绑定、独立复核、构建完成、原门槛运行验收及全部任务逐项闭环。

## 当前状态覆盖说明（以本节为准，后文保留当时审查记录）

R37服务器prepare已实际成功（28文件、backend/frontend两服务、原基线和其他服务守卫通过），新隔离构建runner PID2298647已启动且核对真实命令存活，顺序frontend→backend，尚未终态/未激活。研究R4候选已实际上传独立目录并在服务器通过107项，17文件前后hash不变，inputs SHA仍`abb9ec4756ae7ad450bd8bf66f2b74618094a2dbc037e8ae49353475055ef743`；未启动新worker。证据分别为R37 `prepare-output.log`、`build-dispatch.json`、`build-observation.json`和research R4 `server-staged-tests-output.log`/checkpoint。线上切换、原500ms/1800秒性能验收及真实报告收集仍未完成，不以这些构建/测试结果替代。

R37完整本地回归已终止exit0：47组1130项，逐目标数量与冻结期望完全一致、零失败/忽略/filtered，测试前后源码hash不变，耗时561.19秒；见`r37-full-attribution.json`及原始日志。已开始上传R37并执行新的prepare，尚待终态，不称已部署或性能修复。研究R4仍未上传激活，入口/源码/17件inputs绑定已复核；旧R3服务器107项不能替代R4验证。

下一候选R37本地28文件包及发布脚本已独立复核无P1/P2（仅REV/path绑定变化，继承守卫保持）；5项范围测试通过，完整47组回归仍在同一Cargo进程运行，尚未上传prepare。研究接入另建R4，只把旧R3入口WORK/PUBLISHER/REV绑定R4/R37，其余16文件逐字节不变，inputs SHA `abb9ec4756ae7ad450bd8bf66f2b74618094a2dbc037e8ae49353475055ef743`；107本地测试通过、17文件hash未变、绑定增量独立复核通过，尚未上传/激活。新增最终证据收集用逐目标日志guard，4测试通过且模块独立复核无P1/P2；以未经重排的真实已完成1129项日志正验、真实R36失败日志负验，拒绝仅总数/计数多集合相同的错目标结果。适用范围只含完整顺序行，实际交错header回归会安全拒绝，不排序猜归属；调用方另须验证真实exit0、完整原始日志SHA和源码/命令绑定。尚未接入新collector，未修改旧R35 collector或其结论。

R37本地测试见证修正已通过实际应用调度3项和dispatcher单测3项，独立实现复核无P1/P2。新增字段、方法、记录调用全部cfg(test)，生产行为不变；restart仍700ms且accepted须始终1，补owner>=3及取消后owner>1见证，原双接口fresh测试不改。缺方法RED仅属编译接口证据，不称业务RED。新的完整47组回归已启动，尚未终态。研究R3独立服务器staging实际107项通过且17文件hash不变，worker未启动；绑定的R36 publisher失败，因此该研究入口不能直接迁移到下一revision，须重新绑定验证。

R36后端隔离构建已失败并结束：lib553项通过、1项失败，失败为`r34_restart_does_not_queue_second_flush_behind_accepted_blocking_tail`，原始日志SHA `091cf770a05e22165f51e8d14410dcc2c73a03e1fd6382d6f97887a061807f06`，完整本地副本R36 `failed-server-backend.log`。失败后重新执行原来源/配置/其他服务守卫通过，线上后端仍R35、前端仍UI R4且均healthy。没有激活R36。独立复核确认失败测试的700ms fresh projection不是timer因果见证（projection可busy拒绝且预算为1秒）；下一步仅补cfg(test)真实generation/attempt见证及真实阻塞尾部owner核验，保留独立双接口刷新测试和正式500ms门槛，不简单延长等待或重跑直到绿。

研究生产入口已实现并独立复核无P1/P2，17文件固定inputs SHA `32bb2f3d53a9138b9147cb0402a4848dd0b51b17d25627964c0bf3d0090c308b`；本地及服务器独立staging各107项全部通过，前后hash不变。入口固定服务/unit、共享发布锁、R36运行身份/镜像/健康与全部源码SHA，真实worker本次启动后新tick<=10s，恢复支持已知容器unhealthy及持久恢复。仍未激活；入口绑定R36，而R36构建已失败，后续发布必须对新revision重新绑定和核验，不能直接用于另一版本。此项覆盖旧记录中的“生产入口尚未开发”。

研究持久恢复复核指出恢复自身中断不可重入，已再用真实子进程在quarantine创建后强退72复现并修复：停止前持久化recovery_intent，重用经过非symlink/owner/mode验证的本次私有目录，已有目标一律不覆盖；下次独立recover成功。现13项通过，当前core SHA `77d0d3db4c982d0d96dff00ac48ded791ce8ea99e2b4c42ef202f3d0e9cbd134` 独立静态复核无剩余P1/P2；该批准不包含待开发的生产入口和共享锁接线。R36编译容器仍running、无OOM，累计CPU用时约617秒；该诊断仅证明构建真实运行，不是生产性能验收。没有激活R36或升级研究worker。

研究升级本地核心进一步补持久恢复：停服务前落盘原脚本备份/权限元数据及manifest摘要，journal绑定备份状态摘要；独立recover不依赖原进程内存，正常异常回滚也复用该路径。真实子进程写完第一份新脚本后`os._exit(71)`，另一调用从磁盘恢复旧脚本、恢复前缺失helper且数据库哨兵未变；补healthy版本需显式rollback及备份状态篡改拒绝，共11项通过。当前扩展正在独立复核，旧8项范围结论不替代本次复核。生产CLI、共享锁和R36运行绑定仍未接线，研究服务尚未升级。

R36服务器前端已实际完成serverbase+5文件覆盖的隔离验证：7测试文件130项通过，生产镜像`sha256:f274fccef7946ff8129117ad6e22797bef9d4d4d50928438fca6df972ddb46c1`构建成功（未激活）；与本地125项分别记录，不混用。backend构建仍在同一runner PID2272951进行。研究升级本地核心8项测试通过且当前冻结SHA独立复核无P1/P2：core `9566dd79677a4405ccaa3a8d4bdea12f5303f08bc1ea1c725b63dcc02d10c7fc`。失败会恢复已知旧脚本，新增helper移入私有quarantine保留字节，未知外部变动拒绝覆盖；不回退DB。仍缺生产入口、共享锁/R36运行绑定和持久中断恢复入口，尚未上传或执行研究升级。详见R36两个新checkpoint文件。

R36服务器prepare已实际成功：26文件、backend/frontend两服务、其他服务及配置守卫通过，私有备份仅留服务器。随后启动只做隔离构建的runner PID2272951，已核对`/proc`命令身份与真实存活；先前端后后端串行，日志/终态分别为`build-job.log`与`build-job-result.json`，本地观察见R36 `build-observation.json`。当前构建未出终态，不称通过；没有激活源码/服务，也没有更新研究worker。此记录覆盖下面“prepare尚无终态”的中间描述。

R36发布草案通过独立prepare/build范围复核：默认OomKillDisable null→false表示差异和server Vela依赖漏拷两项已由真实失败回归修复，发布范围测试5项通过；配置true仍拒绝，正常/恢复路径均保留严格检查。wrapper SHA256 `ebf32e38dee3702ac7748e8d753f275b6c140aa801f67e3b93166d0a02ca63f3`。已开始仅上传候选到独立`.runtime/btc-trader-context-20261023-r36`并执行prepare；尚无prepare终态证据，不称构建成功、部署或运行验收通过。后续研究worker升级和完整原门槛验收仍必须完成。

最新查找候选完整本地回归已结束：47组1129项，逐目标计数核对一致，exit0，测试前后源码hash不变，耗时455.29秒；证据 `source-sorted-full-attribution.json`。当前研究工具89项也通过。R36本地发布草案尚未上传，26文件仅覆盖明确后端与5个前端文件。完整前端240文件只读比对另发现67处本地/服务器差异，已明确排除其余62处，保留服务器现有页面作为构建基线；不能把本地125项称为该服务器合并源码的测试结果，必须另跑隔离测试/构建。缓存Node镜像已解析为精确sha256固定，不拉新镜像。研究worker升级仍另需完成。

新版报告本地接收模块已实际完成合成CLI导出的10文件传输/哈希复核，保留8MiB累计解码上限及unvalidated/promotion=false。独立审查无P1/P2，另补写入失败清理本次独占目录及并发抢占目录不删除反例；执行测试8项通过（含4项artifact guard测试）。证据 `t8-report-transport-checkpoint.json`；仍未接入最终发布collector，不冒充服务器真实报告。只读核对T3/T4/T8及查找候选31条路径，其中29条与服务器不同、10条服务器缺失，见 `candidate-release-scope-comparison.json`；这是候选范围核对，不等于完整发布批准或部署。

最新本地性能候选：复用原来源列表的规范排序，以无新增索引分配的二分查找替代重复线性查找；只替换来源定位，不改评级、通知和截点。当前源码 SHA256 `bd0d8d09ced750141dbd20fa7f472dfdeea2785695c6367880b7d7849284a1a3`。真实缺函数失败回归后修复；库与四组行为/评级/送达回归共600项通过，5组零失败，结果见 `source-sorted-lookup-regression-result.json`。原47组完整回归正在另行运行，不能以600项替代完整门槛。候选尚未部署。

隔离查找微测使用实际helper和仅保留symbol/id的来源桩，2248条来源、四类查询各8轮且逐次核对指针相等。线性/二分中位数：首项单查0.060/0.236微秒，末项单查12.043/0.256微秒，64次473.142/14.070微秒，全量16601.923/729.812微秒。保留首项反例，不将局部结果称为整条producer达标。此前另建BTree索引方案因稀疏场景分配成本过高而放弃。原始证据见 `source-sorted-lookup-bench-result.json`，其中sourceSha256绑定微测源码，生产源码绑定见上述回归结果及derivation文件。

**最新覆盖：allocator R2完整1800秒验收失败，已回滚到原R35配置并确认健康，数据库不回退。** producer p95=2734ms；context/behavior接口p95=664.27/499.36ms，均超300ms；大量stale及采样2次writeErrors/2次writeTimeouts。额外内存观测完整、无OOM、最大约1.46GiB不抵消性能与新鲜性失败。原runner PID2183773已证实退出，不重启同一窗口。失败完整数据、独立判定和回滚见arena-final-collection.json、arena-acceptance-final.json、arena-runtime-r2-rollback.json。性能根因仍需处理，不能把配置回滚称为修复。

等待期间完成当前本地完整发布回归：原lib+46 integration目标精确47组、1128项（lib553+integration575），零失败/忽略/filtered，测试前后全量冻结源码hash不变；7个前端文件125项通过，生产构建成功，前端源码hash不变。T8当前只读CLI在既有合成DB实际导出10件，9份导出内容哈希+manifest严格校验通过、DB未变；仅证明包装，不冒充真实回执。新增artifact guard已独立审查无P1/P2，但尚未由新统一发布collector接线。原T3/T4/T8仍未统一上线。

最新实际验收观测：严格预热已通过，同一runner PID2183773在345.46秒时仍真实存活，正式输出finished=false，producer p95=1531ms，仍超原500ms门槛。不得称性能已改善或通过。仅本地新增后处理/既有进程取证器，原11门与R35完整失败报告逐项相同；7项测试通过且独立复核关闭协议/helper绑定P2，未改运行probe/协议。完整窗口结束、正式判定及后续配置取舍仍待完成。

T9最新状态：ENV-only候选R2已实际激活并健康，PID2182708，仍为原R35程序哈希，仅分配器配置与独立审计owner标签变化，评级/通知政策未变。这不是累积T3/T4/T8功能发布。R1此前被Docker默认null→false表示差异拦截并自动健康回滚，未启动候选程序；失败记录保留。独立复核后15项发布/恢复测试及4项observer测试通过；固定原门槛的验收runner PID2183773已派发并核对真实进程存活，最新观测仍在预热、正式窗口尚未确认开始。验收仍pending，详情见allocator-candidate计划及arena-*证据。原R35正式失败不被覆盖，完整T0–T9仍未完成。

T9新增隔离镜像验证：`arena-image-verification.json`确认候选镜像仅增加`MALLOC_ARENA_MAX=2`，全部其他镜像配置、文件层及程序哈希不变，受限无网络/无挂载shell验证环境生效；线上R35容器/PID未改变。候选尚未激活，不能称性能修复。合成并发反例中候选线程退出后内存保留更高，已明确保留；详见`docs/superpowers/plans/2026-10-23-trader-context-allocator-candidate.md`。下步须有单键环境例外的独立发布守卫、精确回滚和原1800秒/500ms全门槛运行验收；不修改旧R35验收记录。

R35正式1800秒运行已结束，结果未通过：producer p95=959ms超过500ms门槛；接口延迟、原始来源新鲜度与采样对账通过不抵消此项失败。实际结果见 `.runtime/btc-trader-context-20261020/acceptance-final-r35.json`、`performance-final-r35.json`，线上仍R35。窗口已结束，后续本地源码变动不属于R35验收源码。

T3结构采样信息、T4逐HTTP腿真实接收时钟和T8三期限报告/来源候选/影子策略分层已本地实现并有阶段测试；尚未统一上线，不能据此关闭原缺口。T4既有真实成交价格路径、T8其余基线维度/真实回执分层与导出接线、性能和完整发布验收仍继续进行。自然前向验证仍pending/unvalidated。

# 交易员信息层独立静态复核：原需求尚未完成项

范围依据原2026-10-20任务书与implementation；不缩小T0–T9目标。审查者/r13_ledger_test_review只读核对真实源码与测试，主代理复查关键路径。以下均为工程缺口，不能归入等待28日样本。

| 原要求 | 实际缺口 | 完成所需证据 |
|---|---|---|
| T3 / 任务书137：每个结构参考带覆盖 | structure.rs计算slots/coverage后构造StructuralZone时丢弃，公共DTO与页面无覆盖字段 | 300/900/3600/前UTC日真实完整与缺失路径回归；DTO/API/UI保留实际覆盖/样本/最大间隔，不给旧未知数据补造覆盖 |
| T4 / 任务书168，plan126：同窗各来源成交与价格响应 | venue_price_responses默认空，生产未赋值，只有测试手工注入 | 既有collector→不可变观测→实际inputs的完整回归；市场/来源/时钟/端点覆盖与迟到反例；继续明确没有来源的交易所 |
| T4接线前置 | 参考价HTTP前fallback_ts当接收时间；一分钟覆盖行无法恢复旧cutoff版本 | 每腿响应完成后真实接收/sample clock；从今往后的不可变版本，不回填早知；不新增feed、不用VWAP/composite冒充venue last |
| T8 / 任务书241–245：两表1/5/15m MFE/MAE | paper path固定15m，真实查询仅900s，汇总未输出全期限风险/空间 | 三期限独立成熟/覆盖/unknown；真实表只读真实回执，paper保留0.5/2/5秒假设；JSON/CSV/中文报告全部可对照；旧缺数据保留unknown |
| T8 / 同上：行为类型与来源覆盖分层 | 源compact payload/admission未保存两维，report只有方向/basis/波动档 | 在准入/送达时冻结公开类型与覆盖维度；新数据不后填旧事实；缺维度纳入unknown分母；各规则同预算与时间留出不变 |

## 已确认应保留的现有机制

真实成功回执唯一身份、60/300/900秒结果账本、顺向先于逆向500、95%覆盖/10秒最大间隔、首见不可变和逐成员版本核验、每天6例/同向15分钟簇、三个模拟延迟、时间留出、pending保护与容量上限均已有实质实现。它们不证明上述缺项已经完成。

## 集中修复次序

1. 冻结这些原需求的字段与未知兼容语义；每个缺口先写真实失败回归。
2. 补结构覆盖的计算→DTO→adapter→页面链；补既有报价采集时钟与不可变样本→生产inputs。
3. 补准入/真实回执的因果分层元数据及三期限结果/报告；不把paper结果写入真实回执。
4. 同一完整源码集独立审查、相关前后端/Python回归与服务器隔离构建；统一做正式运行和页面/通知取证。

当前R35仅归档写锁修复，已通过本地原47组1084项及服务器隔离构建，并已实际激活、服务健康。首次更新检查通过，正式1800秒运行验收已启动：probe PID 2079561，backend PID 2077552，image sha256:992c601ca1807dfd555a830369fc5502101ce3fd1ebd09593da0c7fe2f1ba651。原始启动证据在 .runtime/btc-trader-context-20261020/performance-r35-dispatch.json；尚无完整验收结论。不得据此认定所有功能完成。正式窗口冻结源码与配置，仅使用既定探针观测，不追加现场查询或改动。

自然28日、行情/样本覆盖、统计复核仍为pending/unvalidated；工程缺口补完、测试通过或样本满额都不能自动宣称策略有效或迁移评级/推送。

## T8本地中间步骤（未部署，尚未完成整个T8）

已补实际回执三期限JSON汇总、准入公开分层字段白名单及JSON分层输出。两项原始缺口实际RED后修复；独立复核发现损坏身份丢分母与逐案例查询，又经三项真实失败回归修复。当前全部Python test_behavior_*.py为59项通过；首条候选缺结果不挑后确认，损坏身份保留消息数并禁用案例分母/比例，单批LEFT JOIN不按案例增加查询。另实际report入口五种损坏/错配输入均未崩溃且保留消息数。

精确raw源码和测试经独立静态复核，无剩余阻断P1/P2；Windows raw与LF哈希在report-followup-stage-source-v3.json分别记录。报告尚未同步服务器。paper多期限、上游真实分层元数据及CSV/中文导出仍待补，不能据59项通过称T8完成。正在构建的R35 Rust源码保持原冻结，不包含此报告变更。

### paper 多期限后续本地候选（尚未发布）

现有本地候选另建60/300秒补充表，保留原900秒表与原协议；新测量契约从实际引入时刻开始，不回填历史。真实3项RED→GREEN及全部Python62项通过，原900秒与冻结父版本180个同输入案例所有输出字段一致。以上仅为中间证据，不替代后续代码复核及服务器接线验收。

正式运行窗口结束后，按以下可验证次序补齐，保持原250毫秒总工作预算、100毫秒写事务预算及242/250MiB边界：

1. 初始化DDL、原协议和补充测量契约单一原子事务；创建前及提交前实际核对物理容量。故障注入证明中途失败、SQL取消和容量超限均不留半套schema/元数据。使用大page_size覆盖原128KiB预留不足的反例。
2. 准入补充任务原子性：第三个补充INSERT失败时，准入、三个原任务和六个补充任务均回滚；重复准入不补历史任务，原已有事务中的其他合法操作不被误提交。
3. 60秒23/24时间槽通过、22/24拒绝；最大间隔10秒边界和大于10秒拒绝；窗口末端之后才收到的数据不能补足覆盖；同价冲突、参考价过期及未来评价时钟有独立反例。300/900秒保持对应覆盖标准。
4. 原900与补充60/300共享每轮六任务额度，按到期时间排序；较早到期原任务不被新补充队列挤掉。独立静态复核指出compound ORDER BY表达式与horizon_end_ms+5000谓词不保证索引有界；先用many-future/few-due及VM计数失败回归，再分别按既有时间索引各取最多6项，在内存稳定合并最多12项取6，不能用LIMIT6宣称扫描有界。只剩补充pending时仍保持采集/生命周期，不提前退出，不删除分母。
5. JSON、平铺CSV和中文两张表使用同一批cohort，逐期限报告pending/unknown/complete及MFE/MAE/提前量，保留paper延迟与真实送达时钟区别；缺值为空，不改成0。导出不含收件人或真实消息标识。
6. 上游在真实准入/送达截点冻结行为类型与已观测来源；旧缺失保持unknown。不能只在测试手工填值证明真实分层接线。

补齐后统一精确源码复核、回归、隔离服务器构建和运行验收；此本地候选不属于R35两文件发布清单。

### R35正式窗口期间的隔离副本验证

为保持已发布源码及正式工作负载不变，后续实验仅在本机 .runtime/btc-trader-context-20261020/report-hardening-workbench/ 副本中进行，未复制回scripts、未上传。已实际复现初始化失败留下schema和大page_size越界；修为savepoint原子初始化、保留调用者事务及提交前物理容量核对。又复现原混合队列10000条未来任务下60200条VM工作，以及仅范围修正后10000条同到期任务仍需205000条VM工作；使用完整稳定排序索引和两支各6项有界合并修复。另复现commit失败被已释放savepoint异常掩盖并修复回滚路径。

隔离副本目前原研究回归与新增反例共70项通过，原始最终日志为 .runtime/btc-trader-context-20261020/t9-report-isolated-hardening-regression-v2.log。新增通过项还包括第三个short INSERT失败全准入回滚、23/24与22/24覆盖、窗口末之后接收不补覆盖、仅short pending维持生命周期。第一次扩大回归因副本缺少两研究依赖模块而导入失败，补齐未改的原模块后通过，不能把首次运行算通过。当前等待精确副本独立审查；CSV/中文三期限表、实际上游元数据、后续整合及发布仍未完成。

后续独立复核发现真正SQLITE_INTERRUPT会自动撤销savepoint，使清理异常掩盖原取消；已用两项真实progress-handler中断INSERT的失败回归复现并在副本修复。SAVEPOINT创建失败也纳入owned事务回滚，真实取消后不承诺SQLite已整体回滚的调用者前缀仍然存在。

隔离副本已另加导出模块，真实report CLI会输出paper-horizons.csv、actual-receipt-horizons.csv、strata.csv及horizon-tables.md，并进入文件哈希清单；实际送达等待时差用各自ACK至窗口内首次顺向500时刻，缺失不填零，不标成预测/可交易提前量。原JSON批次作为三期限共同cohort，白名单导出不带消息ID或收件人。最终本机77项通过，原始日志t9-report-isolated-hardening-regression-v4.log及四文件raw哈希见report-isolated-hardening-v4-checkpoint.json；正在精确复核，未复制回scripts、未部署。T8真实上游分层元数据、较长路径/保留边界补充、整合发布仍待完成，不能把副本结果称为线上交付。

隔离候选最终增加300/900秒95%覆盖及10秒gap边界、六个更早到期任务占满处理额度时的pending家族保留反例，全研究工具79项通过（t9-report-isolated-hardening-regression-v5.log）。独立只读复核已关闭取消P2及队列排序P2，精确四文件raw哈希与范围见report-isolated-hardening-review.json；原scripts三文件哈希再次核对不变。

发布链静态检查确认：collect-r35-final.py仍严格绑定服务器研究r2源码aaf4db620425782b5f771865d9adcca290e0ab81d758b84647e28f4a7709bcf4、旧五文件导出和四文件manifest。这是R35冻结范围的正确边界，不能为了新报告改动正在验收的收集器。后续研究版本需同时发布主脚本与trader_context_report_exports.py，在对应新发布收集器严格核对九文件集合、八文件manifest、总大小上限及各文件哈希；不得原样调用R35收集器或只放宽旧源码哈希检查。实际收集/交付仍未执行。

## T3覆盖输出本地接线（R35正式窗口结束后，未部署）

实际失败回归已复现结构JSON没有sampling、API适配丢弃sampling、页面不显示coverage三个缺口。当前候选新增可缺省的sampling，输出真实observedSamples/observedSlots/expectedSlots、2500ms槽覆盖及包括窗口两端的maxGapMs；闭合区间复用一次质量计算，不改变原95%/10秒及边界拒绝条件。已证明的V2冻结边界使用同一冻结截点实际可知路径；旧JSON缺sampling保持None，不补造完整度。

原结构/契约/快照/机会/组装五组共23项通过，含300/900/3600/86400秒真实完整路径、末端30秒缺口拒绝和旧JSON兼容；前端API与页面22项通过，正式前端构建通过。前端校验比例、槽数/窗口、计数与间隔范围，错误或缺失保持未知；页面显示采样槽覆盖、样本数和最大价间隔。精确八文件raw哈希及验证范围在t3-structure-sampling-checkpoint.json。独立复核、完整通知/存储回归及生产页面/运行证据尚待完成；此项不修复R35 producer性能失败，也不代表T4或全目标完成。
