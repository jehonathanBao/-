# R57 first-principles investigation and narrow task card

Problem: preserve immutable behavior evidence while meeting original500ms producerP95, zero sampler write errors and freshness gates. R56 full1800s rejected7/11; candidate stage5252ms/hunter3155ms/samplerwait6954ms/preflight5881ms. Exact inner operation remains unknown.

Axioms: A1 one shared writer mutex excludes other writers until unlock (mutual exclusion); A2 evidence previously published cannot be retroactively altered (causal audit contract); A3 an observation after expiry cannot be fresh (time ordering); A4 SQLite transaction prefix semantics must survive errors/panic (atomicity).

Assumptions challenged: stage boundaries imply bounded latency:discard/A1, single stages remain long; extra timeout solves throughput:discard/A1/A3, only hides wait; deleting research is acceptable:discard/A2; wholeWAL is slow preflight root:unproven/A2, no branch attribution; JSON/SQL/commit dominates audit:unproven/A1, aggregate cannot identify it; phase wall times can be summed blindly:discard/A1, nested measurements overlap.

Ground truths: actual original full window producerP951013ms; candidate/hunter single stages5252/3155ms; sampler6954ms wait overlaps them; independent360/360 sourceP992414ms; no observed memory max/OOM events, CPU PSI correlation insufficient.

Task: bounded diagnostic-only substep totals/counts/errors/panics for current candidate and hunter paths, tagged enums only. Preserve exact SQL, order, transactions, timestamps and returned error; no raw strings/IDs/payloads/SQL/paths or new SQL. Test actual runtime emits complete phases; test failure/panic bounded prefix and no secret leakage; compare old wrapper and traced results on identical fixtures. Use frozenR56 corpus plus allowlist. No quota/grade/notification change. Review before any deployment; diagnosis is not performance success. Follow measured substep with a small reversible optimization and same-input validation before original runtime acceptance. No unchanged rerun or automation.


## Current implementation evidence

Eight source paths only, frozen825inputs source856dbf724ee3bb9123b3b6d4cdb500b2f239b5fd3e5c9260c39882d2335f6248. Fixed11step enums, aggregate wall microseconds/calls/max/errors/panics, one independent profile perstage, no strings/SQL/IDs/payloads. Candidate input preparation, both statement prepares, lookup/build/encoding/write/retention/commit; hunter load/preparation/inclusivecase-loop/encoding/write/retention/commit. CaseLoopInclusive includes its encode/write children; never add nested totals. FailedCommit may includeTransactionDrop rollback; othererror/panic rollback/drop and uninstrumented wrappers remain stage residual. These are diagnostic bounds, not claims every nanosecond is assigned.

Actualruntime RED356bdd... ran1test and failed precisely missingcommit details. InitialGREEN734867...3/3passed. Expanded matrix7a52388...5passed/1failed because directfixture hadnotinitialized huntertable; noproduction regression inferred. Fixedsame initialization as actualruntime in856dbf...6/6passed: real candidate, nonemptyhunter/writes, triggeredWriteError, deferred-FKCommitError, panicstage details+prefix rollback, duplicate5/35second wrapper/profiled rows andfirstNOW, boundedprofilecounts/privacy. Twoentrypoint equivalence sharescore and is notanindependent oldimplementationoracle. FrozenR56diff and exactSQLliteral proof remain required.

All47group/full1209 regression+release is running; not yet passed. No compileroverride/Cargo/config change. ActualR56id403cb6.../image9c23.../PID3245027/start45976979 andeight sourcebeforehashes verified. Prepared guarded diagnosticrelease draft; no server upload/prepare/activate.23releasecontrol testsran20pass/3error because true native/qualification artifacts notyetcreated; these3mustrerun after realmaterials, cannot skip/fakepass. Code reviewP2 unmeasuredprepare_cached boundary fixed; reviewreports no remaining P1/P2 but finalartifact readiness stillpending.


## Full engineering gate and OS corroboration

Actual47groups1209passed (633unit+576integration),0failed/ignored/filtered. Source856dbf...825inputs rechecked, actualreleasebinarydfb6e9ab209fe7a20bdef7ab0ac011b19a5937b7a07580fd33a3c5e9b8b56302,43514632bytes; log71a0603cd06295c14d41c88f9deb830a94a2aa4d8033be04855df27c6b8bc956. Localbuild8GiBpeak,memorymax32766/OOM0/kill0 captured beforeWSLexit. Code/error/panic andartifactscope reviewfoundnoP1/P2 afterStatementPrepare fix. Representative qualification is stillrunning; no production action yet.

