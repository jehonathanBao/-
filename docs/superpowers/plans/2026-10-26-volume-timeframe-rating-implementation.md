# 成交量周期评级 Implementation Plan

> 按任务顺序执行；使用 subagent-driven-development 与 TDD，任务完成后做规格与质量复审。用户已明确要求按粗估标准实施，无需再次确认。禁止自动提交、部署、真实推送、服务重启或改变交易权限。

**Goal:** 把用户批准的“5–15 分钟成交量与净差 → 波幅量级 → 周期 → S/A/B/C”落实为 BTC/ETH 合约监控唯一主评级，并让持久化、API、页面及通知读取同一决定。

**Architecture:** 独立纯 Rust 规则模块生成带版本的证据；现有后台 materialization 在有界只读秒桶上计算并将原源事件决定冻结。原行为评级作为诊断保留。历史无新版决定时保留原版标记，不批量重算历史。前端只投影服务端决定，不重新计算阈值。

**Tech Stack:** Rust/serde/rusqlite/Tokio、现有 React/Vitest/Vite；无新依赖、无新账号或交易接口。

## 全局约束与已经选定的具体规则

1. 规则版本 `volume_timeframe_grade_v1`；主版本为原 configured version 加 `_volume_timeframe_v1`。旧 `behavior_grade::canonical_grade_version` 保持原语义，避免给旧行为决定套新版本。
2. 每个源事件单独计算截止前已闭合的 Binance 永续 5 分钟、15 分钟滚动秒桶；两个窗口分别评级，选择符合方向/数据条件的最高档；同档优先 5 分钟。两窗不相加，重叠不重复累计。
3. 区间下沿是门槛，上沿仅为粗估参考，不作封顶。两项必须同时达到：BTC C=总量200/净差80，B=1000/400，A=3000/1200，S=6000/2500；ETH C=6000/2000，B=30000/9000，A=80000/25000，S=160000/55000，单位分别是 BTC/ETH。
4. C 对应 `1m–5m`，B `15m`，A `1h`，S `4h`；S 始终是候选，模型状态全部为 `rough_estimate`。已通过计算条件不等于统计校准、盈利概率、未来剩余波幅或执行许可。
5. 保留读权限和 `executionEnabled=false`；源质量至少80，时间有效，市场为永续。坏数值、冲突重复、源/方向冲突、未完成窗口或不足覆盖不得凭金额升档；低于最低参考量为 UNRATED，并有具体原因。
6. 输入每次最多约900秒、固定 Binance / perp / symbol；读取有行数、时限和总预算。使用已有 spawn_blocking 路径；不增加热路径远程请求。记录活跃秒比例、最大格点间隔和“聚合观察不能证明逐笔全集”的限制；不将缺失秒伪造为零成交。
7. 量输入按 native 截止剪裁；记录实际 assessment/read 时间，不把事后读取或 created_at 冒称历史提交见证。只对当前实时新源作新版决定；维护作业不自动批量为旧事件生成新等级。存过的新版源决定不由之后的上下文升级。
8. 现有显示量门、推送开关、行为/质量/去重/启动时间与真实回执约束保留；新版本不能制造重发。业务告警的旧策略与新主等级语义分开检查，C/UNRATED 不因新版放宽推送。
9. 新版证据放在 `impactEvidence.volumeRating`；行为证据保留 `behaviorRating`。接口顶层、sourceSignal、事件主评级同源；不修改 spot、TOF、ALT 或旧冻结研究协议。

## 共享接口（后端规则与前端采用同一合同）

`src/contract_whale_monitor/volume_grade.rs` 提供：

```rust
pub const VOLUME_GRADE_POLICY: &str = "volume_timeframe_grade_v1";
pub fn canonical_grade_version(symbol: &str, configured: &str) -> String;
pub fn is_volume_grade_version(version: &str) -> bool;
pub fn assess_volume_grade(
    source: &ContractWhaleSignal,
    buckets: &[ContractFlowBucket],
    assessed_at_ms: i64,
) -> VolumeRatingEvidence;
pub fn apply_volume_grade(
    diagnostic: &ContractEventImpactAssessment,
    source: &ContractWhaleSignal,
    buckets: &[ContractFlowBucket],
    assessed_at_ms: i64,
) -> ContractEventImpactAssessment;
```

`VolumeRatingEvidence` 序列化 camelCase，至少有：`policyVersion, sourceEventId, symbol, sourceCutoffMs, assessedAtMs, quantityBasis, calibrationStatus, selectedWindowSec, referenceTimeframe, grade, isCandidate, direction, totalVolumeBase, netVolumeBase, absNetVolumeBase, windows, reasonCodes, availabilitySemantics`。可附 `referenceMovePct` 与门槛，百分比只能称量价参照。

