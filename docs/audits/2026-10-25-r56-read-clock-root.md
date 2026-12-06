# R56: independent writer stages and response-time expiry

Status: candidate preparation, NOT runtime accepted. Production remains R54 until guarded activation finishes. Original1800s/5clients/5s/11gates/500ms remains unchanged;28-day strategy unvalidated and no grade/notification promotion.

## Proven problems and limited repairs

R54 complete window rejected6/11. Actual behavior callback5077ms held shared writer5090ms; candidate audit2756ms and hunter update2136ms are already separate transactions. R55 private staged-owner now releases the process mutex between independently committed stages, retains one normal-profile connection per blocking job, and preserves error/panic rollback-before-unlock. Owner !Send/!Sync; unfinished transaction now explicitly fails stage and stops prefix. Observation/features captured once after first acquisition; prices retain both source and receipt cutoff. Provides interleave opportunity, not FIFO or500ms guarantee.

R54 APIs also checked expiry with a clock read before cloning/diagnostics. R56 clones the coherent cached frame before reading the actual response clock, rechecks after store diagnostics and serialization, and reapplies existing global/case/current-price/future-clock rules to the private copy. Any actual degradation triggers at most one re-encoding. Cleanup is idempotent, cannot restore Fresh, and preserves all original firstSeen/evidence/published/expiry clocks and frozen metrics. No new headroom policy: even1ms remaining validity stays Fresh until the original boundary. Client/probe receive-time expiry checks remain unchanged. Second encoding/network scheduling can still outlive final check; this is not an unbounded delivery guarantee.

## Tests and immutable artifacts

R55 stage RED e913... actually blocked sampler after audit commit; stage-contract RED79327... reproduced rolled-back stage falsely reported Ok. Final R55 b058...:47groups1192passed and separate representative qualification12rounds/1test passed. No R55 deployment.

R56 first RED500349... compiled unsuccessfully because one existing direct-handler test expected Json.0; only that test was adapted to decode the encoded response. Matrix RED9a490... ran2passed/8failed against unchanged expiry behavior. Added coherent-frame clock ownership RED171b... returned new frame100500 instead of original100000. Final clock GREEN541d...11/11, including case-only expiry, price-only expiry, clock reversal, idempotence, no restoration/headroom, unchanged frozen fields, and clone-before-clock ownership.

Final source541d04ef1e4b6b7a885bac9de7142ea924d3190c1f69febe20b4d4a213a4b991. All824 compiler inputs rechecked. Original47groups1203passed=627unit+576integration, zero failed/ignored/filtered. Release exit0; binaryed20926bac06113696b2ebd564e99553b8e261fb61364fff700de3d5f07c9b7b,43497680bytes. Actual build memory max20335/OOM0/kill0 at8GiB peak; final counters captured.

Same-frozen representative qualification:12/12 actual public ticks, independent metrics failures[],1336writes=1336persisted,155700 first anchors unchanged, leases3opened/2age releases. Synthetic upgrade workload only; not empty-db bootstrap, natural-market efficacy or production acceptance.

Actual isolated loader owner611e74af-9068-4bea-b2aa-1714fd6a3dae passed on R54 image6633b026..., application not started, owned loader container removed, production image unchanged. Canonical raw-byte base64 return prevents pretty/compact or CRLF/LF authority mismatch. Native10files and qualification4files each uploaded/hash-verified;10 evidence pins mechanically bind source/corpus/actual binary/log/loader/qualification. Independent review found no blocking P1/P2.

## Guarded deployment progress

Manifest exactly10source differences from R54,5newfiles, no removal or Cargo/quota/lease/deadline policy change. All changed paths use raw compiler bytes. Resources/env/network/other-services guards retained. No extra test Discord, history deletion, database rollback, recurring automation or automatic commit.

Before actual prepare, local action wrapper refused an old PID3145720 left inside nested Python source. No intent/result/before file existed; live R54 id0431.../PID3193085/start45199160/binarya156... verified. Rejected wrapper and evidence retained. Replaced duplicated numeric/path literals with one structured EXPECTED_PROCESS and pure source generator. Three tests match actual verified before proof and reject wrong PID/reused PID wrong start before any action. All24 release-control tests passed. Server evidence pins and first actual prepare then passed, configuration unchanged, activation false. Runtime-image packaging now in progress. No claim of runtime acceptance.


## Activation and original acceptance started

R56 activation succeeded; actual container403cb6ce12bc5e4e79539a8b013ba6bf57e54427d31fac7b4eef5caaf574a17f/image9c23be57196479b263815d52d05f24459e69331a6def32a280e041ad39ba089a/PID3245027/start45976979/binaryed20926... verified healthy and readOnly. Original resources4GiB/5GiB retained; before/after release guards passed. This supersedes packaging-in-progress status above.

