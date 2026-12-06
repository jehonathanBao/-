# Global pixel typography and blue theme implementation plan

**Goal:** Apply the user-approved B liquidation typography and dark blue backgrounds to all production routes.

**Architecture:** Extend the isolated, verified production snapshot. Share named palette tokens across existing CSS, reuse the original Monitor Pixel font, and explicitly update canvas chart colors. Keep layouts and all monitoring semantics unchanged.

**Tech stack:** React 19, Vite, Tailwind CSS, ECharts.

## Constraints
- Preserve the dirty main checkout; no commits.
- No backend, API, threshold, notification, or execution changes.
- Publish through the existing pinned frontend-only release guard; preserve rollback and backend/container identities.

## Tasks
- [x] Verify deployed source baseline and inspect typography/palette ownership.
- [x] Apply shared heading/data fonts and dark palette tokens to page, panel, table, form and canvas presentation.
- [x] Build and run relevant regression tests. Inspect local representative routes, drawer and narrow viewport with synthetic data.
- [x] Publish the combined theme, verify public build/assets, inspect real pages and save a screenshot.
- [x] Record release evidence and rollback path.
