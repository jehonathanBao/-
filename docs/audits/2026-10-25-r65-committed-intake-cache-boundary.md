# R65 committed intake cache boundary task card

R64 runtime diagnostic was rejected, not formal acceptance:60samples55fresh5stale,59runs47published12overbudget,estimatedP951144ms. Guarded rollback to R61 completed; R64 code/raw evidence remain retained. No natural data or failed evidence is removed.

## Root hypothesis and reproduced boundary

The current with_research_session_cache callback includes intake commit followed by independent read-C work. A later read error/expiry exits that callback and drops the alreadycommitted private seed/session. The next job starts no_seed and repeats the exact scan, which consumes its budget and can cause another read expiry. Site traces show intake completion followed by baseline/read interruption and subsequent no_seed scans. Two actual actor-job fixtures target immediate read failure and read deadline expiry, asserting that intake prices committed, failed read never publishes, immutable anchors remain exact, and second job should need no second exact scan.

## Implementation design

1. Complete the intake storage operation immediately after commit: retire its interrupt owner and run ALL existing original deadline/path/autocommit/native/seed checks before returning the same owned Session to its actor slot.
2. Execute existing readonly C computation outside that completed storage callback, under the same original overall deadline. A later read failure must not revoke an alreadycompleted storage operation.
3. Archive through a second existing cache operation on the same actor/connection, freshly reprepare from its seed, then guarded100ms writer. Never carry IntakeCapacity between operations. Include all extra preparation cost in total producer/archive phase timings.
4. Entered write failure/panic, failed/expired seal, changed schema/WAL/path, unsupported native proof and late publication remain failclosed. Precise WouldBlock keeps the existing optional CleanNoWrite rule. No deadline, WAL lease, quota, clock, sample denominator or notification policy is relaxed.

No archive, unsupported-native, generation-reset and failure-between-phases variants require explicit checks. The method fixes lifecycle coupling; it does not itself prove500ms readiness. Firstobservations, independently committed prefixes, real clocks and failed-job latency must remain visible.

## Native RED confirmed

Frozen REDsource435c005f35fb49274dcf49aa209f1424a00d08c6c7e9de7b15941f30c8d8f249 executes two real producer jobs in each variant. Both fail exactly at totalScans2(expected1); first intake price timestamp1800000035000 committed, original firstanchor1800000025000 unchanged, failed read never publishes, secondjob reasonno_seed. Immediate read abort and original-deadline-expired read both reproduce the loss.0passed/2failed,642filtered (focused RED, not a full gate).

The implementation also must remove the redundant job-end discard only for an independently failed read phase after a fullycompleted intake operation and before any archive attempt. It must continue dropping on publish rejection, any uncompleted/expired storage operation, archive attempt failure, pre-intake error and actor panic. Existing cache API validation remains byte-unchanged; no error is caught to salvage an in-flight operation.

## First GREEN and explicit authority-dependent refinement

First GREENsource8a1dfb788c1549c36257026268c3a6b2072b85967916632263e491526f17ee5f passes35/36 isolation tests. Both new immediate/expired read variants now report secondReason=hit and totalScans=1. All existing R59 write-entered BUSY, seal-expiry and cleanWouldBlock negatives pass. One old R40 fixture expected a single exact preparation despite starting without any native WAL generation. The new independently sealed archive operation must not reuse unsupported authority; it correctly performs a second exact scan.

Independent design review accepts distinguishing authority preconditions, rather than inventing a bootstrap proof from an approximate upper bound. The R40 single-scan test now holds a real keeper and validates a real WAL header. A separate explicit no-native fixture requires two exact scans, real archive commit, exact cutoff and original immutable anchors. Existing stable-WAL acrossjobs and all unsafe-write/error negative tests remain unchanged. This is a disclosed conservative fallback cost, not a relaxed500ms/quota/admission target; if it harms the real window it remains a failure.

## Frozen candidate and full native gate

Finalsource292a103bcd07addd561e51ee2d55b2d49891f444f7d55c5321ab5bb4bb1c508f,825compiler inputs. Focused37/37 isolation tests pass. A separate independent parser asserts both secondReason values are hit, with exactlyone total scan and unchangedoriginal anchors; focused logSHA2158c30cb5676f51e6c7b154cc6f7b47366681a0c3d66b74f1e36ec978695c5e. This is an explicit asserted diagnostic, not merely a printed reason.

