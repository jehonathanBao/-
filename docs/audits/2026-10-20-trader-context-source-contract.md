# Trader context v1 来源与安全契约

状态：T0–T8 工程实现已接入，T9 运行性能验收仍在进行。下列基线和阶段取证保留采样当时语义；最新发布与验收状态见 `docs/reports/2026-10-21-btc-trader-context-delivery.md`。策略效果仍为 unvalidated。

## 当前基线

- 用户明确授权按任务书顺序开发、完成后同步服务器；原分支 `codex/main-force-behavior-v4`，原有修改保留，不自动提交。
- 前驱发布 `btc-candidate-alert-20261020-r1`。已重新导出 774 个公共源文件并记录逐文件哈希（压缩归档 1,613,630 字节）到忽略的任务目录，服务器配置/环境及凭据不导出。
- `behavior_process_route` 当前每次 GET 都读取 4 小时来源、2 小时价格、重建 V2 过程并读取数个汇总。HTTP 2 秒期限并不能取消实际 blocking 计算；并发请求重复此项成本。T1 使用后台单一快照，分别测量读取、计算、提交和发布，不通过扩大超时掩盖成本。

## 来源矩阵

| 输入 | 真实来源 | 可观察信息 | 不能推断的信息 |
| --- | --- | --- | --- |
| 主动成交与方向 | 已接通公共合约逐笔聚合、已有闭合 bucket/FlowWindow | BTC/USD 执行买卖量、成交时间和窗口 | 账户、真实庄家身份、新增资金、完整盘口 OFI |
| 价格路径 | `tof_alert_price_observations` 的 BTC composite mid | source/received 双时钟及真实采样点 | 可执行价格、完整 tick 路径、采样间隙内先后 |
| 既有行为来源 | `contract_whale_signals_history`、`contract_execution_shadow_sources` | 原始不可变来源身份和事件时间 | 两张表未记录的原始网络接收时刻 |
| 行为层首次可知 | 真实后台首次读取/观测及既有审计首次时间 | 此信息层当时已经知道该来源 | 原始交易所网络时延；不能用 source.ts 冒充 receivedAt |
| 行为评级 | 自身来源、canonical version、cutoff 匹配的评级证据 | 事件时点匿名行为证据成熟度 | 胜率、未来空间、当前仍然有效的方向 |
| 当前价格验证 | `ExecutionProcess.market_validation` | 冻结事前边界、实际闭合样本、接受/失效 | 已验证的盈利策略、任意时刻都可沿用的方向 |
| 盘口/被动配对 | 已有 passive execution/discovery | 实际配对成交与可见补量 | 缺失序列下的完整撤单、账户挂单意图 |
| 现货/OI/费率/强平 | 已接通、各自有时间及规格的公共来源 | 独立市场背景和采样范围 | 全市场覆盖、同一主体建仓、缺失来源等于零 |
| Discord 效果锚点 | 平台成功响应及本地实际收到回执的时间 | 实际消息身份与本地确认时间 | 用户设备已读、排队即送达、模拟基准真实回执 |

## 强制规则

1. 新信息层独立版本 `trader_context_v1`，只读 true、analysisOnly true、executionEnabled false；预测为 unvalidated。
2. BTC B 候选、A/S 确认/增强、C 不新推；ETH和山寨现行政策保留；不补发历史。
3. 每项事实保留 source/knownAt/来源/单位。缺原始 receive 时间的历史来源使用此层实际观测时间并明确 observed-in-context 语义，不声称恢复原始 receive。
4. 事实 sourceAt 和 knownAt 都不能晚于其证据截点；迟到输入只影响后来快照。首次与真实回执锚点不可改写。
5. GET 不扫历史、不重算、不写库、不发送消息；陈旧快照不以请求时间续期。
6. 当前价格超过10秒、快照超过15秒或自身有效期时降级。无有效参考价不展示强方向或结构空间。
7. 原事件字母与当前价格支持分别输出；V1/V2关联必须有真实共同sourceEventId，不能借用峰值、邻近案例或其他市场证据。
8. 数值必须有限；缺失/null和真实0分开；零分母、未来时钟、币种/市场/单位错配均明确不可用。
9. 公共接口不输出源payload、原始接收者ID、webhook、令牌或任何账户/执行入口。
10. 当前/后续测试只使用隔离临时库与关闭公共连接的显式配置；不加载工作区 `.env` 作为运行夹具，不发送测试Discord。

## T1 运行基线（只读）

证据：忽略目录 `runtime-before.json`，采样 1792510241142 ms。

- 前后端镜像身份与前驱发布一致，均 healthy，重启 0；只读及禁止启动历史补发均保持。
- 旧行为 GET：HTTP 200，但 dataState=storage_unavailable / storage_read_unavailable，耗时 2306.22 ms。TOF GET 同期 fresh，10.36 ms；不能据此宣称数据库整体不可用。
- shadow 4h 为 370 条 / 3,930,990 payload bytes，单次有界源读取 965.23 ms。实际查询计划使用 idx_execution_shadow_time_id；不靠重复加相同索引处理。
- 近 5 分钟真实参考价格 119 行，最新年龄 878 ms，最大间隙 5130 ms。采样累计 945 captured=945 persisted，但有既往 2 writeErrors/2 timeouts、max queue 8843 ms；累计指标不等于本次新故障。
- 代码证据：GET 另重建执行过程并扫描最多 20,000 条诊断 JSON；HTTP 超时不能终止这些 blocking 工作，4 个并发槽也不能消除重复成本。先迁移到后台快照，再用相同观测口径测改后结果；本次单样本不构成因果 A/B。
- 两次早期端口探测返回 HTTPError，未使用正式前端代理路径，属于无效 API 性能样本，不能纳入延迟基线。

