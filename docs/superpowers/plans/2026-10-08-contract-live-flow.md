# Contract live flow implementation plan

> For agentic workers: use subagent-driven development for independent backend, renderer and deployment preparation.

**Goal:** Smooth three-dimensional flow driven by actual observed trades, implemented and verified on the user's existing server.

**Architecture:** Existing market bus -> bounded read-only WS batches -> receipt validation and client coalescing -> finite side-specific renderer impulses. Canonical 60s windows remain separate from animation impulses.

**Tech stack:** Rust/Axum/Tokio; React/Vite/Vitest; native WebGL; existing guarded Docker release scripts.

## Constraints

No new dependencies, collectors, trading/execution paths or notification-policy changes. Preserve existing dirty files, live private environment, databases and unrelated service identities. No commit; deployment is explicitly authorized.

## Tasks

- [x] Backend: add `src/api/contract_flow_ws_routes.rs`, narrow registrations/accessor, meaningful route/batch tests; run targeted Rust checks sequentially. Latest source: 19 integration tests and 1 bounded-send unit test passed.
- [x] Renderer: update `renderer.js` and `DataStreamRenderer.test.js` for real side-specific impulses, finite continuation and regular frame pacing; verify no-data/pause behavior. 66 renderer tests passed.
- [x] Client: add `liveFlow.js`, `useLiveFlow.js`, tests, and wire `DataStreamWorkspace.jsx` with independent stream status, canonical readings and live impulses; no live socket in demo.
- [x] Integration: existing full frontend suite and production build; independent code review with fixes. Full local frontend: 61 files / 702 tests passed. Server-baseline staged frontend: 11 files / 270 tests and production build passed. Half-open reconnect and cross-connection trade replay findings fixed and covered.
- [x] Release: inspect baseline, freeze patch/hashes, build against server baseline with guarded rollback, activate backend and frontend only, verify health/identity/env/resources/unrelated service preservation. r2 running healthy; 28 scoped source paths, binary and 16 static assets matched; private environment, data and 21 other container identities preserved; rollback retained.
- [x] Acceptance: observe real WS batches and browser frame diagnostics and source freshness, pause/resume/static no-data behavior; save screenshot and short audit evidence. Actual BTC/ETH stream samples passed without invalid/lost messages. BTC visible WebGL draw submissions measured 59.94 / 59.91 FPS in two steady observation windows; actual pause/resume passed. No-data covered by focused tests without interrupting production. Evidence: `docs/audits/2026-10-08-contract-live-flow-sync.md`.
