# Discord personal mentions implementation plan

## Approved scope

The user approved mentioning only their account on each formal alert, retaining
six independent webhook routes, silent test/preview messages, and synchronizing
the verified change to the server. The recipient belongs only in ignored runtime
configuration, never source, fixtures, logs, or frontend responses.

## Implementation and acceptance

- [x] Add a shared delivery-only payload adapter, configured by
  `DISCORD_MENTION_USER_ID`. Start with failing tests for a single numeric
  snowflake allowlist, missing/invalid IDs, non-formal messages, hostile existing
  mentions, Unicode content limits, and repeated preparation.
- [x] Wire the adapter after existing gates in API manual/auto delivery
  (short toxic, TOF, market structure), contract whale, spot whale, and hourly
  delta. Keep original preview/outcome payloads free of recipient configuration.
- [x] Pass the optional env variable through Compose and document it. Preserve
  thresholds, dry-run behavior, URLs, cooldowns, dedupe, and the disabled alt
  contract module. Do not commit or deploy unrelated dirty frontend files.
- [x] Run focused mention, notifier, routing, gate, and outbox regression tests;
  run formatting and backend lint checks. Compare server source before staging
  only these changes, and build without interrupting the old backend.
- [x] Snapshot runtime configuration and the current image before activation.
  Set the recipient server-side, replace only the backend, verify health,
  unchanged six routes and safety flags, and unchanged frontend identity.
- [x] Verify Discord parses exactly the intended user for one clearly marked
  notification-check message. Ordinary TEST messages remain non-mentioning;
  do not fabricate a business event, replay history, or relax a gate to test.

The client badge depends on unread state and client notification preferences;
Discord API confirmation alone does not prove the visible badge.

Completed verification and existing full-repository lint limitations are recorded
in `docs/audits/2026-09-14-discord-personal-mentions.md`.
