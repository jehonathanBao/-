# BTCUSDT day-trader desk implementation plan

Goal: Deliver the reviewed BTCUSDT read-only observation desk, in order: trustworthy display, large aggregate trade isolation, then compatible position scenarios.

Architecture: Add a bounded in-memory observer of the EXISTING execution bus. It reads Binance BTCUSDT aggregate total quantity `q` for every size bucket, independently of the existing `nq` passive-execution evidence. GET snapshots never start collectors, read SQLite, enqueue notifications, or change grades. The UI consumes this snapshot, the authoritative inbox gate, and existing trader context separately.

Constraints: No new feed/network subscriptions, execution, deployment, notification qualification changes, source backfill, threshold widening, commits, or probability claims. Preserve the dirty working tree. Existing continuous price validation and invalidation rules remain authoritative.

## Task 1: Canonical display and candidate scope
- [x] Add regression: an old candidate remains selectable after 80 newer mixed events.
- [x] Count/filter the loaded event universe before limiting displayed rows; exclude system rows from the default trading view and retain a system filter.
- [x] Split active and terminal context cases, preserving explicit invalidation and freshness in the summary.
- [x] Verify `npm test -- src/tests/MonitorFlowDashboard.test.jsx src/tests/TraderContextPanel.test.jsx`.

## Task 2: Bounded BTC desk observer and read-only route
Files: `src/market_data/btc_desk.rs`, `src/api/btc_desk_routes.rs`, `src/app.rs`, their module declarations, `src/api/server.rs`.
- [x] Write tests for `DeskState::ingest(event, received_now)` and `DeskState::snapshot(now, enabled)` before implementing them.
- [x] Use source-qualified BTCUSDT events, positive finite prices/quantities, native and receive clocks, epoch and aggregate-id continuity. Reject future/late data, duplicates and stale books. Expose gaps and warmup rather than fabricate zeroes.
- [x] Retain at most 3602 second buckets and 64 large prints. Aggregate complete UTC seconds for rolling 60s/300s/3600s windows; every window exposes its actual start/end, observation coverage and state.
- [x] Fixed display-only notional bands: small <25,000 USD; medium <150,000 USD; large >=150,000 USD. Version `usd_notional_25k_150k_v1`; quantities are aggregate total `q` including RPI, not account orders.
- [x] Add last public-book midpoint with source/receive times, independent from archived context prices. Keep last-good quotes visible as stale without allowing them to validate behavior.
- [x] Start/stop observer with the existing runtime; stop/reconnect clears coverage authority. GET remains cache-only and rejects unsupported query parameters/symbols.
- [x] Run focused Rust observer and route tests sequentially.

## Task 3: Main desk UI and authoritative toxic state
Files: `toxic-order-monitor/src/{api/btcDesk.js,hooks/useTraderContext.js,components/BtcTradingDesk.jsx,components/TraderContextPanel.jsx,components/ContractWhaleMonitor.jsx,styles/btc-trading-desk.css}`.
- [x] Test malformed response, independent request failure, hanging/replayed snapshots and local expiry before implementation.
- [x] Top strip: source-qualified quote and age, 60s/5m/60m rolling delta, one observation sentence, toxic score plus backend effective gate and delivery state.
- [x] Use `/api/toxicity/signal-inbox/recent?symbol=BTCUSDT`; never parse WARN text or infer sending from score alone.
- [x] Reuse one trader-context poll for summary, scenarios and folded evidence. Fresh quote cannot renew old context direction. Terminal cases are folded and current invalidation remains visible.
- [x] Run focused API/component tests.

## Task 4: Large aggregate prints and CVD
- [x] Test same-source all/large divergence, empty-but-complete versus warmup/gap, correct aggregate quantity basis, bounded tape and disconnect/restart.
- [x] Display small/medium/large signed BTC, recent aggregate prints and same-origin all/large CVD. Label retention/reset start and threshold version. No retail/whale identity labels or anomaly probabilities.
- [x] Do not generate new Discord alerts from display thresholds.

## Task 5: Position scenarios and existing invalidation
- [x] Test OI missing, mismatched window, stale, conflicting and valid aligned sources.
- [x] Display observed price response, aggressive flow and per-source OI change; derive only compatible accumulation/reduction scenarios. Never normalize into four probabilities or force a conclusion.
- [x] Surface existing frozen invalidation boundary/conditions, opposite evidence and funding context without recalculating grades or expiry.

## Task 6: Verification and delivery
- [x] Run affected Rust tests and frontend suites, then frontend build. Diagnose any failures before proceeding.
- [x] Independently review final diff, boundary checks, tests and any remaining gaps.
- [x] Verify local browser with synthetic fixtures using Jev where supported; inspect desktop/mobile layouts and stale/empty/error states. No production runtime startup.
- [x] Record exact commands, results, limitations and source pipeline semantics in a delivery note. No automatic commit or deployment.
