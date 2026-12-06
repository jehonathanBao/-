# Delivery delay: first-principles diagnosis

## Current conclusion

Elapsed delivery time includes repeated runtime investigation and failed acceptance, not one compiler still running. The last R38 frontend/backend build job completed in about52 minutes; its release compilation separately reported20m58s. No compiler was running during the live root-cause inspection.

An inherited CPU quota is a demonstrated latency contributor. It is not an original business requirement, nor is it established as the only cause of live failures. The live database also has read/write contention and broad epoch invalidations. Resource repair and end-to-end acceptance are separate claims.

## Controlled causal evidence

R27 ran the same frozen R23 code with identical fixtures and unchanged1000ms total/100ms writer deadlines. Only CPUQuota varied:25% versus100% of one CPU, period100ms. Both8-source and64-source sets used predeclared ABBA order. All eight runs reached the guarded commit and forced rollback; all fixtures were restored and production identities stayed unchanged. Durable COMMIT was not measured.

| Sources | Quota | External tick ms, including cleanup | Internal elapsed at commit ms | Tick throttling ms |
| --- | --- | --- | --- | --- |
|8|25%|139.241 /63.903|137.5 /62.9|74.119 /11.406|
|8|100%|43.083 /44.050|42.1 /43.0|0 /0|
|64|25%|136.777 /240.670|135.4 /163.9|78.900 /162.560|
|64|100%|62.910 /59.008|61.3 /57.9|0 /0|

The first64-source25% writer consumed88.630ms wall/13.670ms CPU, with74.953ms throttling. At100%, the two writers consumed11.614/11.209ms wall without throttling. This directly attributes substantial waiting to quota enforcement. Since all four25% runs also passed, the experiment does not establish that quota alone caused the earlier failed live windows.

Frozen protocol: `5b41339216b477f8fde24aabf8cdaf60b1daa1df35352b4f2d23268627593243`.
Raw result SHA256: `2f7365d8a1b5295e74e44b335a74d15df5d1845ae9fa701d82448bf7b4d6ceda`.
Evidence: `.runtime/btc-trader-context-research-20261023-r27-quota-cause/`.

## Process correction

The previous investigation treated25% CPU as an immutable constraint, despite the taskbook not requiring it. Repeated narrow code experiments then tried to fit wall deadlines while the scheduler was withholding CPU. This prolonged work. CPU/IO costs, wall deadlines and business acceptance must be considered independently.

R27 also repeated a full unchanged candidate regression while only experiment controls changed. The corrected workflow reuses the171-test server result only after exact22-file source/dependency identity verification, and runs the changed11 control tests afresh. Changed behavior still requires its own relevant tests; test reuse never substitutes for live acceptance.

Python/service-only diagnosis now reuses the verified R38 binary/frontend artifacts. It does not trigger a Rust/frontend rebuild. No unsafe cache reuse, fabricated success, budget relaxation or business-scope reduction is allowed.

## Minimal resource repair

Candidate changes exactly one unit line: `CPUQuota=25%` to `CPUQuota=100%`. Nice10,256MiB memory, IOWeight10, filesystem/network isolation and all data/notification rules remain unchanged.100% is one core on the observed four-core host.

R28 was rejected before activation because interruption recovery and fresh-heartbeat attribution were incomplete. R29 adds durable intent-bound recovery, known-before/after unit ownership, fixed source/container/protocol identities, and a heartbeat after restart from the same new PID. Its8 targeted tests passed locally and on the server. No unchanged182-test source rerun was required.

R29 release pin: `e7e6ddfe80282b1432f85f275f72bd56bc4b87a3876092015e2a569d1b6ea10a`.
Unit before: `71fd89701858cfa52b78a96d79a007a2ac0f38b03648b6d16b5804320cf5af22`.
Unit after: `1ebbe67abd3ce5e3395bbddb8cfa8bef8a75c3df4b34c7af27a908232bc71989`.

