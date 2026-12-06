# Discord notification routing alignment — 2026-09-14

## Outcome

Six signal families now use six distinct webhooks and six distinct channels in `byuds的Bot Alert Center` (guild `1507602849079627806`). The active server runtime, saved environment and Discord targets were checked, followed by six clearly marked TEST posts and message read-back verification. This verifies routing/connectivity; it is not evidence that six new live business signals were triggered.

| Signal family | Discord channel | Verified TEST message |
| --- | --- | --- |
| Hourly buy/sell delta | buy-sell-delta | [Delivery evidence](https://discord.com/channels/1507602849079627806/1507603108618829915/1548969674136358943) |
| Spot whale | btc-spot | [Delivery evidence](https://discord.com/channels/1507602849079627806/1507603129753931786/1548969679450546177) |
| Short toxic order | youdu-dingdan | [Delivery evidence](https://discord.com/channels/1507602849079627806/1510577599422795856/1548969690204733523) |
| Contract whale | contract-whale | [Delivery evidence](https://discord.com/channels/1507602849079627806/1548963153054924831/1548969695787622402) |
| TOF anomaly | tof | [Delivery evidence](https://discord.com/channels/1507602849079627806/1507603153091297330/1548969701168775191) |
| Market structure | market-structure | [Delivery evidence](https://discord.com/channels/1507602849079627806/1548963369803849769/1548969710266093699) |

The two missing channels and their webhooks were created through the user's authenticated Discord client after explicit confirmation. The existing short-toxic webhook was collected through the client. All subsequent server changes and verification were performed without further desktop input. The six selected webhook display names were made signal-specific. Existing channels, messages, unused webhooks, `daily-brief` and exception history were not deleted or repurposed.

## Confirmed causes

1. Contract whale and short toxic were both configured for `buy-sell-delta`.
2. Hourly delta and TOF anomaly were both configured for `tof`.
3. The Rust notification router supports `MARKET_STRUCTURE_DISCORD_WEBHOOK_URL`, but Docker Compose did not pass this setting to the backend. This left market-structure delivery dependent on the global fallback.

The visible hourly record `binance:BTCUSDT:1h:1789351200000` was matched to the server's SQLite record: net buy **1,119.20 BTC**, active buys **6,332.73 BTC**, active sells **5,213.53 BTC**, delivery status `sent`. Discord showed the same figures for 10:00–11:00 UTC+8, but in `tof`. This was a routing mismatch, not a discrepancy in the sampled event's calculation.

## Changes

- Added one Compose environment passthrough: `MARKET_STRUCTURE_DISCORD_WEBHOOK_URL`.
- Updated four server-side environment values: hourly delta, short toxic, contract whale, market structure.
- Spot whale and TOF kept their existing webhook credentials; their channels are no longer shared by the other monitored families.
- Added `scripts/check-discord-routing.ps1`: six dedicated passthrough settings, no embedded webhook credentials, read-only boundary retained.
- No Rust algorithm, scoring, threshold or frontend source was changed for this repair. Existing unrelated local changes were preserved. No commit was created.

## Verification

- Regression check first failed because `MARKET_STRUCTURE_DISCORD_WEBHOOK_URL` was absent; passed after the one-line Compose correction.
- All six webhook metadata GETs returned 200 and matched the intended guild/channel; all destinations are distinct.
- Each TEST was sent from the server using the respective value read from the **active backend container's environment**, with Discord `wait=true`. Each returned a message ID and was fetched back to verify content/channel. No mentions, synthetic trading signal, persisted business-event mutation or historical replay was used.
- The deployment compared the complete unchanged runtime environment by SHA-256; only the four approved webhook variables changed. Compose/runtime had no unrelated drift before the update.
- Backend was recreated using the same image, without building or pulling. The frontend container remained untouched.
- Backend `/healthz` and `/readyz` returned JSON 200, healthy/ready and `readOnly=true`. The frontend `/api/status` proxy returned JSON 200. Both containers reported healthy, with zero restart counts.
- Direct backend `/api/status` without credentials correctly returned 401; verification used the existing authenticated frontend proxy. Public frontend `/healthz` and `/readyz` are SPA fallbacks and were not counted as backend health evidence.
- Before and after the restart, contract outbox was empty; hourly outbox retained 47 sent entries without pending backlog. Cached-on-boot auto-push remained false. No new natural market alert was required to validate this route migration.

Active backend ID after migration: `336fae7197d66e354afd7de5857e79355b7f67b9ddd3b98bfc60c7d5b564ab9f`.

Unchanged backend image: `sha256:30f6114b5b326cd5022ac541ca42c324c26fefa25f54ac06f416b7c347c7d4dd`.

Unchanged frontend container: `d8431f663070311907555db7b405931245bedec84a1e1ce8027584c4ac6f598d`.

## Safety and rollback

`READ_ONLY=true`; all original dry-run, enable/disable, score, quality and alert-gate settings were preserved. Binance alt-contract monitoring remains disabled/dry-run. Real signals continue to require the existing detector and notification gates.

Credentials never entered tracked files, reports, frontend bundles or tool outputs. Webhook staging and environment backups are server-local, mode 0600, under ignored `.runtime/discord-alignment-20260914/`; the copied credential was cleared from the clipboard after collection. Do not attach or commit these private runtime files.

The server has a protected rollback snapshot at `/opt/toxic-order-monitor-rs/.runtime/discord-alignment-20260914/rollback/` containing the previous environment, Compose file and a non-secret verification manifest. Rolling back routing would reintroduce the former grouping, so do not restore it automatically after successful verification.

The API checks follow [Discord's official webhook documentation](https://docs.discord.com/developers/resources/webhook), including message confirmation/read-back and token-based name updates without changing webhook channel permissions.