各 window 至少 `windowSec, startMs, endMs, buyBase, sellBase, totalBase, netBase, observedSeconds, expectedSeconds, maxGapMs, grade, status, reasonCodes`。覆盖验收起点为至少80%活跃秒、首尾距离边界不超过15秒、最大相邻及边界间隔不超过15秒；这仅是粗估输入质量门，不证明完整市场采集。完整窗口结束为 `floor((source.ts+1)/1000)*1000`；不读取结束后的秒桶。

源事件有明确 buy/sell 方向时，候选窗口方向必须一致；未知方向只输出证据方向，不改写源方向。完全相同重复秒去重，冲突重复拒绝。未匹配时 `grade=null`，应用层以 UNRATED 展示。

## Task 1: 纯规则及边界测试

**Files:** 新建 `src/contract_whale_monitor/volume_grade.rs`、`tests/contract_volume_grade_tests.rs`；模块导出与 `ImpactGradeEvidence.volume_rating` 由规则实现者添加，其余文件不改。

- [x] RED：覆盖四档下沿与差一单位、买卖镜像、双边巨量低净差、5s不能假装5min、5/15窗重叠、重复冲突、NaN、未来/未闭桶、薄覆盖/长断流、BTC/ETH单位、S候选与版本幂等。
- [x] 验证 RED，区分尚无模块的编译红与真正业务反例；实现最小纯计算。
- [x] GREEN：运行 `cargo test -j 1 --test contract_volume_grade_tests`，保留输出；不能自行启动服务或真实消息。
- [x] 任务复审：按共享接口与所有全局约束核对，修复重要问题。

## Task 2: 持久化、API 与行为/通知关联

**Files:** `src/contract_whale_monitor/persistence.rs`、`src/storage/contract_event_grade_repo.rs`、`src/api/contract_event_routes.rs`、其他 current-version 路由、`behavior_read_model.rs`、`trader_context/inputs.rs`、`impact_grade.rs`、`discord.rs`/`discord_notifier.rs`，对应现有集成测试及新增 `tests/contract_volume_grade_persistence_tests.rs`。

- [x] RED：源事件冻结、新增未来量不能抬原级别、只累计 Binance 自身秒量、当前源与 peak/alias 不串级、维护不重评旧历史、旧版本明确保留、API/通知同源、新版本不重发真实回执。
- [x] 新增有界读取并生成独立新版 assessment；原市场与行为 assessment 继续保留诊断身份。兼容源级 lookup，新版缺失时只回退真实旧版数据，不冒称新语义。
- [x] 新版标签在主 snapshot 与通知中显示周期、5/15min累计与粗估状态；保留消息门和行为关联的独立判断，避免主字母改变导致旧行为规则误解。
- [x] 运行新集成及既有 grade、routes、notifier、behavior/context 相关回归，诊断所有失败；不得静默放宽或删除旧断言。
- [x] 任务复审与修正。

## Task 3: 前端主等级展示及合同验证

**Files:** `toxic-order-monitor/src/api/contractWhaleRatingEvidence.js`、`src/api/contractWhale.js`、`src/components/ContractWhaleMonitor.jsx`，相关测试；必要时新增小的量评级展示 helper。

- [x] RED：服务端 B=15m、A=1h、S=4h候选、C=1–5m、UNRATED原因、未知/畸形证据、顶层与sourceSignal一致。
- [x] normalize 仅白名单新版字段，不透传任意原始 JSON；所有主要评级徽章明确“量能评级 / 粗估”，S明确候选，旧历史保留旧标签。显示累计窗口、净差和总量，不从总量重新计算等级。
- [x] 旧行为证据仍可在明细里查看；不把等级改成自动交易建议，不增加按钮或写接口。
- [x] 运行相关 Vitest、前端全套和 `npm run build`；独立复审。

## Task 4: 最终核验与交付

- [x] 对任务自身增量做完整审查，保留原工作区更改；模块格式、相关 Rust 测试、前端测试和 build 使用真实输出。
- [x] 再检查 canonical grade 跨持久化、API、前端和通知；确认合成回放的区别及未部署事实。
- [x] 将明确的新合同写进相应 spec index；报告变更、测试、现有缺口与S外推限制。无自动提交。

## 当前进度

- [x] 用户批准实施粗估标准；仓库/包管理/测试方式/安全规则已核对。
- [x] Task 1
- [x] Task 2
- [x] Task 3
- [x] Task 4
