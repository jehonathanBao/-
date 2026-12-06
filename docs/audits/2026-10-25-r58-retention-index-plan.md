# R58 bounded retention work

Evidence: R57 sampled live candidate retention113.353/115.834ms with1/3upserts versus<0.14msactualWrite; hunterretention114.224ms. This does NOT yet explain all old5.25/3.16secstages. Existing capqueries ORDER BY timestamp DESC,rowid DESC can only use descendingtimestamp+differenttiekey index or descendingtimestamp+implicitrowidASC, requiringtemporaryrighthandsort. ThrowawaystdlibSQLite EXPLAIN confirms both sorts and removes them with an ascendingtimestamp-only index; nativebundled validation required.

Axioms unchanged: immutable evidence/firstclocks, exact age+rowcap/tie semantics, original500ms/11gates, readonly/notification boundaries. An index may change physical work, not selected retained rowids. Hypothesis: two small additive ASC indexes let SQLite reverse-scan timestampASC,rowidASC, meetingexactDESC/DESC without temp sorting; keep all oldindexes and originalSQL. Addedindexes outside tradercontextnamespace, but schemaVersion change must invalidate existing proof normally. Initialcreate/writeramplification must be accounted, no DROP, no history rewrite.

Scope: behavior_diagnostics.rs and hunter_case_ledger.rs twoCREATEINDEXIFNOTEXISTS statements only; existingbehavior_staged_writer_tests.rs two native tests. Testsbeforeimplementation:21krows+duplicate timestamps, independentRustrowid sort oracle, actual SQLite StatementStatusSort/VmStep vs originalSQL NOTINDEXED, exact actualrecord/observe retainedrows andcandidate firstclock/duplicate refresh. REDmustshowreal sorts; GREENmustpreserve rows and reduce VMwork. Then original47groups+release, representative same-frozen qualification, review, guardedserver sync; original fullruntimeacceptance remains required andfailuremustremainvisible. No claim all bottlenecks fixed from queryplan or index test.


## Native RED/GREEN and upgraded old statistics

R57terminal447events additionally found actualcandidate4626ms/retention4597542us/4write25748us/commit1441us. ThisprovesRetentionblockedinoneactualslowstage, notthatallold5secondwindowsorbothDELETEsarefullyattributed.

FrozenR57-nativeSQLite RED178e28...2testsactuallyfailedSort13 forboth exactoriginalcapqueries; VM255641/255656. InitialGREEN6cfe...2/2:Sort0,VM45196/45201,fullrecord284828→76457progresscallbacks/fullhunterinclnewtransition441873→232448. Upgradedoldstatistics matrixc767c6920019a00e1e9bd1edfaf3ea48a1defb5768c906633840dcab217d8b2c passed2/2. Bothfixturesbeginwithtrueoldindexset,21krows+ties,ANALYZEoldstats,theninitializecurrentindex. Newindexchosenwithoutsortdespitestaleoldstats. ActualupgradedCREATEmeasured189422/189434progresscallbacks,~9.66/10.17msinmemoryonly; firstschemaVersion+1,repeatinitializeunchanged. ThisdoesnotpromiseproductionDDLwallcost.

Fullcallwork oldschema→newindexrecord284836→76467 (~73%lower),hunter441871→232446 (~47%lower). Progresshandler(1)countsapproximateSQLVMwork,notallSQLiteCtime. IndependentRust(rowid,timestamp)sort oracle andactualDELETEpreservedexactretainedsets; actualnewtransitionwrites/indexcostincluded; duplicate5s/refresh35s/firstNOWunchanged. ProductiondiffonlytwoASCindexes+comments,existingDELETE/limits/age/ties/transactionorderunchanged; DROPonlyinthrowawayinmemoryoldschemafixtures. No productionDROP/DBrollback. Theseadditiveindexesremainifbinary/sourceisrolledback,perexistingnoDBrollbackboundary.

Frozen825sourcec767... full47groups/1211expected (635unit+576integration) +release running; notpassed/yetdeployed. CurrentserverremainshealthyR57diagnosticversion. FirstDDL/WAL/schemaVersion/normalproofinvalidation andextraindexwritesremainwithinexistingguards; newindexesoutsidecontextNSdo notgrantquotaorchangephysicalbudget,butwholeWALboundstillcountsnewwrites. Original500ms/11gatesnotrelaxed.


