# Backend Spec Index

Use this index before editing Rust monitor logic, APIs, persistence, or live diagnostics.

- [`/Cargo.toml`](/Cargo.toml): workspace dependencies and crate shape.
- [`/src`](/src): primary Rust implementation tree.
- [`/docs/security/contract-whale-readonly-boundary.md`](/docs/security/contract-whale-readonly-boundary.md): read-only and disabled-state expectations for contract whale flows.
- [`/docs/project-runtime-acceptance-matrix.md`](/docs/project-runtime-acceptance-matrix.md): runtime checks, data integrity expectations, and diagnostic patterns.
- [`/docs/live-data-deployment-checklist.md`](/docs/live-data-deployment-checklist.md): health and rollout verification for live data services.

Backend rules for this repo:

1. Preserve read-only monitoring semantics unless the user explicitly widens scope.
2. Prefer diagnostics and explicit reasons over silent filtering.
3. Verify real runtime paths when the task touches server behavior or persistence.
4. Discord personal mentions belong only in the gated outbound payload. Use
   `alerts::discord_mentions`, retain all existing alert gates/routes, deny broad
   mentions, and keep recipient IDs out of previews, public APIs, and logs.
5. The explicitly enabled CWM event-tape subscription follows the default BTC/ETH
   list projection (grouping, unique turnover and quality), retaining the current
   grade and independent behavior gates; C stays display-only.
   Use the durable raw-source alias ledger to send a displayed event once, never
   enqueue from a read endpoint, and exclude pre-boot history. Keep rating status
   truthful and retain the legacy major-grade policy when the subscription is off.
6. TOF Discord pressure direction must be recomputed from server-verified,
   individually available, observed and fresh trade/depth metrics at render time.
   Reuse the existing TOF direction resolver; expose conflicts and missing evidence
   instead of deriving a side from unsigned VPIN/risk scores or client declarations.
   Direction display never alters risk gates, dedupe or notification routing.
7. BTC desk total-q observations use the dedicated typed desk channel on the
   existing Binance sockets. Preserve independent BTC/ETH and trade/quote fault
   domains; aggregate venue health and nq-only execution rejection must not
   revoke valid desk q coverage. Keep real sequence loss/receiver lag fail-closed,
   native clocks unchanged, and diagnostic reason counters bounded. This does
   not change the existing passive execution qualification or alert gates.
   Native T may lead receipt within the existing 1000ms source bound. Defer
   publication in bounded per-channel queues until local time reaches native T;
   preserve E/T/receipt, drain without requiring new traffic, and invalidate the
   affected domain on queue overflow. Capture snapshot time under the state lock.
8. Source-stage diagnostics use bounded monotonic intervals and retain the same
   cutoff/absolute deadline as the producer handoff. The source total already
   includes its blocking-pool queue; never add that queue twice or sum unrelated
   phase percentiles. Preserve failed/expired source attempts and distinguish
   unexecuted stages from zero-duration stages. These diagnostics do not change
   grading, notification eligibility, or runtime acceptance gates.
9. Contract BTC/ETH main grades follow the source-owned rough volume/timeframe
   contract in [`/docs/specs/contract-volume-timeframe-rating-v1.md`](/docs/specs/contract-volume-timeframe-rating-v1.md).
   Keep old behavior diagnostics and independent notification gates. Freeze the
   first source decision; validate the complete same-source proof before grade
   filtering/pagination and delivery. Receipt updates cannot alter its historical
   association. S is always a rough 4h candidate; UNRATED never borrows an old grade.
