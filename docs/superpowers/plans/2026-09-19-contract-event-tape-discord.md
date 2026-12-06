# Contract event tape Discord delivery

Goal: deliver future BTC/ETH events shown in the default contract event tape,
including C/B/A/S and sustained observations, to the existing contract channel.
The user explicitly selected future events only; historical replay is excluded.

Architecture: an explicit event-tape policy uses the existing signal producer,
durable outbox and receipt-validated transport. Grades remain descriptive and do
not authorize or suppress this subscription. Keep the previous major-grade policy
available when the new policy is disabled. Preserve all unrelated dirty changes.

- [x] Test visible low-grade and sustained observations, adjacent distinct events,
  duplicate IDs, hidden/invalid events, disabled/dry-run and boot cutoff.
- [x] Add the subscription setting and shared visibility check. Route producer,
  outbox and direct delivery through the same policy; preserve persisted decisions
  in read-only projections. Label provisional/unrated messages accurately.
- [x] Run focused Rust regression suites, compile the actual server baseline with
  only this patch, and inspect the final diff. Do not commit.
- [x] Activate against pinned current runtime with rollback retained, preserving
  configuration and other services. Verify health, future-only queueing and an
  actual Discord save receipt/readback; distinguish test from market evidence.

Local regression: 430 tests passed across the library and six contract-event,
notification, persistence, monitor and read-only integration suites. Independent
review covered visibility parity and changing representatives of a single row;
durable source-alias deduplication has regressions for both cases.

Server regression: 428 passed against its existing source baseline. Release
compiled and activated at 2026-09-19 12:26:44 UTC+8. A natural ETH C event was
saved by Discord and read back; the matching API row is marked sent, with no
historical events enqueued after activation. No simulated message was needed.
