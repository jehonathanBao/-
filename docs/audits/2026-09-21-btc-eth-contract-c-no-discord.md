# BTC / ETH 合约 C 级停止 Discord 推送

2026-09-21 上线版本：`contract-no-c-20260921`。后端健康及就绪检查通过。

## 行为与范围

BTC、ETH 合约按最终事件评级判断：C 级不再发送 Discord，事件评级和网页原有可见性规则保持不变。B、A、S、未评级事件继续使用原有条件，并非无条件推送。山寨监控仍为仅 S 级推送。

生产入队和最终发送均经过 C 级拦截。已排队事件在发送前重新读取最终评级，原为 A、后降为 C 的事件也被拦截；旧严重度判断不能绕过此规则。已发送历史回执及重复事件关联处理保留。接口将未发送 C 级标为 `discordEligible=false`、`discordWouldSend=false`、`discordReason=c_grade_display_only`。

仅修改并同步三个文件：

- `src/contract_whale_monitor/discord_notifier.rs`
- `src/api/contract_event_routes.rs`
- `tests/contract_whale_discord_notifier_tests.rs`

以服务器当前源文件为基线隔离构建；本地既有修改保留。仅重建后端容器，运行环境、配置、前端及其他容器通过原状态校验。未提交 Git。

## 线上核验

通过页面同一接口 `/api/contract-events` 查询 7 天、C 级、每批 50 条、最低名义金额 1,000 万美元。默认列表中 BTC 返回 24 条 C、ETH 返回 5 条 C，均为历史已发送事件，切换前后数量一致。

为核验未发送事件，追加 `include_hidden=true`：

| 币种 | 返回 C 级事件 | 未发送 C 级核验数 | 上线后结果 |
| --- | ---: | ---: | --- |
| BTC | 31 | 7 | 全部不允许推送，原因 `c_grade_display_only` |
| ETH | 25 | 19 | 全部不允许推送，原因 `c_grade_display_only` |

以上为查询快照，含隐藏查询的记录不代表默认页面全部可见。上线前这些未发送记录的原因是 `event_tape_projection_pending`。山寨摘要接口确认 `notificationMinGrade=S`。

## 验证证据与边界

- 两个新增回归测试在原代码上失败，修复后通过，覆盖旧严重度绕过和排队后最终评级降为 C。
- Windows 隔离源代码完整相关测试 347 项通过；同步回本地工作区后通知测试 31 项通过。
- Linux 实际发布源代码测试 347 项通过（248 + 45 + 3 + 31 + 20），正式构建成功。
- 发布保护脚本测试 20 项通过；独立代码复核未发现阻断问题。
- Windows 首轮曾因 PID 重用导致历史临时 SQLite 文件碰撞，3 项队列测试失败；使用全新进程临时目录重跑通过，未删历史数据或修改测试判断。
- 未发送人工 Discord 测试消息。证据为最终发送逻辑回归、实际发布二进制及线上接口状态，不将未触发的新事件声称为实际投递验证。

证据目录：`.runtime/contract-no-c-20260921/`，包含 `live-before.json`、`live-after.json`、`compile-backend.log`、`isolated-tests.log`、`local-synced-tests.log` 和 `release-checks.log`。
