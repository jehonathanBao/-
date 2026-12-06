# Review Verdict: REQUEST CHANGES

# 合约主导资金监控：服务器核心审计与优化方案

审计日期：2026-09-07，证据采集约北京时间 13:26–13:50。范围：服务器实际运行状态、部署目录源码、配置、只读数据库、评级与通知主链路。目标：更早、更可靠地发现疑似大资金合约交易行为，而不是制造更多 A/S 或预测涨跌的确定性。

本次没有修改生产源码、配置、数据库业务记录，没有重启、部署、推送 Git 或发送测试通知。只在本机保存审计材料，并执行隔离的缺陷复现。

## 一、结论摘要

现有系统已有成交聚合、OI、行为分类、事件评级、轨迹、多个预测周期、历史验证和 Discord 通知框架，适合继续改进。但几个模块的输入、时间和评级口径没有贯通。

最重要的结论：**现在既有“真信号被门槛挡住”的问题，也有“证据不足却解释成主力行为”的问题。优先修正证据与评级链路，再增强识别模型。**

- 页面主评级使用 V4.2，筛选和实际通知路径仍受 V3 控制；单 Binance 模式与多交易所确认门槛相冲突。
- 保留的 323 条信号全部带短期波动率缺失标记，持久化现货确认分全部为 0；不能把页面临时补充的数据视为生产评估已使用的数据。
- 清算表 0 行，但采集状态函数固定返回 ready；缺失的清算证据又容易被当作“不是清算、因此是主力”。
- 空头收益方向重复取反，参考价格选择和历史时点存在错误，验证样本重复累计。这些会污染评级依据和效果统计。
- 323 条持久化轨迹都是单动作，却能生成“连续吸筹/派发”描述；当前不能据此声称已经识别同一主力持续交易。

审计结论不等于关闭服务建议。建议保留监控、历史记录和只读展示；在修复并验证前，不将当前胜率、资金归因百分比或“确认”标签当作可靠交易依据。

## 二、服务器基准与证据边界

| 项目 | 实测结果 |
|---|---|
| 部署目录 | `/opt/toxic-order-monitor-rs`，当前不含 `.git` |
| 后端运行镜像 | `sha256:4b0c1625e108bcda2c4169381b6dc51345a3cb2af5555481da09d0d0aace1646` |
| 运行二进制 SHA-256 | `c516e040e2219580f8205f21619f1261bc57bb7e6f9da0660ee7917c3526ae59` |
| 构建上下文内留存二进制 SHA-256 | `471a0e7728c6a0f2862b53c03a057e9d50e71ae605ca66d14928bbb91bf3bed8`，与运行文件不同 |
| 版本可追溯性 | 镜像没有源码 revision 标签；不能证明磁盘源码与运行二进制逐一对应 |
| 服务状态 | 后端、前端均 healthy；`/healthz`、`/readyz` 均 HTTP 200 |
| 数据模式 | 当前 Binance-only；合约监控启用；L2 深度未启用 |
| 本次操作边界 | 只读诊断，未开启任何下单、交易或资金操作 |
| 本地工作区 | `codex/main-force-behavior-v4`，ahead 2；原有未跟踪计划文件保持不动 |

源码证据来自服务器下载快照，**不是本地旧分支**：[服务器源码快照](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot)。源码问题按“服务器目录源码”表述；有 API/数据库交叉验证的另行列明。二进制哈希不同不能单独证明源码版本不同，也不能据此忽略运行数据中的问题。

数据库实测摘要：