## T0 测试证据

隔离显式配置下，新路由先返回404（业务红灯），实现后 disabled 契约测试1/1通过。测试未启动外部连接或推送。缺失/null、有限值及未来可知时刻用例继续补齐。

## 字段级适配约束

- 执行窗口：`ContractWhaleSignal.exchanges[].buy_volume_btc / sell_volume_btc` 单位 BTC；`buy_notional_usd / sell_notional_usd` 单位 USD。不得由净 BTC 乘单一均价伪造实际买卖名义量。源窗口由 source.ts 和 window_sec 定义，窗口内原始接收时间未持久化的部分标记 context_first_observed，不能恢复网络延迟。
- 公共价格：`tof_alert_price_observations(reference_source, source_ts_ms, received_at_ms, price)`，仅 monitor_btc_composite_mid，单位 USD。已有 `load_execution_prices` 丢弃 received_at_ms；新上下文必须使用保留双时钟的单独适配，不改变旧结果版本。
- V2：`MarketValidation.prior_low_usd / prior_high_usd / boundary_frozen_at_ms / follow_threshold_pct / validated_at_ms / latest_price_at_ms / valid_until_ms`。阈值单位 pct（百分比），换算为距离时除以100；接受/回区间由原模块提供。`ExecutionProcess.process.source_event_ids` 与 V1 的真实交集才能关联，不按相近时间拼接。
- OI：`ContractOiSnapshot.oi_btc` 是经过原有合约规格换算的 BTC，`oi_notional_usd` 另列USD；ct_val_available=false 时不能将缺合约转换的数值并入。快照仅ts，未留原接收时间时按本信息层首次可知披露。
- 费率：旧 `ContractFundingSnapshot.funding_rate` 只有快照ts、venue、symbol与比率，不能凭此认定是已结算费率或擅定8h周期。若上游类型/周期证据缺失，字段说明 unknown，不能编造结算变化。
- 参考价格补充流保留 `ContractReferencePriceSnapshot.event_time_ms / received_at_ms / price_source`。这是参考价格，不能替代成交价或盘口完整事件。
- 当前历史层未提供真实price-level成交分布；新卡明确不可用，不以均价分桶画成交密集区。

## 当前测试进展

- 快照有效期测试先出现2个业务断言失败：未能发布有效观测（发布脚手架仅拒绝）；现正在运行实现后的回归。
- 已有行为 GET 的新增回归先失败：未启动后台观测却返回 fresh；另外8个原同组用例通过。修复把唯一计算入口移入后台，GET只读缓存；初始化之前返回 snapshot_not_observed。

## 结构数据依赖与采集边界

实际 `tof_alert_outcome::PRICE_RETENTION_MS=7_200_000`，公共参考路径只保留2小时。闭合5/15/60分钟可在足够连续采样时计算观察区间；前一UTC自然日不能从这2小时恢复。T3/T6需要独立、受研究250MiB总预算约束的公共价格留存（建议48小时，保留原source/received双时钟），或使用已有真实且有覆盖证据的历史源；旧TOF价格保留和结果版本不变。采集满之前前一日层级明确history_insufficient，不由当前范围代替。

独立缓存审查列出的三项P1（expiry续期、preboot坏历史耦合、显示持有研究busy）及服务器时钟P2已进入反例回归。新增cache后台任务独立busy、不排队并计数，发布预算1秒；源cutoff不会因显示构建完成而延长。仍需补齐blocking队列等待时钟和独立busy阻塞测试，再签T1。

## 来源保留期进一步核查（2026-10-21）

2小时仅指BTC composite mid结果路径。现有config默认contract_flow_1s/OI/funding保留14日、contract_reference_prices_1m保留400日；必须核实实际运行配置及数据覆盖后再使用，不能从默认值假定已有完整历史。reference价格的mark/index/futures_last/spot_last是分钟参考，并非完整mid路径或日内实际极值，不可伪造完整前日高低。参考历史/实际OHLC可以作为独立、明确来源的结构输入；若不具备所需覆盖则该层级 unavailable。

contract_flow_1s.created_at在upsert时记录实际本地持久时间，后续修订会更新。可作为“此版本已持久可知”的时钟约束，但不是原始网络received；不能拿source bucket timestamp代替它。压力基准必须保证原买卖名义量与同口径mid参考，不能用mark/last/candle均价混配成composite mid效率。少于200个有效同方向同窗样本继续insufficient_samples。

## 2026-10-21 T4 live source inspection

Read-only inspection in `.runtime/btc-trader-context-20261020/t4-public-source-probe.json` confirms the already enabled aggregate funding service publishes raw per-venue rate, actual interval hours, source time, next scheduled funding time and aggregate observation time. The new context adapter must use that observation time conservatively as knowledge time; it is not the lost network receipt time. Current observations must not be called settled rates. No new funding collector or initializer is required.

The legacy reference-price collector is not a continuous same-venue mid path: it stores local-clock last-price samples and minute revisions. Its source/received clocks and price basis must not be relabelled as a verified continuous exchange mid. Missing or incomparable per-venue price response remains explicitly unavailable; composite-mid pressure response uses the separately archived real composite observation path.
