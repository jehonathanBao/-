# Vela chart style menu pointer repair

User report: the expanded chart-type menu does not accept mouse selection.

## Root cause and scope

Reproduced on the deployed chart: keyboard selection changes the renderer, but a mouse click on a visible row leaves the style unchanged. After the pointer enters the menu, its outer positioner has `isolation: isolate` and `z-index: auto`, even though the child list remains open and has z-index 50. Hit-testing then reaches the plot/volume legend beneath it. Zag's style projection removes the inline z-index previously set by popper.

The embedded stylesheet now assigns the menu positioner the existing `--vela-z-menu` token, with fallback 50. This keeps the parent stacking context above the plot after each projection. It applies only to embedded Vela menu positioners. Official vendored source and provenance checksums are unchanged.

No market-data calculation, archive, Delta filtering, refresh cadence, trading, auth, backend, or production configuration changes. Existing immutable native assets are retained for open sessions. The dirty repository is not deployed wholesale and no commit is created.

## Validation

- Actual pinned Menu regression: open, pointer hover, stable positioner stacking, select, close; all six styles.
- Red/green confirmed against the production stylesheet and corrected stylesheet, respectively. Logs: `.runtime/vela-style-menu-20261020/regression-{red,green}.log`.
- Browser preview: real mouse selection successfully switches to line, bars, area, baseline, Heikin Ashi and candles; each selection closes the menu. Original candles restored.
- Independent source review: no P0-P2 findings; browser verification remains required because JSDOM clicks do not model canvas hit-testing.
- Nested chart build verifies the pinned official source checksums. Parent build and critical-resource checks pass; 12 primary resources, 21 native modules, no eager secondary engine.
- First server check: existing 121 tests passed; new real-menu test could not resolve the separately installed chart dependencies. Validation helper now installs both lockfiles before running the suite. No activation occurred on that failed check.

## Production acceptance

- Deployed revision: `vela-style-menu-20261020`.
- Image: `sha256:4e0e307944effe2d9664fce50e365d00ba99b16040b90a12ea660c43ecad9b20`.
- Source revision: `34931309368d4826b167b7f7260c51f65a110762`.
- Server suite: **27 files, 122 tests passed**; parent build, native/critical budgets and Nginx configuration passed.
- Both post-deployment checks verified all 111 built static files, healthy frontend/backend, frontend restart count 0, unchanged protected configuration and other services. Original archive remains read-only, with original recorded gaps preserved.
- Real production mouse verification: line selected with screen coordinates; bars, area, baseline, Heikin Ashi and candles each selected successfully and closed the menu. Native hit-test returned the requested menu row, with outer z-index 50. Original candles restored.
- Evidence: `.runtime/vela-style-menu-20261020/online-pointer.json`, `online-menu.png`, `verification-01.json`, `verification-02.json`, `build-proof.json`.
- Task-owned local preview stopped and temporary verification tabs closed. Original user tabs preserved.