## First-principles assumption audit

A1: A held shared mutex excludes another writer; this follows from the mutex's mutual-exclusion semantics. A2: A later read/write cannot change when an earlier fact was known; otherwise the causal audit contract is false. A3: `now>=expiresAt` cannot be Fresh under the fixed time contract. A4: A committed prefix must survive a later error while an unfinished transaction rolls back; this is the storage atomicity boundary.

| Assumption | Why challenge it | Axiom | Verdict |
| --- | --- | --- | --- |
| Releasing the lock between stages is sufficient | One actual stage still held4626ms | A1 | Discard as a complete solution |
| Four new writes imply a small writer job | Those writes took26ms, retention4597ms | A1 | Discard; old-history work must be measured |
| A useful existing time index already matches cap order | Native exactSQL actually performed13sorts because rowid tie direction mismatched | A1 | Discard; retain query order and add a matching access path |
| A small number of current cases makes historical cleanup cheap | Cap scans retain20k rows independently of current candidate count | A1,A2 | Discard; validate at cap with duplicate times |
| Lower VM work means500ms is passed | Scheduler, storage, preflight and other stages remain | A3 | Discard; retain original full runtime gate |
| An additive index has no operational cost | First DDL takes schema/write locks and increases WAL/pages | A4 | Modify; measure upgrade, keep schema invalidation and startup guards |
| Rolling back code undoes the new schema | The database and committed chronology are retained | A2,A4 | Discard; disclose additive indexes remain, never automaticDROP |

Reasoning: measuredRetentionhotspot + exactquerysortdefect → add the smallest matching physical access path; unchanged SQL/rowid oracle → no new retention policy; whole-call VM counters including new writes → assess write amplification; oldstats+schemaVersion/idempotence → assess actual upgrade; full gate and original runtime → distinguish engineering evidence from latency acceptance. Alternative quota/timeout/grade changes do not follow from these facts and are excluded.


## Release evidence before actual activation result

Actual47groups1211passed (635unit+576integration),0failed/ignored/filtered; all825compilerinputsrecheckedsourcec767... . Actualbinarybc0484c9e9aad1b620675f569505cfdedef2186f2e009647445c08cd62430981,43518640bytes,log0e42e34d23ff8f2bdf0f97d37cd3bd5f950808c3e4add5b9daba13227142c01e. Nativebuild8GiBpeak/max16532/OOM0/kill0captured. Same825sourcequalification12/12actualrounds,independentfailures[],firstanchor155700unchanged,1330writes=1330persisted,namespace174710784bytes; offline/syntheticonly.

Actualisolatedloaderowner693d1613-f4a9-44cc-ab7b-ea67412647e3 passedonR57runtimebaseab2...,applicationnotstarted/ownedcontainerremoved/productionimageaftermatches.14filesuploaded/hashverified,10artifactpinssetonceandindependentlyreviewed. All24controltestsactuallypassedwithrealmaterials; unitpreparerprintedfixtureprotocolSHAonly,notserverprotocol. IndependentfinalreviewnoblockingP1/P2. Exact3source delta/noaddedremovedcompilerfiles,originalrelease_guardbyte-identicaltoR57,dependencies/config/grades/notificationsunchanged. Serverpreparepassed(configurationunchanged/privatebackup/backendonly),importedruntimeimage04d7444fb432d6c9910ace73d501a367ced6fae601431571075e46720648bd65 builtwithnocompilation. Activationdispatched; nohealth/performanceclaimuntilactualresult/processproof. OldR57diagbody andR56rejectedoriginalwindowretained.


## 原始服务器窗口终态

R58 1800.04 秒窗口结束并取回八份原始文件，运行身份核对通过，owner/runner/group 均结束；原评价器 5/11 门通过，整体拒绝。context P95 344.17ms/P99 1157.4ms，199 stale、5 expired-but-fresh；behavior 20 stale。producer P95 1247ms/max 11512ms。采样 captured718=persisted718，writeErrors/writeTimeouts/overflow/missingSlot 增量0。2个周期未采到，不补造样本。历史摘要过期门0次通过与 context 当前响应5次过期不是同一个指标。保留失败，未重跑同版窗口、未回滚已通过等价验证的索引。下一项已复现根因为 clean no-write 仍销毁容量连接，见 R59 审计。所有性能结论以完整终态为准，不能沿用早期样本。
