# Calibration due lookup within one job

T1/T9 performance investigation has now observed the actual synchronous legacy calibration closure running for2708ms, and history for921ms, without extra API/SQL reads. Surrounding thread CPU is not exact function CPU and this does not prove the cause of earlier deadline failures.

One narrow candidate is the existing calibration due predicate's repeated full history scans. Replace those scans with a lazy per-symbol, per-job index only when both original frozen forecasts exist. Keep the original input cohort, candidate event time, exact event ID/version, horizon order, saturating time arithmetic, complete-any-duplicate semantics and all writes unchanged. Current history is not extended inside this job; do not introduce an update.

Index value for exact event/horizon/version: any complete and maximum evaluated-at. The original eligibility predicate is monotone in evaluated-at. No cross-job cache, new SQL/schema, changed cutoffs, scheduling/resources/notifications or relaxed deadline.

1. Preserve current app and old due predicate. A real failing cost-bound test uses that predicate through the same planned lookup API and counts visited historical rows. No compile failure counts as RED.
2. Test exact original/new eligibility over versions, duplicate/conflicting state, missing keys, future and negative evaluations, candidate-vs-row times, maturity/cooldown/retry boundaries and i64 extremes.
3. Implement the index and wire it lazily to the original fully-frozen branch. Keep cfg(test)-only legacy mode for complete pipeline A/B.
4. Exercise two calibration rounds at the same clocks, compare every column of all four output tables plus original source receipts/outbox, using real nonempty frozen forecasts and both due/skip branches. Measure same-input cost including index build; if insignificant, do not start a release.
5. Review exact source before broader regression/release. R33 source-cohort full-context/DB/byte-limit equivalence and all original T9 gates remain required. No claim of production performance or strategy advantage from local measurements.

Files: src/app.rs; new src/calibration_due.rs and tests in that module; tests may reuse the existing actual calibration fixture. Before editing, original app is archived under .runtime/btc-trader-context-20261020/r33-before-due-index-app.rs, with parent hash in r33-due-index-parent.json.
