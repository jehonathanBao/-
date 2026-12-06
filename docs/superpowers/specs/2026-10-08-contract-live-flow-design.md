# Real contract flow visualization

The user approved the preceding design and requested implementation plus server deployment. The existing three-dimensional visual language remains. The change connects that view to actual received market trades and repairs uneven frame pacing.

## Data and rendering

- A read-only `/ws/contract-flow?symbol=BTC|ETH` subscribes to the existing normalized market-data bus. It does not start collectors or alter monitoring, trading, alert, grade or Discord policies.
- Aggregate actual accepted trades in bounded 100 ms batches. Reject other symbols, invalid quantities, stale/future timestamps and replayed IDs. Include subscriber-loss quality, source time and a canonical 60-second snapshot refreshed at most once per second.
- Heartbeats have zero trade quantities/counts and retain actual source time. They never represent new trades. Transport is bounded and slow clients are disconnected.
- The client validates schema, symbol, sequence, timestamps and quality at receipt, reconnects with bounded backoff and closes in background, on pause or unmount. It merges batches at most five times per second for React updates while conserving observed buy/sell quantities and counts.
- Each new actual trade batch advances only its contributing side. Window expiration or a smaller aggregate total does not become a sell or buy impulse. No old impulse replay after pause/reconnect. Animation consumes finite displacement; no new data means no perpetual animation.
- Retain actual last readings on disconnect with a clear stream status. The 60-second window and event/TOF/funding evidence remain independent. Demo continues to be clearly synthetic and cannot enter production.

## Acceptance and release

Verify validation/dedupe/symbol separation, quiet heartbeats, stale/lagged/disconnected suppression, pause/background cleanup, reconnect, batching conservation and frame intervals with deterministic tests. Verify the actual server WS receives fresh increasing sequences, nonzero batches and consistent units; verify the actual rendered page and diagnostic frame intervals while live data arrives. Keep actual GPU performance separate from algorithmic tests.

Deploy a frozen targeted patch against current server source, preserving its private environment/config/database, resource limits and unrelated services. Retain old images/containers and a guarded rollback. Do not commit the dirty worktree or send synthetic Discord messages. Claim deployment only after source/runtime/assets and live behavior are verified.