| 指标 | 结果及解释 |
|---|---|
| 保留信号 | 323 条，BTC 118、ETH 205；UTC 2026-08-28 07:06:35 至 2026-09-06 23:46:56，不代表全部历史行情 |
| 短期波动率证据 | 323/323 为 `micro_volatility_stale`，样本数均 0 |
| 持久化现货确认 | 323/323 的确认分未大于 0，不等于市场上没有现货交易 |
| 持久化行为轨迹 | 323/323 仅 1 个动作，持续时间 0 |
| 清算数据表 | `contract_liquidation_1s` 为 0 行；不能将其解释为市场清算量为 0 |
| OI | BTC、ETH 各约 57,627 条，最新采样时间接近采集时点 |
| V3.2 评估 | 156 条：116 条基线不足、39 条确认来源不足、1 条已确认但仅 C；不同于原始信号条数 |
| V4.2 预测 | 223 条，A 9、B 65、C 149、S 0；API 表示 productionReady=false |
| V4.2 已关闭周期结果 | 876 条，均为 dataQuality=70；这是事件×周期的行数，不是 876 个独立事件 |
| 参考价格验证 | 仅 11/876 的结果同时满足参考价格条件，约 1.26%；865/876 有参考价回退标记 |
| 通知记录 | 323 条信号均 eligible=0、sent=0，合约监控 outbox 和 V4.2 门控状态表为空；不据此推断现货或其他通知渠道未发送 |

## 三、风险分布

| 核心部分 | 主要风险 | 优先级 |
|---|---|---|
| 评级与通知 | 页面、筛选、推送使用不同版本；单源模式过不了多源门槛 | P1 |
| 输入证据 | 波动率、现货确认、清算状态未形成一致的生产快照 | P1 |
| 行为解释 | 单点推断持续主力，缺失被误作零值，价格验证替代行为验证 | P1 |
| 效果验证 | 空头方向、参考价、时间泄漏、重复样本、虚假覆盖率 | P1 |
| 增量计算 | 高频重复回扫长窗口，负载随历史信号数量增加 | P2 |
| 部署追溯 | 运行程序无法对应一个明确源码修订 | P2 |

本次未发现或验证资金执行类 P0；这不代表完成了全项目安全审计。

## 四、核心发现

### P1-1：评级没有真正统一，通知存在无法满足的门槛组合

**证据：**

- [服务器配置](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/config/default.toml:183)：V3 enabled=true、shadow_mode=false、min_confirmed_sources=2；V4.2 也启用。
- [确认来源生成](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/persistence.rs:530)：来源按交易所去重，Binance 的现货、OI 并不会自动算成第二家合约交易所。
- [V3 前置门槛](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/impact_grade.rs:340)：来源不足即证据不足，尚未进入 A/S 计算。
- [生产通知选择](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/app.rs:1960)、[outbox 选择](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/app.rs:2001)：非 shadow 的 V3 仍控制推送，V4.2 门控在另一分支。
- [页面评级](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/toxic-order-monitor/src/components/ContractWhaleMonitor.jsx:5279)优先显示 V4.2，而[最终事件筛选](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/api/final_event_routes.rs:49)仍选择 V3 grade_version。
- [质量评分](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/api/contract_whale_routes.rs:4455)：单个活跃交易所为 70；[V4.2 正式放行](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/impact_v4_2_gate.rs:201)需要平均质量至少 75。V4.2 S 也需要质量至少 75。

**影响：** 当前新产生的单 Binance 事件既可能被旧 V3 多源门槛阻断，即使接通 V4.2 正式门控，也会遇到 70<75 的结构性卡点。积累更多同质量样本不能解决。页面有 A，不代表该事件能通过实际推送条件。数据库 39 个“来源不足”、所有保留信号未获推送资格，与此一致。

**修复方案：** 统一一个带版本的最终事件评估对象，页面、查询筛选、历史、Discord 均读取它；将“源内质量”和“跨交易所覆盖”拆开，前者由完整率、新鲜度、时序、缺口决定。不能简单把 min_confirmed_sources 改成 1 后直接上线；应同时验证单源模式质量定义、评级与通知规则的一致性。

**验收：** 同一 event_id 在 API、页面、筛选结果、Discord 的等级与版本完全一致；构造合法高质量 Binance-only 事件可以进入候选评估，缺失/过期数据仍不能放行。置信度：高，源码+配置+运行数据交叉支持。

### P1-2：生产信号使用缺省证据，页面补充不等于检测器已使用

