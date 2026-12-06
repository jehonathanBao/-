# Aggregated Funding Implementation Plan

> **For agentic workers:** Use subagent-driven-development for the independent frontend task; the controller implements backend and deployment, with independent review before release.

**Goal:** Add and deploy a time-aligned Binance/OKX/Bybit OI-weighted funding subplot for BTCUSDT/ETHUSDT.

**Architecture:** A separate public-market collector and SQLite store preserve exact observation times, settlement intervals, and historical OI weights. An independent GET endpoint supplies the existing ECharts chart; funding failures never block price/Delta. Deployment patches only feature files onto the active server source and retains rollback images.

**Tech Stack:** Rust/Tokio/reqwest/rusqlite/Axum; React/ECharts/Vitest; existing Docker deployment.

## Global Constraints

- Public market data, GET-only API, no account access, trading, new alerts, or changes to existing detector funding arithmetic.
- Binance + OKX + Bybit USDT linear perpetuals only; BTCUSDT and ETHUSDT.
- Funding ratios normalize linearly to eight hours before nominal-USD OI weighting. Realized settlement rates never fill historical live observations.
- No future samples/weights; 180-second source/OI freshness; no zero substitution for null/missing; at least two eligible venues for an aggregate.
- Three sources = healthy; two = partial/dashed; fewer = unavailable. Coverage transitions break lines and suppress misleading change figures.
- Independent browser polling at 5 seconds; backend funding 15 seconds, OI 30 seconds. Persist minute OHLC with actual observation times; do not invent pre-launch history.
- Keep manual zoom stable and current chart price/Delta/VPIN working. Add about 160 px and place funding immediately under price.
- Existing dirty files, production credentials, database, notification routes, and unrequested frontend changes must be preserved. No automatic commit.

## Task 1: Backend service and API

Files: create `src/aggregated_funding/{mod.rs,model.rs,collector.rs,store.rs}`, `src/api/aggregated_funding_routes.rs`, `tests/aggregated_funding_tests.rs`; integrate `src/lib.rs`, `src/app.rs`, `src/api/{mod.rs,server.rs}` only.

- [ ] Red: weighted normalization example: rates .0001 at 8h (OI 60), .0001 at 4h (OI 30), -.0001 at 8h (OI 10) must equal .00011; stale/zero OI/unknown interval excluded; single venue aggregate null.
- [ ] Green: source adapters retain event timestamps, received timestamps, interval metadata and native/normalized rates. Fixed HTTPS hosts; request timeout and redirect denial; malformed responses yield unavailable source, not zero.
- [ ] Store: separate funding SQLite file beside configured market database, WAL and bounded busy timeout; minute OHLC retention 180 days limited to this service-owned table. Indexed symbol/time query and at most 1000 result buckets; high/low and coverage-change metadata from persisted samples. No legacy backfill because old snapshots lack settlement interval metadata.
- [ ] Service: disabled unless `AGGREGATED_FUNDING_ENABLED=true`; serve lifecycle owns collector; tests and replay do not start network. Independent funding/OI refresh, bounded requests, cache-backed reads; read failure is explicit.
- [ ] Endpoint: validates supported symbol/interval and ordered nonnegative range up to 180 days; latest stale state recomputed from source timestamps. Queries run via spawn_blocking.
- [ ] Regression: normalization/unit errors, source switching, no lookahead, partial coverage, storage restart, API bounds and disabled behavior.

## Shared API contract

`GET /api/market/aggregated-funding?symbol=BTCUSDT&interval=1h&limit=150&startTime=<first candle open>&endTime=<now or final candle end>`

All rates are decimal ratios, not percentage numbers. Multiply rates by 100 for `% / 8小时`; multiply differences by 100 for `个百分点`.

```typescript
type FundingVenue = {
  exchange: 'binance'|'okx'|'bybit'; rate: number|null; rate8h: number|null;
  intervalHours: number|null; oiNotionalUsd: number|null; weight: number|null;
  sourceTimeMs: number|null; oiTimeMs: number|null; nextFundingTimeMs: number|null;
  status: 'healthy'|'stale'|'unavailable'; reason: string|null;
};
type FundingPoint = {
  time: number; observedAtMs: number; close: number|null; high: number|null; low: number|null;
  sourceCount: number; coverageKey: string; coverageChanged: boolean; closed: boolean;
  venues: FundingVenue[];
};
type FundingResponse = {
  symbol: string; interval: string; unit: 'ratio_per_8h'; readOnly: true; enabled: boolean;
  asOfMs: number; sourceAsOfMs: number|null; collectionStartedAtMs: number|null;
  expectedSources: 3; status: 'healthy'|'partial'|'unavailable'|'disabled';
  latest: FundingPoint|null; change1h: number|null; change1hRateOnly: number|null;
  change1hReason: string|null; points: FundingPoint[];
};
```

## Task 2: Frontend (independent agent)

Files: create `toxic-order-monitor/src/api/aggregatedFunding.js`, chart helper/hook as useful, tests; modify only `components/BinanceOrderflowChart.jsx` and funding-related tests. Preserve the original buildChartOption positional parameters and add an optional last funding argument.

- [ ] Write/run failing tests for null handling, aligned timestamps, 3/2/1 source rendering, no future padding values, shared zoom, percentage-point formatting, and independent failure.
- [ ] Independent request with timeout/cancellation and race guard; chart candle range determines API bounds; resetting symbol/interval must never show previous selection data.
- [ ] Four grids: price, funding, Delta, VPIN; all x axes share dataZoom/crosshair. Funding zero axis, positive pale orange/negative pale cyan, dark-blue aggregate; partial line dashed and coverage transitions broken; single-source comparison optional toggle. Header explains live non-final eight-hour equivalent and shows source freshness and missing history.
- [ ] Tooltip displays native/equivalent rates, per-source OI weight, observed time, and settlement time. User-controlled API strings must be escaped or mapped to fixed labels.
- [ ] Run targeted Vitest tests and frontend build. Record report under `.runtime/funding-frontend-report.md`.

## Task 3: Review, release, and verify

- [ ] Independent spec and quality review of feature diff, followed by required fixes and their covering tests.
- [ ] Backend focused tests, full existing gates attempted with baseline failures reported; frontend full suite/build.
- [ ] Compare feature patch to current server files; back up exact affected source and tag running backend/frontend images for rollback.
- [ ] Deploy additive funding env override, build against server source with prior notification edits preserved; do not enable unrelated venue connectors or notification gates.
- [ ] Confirm container health, readiness, source/version fingerprints, both symbols with all three real venue rates and OI, persistence across requests, frontend chart rendering. Record historical warmup honestly.

## Progress

- Server baseline: commit `22ecdd2e3fb5e5665199a7fff94dcb0e768cd1ee`, backend image revision `22ecdd2e3fb5-mentions-20260914`, existing notification edits preserved.
- Dedicated SSH host key file matches server ED25519 fingerprint. Generic known_hosts has an older key; strict verification remains enabled using the correct existing pinned file.
- Working branch: `codex/aggregated-funding-20260918`; no commits requested.
