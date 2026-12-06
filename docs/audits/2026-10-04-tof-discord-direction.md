# TOF 推送方向：本地实现与验收

后续状态更新：用户明确要求“同步”后，已于 2026-10-05 上线 `tof-direction-20261005-r1`，12:02:34 UTC+8 的实际运行核验通过。下文“未部署”描述保留为 10 月 4 日本地验收的历史状态，现由 `docs/audits/2026-10-05-tof-discord-direction-sync.md` 的同步记录更新。自然 Discord 消息实际送达仍未验证。

验收记录生成时间：2026-10-04 23:41:00 UTC+8。用户要求 TOF 推送告知偏空或偏多；本地实现及检查完成，**本轮未同步服务器，未发送 Discord 测试消息，未修改历史消息**。自然消息上线及送达尚未验证。

## 行为

卡片标题增加偏多/偏空/中性/方向未确认，“短线压力方向”和“方向依据”展示同一结论与聚合证据。复用现有 TOF 方向规则：主动成交差占比严格超过 ±25% 产生单边压力；买盘单侧深度撤离严格超过配置阈值（默认 35%）偏空，卖盘单侧偏多；反向冲突或双边撤离表示方向未确认；有效证据未形成单边压力为中性。两类证据都无效时方向未确认；仅一类有效时显示其方向并明确另一类不可用。

每次渲染单独检查成交和盘口来源、实际年龄、可用性与有限范围；不信任请求 side、metricsDirection、未验证数值或整体风险分代替方向证据。方向说明当前观测窗口的短线压力，不表示未来趋势或获利概率，不填造窗口时长，也不把完整度当作方向准确率。严重程度颜色仍为原风险颜色。

相对当前字节基线，生产 API 修改严格限于 import、新增方向 helper 和 TOF 模板。`build_tof_anomaly_alert_request`、`tof_anomaly_evidence`、`evaluate_tof_anomaly_gate` 及其余 API 字节内容（忽略换行编码）保持一致。TOF 阈值、频道、去重、候选分数与发送资格不变；无新接口、配置开关、依赖、存储迁移或执行能力。BTC/ETH C 不推送及山寨 S-only 规则未触及。

## 验证

- 先观察到缺失“短线压力方向”的红色回归断言，再最小实现到绿色；初次批量红色运行的后续 ENV_LOCK 毒化由首个预期断言失败造成，已用独立进程分别确认缺字段失败，未把锁错误当成功复现。
- 最终 `cargo test --locked --offline -j 1 --lib --test discord_notification_routes_tests --test tof_metrics_tests --test discord_personal_mentions_tests --test toxic_signal_alert_preview_tests --test toxic_signal_alert_preview_api_tests -- --test-threads=1`：库 291 项；5 套相关集成 54 项，合计 345 项通过，无失败和编译警告。同一套测试的重复运行不叠加计数。
- 6 个新增方向测试覆盖正反向、中性、严格阈值边界、配置与原解析回退、成交/盘口冲突、双边撤离、缺失、单独失效家族、来源标志/来源时间、NaN/Infinity/越界、未验证客户端、实际候选到模板链路及原 gate/dedupe。
- 两个修改的 Rust 文件 `rustfmt --check --edition 2021 ...` 通过；`git diff --check` 通过，仅提示仓库已有 LF/CRLF 转换配置。全仓 `cargo fmt --all -- --check` 未通过：存在本轮未修改文件的格式差异，包括 `src/bin/cwm_v4_backfill.rs`、`src/alerts/discord_message_builder.rs` 等，完整输出保留，不据此声称全仓格式干净。本轮 Rust 文件的保存基线无格式差异，最终两文件检查通过。
- 最后格式工具遇到 Windows cp936 和混合换行的辅助脚本问题，改为显式 UTF-8 与可识别 LF/CRLF 标记后，新增区域与完整两文件均检查通过；不是编译或策略失败，不改变生产语义。
- 只生成本地真实 formatter payload 样例。未调用 Discord transport，未提及任何真实用户或读取生产凭据。

## 本地消息样例

以下使用合成测试快照，只用于查看新卡片的方向文案，**不是市场事件或历史截图的补判**。截图中的 VPIN/TOF 分数本身不能恢复那两条历史消息的多空方向。

### 偏多

> ⚠️ BTC-PERP VPIN / TOF 异常 critical · 偏多

- 短线压力方向：**偏多**
- 方向依据：当前观测窗口主动买卖差占比 +50.0%；买盘撤离 12.0% / 卖盘撤离 62.0%
- VPIN：82.0/100；相对 VPIN：93.6/100；TOF：72.2/100

### 偏空

> ⚠️ BTC-PERP VPIN / TOF 异常 critical · 偏空

- 短线压力方向：**偏空**
- 方向依据：当前观测窗口主动买卖差占比 -50.0%；买盘撤离 62.0% / 卖盘撤离 12.0%
- VPIN：82.0/100；相对 VPIN：93.6/100；TOF：72.2/100

### 方向未确认

> ⚠️ BTC-PERP VPIN / TOF 异常 critical · 方向未确认

- 短线压力方向：**方向未确认**
- 方向依据：当前观测窗口主动买卖差占比 +50.0%；买盘撤离 62.0% / 卖盘撤离 12.0%；成交与盘口方向相反，方向未确认
- VPIN：82.0/100；相对 VPIN：93.6/100；TOF：72.2/100

### 中性

> ⚠️ BTC-PERP VPIN / TOF 异常 critical · 中性

- 短线压力方向：**中性**
- 方向依据：当前观测窗口主动买卖差占比 +0.0%；买盘撤离 12.0% / 卖盘撤离 12.0%；未形成单边压力
- VPIN：82.0/100；相对 VPIN：93.6/100；TOF：52.2/100


## 文件与状态

- 实现：`src/api/discord_notification_routes.rs`；回归：`tests/discord_notification_routes_tests.rs`。
- 规则说明：`docs/runbook/tof-anomaly-evidence.md`；包约定：`.trellis/spec/backend/index.md`。
- 设计与执行计划：`docs/superpowers/specs/2026-10-04-tof-discord-direction-design.md`、`docs/superpowers/plans/2026-10-04-tof-discord-direction.md`。
- 当前字节基线、scoped diff、来源守卫、日志、样例 payload 均保留于忽略目录 `.runtime/tof-direction-20261004/`，未自动提交。
- 本次新功能未部署。用户提供的 AGENTS.md 要求部署必须获得明确授权；先提供可审阅实现与上述样例，再申请本次服务器同步。授权后需核对当前服务器源码漂移、保留原配置和可恢复镜像，并独立验收运行身份；不能把 Windows 测试当作 Linux 部署或自然 Discord 收到新消息的证明。
