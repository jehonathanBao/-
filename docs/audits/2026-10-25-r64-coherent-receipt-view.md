# R64 coherent receipt view task card

## Proven problem

A display job reads evaluation summary, receipt outcomes and message-update metadata on independent autocommit snapshots. A concurrent valid delivery can therefore produce message_count=1 with two messages of outcomes and the second message update in one display. A native real-receipt fixture reproduces this RED failure using the deployed repository functions and an independent WAL writer. This is a consistency bug independently of the latency hypothesis.

## Authorized narrow implementation

Use one deferred read transaction for the existing snapshot-loop receipt reads, only when there are cases. BEGIN is before the loop but does not pin a WAL view until the first actual metadata query; the earlier archive read transaction remains committed as before. Commit/drop the receipt transaction before the research archive write. Do not retain it across jobs. The original deadline/cancellation and cutoff remain unchanged. Reads committed after the first metadata read may become visible on the next job rather than halfway through the current display.

Alternatives rejected for this step: blindly adding4MB covering index(native read gain small); extending WAL retention/capacity lease(no proof); hiding capacity preflight from producer metrics; reducing retained price history. No grade, notification, archive quota or trading policy changes.

## Verification and limitations

RED: the real concurrent-delivery fixture mixes versions. GREEN: three receipt views equal the pre-update complete view, then next transaction sees the new valid message/update. Test error/panic restore autocommit and query usability; existing delivery/snapshot/runtime tests must continue passing. Test exact no-concurrency outputs through existing tests. Independent review must check runtime wiring and commit-before-write/error cleanup.

Single-view isolation may reduce repeated pager/WAL setup/cache invalidations. This is a hypothesis, not an established explanation for all186–217ms snapshot runs, and not a500ms acceptance claim. Compare native exact-input ABBA with unrelated concurrent commits before considering deployment. Full native regression and qualifying release must use an allowlisted frozen source delta. No new formal window until evidence justifies it.

## First native results

The two real repository/helper tests now pass: consistent pre-update display, next-view visibility, error and panic cleanup. RED and GREEN source/log/library hashes are retained under `.runtime/btc-trader-context-20261025-r64-receipt-view/`. Offline eight-pass ABBA holds receipt outputs,20 cases,60 metadata queries and60 unrelated commits constant: autocommit produces320 pager misses per pass, coherent view8 per pass. Wall times overlap(legacy3.1–6.5ms, coherent3.3–5.3ms); report the stable page-work reduction, not a proven elapsed-latency win. The test does not reproduce live scheduling or filesystem concurrency.

The same-process mature R61 observation completed30 fresh cached reads and29 published producer runs, no failure/over-budget counter increments, estimatedP95656ms. Therefore cold startup alone is rejected. Host fifteen-second CPU steal0%, no CPU quota throttling or memory pressure, measured per-thread scheduling wait is not an attribution of each producer phase. Original R61 689ms sample recomputed with all capacity-preflight cost removed still has estimatedP95624ms; capacity alone cannot solve the tail.

R63 structure-only825-input full native regression completed47groups/1218tests with no failures/ignored/filtered and a release artifact. It is not deployed. R64 supersedes it only after its own full gate, qualification and deployment review. All previous failed windows remain failures.500ms/11gates unchanged.

## Review and cleanup follow-up

Independent review found no P1/P2 wiring blocker. The generic helper relies on its existing runtime caller's read-only connection and read-only closure; it is not a type-level write prohibition. The connection's current default transaction behavior is Deferred, with no setter in this path. Subsequent build_snapshot CPU remains within the pinned snapshot lifetime, bounded by the existing deadline/cancellation rather than any new hard WAL-size claim.

An additional native file-backed WAL fixture now proves error/panic cleanup with actual read marks: an independent writer commits while a view is open; after error/unwind the independent connection can complete TRUNCATE checkpoint with(0,0,0). This occurs only on an owned temporary fixture, not the production database. Four external diagnostic tests pass, separate from the1220 full project regressions.

Deployment-control preflight was invoked too early: three artifact-authority fixtures could not open not-yet-produced native/qualification proofs. One control fixture still referenced R58's old identity and correctly failed; it was updated to the independently saved actual R61 proof, and all three identity controls then pass. These are retained as incomplete/failed preflight evidence, not rewritten as production failures or fake artifacts. R64 artifact authority suite must rerun after real files exist, before any server preparation.

## Namespace-scan scope exclusion

