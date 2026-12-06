# Four-hour Binance Delta labels

Request: show four-hour price-candle Delta labels above the existing strict threshold, and hide them together with hourly labels through the existing switch.

## Change

`supportsDeltaLabels` permits exactly 1h and 4h and drives both the label generator and the two visible eligibility descriptions. The threshold remains strictly `abs(deltaBase) > 1000` in the selected asset's base units. Native indicator description now lists both supported periods.

Visibility continues through the original persisted `monitor-vela-delta-visible-v1` preference and `deltaVisible=false -> setDeltaPayload(null)` path. No second toggle or independent period preference was introduced. Missing, stale and mismatched-market data remain excluded.

No backend, history archive, notification, trading, auth or protected configuration changes. Deploy only the verified source diff, preserving unrelated local UI changes and old immutable native assets. No commit.

## Evidence before activation

- Added four-hour positive/negative/strict-threshold/ETH and stale/mismatched-data coverage. Original implementation fails four relevant assertions; corrected implementation passes.
- Existing hide-switch test now covers 1h -> 4h -> 1h while hidden and remounting on 4h. Native adapter test covers hidden/null versus visible payload on both periods.
- Updated old one-hour-only UI regression and added four-hour eligibility prompt verification.
- Four related files: 34/34 pass in the production-based candidate and after local scoped merge. Independent read-only review also passed 34/34 and checked actual native indicator emits with both timeframes and null hiding.
- A local line merge conflicted with pre-existing UI color edits; only the eligibility condition, prompt and import were applied to that component, preserving those edits.
- Original nine-file candidate was staged but never built or activated. Revised ten-file release is `.runtime/vela-delta4h-20261020-r2`.
- Official vendor source/hash manifest unchanged; nested native build and native resource budget pass.

## Production acceptance

- Revision: `vela-delta4h-20261020-r2`; image `sha256:9988e8c27947b4164b5bf43a7e33d640519401adfa20dac5181d1b4b925bc723`; source revision `499da1cceae3a542aa243ced4e7de19fb624294a`.
- Server checks: 27 test files / 126 tests passed, parent build passed, native/critical resource budgets and Nginx validation passed. Native initial gzip is 399040 bytes, +23 bytes versus previous release; 21 modules retained.
- Two post-deployment checks verified all 113 static files, healthy frontend/backend, frontend restart count 0, unchanged protected configuration and other services. Archive retained its original read-only status and recorded gaps.
- Public 4h API returned 150 real Binance candles, with 55 valid rows above the strict threshold. Browser screenshot visibly confirmed positive and negative numeric Delta labels on the native 4h chart.
- Actual browser verification: hide on 4h clears its labels; switching to 1h keeps labels absent; refreshing retains the pressed hide state; switching to 4h after refresh remains hidden. Re-enabling restores the original visible preference.
- Screenshots and results: `.runtime/vela-delta4h-20261020-r2/online-4h-visible.png`, `online-4h-hidden.png`, `online-1h-hidden.png`, `verification-01.json`, `verification-02.json`, `build-proof.json`.
- Jev executed the initial period selection; subsequent completion/action decisions were low confidence, so Codex performed independent final mouse and screenshot verification without lowering safeguards.
