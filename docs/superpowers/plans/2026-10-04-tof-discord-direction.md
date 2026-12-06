# TOF Discord Direction Implementation Plan

> Execution: inline, following the user's request; no automatic commit or deployment activation.

**Goal:** TOF alerts show a defensible short-term bullish/bearish pressure label and its evidence.

**Architecture:** Reuse `resolve_metrics_direction` only after verifying each metric's provenance, age and range at render time. Add title and fields to the existing TOF-specific Discord payload. Keep candidate selection, sending, dedupe, identifiers and other alert families unchanged.

**Tech Stack:** Rust, Cargo, existing Discord embed structs and integration tests.

## Constraints

- Keep read-only, no execution, no synthetic Discord send and no history replay.
- Preserve all existing uncommitted work; compare this task against saved current-byte baselines.
- Do not infer direction from VPIN, risk score, request side or claimed metricsDirection.
- Do not invent direction confidence or prediction probabilities.
- Missing evidence means unavailable, rather than measured zero.
- No new dependency or schema/storage migration.

## Task 1: Direction semantics, rendering and regression verification

Files: modify `src/api/discord_notification_routes.rs`, `tests/discord_notification_routes_tests.rs`, `docs/runbook/tof-anomaly-evidence.md`, `.trellis/spec/backend/index.md`.

- [x] Add local payload tests for bullish, bearish, mixed/conflicting, neutral and unavailable direction. Assert exact direction field, title, numeric evidence and unavailable-family explanation; deliberately forge side and cached direction to verify they are ignored.
- [x] Run `cargo test -j 1 --test discord_notification_routes_tests tof_direction -- --test-threads=1`, preserve failing output before implementation.
- [x] Implement a small `tof_anomaly_direction` helper returning a label and safe aggregate evidence text. Use per-metric provenance helpers, valid ranges and existing direction resolver. Wire it into title and two fields; keep red severity color and all risk/sending gates.
- [x] Run the same tests to green; then `cargo test -j 1 --test discord_notification_routes_tests --test tof_metrics_tests --test discord_personal_mentions_tests --test toxic_signal_alert_preview_tests --test toxic_signal_alert_preview_api_tests` and the targeted module library tests.
- [x] Check formatting against current-byte baseline, compile the affected crate and inspect the scoped diff for unintended changes. Record preexisting whole-file formatting/lint limitations separately if encountered.
- [x] Document actual rules, evidence-only semantics and deployment state. Save a local rendered embed preview and acceptance record; never send the preview to Discord.
- [x] Compare task files against baseline, verify no candidate/gate/dedupe changes, report local tests and runtime limitations separately. No automatic commit.