The hypothesis that the IN(subquery) dbstat predicate scans the entire3.7GB database was tested instead of assumed. An isolated C harness links the exact bundled SQLite3.46.0 static library(sourceSHA c01235302fe80da901fb70c7622c39147e29d9f29b7f6eb746b23517f320c90d; librarySHA37c9cee9178039c5dfbee551dd034f95b871633e9e95d52f2b37f71e0d7bda76). Expanding an unrelated table fromempty to8000x4096-byte payloads leaves the exact namespace query at278528bytes,443VMsteps and69pager-misses in both variants. Thus unrelated-data scanning is rejected for this tested query plan. The actual namespace exact-scan cost remains real; do not propose an index/filter rewrite to repair a scan that already pushes down correctly.

## Candidate artifact status

R64 frozen source128353e8f5a5f140faf87276ca575a17bbead23a36caede6dbae98f7288edb91,825inputs,47groups1220tests(642unit+578integration), nofailed/ignored/filtered. ReleasebinarySHA bc982f9cbb8ce6d93ac7b1364b58e6bcc1262beed76ba9d689fb68e83f7ab2a7,43534480bytes. LogSHA9790dbd9f23c49f0e3daedc9cad538f203283d3a7988e5bc6366cabcc44342a4. Final resource evidence retained:8GiBpeak/max33180events/OOM0; counters belong to a reused cgroup, so not a no-pressure or runtime4GiB acceptance claim. Same-source release-mode qualification is running; no current production activation yet.

ABBA scope clarification: the fixture performs20 reads of the same fixed receipt case per pass(one distinct case), not20 distinct production cases. Its60 metadata queries/60 unrelated commits isolate cache invalidation;320→8 misses is not a representative market replay or a production speedup estimate. The raw diagnostic `cases:20` field denotes iteration count in that harness and is retained unchanged; this clarification is authoritative for interpretation.

## Actual R64 deployment

All actual admissions completed:31release controls pass,14uploaded files rehashed,10actual artifact pins set, real loader passes without application entrypoint startup, and independent artifact review reports noP1/P2 blocker. Server prepare/build/activate each exits0; server build reports `recompiled:false`. Only the backend is replaced; original configuration, frontend and other services remain protected. No commit or new automation was created.

Actual process: CID `2a6737bda97c93765efb79c9b17858046507f93f27cfe67927e54b32fa99b91a`, image `sha256:1ec14aa0fd6c0870bc4b73bc3574fc921fea49a1c94124b8f8332a1a2727cbb0`, PID `3540650`, startTicks `50508302`. Binary/source hashes match the native proof. Health reports healthy/readOnly=true/runtimeModified=false. Memory4GiB/totalMemoryAndSwap5GiB remain unchanged.

The owned60-sample/5-second cached diagnostic started at1792917618258ms, supervisor3542251/start50525301, scriptSHAc1626a36a055e592e9b53027f8253c89cd8615ab57d75472f95f46bc203b13e0, external timeout360sec+5sec kill grace. Do not duplicate launch or run an extra SQL probe. Original30minute/5client/11gate acceptance has not started. Its500ms target remains unchanged. Await the saved terminal result before latency claims.

## Runtime rejection and guarded rollback (authoritative current status)

R64 terminal diagnostic completed295.215sec, owner/group absent and identity matched; raw resultSHA4ba845cd601c6d14c5887576473b60e778a0941f8198f890f6fdd58703cd6503. All60samples collected:55fresh/5stale;59observed completed jobs47published/12over_budget; estimated producerP951144ms/max1358, requestP95493.402ms; overBudget+12, ledgerFailures/ledgerOverBudget+2, writeSkipped+10. This is a rejected runtime diagnostic, not a formal11-gate pass or proof that R64 code alone caused the regression. Later subsets recover freshness but remain over500ms; they do not erase the full-window failure.

Guarded rollback exits0. Actual original R61 CID a803201034680cd206f259a55e92f1a0cbb043e80c0b10ae30b338a83f75a771/image57740c93071cf65ef544c01afbbce2c4cad0988dc04325f0b119ebab1bd3bfdb is restored with NEW PID3545884/start50574165. Actual binary3b9ecc1... and source5257b240... rechecked; health/readOnly normal, context recovery guard passes, memory4GiB/total5GiB unchanged. No database rollback occurred. The first readonly proof collection referenced an unuploaded expected-process.json and failed before health access; it was corrected to embed the already independently saved public process pin and rerun only the readonly collector, not rollback.

Current production is R61. Local R64 changes and all failed evidence remain available. No formal window was launched, and no automation was created. Next root investigation is R65 cache lifetime coupling after a committed intake followed by independent read failure.
