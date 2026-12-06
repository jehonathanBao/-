# Pressure Field Implementation Plan

> **For agentic workers:** Execute tasks with test-driven development and scoped review. Do not commit; the user approved implementation and frontend deployment, not Git commits.

**Goal:** Replace the rejected candle-led UI with the approved cool-silver financial pressure field and deploy only the frontend.

**Architecture:** Reuse the existing symbol-scoped 60-second flow snapshot and canonical historical events. A pure presentation model validates quantities and produces ribbon geometry; React renders bounded data-triggered transitions and separate event evidence. The surrounding application adopts cool silver surfaces and ink-blue typography without changing business gates.

**Tech Stack:** Existing React 19, Vite, SVG, CSS, Vitest and Testing Library. No new dependencies.

## Global Constraints

- No first-screen K-line or substitute price chart. Keep the dedicated Binance order-flow page available.
- Buy/sell ribbon thickness uses one declared volume scale. Interface position encodes buy share. Zero quantity has zero thickness; missing values are not zero.
- Only actual source updates alter the live field. No random points, fabricated per-trade animation or indefinite loops. The overlapping 60-second windows are not summed.
- History is bounded to 24 session snapshots. Stale snapshots stop motion after 20 seconds; hidden pages, the global motion switch and reduced-motion all disable animation.
- Events stay symbol-scoped, canonical grades remain unchanged, and historical evidence never replaces the live 60-second field.
- Preserve existing user changes. No backend, execution, threshold, notification or secret changes. No automatic commit or source upload. Publish verified frontend artifacts with rollback and health checks.

## Task 1: Validated pressure model

Files: `toxic-order-monitor/src/components/pressure-field/model.js`, `toxic-order-monitor/src/tests/PressureModel.test.js`.

Interfaces: `normalizePressure(trend, symbol)` returns null or `{symbol,time,buy,sell,total,delta,buyRatio}`. `appendPressure(history, sample, limit=24)` rejects old/duplicate samples, resets across symbols and bounds retained snapshots. `pressureGeometry(sample, scale)` returns `{boundary,buyThickness,sellThickness,buyPath,sellPath}` in a 1000x310 viewport. `pressureScale(history,symbol)` returns a round common base-unit scale covering both sides.

- [ ] RED: test valid zero, missing/negative/nonfinite values, wrong symbol, computed direction, duplicate/out-of-order updates and bounded history. Test 80/20 has boundary 740, doubling a side at fixed scale doubles thickness, and zero thickness stays zero.
- [ ] Run `npm test -- --run src/tests/PressureModel.test.js`; verify feature-missing failures.
- [ ] GREEN: finite nonnegative quantities; positive safe timestamp; exact symbol. Compute ratio from quantities, not supplied direction/ratio. Build opposing SVG ribbons from deterministic cubic curves using `boundary = 100 + buyRatio * 800` and `thickness = quantity / scale * 144`. Tests must expect boundary 740 for ratio .8.
- [ ] Re-run targeted tests and review numeric/data isolation boundaries.

## Task 2: Live field and historical event evidence

Files: `pressure-field/PressureField.jsx`, `pressure-field/usePressureHistory.js`, `src/tests/PressureField.test.jsx`; reuse `flow-terminal/model.js` canonical event normalization.

- [ ] RED: test visible live quantities, no K-line, no synthesized missing data, new snapshot/history, same snapshot no replay, symbol switch, live/history separation, canonical grade, stale freeze and reduced-motion behavior.
- [ ] GREEN: render live ribbons and a labeled share axis; encode their data paths via CSS path transitions, limited to .8s per new snapshot. Separate an event rail and evidence pane; newest event selected by default, explicit selection retained, original detail button wired through `onOpenEvent(id)`.
- [ ] Provide view-only pause, time-stamped state, empty and stale explanations, a 24-sample share history marked as session snapshots, and keyboard-accessible event selection.
- [ ] Test real component with mocked clock only where necessary; clean timers and document observers.

## Task 3: Integration and cool-silver theme

