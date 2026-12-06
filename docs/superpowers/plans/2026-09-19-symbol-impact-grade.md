# Symbol materiality implementation plan

1. Preserve initial dirty-file snapshots and capture active-server source/runtime fingerprints. Use that server baseline for release; do not deploy unrelated local modifications.
2. Add explicitly validated per-symbol materiality configuration and resolver. ETH starts at B40M/A120M/S liquidation250M/turnover800M; BTC behavior remains unchanged.
3. Add serialized policy evidence and use the resolver consistently in canonical grading and hard-evidence scoring. Replace misleading blanket C reasons with actual failed checks.
4. Add readable policy and reason presentation to existing event details and Discord fields. Do not add actions or change notification eligibility.
5. Test old assessment compatibility, history recalculation without outbox changes, stable receipts and boot/dedupe behavior. Run focused Rust and frontend checks and a bounded offline comparison.
6. Build from verified active-server source, preserving environment, volumes, service definitions and read-only boundaries. Activate scoped backend/frontend images with rollback assets retained.
7. Verify live source/config/build, API policy and grade agreement, service health and future-only notification invariants. Record exact executed checks and remaining limitations in the acceptance note.

Ownership: calibration/config agent owns config files and dedicated config tests; grading agent owns canonical grader and grade tests; migration reviewer owns persistence tests; root owns UI/Discord presentation, integration, release and acceptance.

Completed 2026-09-19: steps 1–7 implemented and synchronized to the active server. Local Rust/frontend checks: 404/116 passed; server baseline checks: 402/111 passed. Scoped backend/frontend images are healthy and live APIs expose the independent ETH policy. See `docs/audits/2026-09-19-eth-materiality.md` for evidence, the unresolved immediate-before runtime fingerprint discrepancy and separate positive acceptance, preserved historical receipts, and live-delivery/visual-check limitations. No automatic Git commit or push.
