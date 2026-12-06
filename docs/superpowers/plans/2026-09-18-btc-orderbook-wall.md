# BTC Orderbook Wall Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or executing-plans task-by-task. Independent write sets may run in parallel; the controller integrates and reviews them. Do not commit automatically.

**Goal:** Deliver the approved BTC-only >1,000 BTC single-level public orderbook monitoring, a truthful live display, and a distinct personally mentioning Discord route on the current server.

**Architecture:** A dedicated sequenced Binance depth collector owns an exact-decimal orderbook and wall lifecycle detector. Durable event/checkpoint/outbox transactions precede sending; the existing secret-safe Discord transport and personal-mention helper are reused. A read-only API supplies the BTC page; existing detection families and execution boundaries remain unchanged.

**Tech Stack:** Existing Rust/Tokio/Axum/serde/rusqlite; existing React/Vite/Vitest. No new dependencies required.

## Final execution status — 2026-09-19 01:02 UTC+8

Tasks 1–5 delivered and verified on the current server. The checklists below are the original planning record; final evidence and narrowly scoped corrections are in `docs/audits/2026-09-18-btc-orderbook-wall.md`. Backend 330 + compatibility 84 tests, frontend 538 checks, final production builds, 60 seconds continuous live feed, 13 served-asset hashes, preserved safety/configuration, actual browser rendering, and one dedicated-channel personal-mention TEST all passed. Natural >1000 BTC events have not yet been observed and partial depth coverage remains explicit.

The user's later instruction to keep this simple superseded the worker-based execution choice below: all workers were stopped, and the controller completed only integration, bounded bug fixes, deployment and acceptance. No further scope expansion or automatic commit.

## Global Constraints

- Authoritative specification: `docs/superpowers/specs/2026-09-18-btc-orderbook-wall-alert-design.md`, approved by the user's implementation-and-sync request.
- BTCUSDT USD-M perpetual on Binance only. Single exact price level quantity >1000 BTC. Band <=2%, near <=1%. Exact arithmetic for gates, finite values for display.
- Unknown previous quantity is not zero. First-observed and threshold-crossed events differ. Snapshot/bootstrap/reconnect cache does not generate old alerts.
- Sequence gaps, stale >3000ms, invalid/crossed books fail closed. Limited snapshot coverage remains explicit.
- Growth >=500 BTC AND >=50%, at least 60000ms between growth messages. Reduction >=80% of observed lifecycle peak once; explicit zero means disappeared, never automatically filled/cancelled. Rearm <=800 BTC for 30000ms of verified continuity.
- Queue TTL 60000ms. Stable IDs and durable dedupe survive restart. No stale history replay. Formal alerts personally mention only the configured user.
- All collectors disabled by default; new family independent of existing toxic grades. Preserve all six existing family gates, channels, funding and TOF-isolation changes.
- No exchange account operations, secrets in output, public config mutation, commits, destructive cleanup, or full dirty-tree deployment.
- Backend current verified base: `sha256:969af9ac1361521655815def0d776fc3268372aafb931f19235df6b3c37ef697`. Reverify before deployment; do not overwrite later releases.

## File Map and Interfaces

- `src/btc_orderbook_wall/model.rs`, `engine.rs`: exact quantity/price, sequence-aware book, lifecycle, safe output types.
- `src/btc_orderbook_wall/store.rs`, `delivery.rs`: SQLite transactions/outbox, safe payload construction and receipt-aware delivery.
- `src/btc_orderbook_wall/mod.rs`, `collector.rs`: configuration, async runtime orchestration, bounded polling views and storage isolation.
- `src/api/btc_orderbook_wall_routes.rs`; additive wiring in `src/lib.rs`, `src/app.rs`, `src/api/mod.rs`, `src/api/server.rs`.
- React `src/api/btcOrderbookWall.js`, `src/components/BtcOrderbookWallPanel.jsx`, `src/styles/btc-orderbook-wall.css`; BTC-only insertion in `ContractWhaleMonitor.jsx`.
- New focused tests named `btc_orderbook_wall_*`, plus frontend panel/API tests. Current project uses Cargo.lock and frontend package-lock.json.

Shared interfaces are pinned in `.runtime/btc-wall-20260918/interfaces.md`; per-task brief files there define ownership and exact acceptance examples.

## Task 1: Deterministic Book and Detector

- [ ] Add focused synthetic tests: quantity `1000` is silent, `1000.001` crosses; 2% accepted and larger rejected; bid/ask separate; unknown previous quantity stays null; duplicate/gapped updates; snapshot/reset suppression; rearm and follow-up timing.
- [ ] Run the focused test binary before implementation and record expected missing-feature failure.
- [ ] Implement exact parsing and book/lifecycle interfaces from the brief. Serialize only compact lifecycle checkpoint, never a complete raw book in public output.
- [ ] Run targeted tests and rustfmt on owned files; record RED/GREEN evidence.
- [ ] Independent spec and quality review; fix blocking findings and rerun covering tests.