Original unchanged1800s/5clients/5s/11gates/500ms acceptance dispatched once at1792872396083ms. Owner3247443/start46003125; runner3247444/start46003134. Protocol919a5b281b5c13983c87b36da245ac88624fc79da225f76c4136f992207ccd91; launcher165641ed73ba5620ac044225d307a7cc72917563b3240e8994a2f152cf14bf88. Ten pinned inputs downloaded and verified. Warmup exit0 after10.11s, three Fresh observations with age1223/1290/1310ms. Formal acceptance pending; no timer or extraHTTP/SQL requests.


## In-progress evidence and next diagnostic card

At255.21s, 260 requests/route, context5stale and producerP951010ms already violate required semantics/performance in this partial window; expiredButFresh0, HTTPerrors0. At560.18s: 565/route, still5context stale, producerP951006ms, capture224=persist224 and zero new write errors/timeouts/loss. These are partial adverse observations, not final denominators or causal A/B; original window continues untouched.

Read-only code review identifies three distinct hypotheses for slow capacity preparation: missing/discarded session seed; valid seed rejected by generation/schema/layout; or conservative physicalWAL+originalNamespace bound exceeding intake budget. Existing combined `hit` and timings cannot distinguish them or prove each slow call executes exact dbstat. One actual published lastRun cutoff1792872967563 has intakeDeferredCode=writer_busy/cap1ms. runtime.rs sets reusable=false for this condition, clears completed_seed, so with_research_session does not return its session. This establishes a real seed-discard path, but not how many slow scans it causes.

Next narrow task after terminal evidence: deduplicate saved phase observations by cutoff, link prior deferred/error to later capacity time without claiming causality from correlation. If needed add diagnostic-only reason enums and existing scalar captures at original branch boundaries: session/seed present, discardReason, actual exactScan execution/duration, schema/temp/layout/generation/shrink/native-error reason, original namespace/physicalWAL/upper/threshold. Do not add SQL/WAL reads, weaken capacity proof, extend lease, change budgets, drop history, or deploy another unchanged window. Add tests proving existing admission/defer results and immutable clocks remain identical with diagnostic capture. Preserve original failed gates; no promotion.


## Terminal R56: NOT_ACCEPTED / NO_PROMOTION

Original full1800.0seconds completed,1800requests per route,0skipped. Original owner3247443/start46003125 and runner3247444/start46003134 absent, runner group absent; protocol and all pinned inputs verified. Eight raw terminal files copied and hashed; original evaluator recomputed7/11. Launcher completed its protocol successfully (`ownerPassed=true`), which is NOT performance acceptance (`verdict.accepted=false`). No repeat window or collector.

Passed: full duration, original client/cadence, HTTP latency/errors, independent sourceP99, noexpiredhistorymarkedfresh, samplerreconciled, diagnostics. Failed: currentContextFresh, existingBehaviorFresh, noSamplerLossOrWriteErrors, producerP95Within500ms. ContextP95138.76/P99247.30ms,85stale/0expiredButFresh; behaviorP95124.75/P99231.66ms,15stale/0expiredButFresh; TOFP9569.88/P99215.66ms. All routes0HTTPerrors. Independent360/360valid/no unknown checks,P99age2414ms. Sampler718captured=718persisted/nooverflow/missingslot delta, but1writeError/1writeTimeout. ProducerP951013/max6090ms; overBudget+36/writeSkipped+77/ledgerFailures+1. No lowering original gates.

Sampled writer evidence746distinct events, ring incomplete/lastDropped381. Proven single candidate_audit stage lock5252ms, followed by hunter_cases3155ms. One actual sampler mutex wait6954ms overlaps these stages and intervening writers. Thus R55 stage boundary interleave is real but does not bound an individual stage or provide fair sampler scheduling. This is stronger evidence than claiming releasing the lock alone fixed it. Internal build/hash/serialize/query/write/retention/commit attribution within each stage is NOT yet recorded; do not assign5252ms to a particular SQL statement. Research preflight max5881ms independently aligns producer capacity_preflight5881ms/max6090ms. WholephysicalWAL bound, generation reset, and discarded seed remain distinct unproven causes of that scan cost.

Offline attribution retained in terminal-attribution.json with input hashes, exact observed writer events, estimated wait interval overlap and59writerbusy-successor pairs across354observed producer phases. Pairs are correlation; no missing cycles inferred. Resource observer60samples, peakmemory.current3056136192/maxRSS1848492KiB; memorymax/OOM/kill counters0. CPU PSI rose during spike but does not alone establish causality. No newHTTP/SQL for this analysis.

Decision: retain deployed healthy R56 partial repairs, explicitly NOT_ACCEPTED; no evidence here authorizes grade/Discord promotion or blind rollback to another rejected version. Next task card above remains: first instrument existing branch/substage costs without additional DB reads or quota changes, including candidate preparation/lookup/encoding/upsert/retention/commit and hunter load/build/upsert/retention/commit. A future behavior change requires attributable same-input validation and original runtime gate; no unchanged rerun. Final T0–T9/UAT/report delivery remains incomplete,28daypending/unvalidated. No recurring automation recreated.