Full47groups1223tests pass(645unit+578integration),0failed/ignored/filtered. Releasebinaryc5fdbda458acafa9fad0353a70bdbe30bfe3ac4f6610bd00ace9a4f58c9e7e6e/43535624bytes, full logSHA644b1701593f83776843db6554efb7d3a8a5a272ebd7290a44b11427e4ca8872. All825bytes rechecked; noSQLitecompiler override. Reused native cgroup peak8GiB/max34178/OOM0 retained asresource evidence, not a pressure-free or server-memory claim.

Independent review of frozen runtime found noP1/P2 blocker: the detached marker is set only after the complete first cache operation returns successfully; archive clears it before takingthe slot. Preservation additionallyrequires failed/over_budget in read-only phases3..6. There is no catch-and-salvage of a live or expired storage operation. Source/path/native/interrupt/quota policies remain in the existing unchanged storage API.

## Postrollback baseline evidence

A separately owned30sample R61 recovery diagnostic completed145.050sec with30fresh cached samples but29observed jobs27published/2over_budget; estimatedP951007/max1021ms, no ledger failure increment. Native firstpreflight reasons include2no_seed and2wal_identity. Thus healthy HTTP state and rollback do not prove that the preexisting cache/latency problem is solved, and R64-only causality is not established. R64 rejection remains intact; do not silently replace the59-job failedwindow with a later selectedsubset.

Current production remains R61(actualPID3545884/start50574165) while same-source release-mode R65 resourcequalification runs. No new formal11gate window or automation hasbeen launched.

## R65 actual admission and activation

Same-source resourcequalification12/12 passes, independent metric failures[], firstobservations unchanged,1330otherwrites=1330persisted. All825frozen source bytes rechecked.31actualreleasecontrols pass;14uploaded artifact files rehashed;10real artifact pins set. Real loader fa29cb8b-f135-4844-abd3-b45b00db01af validates c5fdbda... on R61image57740..., applicationentrypointnotstarted, ownedloaderremoved andproductionimageunchanged; outputSHA0d824b350f41671e59b46724c39d05cc5387ca0427343179ce614a6968f3980d. Independent artifact review noP1/P2 blocker. Admission is not runtimeacceptance.

Serverprepare/build/activate exits0, importedbinary `recompiled:false`; only backend replaced, configuration/frontend/other services protected. ActualCIDa4ce14c544a64a432d1d5bb5576e0170228f241ab2cbfbcccfb33e8f7b6b239d/image01fc9709be65b56a6888986084442b1fab3d55004115bda63defff5b45ba67ce/PID3571713/start50949983. Actualhealthhealthy/readOnly=true/runtimeModified=false/source292a103b... and binaryc5fdbda... matchadmittedproof.4GiBmemory/5GiBtotalmemoryandswap unchanged.

Owned60sample/5sec cached diagnostic dispatch1792921954990ms, supervisor3572829/start50959017, scriptSHA c1626a36a055e592e9b53027f8253c89cd8615ab57d75472f95f46bc203b13e0, timeout360sec+5sec grace. Observe only saved progress/OS identities; noextraSQL/HTTP probes. Original1800sec/5client/11gate formalwindow notstarted;500ms unchanged. R64failed diagnostic androllback remainretained.

Native-unavailable clarification: the archive reuses the same parked owned connection only when there is a validated seed/session. With no native seed the first connection is destroyed under the existing policy, and archive opens a new private connection with a fresh exact preparation; no proof crosses handles. This disclosed fallback cost is exercised by the explicit two-scan test.

## Terminal runtime evidence: cache lifecycle improved, 500ms not met

The owned diagnostic completed once in295.062sec;60/60cached responses were fresh with0HTTP errors. Process identity still matched after completion. Raw resultSHA c47a8329bc554cabc3376ade7c62d662de88f41598b43a32040106ca040e3803. Of58observed completed jobs,57published and1over_budget; this sampled stream is not a full production denominator. Capacity reasons:55hit,3wal_identity,0no_seed. Hit preflightP95=5ms; WAL-identity preflight284/324/387ms. Counter deltas:0failures,1overBudget,2writeSkipped,0ledgerFailures,0ledgerOverBudget. Lifetime counters before observation were already nonzero.

Cached HTTP requestP95=147.207ms; estimated observed producerP95=727ms,max1012ms. Thus this diagnostic does NOT meet the unchanged500ms producer target. No original1800sec/5client/11gate acceptance was launched, and strategy validation remains unvalidated. Source649ms plus work363ms caused the observed1012ms overrun; other expensive jobs include archive reads, inputs, snapshots and WAL capacity revalidation. Writer callback time alone does not explain these costs. R65 remains the admitted deployed version; these results do not justify calling the entire T0–T9 task complete.
