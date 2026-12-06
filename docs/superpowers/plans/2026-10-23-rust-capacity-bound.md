# Rust research capacity: native ownership and conservative growth proof

Status: design/prototype only. Current production remains R38 backend/frontend, R30 research source and R31 one-core unit. No acceptance gate, receipt, protocol or notification change.

## Problem and measured target

R31's complete120244ms/25-sample window repaired research freshness, but context producerp95 remained867ms. All25 lastRun records deferred intake:24 capacity_preflight_changed,1 writer_busy; preflight170–391ms. Every IntakeCapacity::prepare constructs an empty ArchiveBudgetProof, scans the namespace, then discards it on any external commit. This connection prepares capacity only, while business data/cutoff reads occur independently.

The original500ms producerp95/1second budget,100ms writer bound and242/250MiB capacity limits remain. Do not solve performance by weakening these or accepting a stale business snapshot. LedgerFailures is aggregated; its exact branch must also be identified before claiming all failures share this cause.

## Minimal proposed bound (single operation first)

1. Obtain one exact namespace baseline in a real READ transaction on the exact operation-local connection. Read the native header on both sides of the scan, require actual SQLite txn_state and matching page size. First/invalidated scan remains inside the existing operation's1second deadline; no hidden refresh worker.
2. Release the read transaction, retaining this same borrowed Connection only until this operation completes. Permit only a closed SQL sequence that cannot close/switch its WAL: COMMIT, fixed PRAGMAs and BEGIN IMMEDIATE. Each observation reacquires the borrowed file handle and immediately copies bytes; no raw pointer, FD or proof crosses an operation/task. Cross-task30second caching is deferred and is not part of this first design.
3. Within the actual BEGIN IMMEDIATE, validate native ownership and all identity/layout/generation invariants again. A conservative bound is exact baseline plus the **entire** same-generation WAL size, including partial/preallocated tails. It counts changes to other namespaces too. Unsupported, expired, changed-generation, truncated or near-limit state grants no allowance; use bounded exact fallback or defer.
4. For this transaction's own namespace-only DML, add positive global used-page growth using the existing no-auto-vacuum/no-trigger/no-escaping-FK layout proof. Other B-trees cannot shrink within this controlled transaction. Recheck final250MiB before COMMIT and invalidate on error/rollback/unknown state.
5. Capacity equality may be replaced only when this complete physical upper bound is established. Existing business cutoff, source eligibility, receipt identity and prepared-input equality are unchanged.

This is an upper bound, never a claim that approximate usage hit the limit. Over-counting must request exact fallback/defer rather than record an approximate overflow. Never reuse a data_version value across connections as an identity.

## Integration checkpoint after R33 (not implemented)

Preserve the fixed operation-local connection and existing legacy exact/epoch fallback for unsupported native cases. Stamp before the existing exact baseline scan and after it, avoiding a second baseline scan. Within actual BEGIN IMMEDIATE, validate the native/schema/layout/same-operation proof before controlled cleanup/DML, then seed conservative namespace usage plus entry used-pages for the existing own-growth check. The original exact namespace baseline stays immutable; do not repeatedly add full WAL bytes to an already inflated upper across archive transactions. Native generation/identity unknown must defer or use bounded exact, never adopt a new generation by refreshing only its stamp.

Warm initialization must not unconditionally repeat an exact scan under100ms writer ownership when the existing proof can establish the same unchanged layout's hard limit. Schema-changing cold initialization invalidates the prior proof and retains original exact checks. Any returned committed status still follows actual COMMIT. Ledger refactoring must preserve per-anchor commit/duplicate semantics, three pending horizons, authenticated fixture identity, handled-prefix cleanup and real queue reconciliation; add fixed phase categories without raw errors or recipient/payload exposure.

R31's archive_read phase is business data, not capacity. The25 saved refreshes had no archive write because all intake was deferred. Full producer p95 is867ms, and the counterfactual with capacity cost subtracted still554ms; neither a fast native microtest nor this counterfactual predicts post-fix performance. Required next evidence is the complete admitted source→snapshot→intake→archive→publish path, plus ledger, measured in the original deadlines and with full inputs/outputs compared. If sharing a connection across intake/archive, prove prior interrupt cancellation/restoration before reuse. Do not start an unchanged1800second run until this complete path passes its shorter discriminating check.

## Native ownership question to prove first

