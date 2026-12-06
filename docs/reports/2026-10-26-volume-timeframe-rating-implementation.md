# 成交量周期评级优化实施记录

日期：2026-10-26。工程实施和所选回归完成；未同步服务器、未部署、未重启服务、未发送真实通知、未提交代码。改动保留在现有 `codex/main-force-behavior-v4` 分支。

## 已实现的行为

BTC/ETH 主等级按用户批准的成交总量与绝对净差双门槛计算，分别评价 Binance 永续已闭合的 5 分钟、15 分钟累计窗口，取最高合格档；同档取 5 分钟，两窗口不相加。

| 等级 | 行情尺度 | BTC 总量 / 净差下限 | ETH 总量 / 净差下限 |
| --- | --- | --- | --- |
| C | 1m–5m | 200 / 80 BTC | 6,000 / 2,000 ETH |
| B | 15m | 1,000 / 400 BTC | 30,000 / 9,000 ETH |
| A | 1h | 3,000 / 1,200 BTC | 80,000 / 25,000 ETH |
| S 候选 | 4h | 6,000 / 2,500 BTC | 160,000 / 55,000 ETH |

两项同时达标才可进入该档。全部标为 `rough_estimate`，S 始终为候选。这里的周期表示波幅尺度，不代表采集时长、持仓时间或未来一定还有相应空间。原始估算与局限见 `2026-10-26-volume-amplitude-rough-estimate.md`；此次合成工程测试没有把粗估升级为自然样本校准，BTC S 的外推限制仍保留。

实现合同见 [`contract-volume-timeframe-rating-v1.md`](../specs/contract-volume-timeframe-rating-v1.md)。

## 完整链路

- 新版源决定写入独立 `_volume_timeframe_v1` 命名空间，证据放在 `impactEvidence.volumeRating`。旧 `behaviorRating` 保留诊断身份，真实旧历史可回退展示其原版本。
- 源截止与已闭秒严格绑定，最多读取 Binance/perp/primary 最近 900 秒；不混入其他交易所或未来量。至少 80% 活跃秒、最大格点间隔不超过 15 秒；缺失与坏值、冲突重复、方向冲突或低于参考量均不能凭大金额升级。
- 第一次源决定冻结，后来的成交量不能升级原事件；维护和 GET 不给旧历史制造新版决定。源级查找不借用 peak、projection 或 alias 的等级。
- 评级筛选与展示共用完整 Rust 校验，先校验再分页，并使用同一只读数据库快照。校验超过行数/大小预算时显式报错。
- API 顶层、sourceSignal、最终事件、前端徽章和通知使用同一主评级。前端只白名单投影服务端证据，显示粗估、候选、累计窗口、总量、净差及未评级原因。
- 原行为与业务推送门独立保留，C/UNRATED 不获得新通知权限。非 event-tape 通知保留冻结的旧策略诊断门；量能 B 与已确认行为可正确配合。只读和禁用执行边界不变。
- 发送回执不改变历史评级关联；缺失/NULL 回执正确视为未发送，实际回执与重复标记维持幂等。新 A/S 仍受原永久保留逻辑保护。

`created_at` 仅用于原冻结记录的可查询时间，不能当作历史事务提交见证；输入的可用性仍明确标为 `read_at_assessment_not_historical_receive_time`。

## 验证证据

后端按相关范围分批回归，按每个测试目标最后一次完成结果去重汇总为 **999 项通过**：717 项单元测试及 282 项集成测试。1 项原有显式 release 性能实验保持忽略。后续小修使用关联持久化、通知及上下文测试复验；不把分批汇总冒称一次全仓测试。编译保留原有 dead-code 警告，未声称全仓 lint 无警告。

新增评级专项共 58 项：53 项独立集成/规则用例及 5 项上下文单元用例，覆盖全部 BTC/ETH 下沿、净差不足、买卖镜像、5/15 窗口重叠、原生截止、覆盖/断流、重复冲突、源关联、冻结、并发、版本回退、筛选分页、保留和通知门。

| 验证 | 结果 | 原始记录位置 |
| --- | --- | --- |
| 全部库单元测试 | 717 通过，1 原有实验忽略 | `.runtime/volume-grade-implementation-20261026/final-regression-v2.log` 的 lib 结果段 |
| 评级规则、关联、冻结、筛选、投递 | 53 通过 | `final-integration-v2.log` 对应五个 volume 目标 |
| Contract 事件路由 | 51 通过 | `routes-fixture-green.log` |
| 原行为规则 | 15 通过 | `final-integration-v2.log` |
| 通知 | 31 通过 | `final-regressions-remaining.log` 的 notifier 结果段 |
| 其余 Contract/Context 回归 | 132 通过 | `final-regressions-tail.log`，该批完整退出码 0 |
| 前端完整 Vitest | 97 文件、1,252 测试通过 | `frontend-final-verification/vitest-final.log`，退出码 0 |
| 前端生产构建 | 通过，1,059 模块 | `frontend-final-verification/build-final.log`，退出码 0 |
| 实际 Rust API → 原生前端 normalize | 4 个路由样本通过 | `frontend-final-verification/cross-contract/result.json` |
| 新增 Rust 文件格式 | 通过 | scoped `rustfmt --check` |

表中未展开的日志路径均以 `.runtime/volume-grade-implementation-20261026/` 为基准。某些批次在更晚目标遇到失败后终止，因此表格指向具体已完成目标，不掩盖整体退出码；修复前日志全部保留。测试夹具已分别标明真实旧版历史与新版量评级，GET 测试先准备后台快照，再核对读取不写入。

机器可复算汇总为 `final-evidence-index.json`；`verify_evidence.py` 检查所需目标最后结果、前端退出码、当前 844 个编译输入与最终冻结快照一致，以及三个旧行为/通知规则文件的原始哈希未变。最终编译输入指纹：

`ec82c89b6f00e84230690f626df6e322e03bf68f22150da8023a65b6f02fbc86`

Rust 验证使用本地隔离网络的 WSL 构建环境，8 GiB 内存、4 CPU、512 PID 上限；没有生产服务器操作。前端真实 API 样本的只读/禁用执行标志正确，原有前端 normalizer 不投影这些行级标志；验证记录明确了这一点，没有将缺失标志当作新增执行许可。

独立规则、前端及跨模块审查已完成。审查发现的源绑定、通知旧门、筛选校验和回执时钟问题已修复并保留复现测试。工程通过不构成盈利、未来波幅或实盘许可证明。
