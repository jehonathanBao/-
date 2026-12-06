## R40 期中报表已实际生成并核对 — 2026-10-24

这是原窗口终态之后的一次只读期中观察，不替代最终工程验收。报表仍明确runtimeAccepted=false、finalAcceptanceReport=false、unvalidated、promotionAllowed=false。原R40性能拒绝结果没有被改写，未再次启动原样测试窗口。

独立审查提出的采集器父超时后遗留report子进程问题，已用真实Linux grandchild复现（RED），并通过独立session/process group、保留未回收leader到TERM/KILL结束、取消信号处理及独立GNU timeout兜底修复。隔离Linux10项测试全部通过、无跳过，审查关闭P2。没有修改生产Rust/前端/评级/通知资格。

在原C8协议及运行版本/研究PID守卫下执行既有report CLI：数据库mode=ro/query_only，前后来源守卫通过，没有发送消息。严格10文件/8MiB传输实际获得10文件、2153962字节；本地重新核对文件摘要与JSON/CSV语义。真实回执1/5/15m表3行、真实分层6行、paper horizon45行及案例审计7684行均可读，实际与模拟时钟没有混用。

本次报告内真实消息2条、独立案例2个，其中1个可评价、1个unknown、0个pending。可评价案例没有达到15分钟顺向先达500美元；只有1例且独立日不足，不能由此推断系统总体效果。发送时实际附加新上下文的消息数为0，不用后来重建上下文补入该子集。模拟比较另表，费用/可执行价格缺失，因此利润为空。自然28日尚未成熟，readiness=pending_28_natural_days；coverage完整性仍未证明，缺口和未知保留分母。不能宣称策略优势或迁移评级。

证据目录：`.runtime/btc-trader-context-20261024-r40-report/`。原输入SHA4b1fbfe4db25327fee0a506fb620982ddbe4d09f0d07f55afd0d5eec45d81bc6；GREEN日志SHA31a16e9e6b5522ae14ced5f59dfc46b1f95d208ba5b3a37ab892e770544a2330；实际report.json SHA739610ee9692719b34af91ea0b92c0f56f89c0d8b5941269787852a1b9a9ea61。原始十文件保存在observed-interim/，采集摘要interim-summary.json，独立JSON/CSV核对semantic-reconciliation.json。

工程仍未完成：原新上下文fresh门与producer500ms门失败、原生200%界面验收尚待实际操作、最终工程验收报告仍不能签通过。下一个性能修复应依据R42真实namespace扫描及源读取证据，同时处理全周期必要工作；不能只把扫描耗时改到别的阶段。

## R40 terminal update — 2026-10-24

The original 1800-second, five-client window has completed. Exact owner/runner handles and runner group are absent. Result: **REJECTED, 9/11 original gates passed**, not a performance acceptance. No unchanged retry or deadline relaxation is authorized by this result.

Context HTTP p95/p99=241.56/545.37ms, 1770 fresh and30 stale of1800; existing behavior1800/1800 fresh, p95/p99=170.28/486.18ms; TOF1800/1800 fresh, p95/p99=146.75/354.28ms. All three HTTP error counts are0. Producer observed p95=1038ms against500ms; maximum1775ms. The1800 client observations are not independent producer cycles. Distinct phase evidence contains359 cutoffs:307 published,52 over_budget.

Distinct phase p95: capacity_preflight591ms (nested inside intake608ms), source325ms, archive_read150ms, snapshot139ms, cohort63ms, queue18ms. Do not sum per-phase percentiles or nested capacity and intake. The complete window supports investigating the remaining exact capacity preflight and source acquisition before adding complexity to the small synthetic serialization loop; it does not prove a replacement is correct or faster.

Independent source checks360/360 recorded,359 valid/1 unknown-error, p99 age upper bound1855ms under the original unknown-as-infinity policy. This passes the specified p99 gate, not an all-valid claim. Sampler deltas718 captured/718 persisted, no added overflow/write errors/timeouts/missing slots. Expired history was never marked fresh. Strategy remains unvalidated and promotionAllowed=false.

