# BTC / ETH independent materiality policy

Approved scope: design, implement and synchronize the contract event grading improvement. All future default BTC/ETH event tape entries, including C and unrated entries, remain subscribed to Discord. Historical notifications must not be replayed.

## Decisions

Keep the canonical V3.5 grading algorithm and storage namespace. Introduce separately versioned materiality evidence (`symbol_materiality_v1`) so existing assessments with expired raw evidence remain readable under their original policy. New assessments record the resolved symbol, dollar thresholds, actual episode notional, and whether BTC native-unit alternatives apply.

| Floor | BTC, unchanged | ETH, independent configuration |
| --- | --- | --- |
| B episode notional | $50 million or 800 BTC | $40 million |
| A episode notional | $150 million or 2,500 BTC | $120 million |
| S actual liquidation | $250 million or 2,500 BTC | $250 million |
| S unique turnover | $1 billion or 20,000 BTC | $800 million |

Amounts alone do not determine a grade. Keep symbol + window + source-profile historical baselines, percentile/Z, quality, source confirmation, price/directional-flow confirmation, and tail-support gates. Never compare ETH native quantity with BTC native floors. Resolve the same per-symbol dollar policy in both grade gates and the market-impact hard-evidence score.

The ETH starting amounts use bounded public market history from the active server: 28 complete sampled UTC hours across seven days indicate regular ETH dollar-flow scale around 0.8–0.9 of BTC. Fourteen-day native-volume percentile baselines converted at recent VWAP give a roughly 0.86–0.92 tail ratio, an approximation rather than historical-dollar replay. These observations support a conservative independent starting policy, not a claim of statistically optimal thresholds. Liquidation extremes are too sparse to justify lowering the S liquidation floor. No automatic online retuning is introduced.

## Explainability and compatibility

C reason codes distinguish failed amount, percentile, Z and price/directional confirmation checks. An event above its amount floor must never be described as failing that floor merely because its percentile is low. The UI shows policy/threshold evidence and readable limiting reasons. New Discord cards use the same assessment and append policy context within existing fields, respecting Discord's 25-field limit. Missing policy evidence on an old assessment is explicitly historical/legacy; clients must not invent current thresholds for it.

The existing maintenance path may recalculate history with sufficient original evidence. It must not enqueue notifications, reset sent state, or rewrite delivered Discord messages. Expired confirmed assessments retain their recorded policy. Boot cutoff and durable event/alias dedupe remain unchanged.

## Validation and release

Cover configuration failures, exact monetary boundaries, BTC invariance, ETH unit isolation, same-dollar cross-symbol differences, S hard evidence and scoring, truthful reasons, backward JSON compatibility, API/UI propagation, and history/outbox invariants. Run focused existing regression suites and production builds. Release only reviewed task changes atop the active server source, preserving runtime configuration and unrelated services. Retain rollback images/source, verify live build revision, current API evidence, new Discord delivery when naturally triggered, and zero historical enqueue after activation.