**证据：** [生产入口](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/app.rs:1897)调用的[窗口构建器](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/api/contract_whale_routes.rs:4194)直接设置 `micro_volatility: Default::default()`，没有使用[已有波动率计算](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/aggregator.rs:253)。现货确认在[检测器初始化](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/detector.rs:310)也是默认值，实际赋值出现在[响应装饰层](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/api/contract_whale_routes.rs:1883)。预测校准读取的是已持久化信号。

**影响：** 323 条保留信号均无有效波动率样本，323 条持久化现货确认均未得到正分。行为评估遇到 evidence_degraded 又将置信度[压到不高于 49](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/behavior_assessment.rs:180)。这会削弱动态阈值和证据确认，不能归因于“行情本身不够强”。

同时，[清算采集健康函数](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/collector_binance.rs:32)固定返回 ready，但清算表为 0 行。现有材料不足以定位是连接、订阅、解析、写入还是留存问题；不能凭 0 行断言具体原因。

**修复方案：** 检测前构建唯一、不可变的证据快照，包含 event_time、received_at、freshness、coverage、source、availability。采集状态分为 connected、healthy、stale、unknown；清算还需区分“订阅健康且无事件”与“未知/未采到”。现货和 OI 必须按事件时点对齐，不能用查询时的当前行情改写旧事件。

**验收：** 生产入口与离线回放的同一输入生成相同快照；注入过期/缺失 OI、现货和清算，统一输出 unknown/降级，不能自动当作零；恢复数据后按新事件恢复。置信度：高；清算空表的具体采集根因待专项诊断。

### P1-3：当前“主力交易”归因超出了证据，轨迹与确认语义不可靠

**证据：**

- [归因计算](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/detector.rs:427)将 whale_pct 设为 `1-forced_pct-retail_pct`。在清算缺失被当成 0 时，剩余量自然大多成为“主力”。这是启发式残差，不是真实主力成交占比。
- [单点轨迹](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/trajectory.rs:102)只要买压超过卖压，就可能标记 accumulation；[文案](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/trajectory.rs:235)随后称“连续买方压力”“主力分批吸筹”。全部 323 条保留轨迹只有 1 动作、0 持续时间；隔离测试已复现单买入动作返回 accumulation。
- [确认规则](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/behavior_assessment.rs:220)声称需要价格、OI、现货/合约一致，但[后验确认函数](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/behavior_assessment.rs:234)只检查价格 markout；没有再次核对那些证据。

**影响：** 主动买压可能来自新多仓、空头平仓、强平或其他市场参与者；涨了之后也只能证明价格延续，不能反向证明最初就是主力建仓。

**修复方案：** 将确定事实、行为假设、后续验证分开。缺失归因保留 unknown，启发式分数不得写成真实资金百分比。单点称“大额主动买压”；多个不重复动作、足够持续时间且证据相符后，才称“疑似持续建仓”。价格延续验证和行为确认使用不同字段。

**验收：** 单点不能称分批吸筹；买压+OI下降不能直接认定新多建仓；清算未知不能输出已确认主动主力占比；价格单独上涨不能将缺失证据的行为确认。置信度：高。

