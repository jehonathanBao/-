## R40 terminal update — 2026-10-24

The original 1800-second, five-client window has completed. Exact owner/runner handles and runner group are absent. Result: **REJECTED, 9/11 original gates passed**, not a performance acceptance. No unchanged retry or deadline relaxation is authorized by this result.

Context HTTP p95/p99=241.56/545.37ms, 1770 fresh and30 stale of1800; existing behavior1800/1800 fresh, p95/p99=170.28/486.18ms; TOF1800/1800 fresh, p95/p99=146.75/354.28ms. All three HTTP error counts are0. Producer observed p95=1038ms against500ms; maximum1775ms. The1800 client observations are not independent producer cycles. Distinct phase evidence contains359 cutoffs:307 published,52 over_budget.

Distinct phase p95: capacity_preflight591ms (nested inside intake608ms), source325ms, archive_read150ms, snapshot139ms, cohort63ms, queue18ms. Do not sum per-phase percentiles or nested capacity and intake. The complete window supports investigating the remaining exact capacity preflight and source acquisition before adding complexity to the small synthetic serialization loop; it does not prove a replacement is correct or faster.

Independent source checks360/360 recorded,359 valid/1 unknown-error, p99 age upper bound1855ms under the original unknown-as-infinity policy. This passes the specified p99 gate, not an all-valid claim. Sampler deltas718 captured/718 persisted, no added overflow/write errors/timeouts/missing slots. Expired history was never marked fresh. Strategy remains unvalidated and promotionAllowed=false.

Evidence: `.runtime/btc-trader-context-20261024-r40-acceptance/terminal-collection.json`, immutable seven-file `terminal-evidence/`, and derived `terminal-phase-summary.json`. Performance SHA256=7ce7556f8dfb9e98cf639b8b45c3c6401aa8638f432a076780f7cca8d59bc752; distinct phases SHA256=713971003075ae0e60dafcf314ff6b9c1f7064ea66910931dadb88f6a514dd7c.

Build cache/resource repair is independently established: same-source optimized release285.492s, exit0/noOOM, peak6.73GiB; the earlier4GiB limit actually OOMed. Imported deployment does not recompile. This is separate from the failed runtime gates above.

The optional interim report collector has NOT run: independent review identified a cancellation/orphan lifecycle issue in its proposed wrapper. Preserve its prepared inputs and close that issue before execution. Native200% browser acceptance and final report reconciliation remain open.

# R40 deployed runtime window

Status: original acceptance running, not accepted. No strategy or notification promotion.

## Deployed identity

R40 activation exited0/healthy. Independent post-activation checks passed exact source/private/runtime/network/other-service guards and the actual `/proc/2731431/exe` hash. Backend container f200386e028181753a6908650cce5ecb5f56bd5185ab59e2ac1a19bf72c54773, image sha256:0fb041690d9b26bea3e998e3afe3d23f1e28ec8d9548fe885af68f5dd56c406f, PID2731431, binary7a109295e57a177cac132d50211842ce697453935f7cf1cb5aeabbb69625ba43. Source revision7b855d432f7da840133f53f4697bbc654f214ef39b4e136b20d237a63499a036. Frontend PID2363244 and researchPID2551029/restarts0 remain unchanged. R39 predecessor container/image remain retained; DB was not reverted.

## Original protocol and ownership

Protocol SHA3fc26aa7f0734d843c6d09861a43dca2d5f710b6880977b53083930e2b779656, launcher SHA ed667865099e64501b2d56b54dd977ee2717e10998ef471bde2395cad3e671d4. Only R40 identity/output paths and verified control bindings changed from the reviewed R39 protocol. Original eleven gates,1800s,5 clients/5s,360 independent-source denominator, shared release lock,2100s owner bound and exact-process-group cleanup remain unchanged.

Pre-dispatch review caught an actual raw readiness-file hash mismatch. A regression invoking real warmup byte validation reproduced it before any network request; the minimal pin update and protocol/launcher rebinding closed it. Local21 control tests:18 passed,3 Linux-only skipped. A separate actual Linux run of7 ownership/warmup tests passed without skips and removed its owned container. No formal window was launched with the bad pin.

Dispatched ownerPID2734318/startTicks37909813/session2734318, runnerPID2734319/startTicks37909837. At1792791502680 independent `/proc` inspection verified both live with exact identities. Warmup passed exit0 after25.85s with the original three consecutive fresh rule. Evidence `.runtime/btc-trader-context-20261024-r40-acceptance/dispatch.json` and `dispatch-live-verification.json`.

## Early adverse evidence, not terminal acceptance

The first saved partial had elapsed5.2s,10 repeated client producer observations, p95/max1066ms. These are not10 independent producer cycles and cannot prove a completed latency distribution. They are adverse evidence against declaring500ms achieved. Keep the original window intact, preserve slow/error denominators, and inspect terminal whole-cycle phases before choosing another repair. Do not restart or redeploy on an observation timeout. Native200% UI, final report/receipt reconciliation and the full T0–T9 completion audit remain open; natural28day strategy evidence stays pending/unvalidated.

## Continued observation at1792792285297

The same exact owner and runner were independently live. At elapsed790.23s, each route had795 requests: context770 fresh/25 stale, p95=307.93ms/p99=920.03ms; behavior795 fresh, p95=213.58/p99=788.78; TOF795 fresh. All had0 HTTP errors. Sampling316 captured/316 persisted, zero added overflow/write error/write timeout/missing slot. Producer repeated-client p95=1066ms/max1775ms, overBudget+30/writeSkipped+10/ledgerFailures+0. This partial already retains nonfresh context observations; do not erase them or restart the window.

One published distinct cycle at cutoff1792792280020 recorded source98ms, queue0, blocking work619ms; within work: cohort54, price_copy2, intake290 (capacity284 subset), archive_read96, inputs63, baseline13, snapshot92, archive_write4. Capacity must not be added a second time. This is one cycle, not the full-window stage distribution and not a same-input speedup comparison to R39. A separate local synthetic serialization/key experiment did not reproduce the much slower observed cohort outlier; no micro-optimization was shipped on it. See `2026-10-24-r41-cohort-diagnosis.md`. No extra production DB/HTTP requests were introduced by these file/resource observations.