Core behavioral assertion:
```rust
let snapshot = serde_json::json!({"lastUpdateId":10,"bids":[["99999","1"]],"asks":[["100001","1"],["101000","1000"]]});
let mut engine = Engine::default();
engine.install_snapshot(&snapshot, 1_000).unwrap();
let update = serde_json::json!({"s":"BTCUSDT","U":10,"u":11,"pu":9,"E":1100,"b":[],"a":[["101000","1000.001"]]});
let events = engine.apply_update(&update, 1_100, true).unwrap();
assert_eq!(events.len(), 1);
assert_eq!(events[0].event_type, "threshold_crossed");
```

## Task 2: Durable Events and Discord

- [ ] Write SQLite tests covering idempotent insert, atomic checkpoint/event, restart, pending TTL, receipt success, failure codes and SQL parameterization.
- [ ] Add payload tests asserting allowed personal mentions and no broad mentions using existing shared helper; never use real webhook in unit tests.
- [ ] Observe RED; implement the interfaces in the task brief using existing dependencies only.
- [ ] Run `cargo test -j 1 --test btc_orderbook_wall_store_tests` and delivery tests in an initialized MSVC shell; output must distinguish tests from real sends.
- [ ] Review, fix findings, and retain full focused-test evidence.

Store behavioral assertion:
```rust
let store = WallStore::open(std::path::Path::new(":memory:")).unwrap();
let event = serde_json::json!({"eventId":"unit-1","wallId":"wall-1","observedAtMs":1000,"eventType":"threshold_crossed","side":"ask","price":101000.0,"quantityBtc":1001.0});
store.commit("{}", &[event.clone()], true, 1000).unwrap();
store.commit("{}", &[event], true, 1000).unwrap();
assert_eq!(store.pending(1001, 10).unwrap().len(), 1);
assert_eq!(store.recent(10).unwrap().len(), 1);
```

## Task 3: Live Runtime and Read-Only API (Controller)

- [ ] Add config/disabled-state/API validation tests, including GET-only routes and invalid symbol/limit rejection.
- [ ] Implement dedicated collector using official snapshot and sequenced public diff-depth stream. Buffer during snapshot, validate continuity, suppress bootstrap, timeout/reconnect without old-wall false alerts.
- [ ] Run all sync SQLite work via `spawn_blocking`; bounded queues, books, response lists and periodic retention. Persist detector checkpoint before accepting its dedupe transition; reset on persistence failure.
- [ ] Bind independent service in AppState and start/stop with API process; defaults disabled and dry-run, no module startup from ordinary API reads.
- [ ] Compose passes only new module env flags and dedicated webhook. Existing secret values unchanged.
- [ ] Poll response revalidates freshness. API DTO matches interface document and contains no recipient or webhook.
- [ ] Run new core/store/API tests plus existing API-security, funding, TOF, contract-event and Discord regressions.

## Task 4: BTC-Only Frontend Panel

- [ ] Write rendering tests for live/partial/stale/disabled/error, empty data not equivalent to full coverage, unknown previous quantity, no controls that change runtime, visibility pause/abort and reduced motion.
- [ ] Write API tests for same-origin GET, limit bounds, timeout and cancellation; observe RED.
- [ ] Implement panel and API with the existing silver-console visual tokens. Stable price-distance axis and true quantity sizing only, no candles or invented motion.
- [ ] Integrate only on BTC monitor and into authoritative frontend staging source without overwriting the funding UI.
- [ ] Run focused tests, full staged frontend tests and production build; independently review spec compliance/quality.

## Task 5: Server Sync and Acceptance

- [ ] Read-only pinned-SSH preflight records current image IDs, source/config fingerprints and health; preserve new releases and environmental secrets.
- [ ] Create one dedicated Discord channel/webhook using the user's logged-in browser, without OS mouse; store credential only in ignored/protected runtime configuration and verify destination guild/channel.
- [ ] Stage allowlisted new/changed files over the active complete backend and frontend source contexts. Build/test isolated artifacts without changing running services.
- [ ] Independent whole-change review and secret-scan before activating.
- [ ] Activate only after original base/config fingerprints still match. Retain previous images and backup new-module config; stop on drift, no automatic broad rollback.
- [ ] Verify health/readiness, continuous BTC book counters, truthful coverage, page build hashes/UI, all original family route settings and funding/TOF regression APIs.
- [ ] One or two clearly labelled TEST notifications exercise new payload/mention/receipt/readback; never synthesize a market event in production history or lower threshold.
- [ ] Write `docs/audits/2026-09-18-btc-orderbook-wall.md` and ignored release handoff. Mark goal complete only after required live delivery and UI evidence; distinguish natural-trigger verification if no real >1000 BTC wall occurs.

## Execution Choice

The user explicitly asked for end-to-end implementation and sync. Execute now with disjoint bounded workers and controller-led integration, without another planning approval pause. Keep all source changes uncommitted.
