# Contract Data Stream Implementation Plan

> **For agentic workers:** Use subagent-driven-development for the isolated renderer and final review; implement the coupled model/UI integration in this session. Never commit or deploy during this task.

**Goal:** Implement the approved BTC three-dimensional flow workspace from actual monitoring snapshots and events.

**Architecture:** A scoped `data-stream` module reuses `usePressureHistory` and the existing event adapter. A bounded WebGL renderer owns GPU resources; a cancellable observation hook supplies independent TOF/funding evidence. The contract view selector preserves the existing pressure workspace and original event-detail callback.

**Tech Stack:** Existing React 19, Axios, native WebGL, CSS, Vitest/jsdom, Vite/npm. No new dependency.

## Global Constraints

- Existing dirty files are preserved; no commit, production sync, new mutation API, or backend policy changes.
- Fixed synthetic snapshots are dev-preview only, explicitly labeled; production reads GET endpoints only.
- Missing/future/wrong-symbol/stale values cannot become live data. Historical events remain independently labeled.
- The window is 60 seconds, history limit is 24; repeated/out-of-order samples are rejected by the existing history hook.
- Renderer budget: <= 1.5 device pixel ratio, <= 30 frames per second, bounded particles and lines.
- Background/offscreen/reduced-motion/stale/paused/zero state cancels continuous rendering. Context loss retains numbers and static fallback.

### Task 1: GPU renderer

Create `toxic-order-monitor/src/components/data-stream/renderer.js` and `src/tests/DataStreamRenderer.test.js`.

Interface: `createStreamRenderer(canvas)` returns `null` on unsupported/failed context, otherwise `{ update(state), setView(yaw,pitch), resetView(), dispose() }`. State is `{ sourceTime, buy, sell, scale, animate, pulse }` with a positive finite source timestamp and finite nonnegative quantities. First snapshot is static; strictly newer source time plus actual quantity change permits one transition of at most 900 ms, independently per side. Equal quantities, duplicate/old timestamps and pulse alone cannot restart a loop. Geometry is deterministic and reusable; cleanup is complete. User's 2026-10-08 correction removes automatic rotation and perpetual movement.

- [x] Write and observe failing tests for bounded geometry, state guard and loop disposal.
- [x] Implement the renderer and make those tests pass.
- [x] Review renderer spec and resource lifetime.

### Task 2: Evidence model and workspace

Create `data-stream/model.js`, `useStreamContext.js`, `DataStreamWorkspace.jsx`, `ContractFlowView.jsx`, and scoped `styles/data-stream.css`; add model/component tests first.

Interface: workspace accepts the same `symbol/trend/events/loading/stale/eventsStale/onOpenEvent` props as PressureField, plus optional `context` and `demo/now` for deterministic dev preview. `context` exposes independently observed `funding` and `inbox` data/failure state. The hook requests `/api/toxicity/signal-inbox/recent?symbol=BTC-PERP` and the existing normalized funding API at most once per 30 seconds while mounted and visible, aborting on hide/unmount.

Tests must include these actual assertions:
```js
expect(screen.getByLabelText('实时主动买量')).toHaveTextContent('80.0');
expect(screen.getByRole('region', {name:'三维数据流工作台'})).toHaveAttribute('data-motion','off');
expect(screen.getByRole('complementary', {name:'事件证据'})).toHaveTextContent('历史事件');
expect(open).toHaveBeenCalledWith('old-event');
```

- [x] Add tests for live quantities, stale/zero/future rejection, pause/resume, historical event lock, source provenance and motion settings; observe red.
- [x] Implement model, hook, interactive workspace and visual treatment; verify green.
- [x] Add selector to BTC only in `ContractWhaleMonitor.jsx`; import scoped style in `main.jsx`; extend dev-only `InstrumentPreview.jsx` with explicitly labeled samples and view selection.
- [x] Update contract expectation for approved default view. Align the pre-existing Dashboard test's unsupported-forecast fixture with the existing forecast visibility gate; no business change.

### Task 3: Verification and review

- [x] Run data-stream model/workspace/renderer/context/view tests.
- [x] Run contract/pressure/API/motion regression tests and `npm run build`; complete frontend suite.
- [x] Run local dev preview on a free port. Apply Jev navigation/toggle checks where available and independently inspect screenshots; reduced motion and failure cases also verified by tests.
- [x] Read-only final code review of only this task's changed files; fix missing source checks, receipt-time validation for future metrics/events and finite pulse reset. Reviewer confirms no remaining P1/P2.
- [x] Record validation and browser limits in the audit. Automatic Brave launch was denied by approval review (blocked by policy, no specific reason); deliver a preview link and captured page instead. Report local completion separately from production deployment.
