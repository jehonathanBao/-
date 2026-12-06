# 4h Delta labels

Keep Binance Delta and the existing strict absolute threshold (>1000 base units). Permit 1h and 4h; other periods remain hidden. Reuse the existing persisted visibility flag across both periods and refresh. Update all visible eligibility descriptions. No backend, archive, notification, auth, or trading changes.

1. Add failing four-hour threshold/identity and shared hide-switch tests.
2. Update shared eligibility predicate and native indicator description.
3. Build nested chart while retaining immutable assets, run related regressions and budgets.
4. Deploy verified frontend-only diff with rollback and verify actual 4h labels/hide/switch/reload on production.

Completed: 34 focused tests pass after preserving existing local UI changes; independent review passes; 126 server tests and build/budgets pass; frontend-only revision vela-delta4h-20261020-r2 activated; both static/config/service checks and real 4h/1h hide-switch/reload browser acceptance pass. Details: docs/audits/2026-10-20-vela-delta4h.md.
