## R40 期中报表已实际生成并核对 — 2026-10-24

这是原窗口终态之后的一次只读期中观察，不替代最终工程验收。报表仍明确runtimeAccepted=false、finalAcceptanceReport=false、unvalidated、promotionAllowed=false。原R40性能拒绝结果没有被改写，未再次启动原样测试窗口。

独立审查提出的采集器父超时后遗留report子进程问题，已用真实Linux grandchild复现（RED），并通过独立session/process group、保留未回收leader到TERM/KILL结束、取消信号处理及独立GNU timeout兜底修复。隔离Linux10项测试全部通过、无跳过，审查关闭P2。没有修改生产Rust/前端/评级/通知资格。

在原C8协议及运行版本/研究PID守卫下执行既有report CLI：数据库mode=ro/query_only，前后来源守卫通过，没有发送消息。严格10文件/8MiB传输实际获得10文件、2153962字节；本地重新核对文件摘要与JSON/CSV语义。真实回执1/5/15m表3行、真实分层6行、paper horizon45行及案例审计7684行均可读，实际与模拟时钟没有混用。

本次报告内真实消息2条、独立案例2个，其中1个可评价、1个unknown、0个pending。可评价案例没有达到15分钟顺向先达500美元；只有1例且独立日不足，不能由此推断系统总体效果。发送时实际附加新上下文的消息数为0，不用后来重建上下文补入该子集。模拟比较另表，费用/可执行价格缺失，因此利润为空。自然28日尚未成熟，readiness=pending_28_natural_days；coverage完整性仍未证明，缺口和未知保留分母。不能宣称策略优势或迁移评级。

证据目录：`.runtime/btc-trader-context-20261024-r40-report/`。原输入SHA4b1fbfe4db25327fee0a506fb620982ddbe4d09f0d07f55afd0d5eec45d81bc6；GREEN日志SHA31a16e9e6b5522ae14ced5f59dfc46b1f95d208ba5b3a37ab892e770544a2330；实际report.json SHA739610ee9692719b34af91ea0b92c0f56f89c0d8b5941269787852a1b9a9ea61。原始十文件保存在observed-interim/，采集摘要interim-summary.json，独立JSON/CSV核对semantic-reconciliation.json。

工程仍未完成：原新上下文fresh门与producer500ms门失败、原生200%界面验收尚待实际操作、最终工程验收报告仍不能签通过。下一个性能修复应依据R42真实namespace扫描及源读取证据，同时处理全周期必要工作；不能只把扫描耗时改到别的阶段。

# R39 report reconciliation readiness

This is a local readiness audit, not a production report or acceptance result. No report command, database read, notification or production change was made by these checks. Current checkpoint: the R39 full window is terminal and rejected (three failed gates), while R40 functional regressions pass locally and its release artifact is pending. The historical partial-window paragraphs below are retained as prior observations, not current process status. A new report collector must bind the actually accepted future version; neither the rejected R39 window nor an undeployed R40 test result authorizes a final engineering acceptance report.

## Verified local checks

On 2026-10-24, the existing report export suite passed5 tests and the report requirements suite passed7 tests. The artifact integrity suite passed4 tests; transport discovery passed8 tests, including the same4 imported integrity tests. Thus20 distinct tests passed, with24 test executions, not24 independent scenarios.

Coverage includes actual ACK-relative observed wait, all60/300/900-second persisted horizons, unknown identity preserving message denominators while disabling unsupported ratios, first-candidate cohort retention, future results remaining pending, public-field masking, exact ten-file artifact scope, hashes/size limits, and preserving a competing destination. Synthetic CLI exports prove engineering behavior only; no synthetic record was sent to Discord or treated as a real receipt.

## Current collection gap

`.runtime/btc-trader-context-20261020/collect-r38-final.py` correctly rejects a current R39 collection: it pins R38 acceptance, R38 target and runtime contract, research R9 inputs, the former unit hash and prior worker files. Do not disable these assertions, overwrite old acceptance files or substitute a current health result. It remains historical, fail-closed evidence.

A new collector must consume the terminal R39 owner result, original eleven-gate result and exact process/target proof; independently reconcile the current release/build source and47-group1147-test record, unchanged frontend, reviewed R30/R31 research guard, original immutable C8 protocol and current worker/source/unit pins. Only after that may it run one bounded read-only report into a new owned destination, verify all ten files against the strict existing integrity/transport checks, and publish public aggregates. The existing report itself must retain unvalidated/no-promotion and pending/unknown denominators. Actual receipt identity reconciliation must not expose message/channel IDs or raw payloads.

The current full runtime window is still running. Its partial130.08-second sample at1792786068628 already shows producerp95=1024ms against the unchanged500ms target, overBudget+3, writeSkipped+4 and at least one nonfresh context response. These are preliminary adverse evidence, not a completed window. HTTP response p95 was185.25ms(context)/111.81ms(behavior), with no observed HTTP errors in135 requests per route. This demonstrates why fast cached reads cannot substitute for producer freshness/performance. Keep the original window intact to collect its final denominators and phase observations; do not promote a final report on these partial results.

Evidence: `.runtime/btc-trader-context-20261024-r39-acceptance/partial-observation-report-audit.json`. Both exact owner2696007 and runner2696008 were verified live through `/proc` at that observation. Runtime performance, native200% UI, final report/receipt audit and full T0–T9 acceptance remain open. Natural28day strategy evidence remains pending/unvalidated.