公开数据能力边界：Binance 公开成交数据没有其他交易者的账户持仓身份，系统可以识别“疑似主导交易行为”，不能证明属于某个真实账户，也不能把市场 OI 增加全部分配给主动买方。Binance 官方连接器亦说明 forceOrder 是按每币种 1000ms 保留最新清算订单的快照，而非全量清算流水；因此观测清算量必须标为采样观测量，不宜计算精确资金占比。[Binance 官方连接器说明](https://github.com/binance/binance-futures-connector-python/blob/main/binance/websocket/um_futures/websocket_client.py)

### P1-4：空头结果的符号在模型和门控中重复反转

**证据：** [结果计算](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/impact_forecast.rs:411)已经将价格收益乘以方向，因此 signed_markout>0 对多空都代表方向正确；[门控](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/impact_v4_2_gate.rs:103)却认为 bearish 需 markout<0 才成功。[混合模型](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/impact_v4_2.rs:135)又给空头模型中位数加负号，再与已签名的历史收益直接混合。

**实测案例：** BTC bearish 事件，入场参考价 77,329.07249，15 分钟后 77,190.32824，signedMarkout=+17.94206 bps，原结果 followThrough=true，但门控成功函数返回 false。

**复现：** 相同强度的多/空测试，模型签名中位数分别约 +19.635/-19.635 bps；空头成功用例失败，多头对照用例通过。

**修复方案：** 明确 raw_price_return_bps 与 direction_aligned_return_bps 两种类型/字段；校准、成本扣除、胜负判断只使用后者，展示价格方向时才转换一次。

**验收：** 多空镜像行情的方向正确率、成本后收益、分位数和评级应一致；只有展示的价格涨跌方向相反。置信度：高，源码隔离复现+服务器真实事件。

### P1-5：参考价格优先级失效，并存在历史时间泄漏

**证据：** [参考路径](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/impact_forecast.rs:892)先按分钟放入 index/mark，再插入秒级成交 VWAP；[选择器](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/impact_forecast.rs:933)只取最近时间，秒级 VWAP 经常压过仍在有效期的首选参考价。数据库 865/876 个 V4.2 结果有 ref_price_fallback 标记。

[历史采集](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/collector_binance.rs:228)把 K 线收盘价存入开盘分钟桶，同时记录实际 close_ts；参考路径只看 ts_bucket、不看 event_time_ms。于是 60,000ms 桶中 119,999ms 才知道的收盘价，可能在 90,000ms 的历史事件处已被使用。隔离测试已复现。入场价还有向未来找最近点的 fallback。

**影响：** 指数/标记价格覆盖不足和历史回放前视都会污染统计；尚不能量化它们对实际收益统计偏差的具体大小。

**修复方案：** 按实际可知时间实施 as-of 对齐，入场禁止未来价格；优先源按相同时间粒度、明确容忍时延选择，回退必须显式降级。历史重建与真实当时可用的数据分轨保存，不允许回填收盘价改写实盘触发时的证据。

**验收：** 上述未来收盘价不可用；首选 index/mark 有效时不会被秒级 VWAP 静默替代；晚到数据不改变已冻结的触发快照。置信度：高，两个隔离测试已复现，覆盖问题有数据库佐证。

### P1-6：校准重复累计样本，覆盖率与门控时间边界不真实

**证据：**

- [加载历史](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/app.rs:1420)后循环重算近期旧事件，又[追加到同一 history](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/app.rs:1509)，混合模型没有按 event/episode/horizon 去重。最新 ETH 15m 预测 rawSampleCount=182，但该时点已成熟的 V4.1 数据库独立事件只有 155；BTC 对应为 67 对 64。
- [门控覆盖率](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/impact_v4_2_gate.rs:193)有样本就返回 1.0；分母没有包含应完成但缺失的候选事件。
- [价格路径覆盖](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/impact_forecast.rs:472)用可能含秒级点的数量除以期望分钟数。大量秒级点集中于短片段也能表现为满覆盖。
- [门控历史查询](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/contract_whale_monitor/impact_v4_2_gate.rs:118)限制 event_ts 早于当前事件，却未要求其完整预测周期在当时已关闭；历史重评时可能使用当时尚未知晓的结果。相比之下，混合预测 valid_prior 已有周期关闭条件，应保留并扩展。

**修复方案：** 一个独立 episode、一个 horizon、一个 outcome_version 只计一次；分离候选、成熟、有效、降级、缺失样本。覆盖率按“有效已关闭/应已关闭”计算，价格覆盖按唯一时间槽计算。统一截至时点，按 episode 分组做滚动训练/验证，避免相邻重叠事件跨训练测试边界。

**验收：** 同一批数据执行 1 次和 10 次，独立样本数/权重/预测结果不变；复制一个事件的 5/15/60 秒信号不增加独立样本；缺失 20% 应成熟结果时覆盖率为 80%；未成熟结果不能参与当时门控。置信度：高；未来结果在门控上的实际历史影响尚未回放量化。

### P2-1：校准循环重复扫描长窗口，扩展成本高

[校准周期](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/snapshot/src/app.rs:1311)每 2 秒触发；对近期事件分别读取事件前 4 小时至后 24 小时范围的逐秒流、参考价、OI、资金费率等，再重算与写回。数据库已约 3.6 GiB。

这是可由源码确认的负载放大风险，不代表本次测得接口已经卡顿。当前健康接口正常，未执行生产压力测试。

**优化：** 以事件×到期周期为队列增量计算，已完成且输入版本不变的不重算；合并同币种公共价格区间读取，缓存短窗特征，分别记录采集延迟、检测延迟、队列等待和写入耗时。验收比较同一离线数据下结果一致性及 P95/P99 耗时、读取行数。

### P2-2：运行版本缺少可追溯构建证据

部署目录无 Git 元数据，镜像无源码 revision，留存构建文件与运行二进制哈希不同。不能基于旧部署笔记宣称“服务器已与 Git 某提交一致”。

**优化：** 后续获准部署时固化源码 commit、构建时间、二进制 hash、无密钥的配置摘要、schema/grade 版本；只读 build-info 可用于核验。保留旧镜像回滚，不覆盖现有运行数据。验收提交、镜像、二进制、健康检查四者可对应。

## 五、优化方向：识别主导资金行为，而不是只等暴涨暴跌

### 5.1 方案取舍

| 方案 | 收益 | 局限 | 建议 |
|---|---|---|---|
| A：修复现有链路，再增量增强行为识别 | 复用现有采集、事件存储和 outbox；可以逐项回放验证 | 必须先修数据口径，不能立即承诺效果提升幅度 | 推荐 |
| B：只降低成交量和评级门槛 | 工作量较少，信号可能更多 | 不解决符号、时间泄漏、虚假归因和版本分叉，可能增加误报 | 不推荐作为独立方案 |
| C：重建多交易所完整监控 | 可扩展覆盖和盘口研究 | 范围大、迁移风险高；更多源也不能自动提供交易者身份 | 后续可选，不作为本轮前提 |

### 5.2 保留一套 S/A/B/C 标准，但把行为类型和验证状态分开

唯一等级表示**事件的重要程度**，不等于上涨概率、下单建议或“确定是某个主力”。同一标准用于 BTC、ETH，以及将来获准接入的合约；使用 USD 名义量、相对本币流动性的异常程度和标准化冲击，不直接拿 ETH 数量与 BTC 数量比较。

- 评分输入：异常净主动流、持续性/参与率、结构影响、独立证据一致性。吸收的结构影响看承接/回补与低价格效率，不能只看上涨幅度。
- S/A/B/C 阈值只存在一个版本化配置与一个评估函数中；具体权重和切点通过修复后的留出回放确认，本次不拍板一个未经验证的新数值。
- 数据不足显示“待评估/证据不足”，不能伪装为普通 C；这是状态，不新增另一套字母等级。
- 行为类型使用“疑似新多建仓、疑似新空建仓、空头回补、多头减仓、清算驱动、吸收候选、混合/不明”等描述。
- 状态使用“观察→候选→证据确认→减弱/失效”；置信度明确标注为证据强弱，不输出未经校准的成功概率。
- 高等级强平事件可以很重要，但类型必须是“清算驱动”，不能因此称为主动主力建仓。

统一事件对象至少包括 event_id、episode_id、event/as-of 时间、evidence_version、grade_version、score/grade、行为类型、支持/反对/缺失证据、状态、失效条件；生产者完成评估后持久化，所有消费者只读这个对象，不自行重算等级。

### 5.3 三类互补检测，共用事件与评级

| 类型 | 要捕捉的行为 | 必要证据与边界 |
|---|---|---|
| 快速主动扫单 | 数秒内显著主动成交与结构突破 | 复用 5/15/60 秒流；净量、参与率、时段异常、价格效率；总量大但净方向小需区分双向换手 |
| 持续拆单/建仓候选 | 每笔未过大额阈值，但 1/5/15/60 分钟持续单侧参与 | 独立逐秒增量、持续 CVD、回撤后的流向恢复、OI 时序；将相邻重叠窗合并成一条 episode，不能重复累计成交量 |
| 被动吸收/压制候选 | 主动卖出很多但价格抗跌，或主动买入很多却涨不动 | 无 L2 时只称价格效率异常/吸收候选；以后经单独批准接入并校验盘口序列后，再加入深度消耗、挂单回补、撤单证据 |

服务器已有 15m/1h/4h/1d 的**事后预测周期**，不等于已实现这些周期的持续拆单检测。需要把时间尺度用于发现交易过程，而不是仅用于事后看涨跌。

OI 是市场总持仓上下文，不能与某个主动成交逐笔归属。买压+OI上升只能支持新多主导假设；买压+OI下降更接近平空/挤空候选；必须同时看价格、清算可用性、现货和后续持续性，不能用简单四象限证明真实账户开平仓。

### 5.4 通知分为观察提示与事件升级，避免为了验证等待过久

建议在统一最终事件之上区分内部观察与获准对外通知。早期提示可以在价格未明显扩张时出现，但必须写明“候选/未确认”。后续只在等级显著升级、行为确认或失效时更新，同一 episode 不因每个滚动窗口刷屏。

保留现有 outbox、去重、重试和限频结构；修复选择最终评级的入口。行为重要性通知不应被“未来收益预测已成熟”完全阻断，预测统计则必须继续受严格样本门槛约束。具体外部通知规则与现有接收目标均待实施获准时确认，本次未改变。

## 六、分阶段任务卡与验收

| 阶段/任务 | 交付 | 验收条件 |
|---|---|---|
| 0：锁定运行版本 | 将服务器基准整理成可构建修订及脱敏证据包 | 不覆盖生产；源码、构建、运行二进制关系可验证 |
| 1A：单一生产证据快照 | 打通波动率、现货/OI和清算可用性 | 生产/回放同输入同结果；missing 不等于 0；数据健康由实测确定 |
| 1B：修正收益与时间口径 | 多空签名统一、as-of 价格选择 | 本报告 5 个失败复现改为通过；增加真正跨模块回归 |
| 1C：修复校准样本 | 去重、成熟样本过滤、真实覆盖率 | 重复重算不改变样本数；未到期结果不参与过去预测 |
| 2A：统一事件评级 | 一个评估源供页面/筛选/API/Discord | 单一 event_id 的等级、版本、状态完全相同 |
| 2B：修正行为解释 | 事实/假设/验证分离，unknown 可见 | 单点不称连续建仓；价格验证不能替代行为确认 |
| 3：持续资金行为检测 | 多尺度增量 episode、建仓/减仓/回补区分 | 测试包含低单笔持续拆单、强平、双向换手、反向吸收与失效场景 |
| 4：离线与影子验收 | 新旧版本并行，只记录不扩大对外通知 | 达到事先约定的留出评估和资源预算；不能仅凭新增 A/S 数量通过 |
| 5：获准后部署 | 可回滚镜像、健康验证、标记 TEST 的通知验证 | 源码与服务器一致、运行健康、同一事件全链一致；不发送历史积压真实信号 |

建议验收指标：

1. **正确性硬门槛**：未来数据引用为 0；重复事件新增样本为 0；缺失证据误判为已确认的用例为 0；多空镜像测试对称；全链评级一致。
2. **识别效果**：在独立人工复核的行为标签上比较精确率、漏检率、每天误报数、首次发现延迟和重复提示数。没有真实账户标签时，仅报告行为模式识别，不宣称真实主力身份识别准确率。
3. **防止过拟合**：BTC/ETH、多空、震荡/趋势分别统计；按完整 episode 分组，滚动时间留出，隔离重叠标签区间；不能用调参样本同时做验收样本。
4. **预测统计降权**：未来收益和价格延续只做附加评估。方向概率需单独校准；样本不足显示样本不足，不用确定性公式包装成已验证胜率。
5. **资源指标**：测试采集延迟、P95/P99 检测时延、数据库读取行数、写入耗时与队列积压。具体预算先在受控回放测基线，再确认，不在生产施压。

你之前提到的“BTC 单日上涨约 10% 但评级只有 B”，不能仅凭日涨幅直接认定某个秒级事件应该 S；日行情、单段事件、主动建仓与被迫回补是不同对象。本次确认了当前存在门槛冲突和输入缺失，但未对那个未明确日期的行情做逐事件复盘，不能把所有历史低评级都归到同一个原因。

## 七、已执行验证与未执行项目

| 检查 | 结果 | 边界 |
|---|---|---|
| SSH、容器、健康接口 | 成功读取；两个容器 healthy；两个健康接口 200 | 未重启或部署 |
| SQLite 只读统计 | 取得上文信号、评级、结果、通知、数据源统计 | 只读连接与 query_only；不是全历史行情审计 |
| 服务器源码和配置主链路 | 完成针对性阅读，交叉检查运行数据 | 运行二进制源码 provenance 尚未闭合 |
| 隔离 Rust 复现 | 编译成功；6 个用例中 1 个对照通过、5 个缺陷用例失败 | 从服务器源码直接抽取 5 个纯函数，外围类型/方向输入用最小桩；不是完整服务测试 |
| 全量 cargo/前端/E2E | 本次未运行 | 没有业务代码修改；不声称项目测试通过 |
| 历史回放/收益提升评估 | 未执行 | 修复前统计口径有问题，未给出提升幅度承诺 |
| Git 提交、生产写入、测试通知 | 未执行 | 本次仅审计与方案 |

隔离验证材料：[复现脚本](C:/Users/byhdo/AppData/Local/Temp/codex-cwm-audit-20260907/audit-regressions.ps1)。运行方式：在 PowerShell 执行此脚本；预期当前快照退出码 1，显示 5 个失败，表示复现到既有缺陷，不是已修复。样本与脚本位于本机临时目录，若需长期留存应在实施阶段整理为不含敏感内容的正式回归夹具。

必需补充的正式回归：

- [ ] 生产检测入口实际填充微观波动率、spot/OI证据，而非只测试工具函数。
- [ ] Binance-only 高质量事件可评估；来源缺失/过期时仍保守处理。
- [ ] event_id 贯穿最终事件、筛选、页面、Discord，等级与版本一致。
- [ ] 多空镜像行情、收益签名、成本扣除、门控统计对称。
- [ ] 入场快照不读未来 K 线、不因事后回填改变。
- [ ] episode/horizon/version 去重，重复计算与重启幂等。
- [ ] 清算 healthy-empty、stale、unknown 分开；采样量不描述为真实全量。
- [ ] 单点买压、OI下降买压、强平挤空、低单笔持续买入、吸收候选、失效反转分别有覆盖。
- [ ] 价格后验成功与行为证据确认独立，不能互相替代。
- [ ] 模拟通知明确 TEST，禁止回灌历史真实告警。

## 八、最终检查结论

以下为本次单次审计的检查维度，不表示进行了独立多代理评审：

- Capital Risk Reviewer：PASS，仅限本次只读操作边界；没有资金执行。
- Correctness Reviewer：FAIL，存在已复现的方向、时间与归因错误。
- Security Reviewer：NEEDS VERIFICATION，未做完整安全审计，报告和操作不包含凭据。
- Architecture Reviewer：FAIL，生产证据、最终评级和消费端需要统一。
- Test Reviewer：FAIL，隔离缺陷复现 5 失败；完整回归待修复阶段补齐。
- Merge verdict：REQUEST CHANGES；本次无待合并业务代码，也没有上线批准。

建议顺序：**证据与统计修正 → 单一评级和通知链路 → 持续主导交易识别 → 留出回放与影子运行 → 获准后部署。**
