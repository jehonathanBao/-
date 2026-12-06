# Pixel Terminal UI Implementation Plan

**Goal:** Implement the supplied light terminal reference with stronger square pixel styling on the verified production frontend.

**Architecture:** Build from the server-verified source snapshot in `.runtime/releases/pixel-terminal-20260920/frontend`; retain React/Vite, data APIs and all grading/delivery policies. Add a last-layer theme, reorganize contract pressure into four metrics plus chart/evidence, compact event filters and inspector.

**Tech Stack:** React 19, CSS, existing Heroicons, Vitest, Vite. No dependencies or downloaded fonts.

## Boundaries
- Server source revision c1eb03abc24648b224eda2ff3d7cd2351e439bc4 is the baseline. Preserve dirty main workspace.
- Real source data only; label event price and event context distinctly from current 60-second flow. Never infer delivery or fabricate history.
- Alt Discord remains A/S only. No backend, notification, environment or resource mutations.
- No automatic Git commit. Frontend-only deployment with rollback and unchanged backend identity checks.

## Tasks
- [x] Add `src/styles/pixel-terminal.css`, loaded from `src/main.jsx`, for square surfaces, stronger grids, numeric typography and responsive inspector width.
- [x] Extend `src/components/market/MarketPressure.jsx` with optional leading metric and evidence content, preserving bounded real samples and stale/missing rules; verify optional evidence does not make missing flow live.
- [x] Update `src/components/ContractWhaleMonitor.jsx`: concise heading, event-context evidence rail, grade buttons using the existing filter state, square grade badges, concise selected-event brief before expandable complete evidence. Keep native C grade semantics.
- [x] Update `src/components/EvidenceDrawer.jsx` responsive dock threshold consistently with CSS. Preserve keyboard and focus restoration behavior.
- [x] Run focused tests for flow availability, filters, detail disclosure and drawer interactions; then existing full frontend suite and production build.
- [ ] Browser visual verification at 390/1280/1586/1920 remains unavailable: tab creation timed out, inventory returned browser bridge fetch failure. No screenshot or visual acceptance claimed.
- [x] Adapt existing guarded frontend publisher to this baseline; package checksummed sources/assets, prepare rollback, publish only frontend and run public route/API/hash checks.


## Release evidence
- Published source revision `cd52f1c08ed2102cd8a4803538abba1a191c06e4`; production frontend healthy.
- 53 frontend test files / 474 tests and 22 publisher/audit tests passed. Production build passed; existing large-chunk warnings remain.
- 140 source hashes, 14 assets, 15 public page routes and 10 read-only business API checks passed. Local Windows also verified public index and build-info hashes.
- The broad post-release baseline audit reports false because the alt worker was replaced after this frontend deployment (new start 08:08:41Z vs frontend 08:07:08Z). Its subsequent health is healthy. The original failed comparison is preserved in `live-audit.json`; frontend-specific verification is independently true in `acceptance.json`. No attempt was made to reverse the concurrent service update.
- Rollback image retained: `toxic-frontend-rollback:before-pixel-terminal-20260920`. Because of the subsequent alt identity change, the guarded rollback would require reviewing the current service baseline before use; do not bypass its guard.
- All work lives in `.runtime/releases/pixel-terminal-20260920/frontend` and the matching server source; pre-existing main-workspace changes were preserved. No Git commit was made.