Evidence: `.runtime/btc-trader-context-20261024-r40-acceptance/terminal-collection.json`, immutable seven-file `terminal-evidence/`, and derived `terminal-phase-summary.json`. Performance SHA256=7ce7556f8dfb9e98cf639b8b45c3c6401aa8638f432a076780f7cca8d59bc752; distinct phases SHA256=713971003075ae0e60dafcf314ff6b9c1f7064ea66910931dadb88f6a514dd7c.

Build cache/resource repair is independently established: same-source optimized release285.492s, exit0/noOOM, peak6.73GiB; the earlier4GiB limit actually OOMed. Imported deployment does not recompile. This is separate from the failed runtime gates above.

The optional interim report collector has NOT run: independent review identified a cancellation/orphan lifecycle issue in its proposed wrapper. Preserve its prepared inputs and close that issue before execution. Native200% browser acceptance and final report reconciliation remain open.

## 2026-10-24 current evidence override: R40 deployed, original full window running

R40 exact source/binary/runtime guards pass after activation; actual backend PID2731431, binary7a109295e57a177cac132d50211842ce697453935f7cf1cb5aeabbb69625ba43. Linux47groups/1158 and Windows571 functional tests pass. Frontend and research identities remain unchanged. The new original1800s window is independently live under owner2734318/start37909813 and runner2734319/start37909837, protocol3fc26aa7f0734d843c6d09861a43dca2d5f710b6880977b53083930e2b779656. Readiness passed25.85s; early5.2s repeated observations still include1066ms producer work, not a performance pass. See `2026-10-24-r40-runtime-window.md`. Terminal performance, native200% UI, report/receipt reconciliation and final requirement audit remain open. The rejected R39 evidence below is historical and retained.

## 2026-10-24 historical evidence override: R39 full window rejected

The original full runtime window has ended:8/11 gates passed, context/behavior freshness and producer500ms gates failed. Actual producerp95=1101ms; no process or probe remains live, exact target/research/input proofs passed. See `2026-10-24-r39-runtime-window.md`; the following dispatch paragraph is historical and is not acceptance.

R39 is activated with binary `583c68da608b5148e89757adaf58c7359485bf2068411d63a5c2c2ac7c8d76c5`; full backend47groups/1147tests passed. The original1800s/five-client acceptance is now running, protocol `f94ad6cc8b52399fe241da28fbccba13b3379bb9d44c5690b685d8ab58c9421e`. Independent /proc checks at1792785977773 verified owner2696007 and runner2696008 alive with exact startTicks; readiness passed but no terminal acceptance result exists. This closes the historical “not started” status only, not any runtime gate. Details and remaining gaps are in `2026-10-23-trader-context-completion-gaps.md`. Historical entries below remain unchanged as evidence. UI native200%, report/receipt reconciliation, final audit and natural strategy validation are not signed off.

## 2026-10-23 R30/R31 当前覆盖（整体未验收）

研究启动修复R30与一核配额R31已真实上线，194源码测试及8资源更新测试通过。唯一完整短窗口25/25不同成功tick，maxage3839ms，零新增采集丢失/写错/超时/缺槽，所有来源/单位/C8/FD身份通过；不代表正式1800秒/5客户端通过。producerp95仍867ms，intake25/25延后，ledgerFailures+24/historyFailures+4；UI200%、报告与真实回执核对未完成。原失败窗口保留。当前根因、发布与测量指纹见`docs/audits/2026-10-23-delivery-delay-root-cause.md`。

## 历史R23覆盖（不代表工程验收通过）

R23实际上线：owner2508571/child2508572终态0，worker2508945，固定24项输入的服务器182项测试通过且无跳过；四源码、服务单元、原协议及真实SQLite句柄均匹配，R38前后端身份健康不变。完整120319ms/25样本仍失败：17成功时点，年龄125–29225ms，4条超过10秒，gaps1188→1189，overflow0；无观察错误，不重跑同版窗口。正式1800秒窗口及中央工具改绑未启动，完整UI/原生200%、最终报告/通知核对仍缺。一次公开API请求200/fresh含2条真实历史Binance合约价路径，但18案例全部expired，不据此签当前方向有效或T4完整通过。详见R23运行证据及完成缺口审计。

