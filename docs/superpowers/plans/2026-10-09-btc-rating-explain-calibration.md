# BTC Rating Explainability and Shadow Calibration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement task by task.

**Goal:** 落实已批准审查报告的评级解释、量口径、双轴分、样本容量与按窗口影子校准。

**Architecture:** Rust 在现有评估路径追加向后兼容证据。按事件前同窗口基线计算独立 BTC 影子评级；React 只展示保存证据，canonical 字母与通知门控不变。

**Tech Stack:** Rust/Cargo/serde/rusqlite；React 19/Vite 7/npm/Vitest 4。

## Global Constraints

- 不部署、不提交，不写生产数据库或配置。
- Preserve readOnly=true and executionEnabled=false.
- 只改变本轮涉及文件的指定局部，保留已有修改；快照位于 `.runtime/btc-rating-implementation-20261009/before`。
- `shadowAssessment.promotionAllowed=false`；不得用于通知、历史主字母或交易。
- 旧字段保持兼容，未知历史输入为 null，不用当前配置重算解释。
- 使用因果基线与去重证据；保留 S 硬证据与原推送边界。

### Task 1: Backend evidence and capacity

**Files:** `src/contract_whale_monitor/impact_grade.rs`、`impact_episode.rs`，对应评级/持久化/Discord fixture 测试。

**Interfaces:** 新增 `assessmentInputs`、`gradeChecks`、`nextTierMissing`、`tailSupport` 可选/默认证据字段。gradeChecks 每项含 `code,passed,actual,threshold,unit,basis`，passed 为 Option<bool>；每组含 `grade,eligible,checks`。nextTierMissing 为 null 或 `{grade,checks}`；assessmentInputs 保存原币单位和方向判定实际值/门槛。

- [x] 写 JSON 断言失败测试：输入精确保存、真实大 B 缺 Z、资金与价格替代分支、尾部容量。
- [x] `cargo test -j 1 --test contract_whale_impact_grade_tests` 记录 RED，随后实现。
- [x] 将原判断语义与诊断检查保持一致，缺证据不得显示通过。
- [x] 跑同文件和持久化/Discord覆盖，记录原主字母不变。

### Task 2: Frontend saved evidence display

**Files:** `toxic-order-monitor/src/api/contractWhale.js`、`src/components/ContractWhaleMonitor.jsx`、相关测试；可抽取单一展示辅助模块。

**Consumes:** Task 1 字段与 Task 3 只读 shadowAssessment。

- [x] 写 0.62→62/100、主表量来源、B缺Z、旧数据不猜门槛、双轴/影子标记失败测试。
- [x] `npm test -- --run src/tests/ContractWhaleApi.test.js src/tests/ContractWhaleMonitor.test.jsx` 记录 RED。
- [x] 规范化新字段，显示保存输入、逐级缺项、容量与影子结果；不新增动作按钮。
- [x] 同命令 GREEN，保留原筛选/网络边界/推送安全测试。

### Task 3: Window-calibrated shadow evaluator

**Files:** 新增 `src/contract_whale_monitor/impact_window_shadow.rs`、`tests/contract_whale_impact_window_shadow_tests.rs`；module 注册由 root 整合。

**Produces:** `WindowShadowAssessment` serde camelCase 与 `attach_window_calibrated_shadow(&mut ContractEventImpactAssessment, &ContractImpactEpisode, &ContractWhaleRuntimeConfig, Option<&RobustImpactBaseline>, i64)`。

- [x] 写 BTC候选A、普通流不升级、ETH不应用、基线不足/错窗口/profile/截止拒绝、S不放宽失败测试。
- [x] 候选 Z 按设计分位生成，使用 max(BminZ,quantileZ)；保留其他条件，不改 config。
- [x] 缺基线等记录 blocked、promotionAllowed=false；所有结果在独立字段。
- [x] 测试不变 canonical 与通知标志，记录 GREEN。

### Task 4: Persistence/API integration and release checks

**Files:** `src/contract_whale_monitor/persistence.rs`、`mod.rs`、API/持久化测试，说明文档。

- [x] 用本轮快照生成差异，仅检查本轮新变更；接口字段按新证据契约整合。
- [x] 在已有 causal snapshot 评估完成后附加 shadow，不增加DB加载，不覆写主评级。
- [x] 检查公开 API 原样传递已保存 evidence，添加 JSON 持久化与 main grade 不变回归。
- [x] 跑评级、聚合/持久化、API、通知安全 Rust覆盖；前端相关测试、全测试与 build。
- [x] 用基线夹具及审查现场数据生成可审查对比，明确哪些历史输入不足不能精确回放。
- [x] 独立代码审查并修复重要问题。保存交付报告，不部署或提交。
- [x] 使用实际组件和合成已保存证据完成本地页面验证。
