# Hunter continuity and persistence reliability

The user approved implementation of the preceding capability assessment. This is a focused correction of discovery retention, four-hour process continuity and shared-writer contention, followed by an evidence-based effectiveness audit. No additional approval or Git commit is required or authorized.

## Design

1. Keep the legacy passive engine's 300-second retention. Give only the independent discovery engine enough bounded interval history for a 300-second closed window plus its delayed scan/retry budget. Preserve the 250ms matching gap, real source clocks, quantity reconciliation and quality thresholds. Test queries after 30 and 90 seconds of further source progress; historical windows must not gain future evidence.
2. Replace the 240-row shadow-source cutoff with a time-bounded, size-bounded loader that covers the declared four-hour process horizon at the production producer rate. Reject oversized/invalid data and expose overflow rather than silently treating a truncated input as absence. Preserve immutable first observations and process causality. Test a sustained process whose first window is older than the latest 240 carriers.
3. Move historical source/price reads and process computation outside the serialized SQLite writer. Keep source insertion, actual observation times, immutable anchors, case changes and price acknowledgements causal. Batch outcome updates in a transaction. Retain the existing single blocking-worker guard after a caller timeout and preserve buffered prices until durable commit. Measure lock wait separately from work, retaining cumulative timeout evidence.
4. Keep current formal BTC/ETH grading and Discord gates unchanged. New evidence remains observational; no trading, new routes or historical notification replay. Separate either-side $500 space from direction-consistent $500 space in effectiveness evidence. Reuse the existing equal-alert-budget comparison and case review tools; report missing, unconfirmed and unmatched denominators without declaring predictive success.

## Alternatives

Lowering evidence thresholds would conceal data gaps and is rejected. Unbounded history or a larger timeout alone would increase memory or hide contention and is rejected. The selected approach corrects bounded data availability and writer ownership while retaining the strategy rules.

## Verification

Write failing regression tests before production edits. Verify legacy passive isolation, delayed closed windows, dense multi-side continuity, read-only loading, price durability during contention, timeout completion and immutable anchors. Run related Rust suites sequentially and scoped formatting. Any server release must use a fresh authoritative public-source snapshot and only the reviewed task delta; preserve current frontend, protected configuration, other services and rollback state. Engineering checks and natural runtime progress are distinct from prospective 15-minute directional efficacy.