## 历史R16覆盖

R16研究容量修复已激活，实际服务器164项通过；R38后端/前端保持原版本与健康状态。完整120400ms/25样本的新鲜度复核失败：年龄最大24320ms、gaps1029→1034；实际FD/来源/unit/C8及进程身份正确。T8持续运行、T9原1800秒11门槛、全UI/原生200%、最终真实报告/通知核对仍未完成。中央验收工具尚未改绑R16或启动窗口。后续历史条目保留为当时证据，当前以完成缺口及容量成本审计为准。

# BTC 交易员信息层：交付核对表

范围：对应 2026-10-20 任务书及 T0–T9 实施计划。工程行为测试、生产运行验收和策略效果是三类独立证据；任何一类通过都不替代另外两类。

2026-10-23 最新覆盖：R38后端/前端已完成实际构建及激活，47组1131项后端、130项相关前端测试通过。R10孤立WAL/SHM已取证并停止；R13修复后同一21文件的服务器161项通过、owned activation实际退出0，外部心跳与真实连接句柄已核对。仍观察到研究准备冲突、预算失败和gaps增加；T8持续运行、T9正式1800秒窗口、完整UI/原生200%、最终生产报告和通知核对尚未完成。不能宣称工程验收通过；下表R9/R10激活与静态容量批准均为历史证据，当前状态见2026-10-23完成缺口及SQLite锁修复记录。

| 任务 | 已接入的交付 | 可复核的主要证据 | 当前限制 |
|---|---|---|---|
| T0 来源与契约 | 独立版本、双时钟、单位和来源身份、空值/真实零分离、只读公共投影 | `tests/trader_context_contract_tests.rs`；`docs/audits/2026-10-20-trader-context-source-contract.md` | 历史缺少的网络接收时间不能恢复；匿名成交不能识别账户 |
| T1 快照与读取 | 单后台生产、只读缓存 GET、独立历史时钟、预算/到期/跳轮诊断 | `tests/trader_context_snapshot_tests.rs`、`trader_context_runtime_tests.rs`、`trader_context_routes_tests.rs`；正式运行窗口记录 | 最终 30 分钟性能验收仍待通过；短时恢复不算窗口通过 |
| T2 价格控制权 | 同窗主动买卖名义量、净差、价格响应、事前同口径基准 | `tests/trader_context_pressure_tests.rs` | 少于 200 个有效同口径样本不输出分位；推进弱不能单独称作吸筹 |
| T3 结构与时机 | 冻结事前区间、真实成交 VWAP、复用接受/失效、首见和当前距离分离、观察条件状态 | `tests/trader_context_structure_tests.rs`、`trader_context_opportunity_tests.rs`；既有 execution process 回归 | 缺真实分价成交量不画密集区；空间比不是预期收益；未知费用不计算净利润；结构采样槽覆盖、样本数和最大间隔已接入 DTO/页面及较长窗口回归；本地完成，尚未随通过验收的版本上线 |
| T4 市场背景 | 同窗可比来源、OI 规格、费率类型/周期、采样强平及来源年龄 | `tests/trader_context_confluence_tests.rs`；实际来源检查 | 当前持久化原始成交流仅确认 Binance 合约；现货告警不能替代完整同窗现货成交；既有 Binance 公共价格事件 → 有界采样 → SQL 提交见证 → 激活围栏 → 同窗只读响应已接入R38发布。真实时钟到案例/API的合成测试通过；其他未观测来源仍unknown。生产内容、稳定时效与正式窗口仍待验证，不据部署即签链路验收 |
| T5 网页 | 方向压力、价格支持、位置/时机、失效参考、支持/反证、时间及可展开过程 | 前端 `TraderContextApi.test.js`、`TraderContextPanel.test.jsx`、`ContractWhaleMonitor.test.jsx`；构建及人工检查 | 200% 内容缩放已检查，浏览器原生 200% 缩放未覆盖；最终生产截图待收集 |
| T6 真实结果账本 | 真实平台消息唯一身份、冻结回执参考、独立 1/5/15 分钟方向结果、覆盖和未知分母 | `tests/trader_context_outcome_tests.rs`、`trader_context_delivery_runtime_tests.rs`；旧行为/TOF 结果回归 | 排队、dry-run 和模拟不算送达；无法确定顺逆首次顺序时不算方向成功 |
| T7 通知闭环 | 合格原通知追加新鲜解释；只更新经验证的原成功消息；未知更新不盲目重试 | `tests/trader_context_discord_tests.rs`；既有通知、候选、去重及 ETH 回归 | BTC B/A/S/C、ETH、山寨现行推送资格保持；自然新消息的外部端到端覆盖以实际出现为准 |
| T8 前向研究 | 固定28日协议、实时预算/拒绝、真实与模拟分离、共同预算基准、组件诊断和固定窗口漏报 | `scripts/test_behavior_trader_context.py`及容量/期限/分类回归；实际冻结发布、导出校验 | R10已激活，150项本地及服务器测试通过，原28日协议未重置；R9持续心跳检查失败，R10正在分类原因。真实最终报告和持续新鲜性仍待验收，不能拿自然样本尚未成熟掩盖工程缺口。等数量比较不是因果试验；不自动迁移评级或推送；继续unvalidated |
| T9 同步与验收 | 权威服务器来源的小范围发布、隔离构建、配置/其他服务保护、镜像及程序哈希、逐层恢复 | R38最终构建/激活及R9/R10冻结manifest、真实退出码和运行记录 | R38后端/前端已真实上线，后端47组1131项及相关前端130项通过。研究R10已按三文件回退边界激活，但持续运行未验收；正式1800秒窗口尚未启动，完整UI/原生200%、真实报告和通知核对仍待完成。R35及后续失败实验完整保留，不拼窗、不放宽原门槛 |