Do not reopen/read/close the main database or SHM file through ordinary file APIs while SQLite owns connections; the prior POSIX-lock incident makes this an explicit boundary. Metadata-only inspection is allowed. No pointer to a private unixFile layout is permitted.

SQLite's public FILE_POINTER/JOURNAL_POINTER APIs expose borrowed sqlite3_file objects; JOURNAL_POINTER names the actual rollback journal or WAL. The public VFS xRead/xFileSize methods could read the owned WAL header/length without opening an independent descriptor. HAS_MOVED can check a supported native main-file handle. References: [file controls](https://sqlite.org/c3ref/c_fcntl_begin_atomic_write.html), [file_control](https://sqlite.org/c3ref/file_control.html).

Important limitation found in the locked libsqlite3-sys0.30.1 amalgamation: Unix fileHasMoved checks pInode only. The WAL is opened noLock and may not have pInode; a zero HAS_MOVED on that handle is not by itself ownership proof. Do not blindly generalize main-file guarantees to WAL.

The first prototype proves borrowed-handle reads only. The narrower next proposal uses lifetime/control-flow reasoning: in locked SQLite3.46.0, the only sqlite3WalClose callers are PagerClose and PagerCloseWal (journal-mode switch). Neither occurs in the fixed single-operation sequence while its Connection lives. Normal multi-connection commit/checkpoint/reset/close counterexamples still need fixture verification. READ/WRITE txn_state, baseline double-sided header checks and writer-entry/native page agreement remain required. No capacity allowance has been implemented or approved.

This is capacity of the file the connection actually uses, not automatic proof of public pathname ownership. The supported boundary requires all DB access through correct SQLite VFS use, no external main/WAL/SHM replacement and no raw main/SHM open-close while SQLite owns connections. The prior POSIX-lock incident is a real API-lifetime bug, not merely a hypothetical manual-file attack; the isolated prototype must not reproduce it. Unsupported VFS, unavailable controls or ownership unknown must defer. Public references: [WAL lifecycle and locks](https://www.sqlite.org/walformat.html), [transaction state](https://www.sqlite.org/c3ref/txn_state.html).

Removing repeated scans or introducing a cache is not itself a performance result. All first scans, fallbacks and invalidations count in the original latency denominator. At a5second cadence, even one expensive scan per30seconds exceeds a5% tail; do not claim the500ms p95 target from the fast path alone.

## Implementation sequence and evidence

- [x] Standalone fixture-only crate using exact root-locked rusqlite0.32.1/libsqlite3-sys0.30.1;5 local tests and all-target clippy -Dwarnings pass. FILE_POINTER/JOURNAL_POINTER/xRead/xFileSize return copied observations only, with no owning Drop/close. Actual isolated Linux5 tests passed (56.22s compilation/0.03s tests), owner2572126 terminal, owned container removed, before/after production identity guards passed. Evidence `.runtime/btc-trader-context-20261023-r32-native-capacity-exec/`. The initial noexec infrastructure failure is preserved separately. No application rebuild for this feasibility question.
- [ ] Review native ownership design and failure matrix before integrating unsafe FFI into production.
- [x] Fixture feasibility only: R33 actual Linux16 tests passed without skips (58.53s compilation/0.15s tests), owner2576785 terminal, owned container removed, before/after production identity guards passed. Covers checksum/endian/page sizes, full-tail accounting/overflow, READ/WRITE pinning, unrelated commits (including during pinned read), namespace growth/freelist reuse, same-connection lifetime/other close, checkpoint/reset/new-generation rejection, schema change, ATTACH, own-gap DML, unsupported trigger and read-mark0 reset-before-first-stamp. Local Windows8 tests/clippy pass with ownership unsupported explicitly rejected. Evidence `.runtime/btc-trader-context-20261023-r33-single-operation/`. No production quota API, commit authorization, timing improvement or cross-task cache is proved.
- [ ] Deterministic large-namespace/one-valid-anchor regression through the actual ledger path. Preserve authentic acknowledgement, three pending horizons, duplicate semantics and committed-prefix handling. Split phase diagnostics without raw payloads/recipient IDs/errors.
- [ ] Integrate only the approved proof, preserving bounded operation/transaction lifetimes. Test native file replacement/checkpoint races in isolated fixtures; no production database experiment or historical resend.
- [ ] Run targeted then required backend checks, independent review, source/build identity, guarded server release and original runtime acceptance. Strategy evidence remains pending until natural data matures.

No production activation is authorized by this design document alone; existing user deployment authorization still requires a concrete reviewed change and actual verification.
