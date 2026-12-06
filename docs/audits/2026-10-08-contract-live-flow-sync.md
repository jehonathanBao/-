# Real contract flow release acceptance

Human request: implement genuine data-driven flow and deploy to the existing server. This work changes a read-only visualization and its transport. It does not change event classification, Discord policy, execution, collectors, dependencies, environment, or database schema. No commit was requested or created.

## Implementation and validation

- Existing normalized contract trades feed a bounded read-only WebSocket endpoint for BTC and ETH. The BTC contract page defaults to the three-dimensional stream with a retained pressure-field option. ETH retains its existing pressure-field UI.
- The server emits actual trades in 100 ms batches; the browser coalesces received batches over 200 ms while conserving quantities and counts. Canonical 60-second rolling totals remain independent of movement impulses.
- No heartbeat or rolling-window decrease creates an impulse. Invalid, stale, unconfigured-source, and duplicate trades are rejected. A new connection seeds recent exchange IDs without volume or a source clock, preventing recent fallback trades from replaying after pause/reconnect. New IDs with identical timestamps remain valid.
- The client detects half-open sockets, reconnects with bounded backoff, retains the last valid reading, and stops movement during stale/incomplete data. Pause, hidden/offscreen state, reduced motion, and unavailable WebGL retain static readings.
- Local frontend: 61 files / 702 tests passed. Renderer subset: 66 tests. Server-baseline isolated frontend: 11 files / 270 tests and production build passed. Latest Rust source: 19 route/batch integration tests and 1 bounded-send unit test passed. Server r2 backend: 292 library tests plus five integration groups (46/19/42/31/4), 434 tests total, all passed. Release protection: 44 tests passed locally and on server before release preparation.
- Independent review findings for cumulative loss recovery, heartbeat reconnect, and cross-connection replay were fixed and tested. Failed intermediate checks are retained in runtime evidence.

## Release scope

The existing checkout contains many unrelated changes. Production public source was copied into an isolated candidate and compared by hash. Only 28 approved paths are in the release. Existing navigation, global pixel theme, fonts, unrelated frontend source, private environment, runtime data and alt monitor are preserved.

Candidate r1 was stopped before activation when the replay issue was found. Only its owner-verified build container was stopped; original services remained healthy and unchanged. Frozen r1 evidence is retained.

Final candidate: `contract-stream-live-20261008-r2`.

- Manifest SHA256: `42110f6525c39fcdf13a597e5084069bec2552861ef95faafa9d4845d06bc747`
- Patch SHA256: `7d6d77512ce82891876cd2a1286002f42b3ce3b5dae14624f26b09f84d85f7fd`
- Wrapper SHA256: `dce2f4aa583a720e57b3ceffb649d9b3bec7b7b9969e0a559d37b45888b2a7a5`
- Guard SHA256: `4edf549d73fd543eb06caadd1545e71237f4257e593dbd3f596c393d951aadca`

## Runtime acceptance

Guarded activation completed successfully at approximately 2026-10-08 01:37 CST. Backend and frontend run `contract-stream-live-20261008-r2`, are healthy, and have restart count zero. `/healthz` and `/readyz` returned HTTP 200 with read-only boundaries; upstream diagnostics confirmed Binance WebSocket connected with active public trades and execution disabled.

- Backend image: `sha256:f2d98277736f2d872149600f09c207600ceba9b6626f1502021f11863132d18a`; running binary SHA256 `49e415d0fce7add094219901fda417130dc21c13897bb65b23f813dd912d795f`.
- Frontend image: `sha256:75e7a5126cda5afd4489987f7af4231a76b6dc5c383251c602a7b6a009e751b0`; public source revision `75529d47f214f4951471b47cc5f66c69637a182a`. All 16 served static assets match the candidate inventory; all 28 deployed source paths match the manifest.
- Original environment values, full HostConfig/resources/mounts, stable network configuration and rendered gateway configuration were preserved. Alt remained the original healthy container/image. All 21 other original container identities were preserved. Original backend/frontend containers and rollback image tags remain stopped and retained; source backups verified. Private configuration backups stayed on server. Database mounts were preserved and no database restoration occurred.
- Sixteen-second real stream sampling passed for both assets: BTC 50 nonzero batches / 136 observed executions; ETH 61 nonzero batches / 117 observed executions. Both had zero invalid frames, source regressions or lost messages. Maximum observed trade source age was 679 ms for BTC and 698 ms for ETH on this client/network. These are sample observations, not latency guarantees.
- Actual deployed BTC page was `fresh`, `webgl`, visible and moving, with real buy/sell readings and increasing received batch counters. At canvas 733 x 410, two observation windows measured 59.94 and 59.91 draw submissions per active second. Each window exceeded 30 seconds wall time; intentional idle intervals were excluded. The previous maximum interval did not increase during either window.
- Pause was verified through the actual page: draw counts, batch counts and displayed readings remained unchanged between observations 23.065 seconds apart. Resume restored `fresh` movement with 63 subsequent batches and 806 additional submitted frames. No captured browser console errors.
- Jev's first bounded pause task aborted before an action because the page snapshot exceeded its size limit. The documented browser locator fallback handled pause/resume; Codex independently checked DOM state and the screenshot. No safeguard or confidence threshold was changed.
- TOF/depth fields correctly showed waiting because the independent recent signal inbox had zero entries; the visualization does not invent fresh risk scores. No-data and stale/reconnect behavior are covered by focused tests; production market data was not deliberately interrupted.

Live page: `http://5.104.80.120:5173/contract-whale/btc`. Actual screenshot: `.runtime/stream-live-20261008/live-btc-stream.png`. Read-only deployment proof: `r2/server-final-readonly-verification.json`; actual feed proof: `live-flow-acceptance.json` and `live-venue-evidence.json`; browser proof: `browser-stream-acceptance.json`.

Browser diagnostics measure WebGL draw submission callback cadence. During a stable renderer, use `1000 * delta(streamFrameIntervalCount) / delta(streamFrameElapsedMs)` over at least ten seconds of activity. Intentional idle between finite bursts is excluded. This is not a measurement of completed GPU work or compositor presentation; screenshot and visible behavior are independent evidence.

Detailed non-secret evidence: `.runtime/stream-live-20261008/` and `.runtime/stream-live-20261008/r2/`. Private rollback/configuration backups remain exclusively in the server release directory.