Files: `ContractWhaleMonitor.jsx`, `MonitorFlowDashboard.jsx`, `pages/InstrumentPreview.jsx`, `styles/silver-console.css`, `styles/pressure-field.css`, `main.jsx`, `PRODUCT.md`; additive adapter provenance and affected tests.

- [ ] RED: update page expectations to the pressure field using real existing summary fixtures; no additional candle requests on contract pages.
- [ ] GREEN: replace `FlowTerminal` on both surfaces with `PressureField trend={summary.trend60s}`. Keep independent snapshot/event errors; retain filters, evidence dialogs and all safety controls. Replace the old theme import, avoid cascading extra dark overlays.
- [ ] Theme: silver `#edf1f5`, surface `#fafbfd`, navy ink `#1b2e48`, teal buy `#137b71`, muted garnet sell `#aa4c61`, ink-blue selection. Thin dividers, modest radii, readable 12–14px labels, numeric alignment, no decorative section numbering.
- [ ] Dev-only preview uses clearly disclosed finite snapshot playback, no external requests, with play/pause and empty states. Production does not bundle fixtures.
- [ ] Check 390px, 900px and desktop: no page-wide horizontal overflow, local event/table scrolling, touch controls and readable contrast.

## Task 4: Verify and deploy frontend artifact

- [ ] Run affected tests, full frontend suite, `npm run build` and `git diff --check`. Inspect actual UI and data-triggered geometry change, including a no-update interval.
- [ ] Independent scoped review of data fidelity, timer cleanup, accessibility and safe integration; resolve material findings and re-run covering tests.
- [ ] Read server baseline with pinned SSH host key: release metadata, backend identity, frontend image, config checksums and health. Retain previous frontend image.
- [ ] Upload only the verified frontend build artifact to a new private release directory. Keep release ID and artifact checksum. Use the existing frontend runtime image and configuration; recreate only frontend with `--no-deps --no-build`.
- [ ] Verify public artifact bytes, BTC/ETH API data, frontend/backend health, unchanged backend identity and configuration hashes. Roll back frontend on health failure.

## Progress

- Design approved by user: cool-silver pressure field, followed by server sync.
- Preflight: existing dirty worktree preserved; npm package and scripts inspected; authoritative frontend currently deployed as an uncommitted artifact.
- Implemented tasks 1–3 with RED/GREEN checks: actual volume geometry, symbol isolation, missing/zero distinction, pause, bounded snapshot history, event lock and finite dev-only replay.
- Added `flowAvailable` to preserve absent raw quantities while keeping legacy adapter fields compatible. Added BTC/ETH-specific event errors for independent evidence freshness.
- Independent review found future-time recovery, disappearing selected evidence and one-asset event-failure gaps; all reproduced with regression tests and fixed.
- Final local validation: 46 test files / 404 tests passed; production build passed (existing large-chunk warnings); diff whitespace check passed.
- Browser verified: 390px, 900px, 1440px; no page-wide overflow; deterministic sample playback changed live quantities and ribbon paths; real BTC/ETH data and read-only evidence dialog inspected.
- Frontend-only artifact deployed with SHA256 `8761ee1290cf9bb0a9fdefab15c88b60c6c1e37dcb1ff1a82d1ef3c21cc8c061`; release `ui-pressure-20260908-1322`, frontend image `sha256:a201cad0925e62403739ca1354a210c65c2f9b0870b58927ce1a0d818399e675`.
- Public verification after the completed switch: release metadata matches; index, stylesheet and Dashboard bundle SHA256 equal the local build. BTC and ETH summary endpoints return matching symbol/base units and real quantities. `/api/status` succeeds.
- Frontend and backend both healthy. Backend container ID, start time and image unchanged; `.env` and compose file SHA256 unchanged. Previous frontend image retained as `toxic-frontend-rollback:ui-pressure-20260908-1322`.
- Production browser reload timed out; do not count that as a visual pass. The local interactive browser pass and independently matched public asset bytes are the recorded UI/runtime evidence.
- No Git commit, backend restart, source snapshot upload or alert/config changes performed.
