# Research admission write cost correction

This is a bounded continuation of the approved trader-context implementation and T9 runtime work. It does not authorize a policy or acceptance-threshold change.

R20's eight identical-input synthetic trials all measured actual clocks under CPU25%. Seven exhausted the100ms writer budget. The10ms period completed0/4 versus1/4 for100ms, so no production period change is justified. Repeated protocol decoding, facts serialization and per-candidate SQL calls remain inside the writer. Instrumentation adds overhead; these measurements do not prove production throughput or an exclusive bottleneck.

Implement in `scripts/behavior_trader_context.py` and a focused admission regression test:

1. Keep public `admit` behavior, protocol bounds, exact full-key precheck, Python1024-character truncation, UTC daily cap6, direction/cluster priority and all paper horizons.
2. In tick's existing pinned read phase, reuse its validated protocol and prepare the existing safe facts projection/JSON. Cache expected encoding errors and defer them until the old consumption branch; an expired/out-of-protocol/duplicate candidate must not begin failing because its unused facts are malformed.
3. Use a private prepared admission path only after the existing strict same-connection/schema/epoch writer validation. Determine status dynamically in one fixed INSERT…SELECT CASE…RETURNING statement. Earlier same-tick inserts remain visible. Drain and close RETURNING before RELEASE, paper creation or commit. Preserve SAVEPOINT cleanup.
4. Load measurement contract lazily on the first actual accepted insert, retaining its missing/corrupt rejection. Do not validate it merely because a candidate exists. Actual per-candidate admission clocks and commit expiry behavior remain unchanged, including ignored truncation conflicts.
5. Test old/public versus new/private complete table contents for cluster endpoints, daily/UTC boundaries, future rows, duplicates, truncation collisions and malformed unused inputs. Prove JSON/protocol work occurs before first writer DML; retain full interrupt/rollback/expiry/capacity suite. Test the real forced-rollback diagnostic connection.
6. Freeze reviewed candidate and tests. Compare old/candidate under fixed nonempty same-input fixtures, including total preparation cost. No batch reduction, dropped denominators, epoch relaxation, production budget/resource change, or unchanged-window retry. Release only after reviewed evidence; original sustained freshness and1800s acceptance remain required.

The alternative of a shorter CPU period has negative evidence. Raising deadlines or dropping candidates would alter the contract and is excluded. Production remains R16 until a separately verified activation.