Existing serverperf19Hz/20s actually captured201userspaceCPU samples on pinnedR56,0lost,identityaftervalid,0API/SQLrequests. Resolvedleafsqlite3VdbeExec5.97%,jsonTranslateTextToBlob5.47%,pcache1Fetch2.49%; percentages are limitedCPU sampleweights, NOT wall-time attribution or proof of candidate-stage SQL root. Frame-pointer callchains incomplete, unknown addresses notused asmeaning. Separate10s OS/cgroup sampletargetidentityvalid: hostidle83.36%,steal0%,iowait0.18%; no CPUquota throttling, memorypressure0/max/OOM0 for that sample. This neither proves resources alwayshealthy nor explains older spikes; do notbuy capacity/changequotas from it. Raw/derivedevidence retained underreleaseignoredruntimefolder.


## Activated diagnostic candidate; NOT runtime acceptance

Finalsame-frozen representative qualification12/12 actualticks, independentMetricFailures[], offlineOnly. Actual loader owner1a317a51-d1fd-4095-9b2b-984063d4a99a passed onruntimebase9c23..., applicationnotstarted, ownedcontainerremoved, productionimageaftermatches.14filesuploaded/hashverified;10artifactauthoritypinsverified. All27local release/observer tests passed after real native/qual/loader material existed. Final independent reviewfoundnoP1/P2scope/pin blocker. Serverprepare/build/activate and before/afterguards actually passed; no servercompilation, nofrontend/config/grade/notification/quota changes.

R57actualbackend container5c4b1da410d9c8dca77ab0cc794f4c05b1fe07d450074a92c35113972ca8db7b,imageab2e5c004d92d9637fd250dd53ab8f4b897dcf2fb85cdb3591c20d0e28370dac,PID3408470/start48539604,binarydfb6e9.../source856dbf...,healthok/readOnly/runtimeModifiedfalse. Resources4GiB/5GiB unchanged.

Singlebounded diagnosticobserver launched1792897848374ms: GNUtimeout supervisorPID3409580/start48548355/pgrp=session3409580,scriptSHA67d6512e315f05d4fda4bc63bbcc671d2b98c6d08af8fdca91936c520935a664. Planned120existingcachedGETs/5s, noSQL; external650s+5skill, no recurringautomation. Observerenvproxyandredirectdisabled,2MiBresponsecap,fixedenum+uint64 only,5stages×11details bound,1000events cap+omitted/invalid/missingcounters. Incompleteeventstream andsame-ms-signaturededup limitation explicit; observedDetailSamples caninclude duplicate observations. Minutesnapshots copyalreadycollectedevidence only. Collector32MiBcap/source/script/intent/actualsupervisorstartandownedgroupabsence checks; missingdispatch refusesblindrerun. Samplingnotformalacceptance, no500ms claim, noforecast/gradepromotion. Next: useactualsubstep evidence tochoose optimization; preserve all originalR56failedgates.


## Terminal bounded diagnosis

All120plannedcachedsamples completed595.2089s,447deduplicatedsampledevents,0HTTPerrors/missingdiag/invalid/omitted. Actualsupervisor3409580/start48548355 andownedgroup absent; before/aftertargetidentityvalid. RawresultSHA c17421e75ce3095adbee05a229f9e662ecc47d53902d8a089fd4127389f35e61, heldlocally. Completeeventstream remainsfalse; this is NOToriginal30minuteacceptance. Context97fresh/23stale, maxreportedproducer18171ms; diagnostic-onlyR57 didnotfixperformance.

Specificactualcandidate stage start1792898239419 held4626ms:Retention4597542us,4writes25748us,Commit1441us,Prepare466us,Lookup628us,Build217us,Encode513us,StatementPrepare100us. This localizesoneconcretelongwriter toRetention ratherthanJSON/Commit, but retention includes twoDELETE statements; do not assignall4597ms to capsorting alone. Independentqueryplan/nativework evidence identifies capsort as a specific avoidablecost; R58 narrowindex task documentsactualtestproof andremainingbottlenecks. Largestobservedhunter408ms includedCommit244569us,soCommitcanstillmatterindependently. Root diagnosis is no longer just a five-stage aggregate.
