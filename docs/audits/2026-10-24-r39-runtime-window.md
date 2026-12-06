# R39 original full runtime acceptance: rejected

This is the single complete original1800-second/five-client window, not combined short observations. Frozen protocol SHA `f94ad6cc8b52399fe241da28fbccba13b3379bb9d44c5690b685d8ab58c9421e`; target backend `d4987ed586ec5cd560362fb166ca4efcfa06c496fddd0a7aaa982f62eb4a9676`, PID2673415. Source, frontend, research worker and original research protocol guards passed before and after. No deployment, source patch or added phase query occurred during the window.

## Authoritative result

The executor completed normally, all owned runner process-group members were independently absent, final input hashes matched, and the runtime observer/target identity proof passed. Operational execution passed; application acceptance did not. The original evaluator passed8 of11 gates and rejected current-context freshness, existing-behavior freshness and context producerp95<=500ms. No threshold was changed.

| Measure | Actual full window |
|---|---|
| Duration / scheduling | 1800 seconds,5 clients every5 seconds,0 skipped cycles |
| Requests | 1800 each for context,behavior,TOF |
| Context cached HTTP | p95=209.05ms,p99=397.45ms,0 HTTP errors;1715 fresh/85 stale |
| Existing behavior HTTP | p95=116.56ms,p99=253.65ms,0 HTTP errors;1790 fresh/10 stale |
| TOF | p95=88.29ms,p99=218.8ms;1795 fresh/5 storage_unavailable;max2069.01ms |
| Context generation | p95=1101ms,max12576ms;overBudget+75,writeSkipped+72,ledgerFailures+0 |
| Existing producer | workp95=387ms;overBudget+5,historyFailures+10 |
| Independent public price | all360 checks valid,0 missing/error/>10s;p99 age2039ms |
| Sampling | captured718/persisted718;0 added overflow,write error,write timeout or missing slot;reconciled |
| Historical summary | fresh1300/unavailable230/stale270;0 expired history marked fresh |

Fast cached responses and fresh incoming prices therefore do not establish timely context generation. History/TOF degradation remains separately visible; this result cannot be described as full-site stability.

## Causal stage evidence

The probe retained356 distinct producer cycles using already fetched diagnostics, with no extra requests:281 published/75 over_budget. Capacity preparation is nested inside intake and must not be added to it. Distinct-cycle phasep95 values are source283ms,cohort62ms,price_copy15ms,intake563ms(capacity554ms subset),archive_read132ms,inputs59ms,baseline26ms,snapshot124ms,archive_write325ms. Do not sum these quantiles or equate them to the repeated five-client producerp95.

The largest full cycle was12576ms: capacity_preflight12419ms inside intake12433ms, with storage_interrupted and no archive work. Thus cancellation was cooperative enough to overshoot the1s budget in this case; it is not evidence of a1s hard wall-time bound. It also does not attribute this delay to the separate late-interrupt prerequisite reproduced for future connection reuse.

Offline per-cycle arithmetic that unrealistically removes BOTH entire intake and entire archive_write still leaves p95=572ms,35/356 cycles above500ms. This optimistic floor is not a runnable implementation or speedup claim. It proves that eliminating only the second capacity scan cannot by itself establish the original500ms requirement on these observations. The operation-owned proof remains a justified removal of real duplicate work, but source acquisition, business reads and snapshot calculation also require whole-causal-path optimization and fresh same-input evidence. Do not move required work outside the measured producer or discard slow/error cycles.

## Evidence and next action

`.runtime/btc-trader-context-20261024-r39-acceptance/terminal-collection.json` holds independently verified stopped handles, immutable artifact hashes and all eleven original gates. `terminal-evidence/` contains raw full performance, phase observations, runtime identity, owner/runner terminal records, warmup and protocol. `terminal-phase-analysis.json` and `optimistic-capacity-removal-floor.json` derive the preceding stage findings offline.

R40 local prerequisites have actual RED/GREEN evidence for cancellation and archive/legacy overflow capacity. The subsequent reviewed operation-owned implementation now passes the actual producer regression with1 exact scan and a real case archive; complete Windows parent tests pass571/571. Linux native tests and performance acceptance remain pending; see the R40 operation-capacity plan for current evidence. Independent COMMITs, bounded writer acquisitions, original cutoff/deadlines and truthful metrics remain required. Remaining whole-cycle costs still need investigation. No unchanged full-window retry is warranted. Final report/actual receipt reconciliation,native200% UI and T0–T9 engineering acceptance remain open. Natural28day strategy evidence remains pending/unvalidated; no grade or notification promotion.
