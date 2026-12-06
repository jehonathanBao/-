# R18 上下文生成诊断与局部写入延期

状态：本地与服务器各 42 组 944 项回归通过，其中单元测试 401 项，8 项针对性测试通过。R18 正式构建和健康激活完成，预热 10.18 秒通过；独立完整 1800 秒运行窗口进行中，尚未验收通过，T9 未完成。

首个运行进度快照保留了一条预热前的启动超预算记录：来源准备 615ms、上下文工作约 390ms，局部采集出现 capture_budget，最终以 over_budget 中止而未发布。它在正式窗口基线之前，不能冒充窗口新增错误，也不能从启动记录中删除。预热三次实际观测均 fresh；首轮快照年龄约 1636ms，这不代表进程启动瞬间已全部新鲜。

R17 的 945.34 秒正式窗口出现一次五客户端共同观察到的上下文陈旧：950 请求中 945 fresh、5 stale。原行为 950 请求全部 fresh；378 条采样全部持久化，无新增采样错误。上下文生产 p95 为 823ms，超过冻结的 500ms 标准。失败窗口已停止并保留，不与其他窗口拼接。

## 已证实的处理缺口

研究来源采集使用局部 100ms 写入截止时间。SQL 内部超时按延期处理，Rust 采集循环触及同一期限却返回 `research_capture_budget_exceeded`，未被原延期分类识别，导致整个上下文任务失败且不发布。连续未发布可使原有 15 秒快照到期，即使单次工作没有超过全局 1 秒。

这是代码和真实函数测试证实的机制，不能追溯认定 R17 的全部 8 次普通失败均由此引起。R18 仅将该精确错误加入原延期分类：继续读取和展示可验证的已有案例，标记本轮研究持久化未确认，不准入未经持久化的新案例。输入校验、空间硬上限及全局超时仍保留原处理。

## 空间核算

`dbstat` 改用 `aggregate=TRUE`，仍累加相同研究命名空间的物理 B-tree 大小，包含索引。保留 242MiB 准入线、250MiB 硬上限及全部检查位置、事务和回滚边界。聚合模式的含义见 [SQLite 官方说明](https://www.sqlite.org/dbstat.html)。

只读同快照交替探针中，两种查询八次返回相同的 12,066,816 字节；中位时间约 19.028ms 与 15.353ms。Rust 实际 bundled SQLite 测试覆盖索引、overflow 页、其他命名空间、空库、事务内写入/删除/回滚和 WAL 只读快照，并要求实际 VM 工作量下降至少 15%。这些证据不能替代完整运行验收或证明整机加速比例。

## 公开诊断字段

`runtimeMetrics` 新增可缺省的 `lastRun`、`lastFailure`、`recentFailures`。失败历史保留最近 8 次，成功恢复不清空历史；累计计数保持原含义。它们描述此上下文生成器，不代表所有上游任务均已执行。

| 字段 | 含义 |
|---|---|
| `cutoffMs` / `completedAtMs` | 原始证据截点与本次完成时间，不刷新快照的证据时间 |
| `totalWorkMs` | 此后台任务的实际经过时间；上游来源耗时另列 |
| `remainingBudgetMs` | 完成时全局预算剩余量，最小为零 |
| `phase` | 本次结束阶段，固定分类 |
| `status` | published / failed / over_budget / publish_rejected |
| `errorCode` | 固定错误分类，成功为 null |
| `intakeDeferredCode` / `archiveDeferredCode` | 已处理的局部延期原因，不能当成整轮失败 |
| `phaseDurationsMs` | source、queue、cohort、price_copy、intake、archive_read、inputs、baseline、snapshot、archive_write、publish 的耗时 |

错误分类包括 capture_budget、phase_budget、global_budget、storage_busy、storage_interrupted、storage_unavailable、payload_invalid、clock_invalid、clock_or_queue_expired、source_mismatch、observation_limit、hard_budget、operation_failed、publish_rejected。未知错误只输出固定 `operation_failed`，不输出原始错误、SQL、路径、消息标识或来源内容。

研究写入延期通常仍会发布带未确认标记的快照，因此 `writeSkipped` 本身不是陈旧的直接归因。上游未调度或失败也可能导致旧快照到期，应同时核对原行为生成器、采样和独立价格源的时钟与计数。阶段耗时是墙上经过时间，不是独占 CPU 时间。

## 验证与边界

实际 RED 记录为 2 通过、5 个业务断言失败；修复后 8 项针对性测试通过。测试证明真实采集期限错误不再阻止已有案例更新，真实构造的新案例在延期时不准入、正常恢复后才出现且不回填首次观察时间；原始错误含测试标记时仍不泄露；完整八次失败顺序与成功恢复后的保留行为可核验。

独立源码审查无 P1/P2 阻断。仍须完整回归、冻结来源发布、实际预热、独立完整 1800 秒五客户端窗口、生产页面和最终完整性核验。冻结标准、评级、推送、TTL、来源截点、真实回执和 28 日研究协议均不因本次改变。策略状态仍为 unvalidated。
