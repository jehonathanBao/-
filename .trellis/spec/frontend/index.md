# Frontend Spec Index

Use this index before editing React pages, API adapters, or operator-facing dashboards.

- [`/toxic-order-monitor/src`](/toxic-order-monitor/src): Vite/React UI surface.
- [`/PRODUCT.md`](/PRODUCT.md): design language, state semantics, and anti-patterns.
- [`/docs/toxic-signal-operator-runbook.md`](/docs/toxic-signal-operator-runbook.md): operator expectations for read-only review flows.
- [`/docs/react-risk-console-scaffold.md`](/docs/react-risk-console-scaffold.md): dashboard composition and console-style UI expectations.

Frontend rules for this repo:

1. Explain risk and state before exposing low-level metrics.
2. Distinguish `online`, `stale`, `disabled`, `spot_only`, and `dry-run` with text, not color alone.
3. Do not imply automated execution from ranking or intelligence panels.
4. The BTC desk market source is Binance BTCUSDT, while the existing risk inbox
   uses canonical BTC-PERP. Map this explicitly at the desk adapter; do not widen
   global symbol equality. Empty current fusion candidates do not mean zero risk
   or durable history. Keep effective short score, eligibility, and delivery
   receipt separate; only render allowlisted source diagnostics.
5. Accept BTC desk source/receipt clock lead only under the exact versioned
   native-transaction clock policy. Even then, published source and receipt must
   not exceed snapshot time. Deferred publication counters are not gap counts.
6. Contract volume grades project the server's source-owned decision; never
   recalculate volume thresholds in the browser. Follow
   [`/docs/specs/contract-volume-timeframe-rating-v1.md`](/docs/specs/contract-volume-timeframe-rating-v1.md):
   validate source identity, native cutoff and window arithmetic/coverage, allowlist
   evidence, label all grades as rough estimates and S as a 4h candidate. Keep
   real legacy history labels and behavior diagnostics distinct from the main grade.