## 必须保留的反例

- 大成交但价格反向、买卖平衡、缺被动配对时，不输出有效推进或主力身份结论。
- 未来或迟到证据不能改写过去快照、首次发现、原评级或真实回执参考。
- 缺结构、方向未确认、价格过期、来源错配时，撤销对应强结论；不能使用零、无限空间或相邻案例补齐。
- B 与 A/S 的真实送达各有独立时钟；编辑原消息不增加样本，不重置锚点；C 不新发。
- 总振幅达到 500 美元不能替代顺向先触及 500 美元；缺覆盖、未知顺序、缺成本分别披露。
- 自启动历史错误与正式窗口新增错误分开；最终全部入库不能抹去窗口内发生的写超时。
- 所有失败窗口完整保留；不拼接、挑选或在看到结果后放宽门槛。

## 正式运行门槛

固定 1800 秒、5 客户端每 5 秒轮询。新旧主接口全部新鲜、零跳周期、零 HTTP 错误；响应 p95 不超过 300ms、p99 不超过 800ms。独立价格源按任务书第9节统计年龄 p99≤10秒，360条检查中的错误、缺失和非法值均作为正无穷保留在分母；原“每条≤10秒且无查询错误”的更严格结果另列，不替换任何已拒绝窗口；采样总量可对账，无新增溢出、写错误、写超时或缺槽。上下文后台生产 p95 不超过 500ms，1 秒预算到期按原协议中止/降级；历史及 TOF 对照降级另列，不能据主接口通过宣称全站健康。

最终版本、实际测试数、运行数据和恢复顺序以 `docs/reports/2026-10-21-btc-trader-context-delivery.md` 为准。本表不构成提前验收。

历史证据保留：r17本地692项/服务器936项及构建通过，健康同步；945.34秒正式窗口因5次上下文陈旧被拒绝，旧行为950次全新鲜，378条采样对账且无新增写错误。失败已停止归档，后续修复及最终验收待完成。以上为r17当时记录，不代表当前版本通过。