Apply was dispatched once; actual owner2539749 reached terminal failure. PID changed while waiting for a post-restart heartbeat, so the guard rejected it. Owned rollback restored unit71fd... and actual25% quota; worker2540077/NRestarts0 wrote a new heartbeat at1792764036252. No after-change window was started. The100% quota is **not active** at this checkpoint.

### Newly confirmed startup defect

The first100% worker2539861 exited with status1 before its schedule marker. Safe journal traceback identifies `main:1214 -> initialize:35`, `BEGIN IMMEDIATE`, `sqlite3.OperationalError: database is locked`. It is not the74/75 FD-identity/connection-restoration fatal path. Repeating initialization of an already initialized database unnecessarily reacquired the live writer and ran physical scans. The initialization call lay outside the loop's transient-error handling.

R30 fixes that specific path: compare complete required table/index SQL in one read snapshot, verify original protocol/measurement payload hashes, and adopt without DML or physical namespace scans. Missing schema retains the original cold initializer; incompatible existing schema/metadata is rejected. Startup transient errors are handled in the same process, and successful initialization is not repeated each tick. Existing capacity refresh/write proofs remain mandatory. Housekeeping read failures are also classified, retaining any already committed tick and treating pending work as unknown.

Startup checks never change query_only. Readonly or unsuccessfully restored connections terminate rather than entering the writer.95 behavior tests pass locally, including a real concurrent WAL writer, cold-start BUSY/recovery, schema/metadata corruption and post-commit housekeeping failure. Actual server194 tests passed without skips in75.932s. R30 activation owner2547444/child2547445 reached terminal exit0 at1792765147258; recovery journal healthy, new worker2547886. Source/unit/C8 and actual main/WAL/SHM identities matched. The first later observation still had16.277s health age. The complete single120026ms/25-sample window subsequently FAILED: age311–11083ms,3 samples above10s,18 distinct ticks, gaps1308→1311, overflow0; all source/unit/C8/FD checks passed with stable PID. This proves that the startup fix alone is insufficient for sustained freshness. Source SHA: `0dee1b58fc9475c0a1063308f1c1a33012214b6e03d35a0a820a5e02633ce351`; inputs: `0545b3d9cfc59020c18d408cf04995b482c2ccdf28f5aafd4418de0ec6a36545`.

R31 applied the identical one-field quota repair over the actual R30 source/PID binding. Release pin `dff28549667e41e2951b92c281133c30b57fd0217caf5af4a2d11983835e2421`;8 server tests passed. Owner2550926 reached terminal exit0 at1792765497321, applied=true. Actual worker2551029/NRestarts0, effectivecpu.max100000/100000, unit1eb..., unchanged R30 sources/C8 and healthy R38 containers were verified.

The single complete passive window passed the research freshness sub-gate: observer2551720 terminal,120244ms/25 samples,25 distinct successful ticks, age1548–3839ms, gaps1315→1315, overflow0. All FD and initial/final source/unit/protocol guards passed, PID remained stable, and CPU throttling did not increase.48 captured/48 persisted observations reconciled at every sample; no new drops, write errors, timeouts or missing slots. Source age max2876ms. Context/behavior were fresh throughout, with HTTP p95=62.866/67.829ms and p99=68.616/87.809ms, no request errors. This is a short passive window, not the1800-second/5-client acceptance.

Initial result retrieval exceeded the25-second SSH deadline. The same durable result was then compressed for transport and successfully retrieved; neither the window nor the service was restarted. Transfer timeout45s is not a business-budget change. Full local result SHA256: `d8890afa6ba1d22b596e5546b046fef33d3f59b90769e3d6c54070e65c5f5e68`.

## Remaining causal boundary

The before-change sample already exposed a separate backend path: last published context took834ms total, including487ms capacity preflight, and deferred intake with `capacity_preflight_changed`. This Rust path does not inherit the Python research unit quota. The R31 window confirms it remains: context producer p95=867ms (original target500ms), writeSkipped+24, ledgerFailures+24, behavior historyFailures+4. All25 lastRun records deferred intake (24 capacity_preflight_changed,1 writer_busy), with capacity_preflight170–391ms. Old recentFailures did not change during this window and must not be represented as new failures.

