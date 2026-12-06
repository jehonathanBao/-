# Chart style menu pointer selection

Scope: readonly native chart menu, no market-data/trading/backend changes.

1. Reproduce actual pointer selection and identify paint/hit-test cause.
2. Add native menu regression for open/hover/select and stable stacking.
3. Apply small embedded stylesheet correction; preserve official vendor hashes.
4. Build nested chart and parent, check chart regressions and resource budgets.
5. Deploy only verified frontend diff with rollback; verify actual mouse selections on production.

Evidence: keyboard selects successfully; pointer highlight removes positioner inline z-index while --z-index remains50. Its isolated stacking context becomes auto, underneath the chart; DOM hit-test then reaches the volume legend/canvas while menu remains open.

Completed: scoped CSS correction, actual Menu red/green regression, native/parent builds, 122 passing server tests, independent review, frontend-only release, production mouse checks for all six styles, two healthy/static/config/archive verifications. See `docs/audits/2026-10-20-vela-style-menu.md`.
