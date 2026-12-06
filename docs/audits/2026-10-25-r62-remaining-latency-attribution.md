# R62 remaining latency attribution (in progress)

## Constraints and facts

1. Producer latency is elapsed source, queue and execution time; a fast cached HTTP response does not establish producer latency.
2. The same cutoff and public observations must produce the same monitoring output; dropping price history or weakening evidence is not a performance fix.
3. The existing 500 ms / eleven-gate protocol remains the acceptance authority; a shorter diagnostic sample cannot replace it.

R61 source `5257b240f17731f3ab621b42404129f3d6635d49c6c191d8d23b9e950fb41b8b` is deployed and healthy. Original R58 rejection remains retained. R61's bounded diagnostic completed 60/60 fresh cached samples, 59 observed completed/published runs, zero failure/over-budget counter deltas, but estimated source+queue+execution P95 689 ms. This is **not formal acceptance**.

## Negative attribution evidence

The coherent public source extraction read 11 history events, 207 shadow events and 2878 price points in approximately 42 ms using Python SQLite 3.45.1. It is a different observation time and SQLite build from the live producer, so it does not prove that all production reads are equally fast.

An isolated optimized native harness links the verified R61 libraries after checking all 825 source files. Six passes on these same captured inputs yield 25 processes; grouping costs 7.1–10.8 ms, steady history parsing 0.58–0.78 ms, shadow parsing 4.1–5.8 ms, context clone 1.2–2.0 ms. The empty-price diagnostic counterfactual is not a valid monitoring output. Evidence: `.runtime/btc-trader-context-20261025-r62-cohort/probe-{authority.json,result.log}`. First harness launch failed before compilation because RUSTUP_HOME was missing; rerun used the existing SDK without installing or altering a toolchain.

A full two-day 69121-point synthetic structure sample allocates 3405 times and takes 2.9 ms locally. The proposed bounded-allocation regression is red, but this does **not** establish that allocation is the material production bottleneck. No production structure change has been made on this evidence.

A 15-second OS-only sample shows no CPU quota throttling, no memory pressure, no OOM/max events and just 24 KiB of physical reads during that sample. Thus neither increasing the container memory limit nor blaming disk alone is justified by this interval. CPU scheduling pressure exists but the sample does not attribute individual job stalls. No HTTP or SQL requests were added for this sample.

## Next task card

Finish the one-shot bounded archive extraction and measure price/baseline parsing plus snapshot construction on the verified native code. Distinguish per-case CPU from database calls and cold/concurrent effects. Apply a small reversible fix only after its cost is reproduced, preserve exact outputs and clocks, and validate the next release under the unchanged acceptance criteria. Do not rerun an uncertain capture: inspect saved intent/results first.

No monitoring policy, grade, notification or execution boundary is changed by R62 diagnostics. No test Discord, recurring task, database cleanup or Docker Desktop action was performed. Broader T0–T9 delivery and 28-day evidence remain unfinished / pending / unvalidated.

## Completed archive capture and candidate checks

The remote extraction completed once despite the initial SSH stdout timeout. Saved proof and all eight compressed chunks were collected without repeating either query. Compressed SHA256 `933496df0c48dfe3b3caf67cf0a30ababcad115c8c0d5568a691c08f45141aec`; raw SHA256 `3cb55c2cbbb896bc25cbc24e98e75f3569ce06309073d62b7861995c750a4336`. This contains 68746 price observations and 4263 baselines. The one-shot production read timings were 185.21 ms and 11.70 ms, respectively. These Python timings are not attribution of every Rust producer phase.

The native exact-query ABBA experiment returned identical ordered strings, clocks, price bits and conflict values. A covering index reduced VM steps 893715→824968 and native repo decoding roughly15–18→12–14 ms, at 4005888 additional index bytes. It is **not selected for deployment** from these results; automatic covering access does not establish that it solves the production tail.

One local candidate changes private ordered sampling to count adjacent slot transitions. Canonicalization, frozen knowledge, clock/gap/coverage and conflict gates remain unchanged. Existing public structure regressions plus the independent tree oracle passed10/10 in an optimized external native harness. The synthetic allocation regression was red at3405 allocations, green at73; observed local time2.91→1.25 ms. Actual68746-row archive structure output equals the frozen R61 output exactly. Real archive twenty-case timings overlap(before15.7–19.9 ms; after15.9–18.1 ms), so a material current-production latency benefit is **not proven**. Independent read-only review found no P1/P2 semantic blocker, but did not endorse500 ms readiness.

Harness failures retained as diagnostic limitations: initial external compiler environment lacked RUSTUP_HOME; generated include paths first used Windows default encoding; the first shifted-clock structure fixture was invalid, then a complete24h-zone assertion was incompatible with the actual gapped archive. Those runs are excluded from timing conclusions; the final harness explicitly validates inputs, executes the public entry and compares full output against the frozen library.

R62 has **not been deployed**, and its full Cargo regression/release qualification is pending. The small local optimization must not be presented as resolving the remaining producer tail. R61 remains the deployed healthy release. No original acceptance window was restarted merely to reproduce a known miss.