Static code confirms a fresh namespace scan and whole-database epoch equality in `IntakeCapacity::prepare`; unrelated commits can invalidate that attempt. The connection prepares capacity only; business source/cutoff reads occur separately. The next minimal design should therefore evaluate a strict capacity-only conservative bound, not replace every business read with an optimistic replay protocol. DB/WAL identity, generation, schema, supported layout,242/250MiB bounds and own-growth accounting must remain provable; never merely remove epoch equality. First/invalidated exact scans still count in the original1-second budget.

LedgerFailures is an aggregate of initialization, anchor persistence, due preparation and outcome persistence. The window had1 enqueued/0 persisted, but the aggregate alone does not identify the failed branch. A deterministic large-namespace/one-valid-anchor regression and phase evidence are needed before attributing all24 failures to the writer scan. No fake receipts, new sends or historical replay are authorized.

## R32 narrow feasibility, not another full build

The capacity proposal first removed cross-task caching from scope. Its first question is whether the exact SQLite-owned WAL can be observed without raw main/SHM open-close, private unixFile layouts, owning Drop or pointer escape. A standalone crate uses23 registry packages with versions/source/checksums exactly aligned to the root lock, including rusqlite0.32.1/libsqlite3-sys0.30.1/SQLite3.46.0.5 local tests and all-target clippy-Dwarnings passed.

The first isolated Linux attempt failed before testing: the temporary compilation filesystem defaulted to noexec, preventing zerocopy's build-script execution. Actual owner2569495 reached terminal, exit101/notOOM; owned container was removed and both production guards passed. Preserve this as failed infrastructure evidence, not failed/passed native tests. Result SHA256 `8ef98187fb4384a58bccf8c250286eaa910e342c4e2a5fdcd5232455bff827f3`.

A separately frozen/reviewed exec-corrected pack ran once. Actual owner2572126 terminal, exit0/notOOM;5 tests passed without skips in0.03seconds, compilation56.22seconds, total63945ms. Owned temporary container was removed. Before/after guards retained actual researchPID2551029/NRestarts0/R31unit/R30source/C8/R38. No production DB/env was mounted. Result SHA256 `8e1d58054e0aa6cb30b84178df623034c4463ed423e4f8209a2b1f9825b9833c`, evidence `.runtime/btc-trader-context-20261023-r32-native-capacity-exec/`.

This establishes borrowed native observation only. It does not grant capacity, prove public-path ownership, eliminate any original deadline or establish producer performance. Windows's missing main HAS_MOVED control must reject the proposed upper rather than silently assume ownership. The single-operation proposal retains the same connection for a closed SQL sequence and reacquires borrowed handles per observation; no cross-task Connection/pointer/FD cache is proposed. Review boundaries and references are in `docs/superpowers/plans/2026-10-23-rust-capacity-bound.md`.

R33 test-only continuation adds READ/WRITE txn_state, exact-scan double-sided generation checks, schema/temp/page/layout/same-connection guards, whole-WAL-byte conservative upper and checked arithmetic. Actual owner2576785 reached terminal exit0/notOOM:16 Linux fixture tests passed without skips in0.15seconds, compilation58.53seconds, total67635ms. Tests include ordinary concurrent writes, freelist reuse, close, checkpoint/reset, ATTACH, own-gap DML and the read-mark0 reset-before-first-stamp edge. Owned container was removed and both production identity guards passed. This is not production integration or a quota API. Local Windows8 tests/clippy pass by explicitly rejecting unsupported ownership; Windows results cannot stand in for the Unix positive cases. Evidence `.runtime/btc-trader-context-20261023-r33-single-operation/`.

