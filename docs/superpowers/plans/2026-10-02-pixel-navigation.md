# Dark pixel navigation implementation plan

**Goal:** Implement user-selected preview B: horizontal navigation throughout the application and a dark pixel liquidation observation page.

**Architecture:** Start from the verified production snapshot, preserve the dirty local checkout. Keep the Sidebar export for existing consumers but render two horizontal navigation rows. Scope the dark content theme to liquidation; shared navigation is dark on every route. Use existing API data and request lifecycle unchanged.

**Stack:** React 19, React Router, existing CSS/Tailwind and Vitest/Vite; no new runtime dependencies.

## Constraints
- User approved B on 2026-10-02. Preview numbers are not production data.
- Preserve missing/stale telemetry semantics, notification grades, runtime boundaries, API calls and polling.
- No backend restart, environment changes, commits, or messages.
- Existing routes, active route labels, density and motion controls remain reachable.
- Mobile navigation scrolls within its own row; main content has no horizontal page overflow.
- Prepare rollback and validate source/container identities before frontend-only publication.

## Tasks
- [x] Verify production source hashes and copy the previously verified source snapshot into `.runtime/pixel-nav-dark-20261002/frontend`.
- [x] Replace `src/components/Sidebar.jsx` with accessible two-row navigation; add navigation regression coverage for every route and persisted preferences.
- [x] Restyle `LiquidationCascadeDashboard.jsx`, add scoped dark pixel CSS, pixel icons, segmented meters and small original numeric font. Keep unavailable, error and symbol isolation behavior. Update `Dashboard.jsx` only to mark the liquidation route and heading.
- [x] Run related tests, full frontend suite and production build; inspect browser desktop/mobile layout and navigation with synthetic data where necessary.
- [x] Review focused diff, package guarded release, publish frontend only, verify public assets and unchanged backend identities. Record limitations and rollback evidence.

Implementation proceeds in this session; no Git commit is requested.