Read-only feasibility observations at1792768814750 found main3770359808B/WAL37055312B/SHM196608B with unchanged metadata identities559814/600617/600618. Path metadata alone grants no capacity. A subsequent bounded read-only namespace scan returned OperationalError without a completed count (elapsed1101.5ms, error branch not recorded); exact namespace and practical upper headroom remain unknown. Do not repeat the unchanged probe or represent it as a timing/capacity success. A later current-state guard had gaps1316 versus the completed R31 window's1315; the earlier short-window success does not establish perpetual freshness.

## Whole-path cost, corrected from the same25 samples

Independent review recomputed all25 distinct cutoffs from the saved R31 window. `source + queue + blocking` p95 is867ms; blocking work alone is625ms. Capacity preflight p95 is336ms and is a subset of intake, not a second additive phase. Source p95 is241ms; `archive_read` p95 is131ms and is **business price/baseline reading**, not a second capacity scan. Actual `archive_write` is0 in all25 records because intake was deferred. Removing that business phase or claiming two capacity scans in this window would be incorrect.

Subtracting each sample's entire capacity time, while hypothetically freezing all other costs, still gives554ms p95. This is a counterfactual, not a performance lower bound: removing contention can change other costs, while restoring real intake/archive adds work absent from the current deferred path. A native capacity proof is therefore necessary to assess starvation, but cannot itself establish the500ms target. The next complete fixture must execute source→snapshot→actual intake→archive→publish, plus a valid synthetic-fixture anchor/three pending horizons, compare complete causal/database results and record all phase costs. No synthetic receipt is sent or written to production. Ledger phase attribution remains required. Evidence `.runtime/btc-trader-context-20261023-r33-single-operation/r31-phase-analysis.json`.

The actual source stage is `behavior_read_model.rs::schedule_inner` through `schedule_after_source_read`, including bounded row copying, execution-process preparation and cloning. It is not just the frontend GET. The actual blocking path is `trader_context/runtime.rs::schedule_inner`; source/queue time is charged to the same original deadline. Optimizing either must preserve complete source/window/coverage and cutoff inputs. Sharing an intake/archive connection within a job additionally requires proof that the prior interrupt deadline has been cancelled before reuse.

## Actual compiler-cache boundary

Read the effective R38 wrappers, not only their older generic release helper. `remote-build-runner.py` dispatches frontend/backend once each; `sync_release.py::build` separates those branches, so the generic helper's apparent fall-through does **not** prove a duplicate backend compile in R38. The effective backend uses a fixed reviewed builder image,1.5CPU,4500MiB,offline/serial Cargo and CARGO_INCREMENTAL=0. Its `/app/target` has no persistent target mount and the compile container is removed. New outputs from that job therefore do not become the next job's target cache, although the immutable image still supplies its previously cached dependencies. This structural cache limitation is verified from the effective command; its contribution to the20m58s release compilation has not been benchmarked. No cache/profile/resource change was silently applied, and no new full application build was run for R32/R33.

## R34 parent integration, 2026-10-24 (not deployed)

The warm initializer's unconditional physical scan was reproduced as two scans instead of one. Reusing the existing supported proof passed the actual root storage group. A separate real two-connection regression found the archive prior/history read outside the write transaction: a competing newer commit could leave stale transition history. The prior lookup and history/current writes now share one transaction; stale WAL read upgrades fail rather than record the old observation.

Ledger errors now expose a fixed phase/code/time and bounded per-phase counters. Real anchor-insert/pending-outcome/due-prepare failures were tested without emitting raw errors or recipient/message identities. Before native integration,7 R34 root tests and44 storage tests passed. This is diagnosis of the actual failing stage, not an assumption that every failure is a quota error.

Native capacity is being connected to intake only. Archive explicitly retains its strict legacy preparation. The baseline is one exact namespace count bracketed by borrowed WAL observations in a real read transaction. The same borrowed Connection must enter IMMEDIATE with unchanged schema, layout and own changes; only then can original exact namespace plus the entire same-generation WAL seed the controlled own-growth bound. Generation reset, unknown ownership and ATTACH must defer; near-limit accounting is exact; cold initialization revokes the native proof; success follows COMMIT. No cross-task cache or shared intake/archive interrupt scope was introduced.

The first Windows parent regression after integration passed102 tests/no skips (compile2m59s,tests5.41s). It does not exercise Linux ownership. Review then found the missing ATTACH entry recheck; that has been added with two native negative paths and still requires Linux parent evidence. The proposed single isolated Linux job reuses one compilation target for the old failing implementation and the fixed implementation, verifies the original817-file R38 public source pack plus six explicit overlays, and never mounts the live database. It is not a release build or producer-latency acceptance.

Latest transport investigation: one25s SSH query timed out; subsequent direct22/5173 connections and the pinned public-source metadata read succeeded. This was not evidence of a stopped server, failed Rust build or authorization to restart anything.

Full taskbook T9, all eleven original runtime gates, UI200%, receipt/report reconciliation and natural forward strategy evidence remain open. No notification policy, rating admission, original C8 protocol or database history was changed by this investigation.

## 2026-10-24 build workflow correction

Delivery time must be separated into source transfer, dependency preparation, compilation, tests, runtime acceptance and failed-attempt recovery. More model reasoning cannot repair a discarded compiler cache or an OOM-killed compiler. The R38 release compiler's20m58s is only part of its52-minute job and the much longer overall delivery.

The effective wrapper changes BUILD_GIT_SHA to each attempt's REV. src/api/routes.rs embeds that value with option_env!, so an attempt rename changes a real crate input. Its compile script also deletes/re-copies all application sources, changing mtimes, while the compile container's newly produced target outputs are discarded. Persistent target alone therefore does not establish reuse. The repair keeps a stable verified content fingerprint separate from the deployment attempt ID, preserves unchanged source bytes and mtimes in an owned workspace, and retains a builder/lock/profile-keyed target. A separately owned process-held lease prevents concurrent cache mutation and survives cargo-clean. Cargo still validates and executes the requested tests/build; cached binaries are never directly promoted.

The deploy/rust_build_cache.py and deploy/rust_source_cache.py helpers implement that mechanism. Source synchronization rejects unknown sources, symlinks, changed stale files and future compiler timestamps. No user checkout is restored or deleted. The Windows helper tests passed14 cases. These helpers are being exercised by the actual parent regression; they are not yet the production release wrapper.

The first R34 Linux parent attempt had a3GiB cap and was OOM-killed before running its failing test. It supplies no code-test result. The replacement runs locally, without production DB access, with4CPU/8GiB/no swap/offline dependencies; the compiler was observed above4GiB. Local Docker's inaccessible stale IPC endpoints were preserved in same-parent backups before restarting the previously stopped engine. Images, volumes, user settings and existing sessions were preserved. A25-second SSH read and a2.4MB/120-second SCP timeout were transport failures, not compiler failures. The fallback reconciled all817 public R38 files, transferring only six missing files/121227 bytes.

The old c503 builder export timed out and remains failed evidence. Local tests instead use separately verified official Rust1.98.0 bookworm/linux-amd64 SDK image313b6a3f..., with299 lockfile-pinned public packages prepared offline. This SDK differs from the c503 production builder; these tests cannot replace release-builder identity or deployment acceptance. Failed download/import attempts retain their own results; separate verification establishes the actual local image.

The execution guard verifies the exact public Cargo file set, not just listed hashes; unlisted dependency sources, symlinks and special files reject the job. Real /bin/sh negative checks establish that failed source synchronization exits before Cargo. The initial local parent fixture reached its expected old RED, then107/108 GREEN tests passed. The failed test still invoked the new native route while asserting the explicit legacy route's epoch rejection. This failed result remains preserved. Only tests changed: the legacy test now explicitly invokes prepare_legacy, and a new Linux test proves a concurrent commit retains the original exact namespace baseline, performs a real admitted commit and adds no writer-phase exact scan. Production capacity functions did not change.

The corrected v2 job reached terminal exit0/notOOM:109 unit plus10 outcome and5 runtime tests passed. Its new container reused all dependencies, synchronized only one changed source file and kept813; the unit compiler reported38.86s and integration compiler1m41s. These are test-profile results, not release optimization timings. Before/after production identity guards passed and the owned container was actually removed. The original old-implementation RED need not be recompiled unchanged again.

The first warm attempt failed before any container creation because host available memory8.33GiB was below the original10GiB preflight. It is retained as a resource-preflight failure. A separately reviewed warm-only job reduces its own cap to2GiB/no swap, with at least3GiB host/VM availability, instead of changing system settings, shutting down other sessions or clearing caches. This resource difference prevents a clean single-factor cold/warm speedup claim.

Actual warm v3 succeeded in a NEW container with the same source revision/cache/profile: all814 source files kept their mtimes, zero changed/removed; there are no Compiling lines. Cargo reported0.88s and0.12s preparation; the two complete build+test commands took3.767727699s and1.130512432s, total4.898240131s, with all124 tests passing again. Both guards passed; the owned container was actually removed. Result log SHA256797506139a1b06f7236240fd8479017a5e6ebd950288d399ceba49ffe7e19303. Evidence and independent hash/count/absence reconciliation: .runtime/btc-trader-context-20261024-local-builder/build-cache-verification.json.

This establishes local test workflow repair and actual cross-container reuse. It does not claim that a52-minute full release now takes5seconds, that the c503 release builder has run, or that production has been activated. The persistent-cache/content-identity/source-mtime mechanism must be wired into the NEXT reviewed production release wrapper; frozen R38 deployment evidence is not edited retrospectively. Native intake integration is engineering-tested only, archive still explicitly uses strict legacy capacity, and full producer/runtime/receipt/UI acceptance remains open.


## Verified optimized artifact, 2026-10-24

The local isolated optimized release build completed successfully (exit 0, no OOM) in 588.803 seconds including controller preparation and checks. Binary size 43,414,776 bytes; SHA-256 `583c68da608b5148e89757adaf58c7359485bf2068411d63a5c2c2ac7c8d76c5`; source revision `ba291574ab4481e59d2bd5bc3c6f7ff9ed1c562dea9043f9e679e15c28389f67`. The artifact and build log hashes were independently rechecked. This is not a same-hardware comparison with the former server build, and is not runtime compatibility or production acceptance. The complete original backend matrix passed 47 groups / 1,147 tests; the build-cache/source-cache regression suite passed 14 tests. Same-source warm test commands previously took 4.898 seconds without compilation; that number is not a complete release build time. Server activation remains pending.

## Subsequent activation and acceptance preparation

The preceding paragraph records the pre-activation checkpoint. R39 subsequently activated with binary hash `583c68da608b5148e89757adaf58c7359485bf2068411d63a5c2c2ac7c8d76c5`, container `d4987ed586ec5cd560362fb166ca4efcfa06c496fddd0a7aaa982f62eb4a9676`, PID 2673415. Frontend and research worker identities remained unchanged. The activation controller's original false result is retained: its final research guard still expected the preceding R38 backend. A separately reviewed current-release guard verified the unchanged research inputs, quotas and process while checking the new exact backend identity. This does not convert the old controller result into a pass.

The first readiness attempt rejected unavailable history. A read-only actual Rust summary inspector later completed in 1465ms; the actual history producer recovered to fresh with last work 1627ms without an index or production source change. A same-input private index experiment showed only small, noisy gains and was not shipped. See `2026-10-24-history-summary-diagnosis.md` for limits and retained failures.

The original 1800-second, five-client acceptance protocol remains unchanged. Its new isolated execution owner holds the shared release lock, pins all six protocol inputs and uses an independent 2100-second absolute deadline with exact process-group cleanup. An actual Linux cancellation during process creation reproduced the old lost-child failure; the corrected owner and original gate/observer tests passed 19 tests with zero skips. Review found no remaining blocking P1/P2 for a single execution. None of this pre-judges the eleven runtime gates or strategy effectiveness.
