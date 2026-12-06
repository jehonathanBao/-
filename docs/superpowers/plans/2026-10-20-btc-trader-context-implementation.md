> 当前检查点：R50完整原窗3/11拒绝，8文件证据已收集并原门重算；已受保护恢复R48（PID3145720/startTicks44453232），DB未回退。R53修复可合作SQL取消的同pool排队缺陷，12项不同定向测试通过，完整测试/构建中，尚未部署/验收。详情见docs/audits/2026-10-25-r53-cancellation-root.md。以下检查点均为历史，不可复用其PID启动窗口。

> 当前运行状态更新：R50 已完成1179项原生测试、release及实际loader，服务器prepare/build/activate成功。实际PID3129438/startTicks44200932、binary1082e73f393dd7e2417ad978d9c6a7e0c6ab68ca2271dd1433d15c3cf305fe4c。原规格新窗口预热43.14秒通过，正式1800秒运行中；owner3131893/start44226103，runner3131919/start44226129。未通过最终11门，不勾选T1/T9验收；28日仍pending/unvalidated。下方检查点为历史。

> 2026-10-24 当前执行状态：R48 原窗口终态 4/11 拒绝；R49 预热失败，正式窗口未开始，已受保护恢复 R48（PID 3099327/startTicks 43706008），历史数据未回退。R50 从冻结 R48 仅修改 SQLite MM 编译配置及测试，47 组 1179 测试全部通过，release 构建中；尚未部署、尚未验收。详见 docs/audits/2026-10-24-r50-cache-contention.md。以下旧运行标识保留为历史证据，不可复用启动或收集旧窗口。自动跟进已按用户要求取消。

# BTC Trader Context Implementation Plan

> Acceptance correction: the first R48 harness stopped before warmup because its embedded warmup hash still named the old output. Failure artifacts are retained; no performance window ran. The corrected v2 harness verifies all readiness pins, exact frozen evaluator bytes and probe-only output change. It is actually running under owner PID 2939868 / startTicks 40974457, runner PID 2939869 / startTicks 40974463, protocol SHA c676844c7a8891547a77fb3c556969c327fb7666bb62191c002fff17c284c02d. Readiness passed on three consecutive real snapshots; full 1800-second result remains pending.


> Latest checkpoint (2026-10-24): R48 backend activated; actual binary SHA 15db2337fc8507bdddc174a470b586074f0a30e0deb9d9301252d88e9bdcc0be, health source 57558d400e828bf83c33d5b250e88be3bf9ba819077059363f8ce11124a568d2, readOnly=true. Native Linux 47 groups / 1177 tests passed. R47 pager-cache candidate rejected and not deployed. R48 original 1800-second / five-client / 11-gate window running under owner PID 2938953; pending terminal evaluation, not accepted. Resource baseline explicitly 4 GiB RAM / 5 GiB total. T0-T9/UI/report audit and 28-day strategy validation remain pending/unvalidated. Older checkpoints below are historical.


> 最新终态（2026-10-24）：R45原完整1800秒/5客户端窗口7/11拒绝；HTTP延迟门通过，但context65 stale、behavior15 stale、采样1次写错误/超时、producer P95=1062ms，原500ms目标未达。7文件已取回并重算原门，监督/runner/进程组均结束。不再监看旧进程或重跑同版窗口，转入真实behavior_evaluation共享writer锁5172ms的子步骤归因与修复，具体子步骤尚未证明。详见r45-runtime-window。以下发布/进行中状态为历史记录。


> 最新发布检查点（2026-10-24）：后台R45已实际激活并独立核对 /proc/PID/exe=9e35a909dfabce0cfbefdacb2dab52bb74ac03011dfc330641052891be2170d7，健康source=c5cb5f8c4169c6896125a2ede00be7d51cb10fbf90e1fe6c9a7e94a1459c148c。原47组1166项通过，8项Linux原生通过，前端/研究/配置/网络不变，无DB回退。原30分钟/5客户端窗口已真实启动，监督PID2832765、runner2832766、warmup ready；尚未终态，不能称性能验收通过。策略pending/unvalidated、原生200%及最终范围审计仍待完成。以下均为历史检查点。


> 最新检查点（2026-10-24）：生产后端R40，原完整30分钟验收9/11通过、最终拒绝；失败项为上下文新鲜度及producer P95（1038ms/目标500ms）。R45跨周期私有会话仅本地，实际poison/超时RED→GREEN、路径Windows3/3、真实时钟端到端93.33秒通过；每事务路径身份已由独立复审确认源码层闭合。完整Windows库574测试已通过（0失败/忽略，198.20秒），Linux引擎未就绪、native测试未执行，不可发布或宣称性能通过。28日自然证据仍pending/unvalidated，原生200%与最终交付审计仍待补齐。以下旧检查点均为历史记录，不能当当前状态。


> 当前执行检查点（2026-10-23）：前后端仍R38；研究源码R30修复重复初始化写锁及未处理的启动/尾部异常，服务器194项通过，实际激活终态0。R31已将研究CPU配额25%→100%（一核），其余隔离/预算不变。原25样本持续观察取得25个不同成功tick，最大年龄3839ms，无新增gap/采集错误或丢失，接口均fresh。整体尚未通过：上下文producer p95=867ms，研究准入及账本仍延后，正式1800秒/5客户端与UI/报告核对尚未开始/完成。旧失败窗口保留。根因及下一步容量证明设计见`docs/audits/2026-10-23-delivery-delay-root-cause.md`；T0–T9目标继续，未宣称策略验证。

> R33补充检查点：仅隔离原型推进，未改生产Rust。SQLite原生借用句柄Linux5项通过，单operation保守容量反例Linux16项通过（无skip、实际owner均终态、临时容器清理、前后R31/R38身份通过）。完整25样本归因确认capacity子计于intake；archive_read为业务读取，archive_write全0。即使反事实扣除全部容量成本，总p95仍554ms，不能宣称容量原型解决了500ms目标。下一步封闭实际容量API、账本分阶段归因，并验证真实准入/归档完整路径；来源及业务快照成本保留为共同优化目标。禁止把Windows显式拒绝的ownership用例替代Unix正向验收。T9仍未通过。


> R34/构建修复检查点（2026-10-24）：本地官方同版本 Linux SDK（区别于生产 c503）已实际完成父项目109单测+10outcome+5runtime；原生 intake、并发/ATTACH/硬额度/失败提交、warm initializer、历史事务及账本阶段诊断在此范围通过。旧 RED 与107/108失败保留，后者由保留legacy拒绝测试并补native并发基线测试修正，生产函数未为测试改判。跨新容器同源复用再过124项，814文件零改写、无Compiling、两条构建加测试命令共4.898秒。之前3GiB OOM、传输失败、warm内存预检失败均未记成功。缓存/源码内容身份工具在deploy中；下一正式发布wrapper仍需接线、审查及实际release证据。当前生产前后端保持R38，archive仍legacy；large-namespace真实账本/完整准入路径、500ms producer、1800秒五客户端、UI200%及回执报告核对仍开放。详见根因审计末节及.runtime/btc-trader-context-20261024-local-builder/build-cache-verification.json。未宣称完整T0–T9交付。

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. 默认在当前任务中顺序实施；本计划不授权自行启动并行子代理。

**Goal:** 在现有 BTC 合约监控中交付可信、可追踪、可评价的交易员上下文信息，不改变既有行为评级和交易安全边界。

**Architecture:** 复用现有匿名行为、V2 价格验证及案例台账，新增后台只读上下文快照和独立研究锚点。页面和合格通知读取同一版本快照；GET 不重算，统计从不可变真实回执锚点出发。

**Tech Stack:** Rust/Tokio/Axum/rusqlite；React 19/Vite 7/Axios/Vitest；现有 Python 离线比较脚本；不因本任务增加账户权限或第三方黑箱模型。

## Global Constraints

- 规格以 `docs/superpowers/specs/2026-10-20-btc-trader-context-taskbook.md` v1.0 为准。
- 数据协议 `trader_context_v1`；预测状态 `unvalidated`；只读 true、analysisOnly true、executionEnabled false。
- BTC B 候选、A/S 独立确认、C 不新推；ETH/山寨政策不变；历史不补发；不增加事件提醒数量。
- 原 B 不占用 A/S 既有 delivered 锚点；新上下文研究账本与原版本隔离。
- 当前价格年龄上限 10 秒，快照间隔 5 秒、有效期最多 15 秒；真实回执参考价年龄最多 5 秒。
- 缺失不等于零、未知不等于失败或成功、陈旧数据不刷新为 fresh。
- 仅使用截点时已收到的数据；不以未来价格、后补历史或后来基准重写过去结论。
- 只改明确列出的文件，实际首次编辑前记录 git 状态和生产来源。现有大量修改不覆盖、不回退、不自动提交。
- 只运行项目确有的验证命令；前端没有声明独立 lint/typecheck 脚本，不编造命令。
- Cargo 由主执行者串行运行，编译期间不编辑 Rust；失败先诊断并保留证据。
- 后续发布必须复用经 builder/锁文件/profile 校验的持久 target、独占 lease 和构建专用源码卷；未变源码保持 mtime，不用尝试编号改变 BUILD_GIT_SHA。部署编号保留在发布清单/镜像标签，healthz 核对实际内容指纹。仍运行所需 Cargo 构建/测试，不直接提升缓存二进制；正式接线先测试/审查，不回改冻结的 R38 证据。
- Python/研究服务/部署控制变更不自动重编未变化的 Rust/前端。观察超时先查同一实际 owner 的终态，禁止把超时当成重开构建许可；新变化只跑相应检查，完整发布验收仍保留。
- 新逻辑逐项 TDD。文档交付不代表应用功能已实现，本次只新增本任务书与实施计划。

## 文件与职责

| 文件 | 职责 |
| --- | --- |
| 新建 `src/contract_whale_monitor/trader_context/types.rs` | 版本化 DTO、状态、字段来源和缺失原因 |
| 新建 `src/contract_whale_monitor/trader_context/snapshot.rs` | 有界证据快照、截点和提交前有效期校验 |
| 新建 `src/contract_whale_monitor/trader_context/pressure.rs` | 成交/价格响应、稳定除法和事前基准 |
| 新建 `src/contract_whale_monitor/trader_context/structure.rs` | 冻结结构区及真实价量累计 |
| 新建 `src/contract_whale_monitor/trader_context/confluence.rs` | 时间对齐的现货/合约/OI/费率/强平背景 |
| 新建 `src/contract_whale_monitor/trader_context/opportunity.rs` | 已走距离、结构空间、启发式时机状态 |
| 新建 `src/contract_whale_monitor/trader_context/lifecycle.rs` | 上下文转换和既有消息失效更新意图 |
| 新建 `src/contract_whale_monitor/trader_context/outcome.rs` | 独立上下文锚点和 1/5/15m 结果 |
| 新建 `src/contract_whale_monitor/trader_context/mod.rs` | 模块出口及唯一后台运行入口 `TraderContextRuntime` |
| 新建 `src/storage/trader_context_repo.rs` | 版本化持久记录、索引、幂等事务和有界查询 |
| 新建 `src/api/trader_context_routes.rs` | 缓存 GET 与允许字段投影 |
| 按需修改 `src/api/monitor_usefulness_routes.rs` | 针对当前行为接口实际测得的查询/排队原因做有界读取或缓存改进，保持原研究语义 |
| 修改 `src/contract_whale_monitor/mod.rs`、`src/storage/mod.rs`、`src/api/mod.rs`、`src/api/server.rs` | 注册新模块和只读路由 |
| 修改 `src/app.rs`、`src/contract_whale_monitor/behavior_evaluation_runtime.rs` | 最小后台接线；不把新算法继续堆入 app |
| 按需修改 `src/contract_whale_monitor/execution_process.rs` | 只公开价格验证实际使用的结构参数，保持原行为结果 |
| 修改 `src/contract_whale_monitor/discord_notifier.rs` | 同一快照的解释及已成功发送消息的可验证编辑 |
| 新建 `toxic-order-monitor/src/api/traderContext.js` | 超时、版本校验和缺失/陈旧处理 |
| 新建 `toxic-order-monitor/src/components/TraderContextPanel.jsx` | BTC 主信息卡与案例详情 |
| 修改 `toxic-order-monitor/src/components/ContractWhaleMonitor.jsx` | 注入新卡，保留事件流、筛选与研究视图 |
| 修改 `scripts/behavior_comparison.py`、`scripts/behavior_case_review.py` | 新锚点、同预算比较、漏报审计，不改旧指标含义 |

`types.rs` 统一定义并导出 `ContextInputs`、`TraderContextSnapshot`、`TraderCaseContext`、`PressureContext`、`StructureContext`、`ConfluenceContext`、`OpportunityContext`、`ContextAnchor`、`ContextOutcome` 和 `ContextBuildError`。具体成员按任务书字段表实现，所有金额/价格字段附计量单位和来源。

模块间固定入口：

```rust
build_pressure(inputs: &ContextInputs) -> PressureContext
build_structure(inputs: &ContextInputs) -> StructureContext
build_confluence(inputs: &ContextInputs) -> ConfluenceContext
build_opportunity(inputs: &ContextInputs, structure: &StructureContext) -> OpportunityContext
build_snapshot(inputs: &ContextInputs) -> Result<TraderContextSnapshot, ContextBuildError>
```

以上是待实现的接口约定，不是当前已存在的函数。`ContextInputs` 封装已验证的有界来源、截点、既有过程/验证、当时已知结构、当时可知价格和成功回执；构造器不允许任意前端字段进入事实层。

## Task T0：业务契约、来源与基线

**文件：** 新增来源说明 `docs/audits/2026-10-20-trader-context-source-contract.md`，建立 `types.rs`；测试 `tests/trader_context_contract_tests.rs`。

**输入：** 当前生产来源及配置指纹，真实公共字段，现行通知策略。**输出：** 固定 DTO、状态和来源矩阵，供 T1–T8 使用。

- [x] 重新记录 git 状态、Cargo/npm 文件、后端/前端实际版本和部署文件范围；只导出允许的公共来源，不导出配置/令牌。
- [x] 为成交、价格、盘口、OI、费率、强平逐项记录字段、单位、source/received 时间、窗口、覆盖及不可观察的内容。
- [x] 固定 gradeProcessId/executionProcessId/sourceEventId 关联契约，分开原事件评级和当前价格支持，错配时新解释不可用，不借展示峰值或相邻案例。
- [x] 写失败测试：缺失序列化为 null、非有限金额拒绝、未知枚举不变成强方向、来源不匹配拒绝、回执不是已读时间。
- [x] 实现 DTO 和允许字段投影，固定任务书的状态顺序与版本。
- [x] 运行 `cargo test --locked --all-features -j 1 --test trader_context_contract_tests -- --test-threads=1`，保存先失败/后通过结果。通过条件是实际断言成立，编译错误本身不替代业务红灯。

## Task T1：快照运行时与读取可靠性

**文件：** `snapshot.rs`、`mod.rs`、`trader_context_repo.rs`、`trader_context_routes.rs`、按实际根因修改 `src/api/monitor_usefulness_routes.rs`、最小 AppState/生产循环接线；测试 `tests/trader_context_snapshot_tests.rs`、`tests/trader_context_routes_tests.rs`。

**输入：** T0 类型及已有行为/行情一致读快照。**输出：** `TraderContextRuntime` 每 5 秒发布不可变上下文，注册 `GET /api/contract-whale/trader-context?symbol=BTC`；单案详情 `GET /api/contract-whale/trader-context/cases/{case_id}?symbol=BTC`。

- [x] 写失败测试：GET 不增加写入/计算/通知计数；同截点结果一致；超时不重新盖时间；停顿 16 秒后不能仍为 fresh；相邻请求共用相同快照。
- [x] 新增 `TraderContextRuntime` 的单一后台任务、只读缓存 getter、单周期预算 1 秒和 skip-overlap 指标。新任务只在既有监控启用条件下运行。
- [x] 复用现有完整 4 小时来源、2,048 条/32 MiB 有界快照；超限或损坏时完整拒绝该轮，不从残缺数据创造“新行为”。
- [x] 在锁外计算；短事务提交前再次校验证据 expiry；记录 source/capture/queue/start/finish/publish 时钟。
- [x] API 最多返回 20 案；详情最多 24 转换、20 结构区、12 来源。case id 只接受既有规范且最长 512 字节；缺案返回明确不可用，不全表回扫。
- [x] 分别给现有行为接口做连接等待、查询计划、计算及序列化取证；缓存/索引修复必须与根因对应，不能只放宽超时。
- [ ] 运行 T1 两个测试目标，随后以 5 客户端/5 秒轮询做 30 分钟运行测试；给出 p95/p99、超时、snapshot 年龄、采样入库和溢出结果。

## Task T2：价格控制权

**文件：** `pressure.rs`、DTO/快照接线；测试 `tests/trader_context_pressure_tests.rs`。

**输入：** 同一真实闭合窗口的执行买卖名义量、开始/结束 mid、事前历史。**输出：** `PressureContext`，由 `build_pressure` 产生。

- [x] 写失败用例：买 800 万、卖 200 万、起价 100,000、终价 100,100；净量为 600 万，占比 0.6；响应约 9.995 bps，每百万净量响应约 1.666 bps。
- [x] 写反例：主动买入同样大但终价 99,900，顺向响应为负，不显示有效上推；买卖平衡时单位净差响应为空。
- [x] 按任务书公式实现，稳定条件为净名义至少 100 万美元且净差占比绝对值至少 0.05，仅控制该派生字段是否可用。
- [x] 基准仅取截点前 7 天、同方向同窗口；少于 200 个有效窗口返回样本不足。添加未来巨大成交不能改变过去窗口基准或结论。
- [x] 复用既有被动证据；没有配对证据的“卖出但未跌”只能描述推进弱，不能命名为吸筹。
- [x] 运行 `cargo test --locked --all-features -j 1 --test trader_context_pressure_tests -- --test-threads=1`；同一输入不得改变 canonical grade。

## Task T3：结构、空间与时机

**文件：** `structure.rs`、`opportunity.rs`，按需公开 `execution_process.rs` 的实际缓冲；测试 `tests/trader_context_structure_tests.rs`、`tests/trader_context_opportunity_tests.rs`。

**输入：** 已验证历史价格、真实价量累计及既有 V2 冻结边界。**输出：** `StructureContext` 与 `OpportunityContext`。

- [x] 写失败测试：行为前区间高点 100,200，后续涨至 101,000，过去冻结高点仍为 100,200；不得把后值用于首次判断。
- [x] 接通事前 60 秒、闭合 5/15/60 分钟及前 UTC 日边界；显示来源和时区；缺失整段历史时该层级不可用。
- [x] 真实 VWAP 用原始执行累计；没有真实 price-level 累计时成交密集区返回不可用。需要扩展公共价量采集时先提供独立字段与重放测试，再展示密集区。
- [x] 复用既有两根闭合 15 秒价格和动态缓冲的接受/失效结果；公开真实用到的缓冲值，不再复制同类判定器。
- [x] 方向为多、当前价 100、对侧区近端 106、失效边界 98 时，结构距离为 6、风险距离为 2、比值为 3；三个值均为观察几何，不能变为收益预测。
- [x] 若首见价 100、冻结对侧近端 110、当前价 107，progress 为 0.7，显示 already_extended；无对侧区或无失效边界必须显示证据不足，不能显示无限空间。
- [x] 实现任务书固定的状态优先顺序；测试失效覆盖“已经延后”、未知覆盖所有强状态、无成本来源则成本后字段为空。
- [x] 串行运行 T3 两个测试目标；对 `execution_process` 既有测试做同输入兼容检查。

## Task T4：跨市场与风险背景

**文件：** `confluence.rs`、后台输入适配；测试 `tests/trader_context_confluence_tests.rs`。

**输入：** 实际已接通来源、各自 source/received 时间、窗口、合约规格和质量。**输出：** `ConfluenceContext`。

- [x] 写失败测试：同窗合约偏多、现货偏空，必须输出冲突；现货缺失不能自动等于确认或否定。
- [ ] 按同窗计算主动成交和价格响应；保留每个来源的数据年龄，不用接收时延伪造谁先发动。当前仅有主动成交生产路径与手工价格响应测试；venue_price_responses 生产仍为空，须补不可变真实成交价观测→inputs→confluence完整证据后才能勾选。
- [x] 两个 OI 输入分别 10 BTC 和 100 万 USD 且缺合约/价格转换依据时，不能合计；同源 OI 断档不能当成平仓或新增持仓。
- [x] 费率显示当前估计/最后结算和周期；强平明确实际采样范围；不写账户归因。
- [x] 来源只覆盖两家时显示“两家观测来源”，不显示“覆盖全市场百分比”。
- [x] 运行 `cargo test --locked --all-features -j 1 --test trader_context_confluence_tests -- --test-threads=1`。

## Task T5：网页信息卡与详情

**文件：** 新 API adapter、`TraderContextPanel.jsx`、`ContractWhaleMonitor.jsx`；测试 `TraderContextApi.test.js`、`TraderContextPanel.test.jsx`、既有 `ContractWhaleMonitor.test.jsx`。

**输入：** T1 GET 的同版本汇总。**输出：** BTC 页面主卡和详情，引用原有案例/事件，不新增买卖操作。

- [x] 写失败测试：缺失显示“未知/数据不足”，不显示 0；过期撤销强方向和动效；unknown 不能变为“适合开仓”；不同版本不能拼成一张卡。
- [x] 主卡按“行为与方向压力 → 价格支持 → 位置/时机 → 失效参考 → 支持与反证 → 数据年龄”排列；六类详数移入详情。
- [x] 保留当前横向导航、字体主题、评级筛选和事件流。沿用当前真实数据动效约束，不添加随机动画。
- [x] adapter 保留服务端 asOf/expiry；错误时只可展示带原时间戳的陈旧内容。浏览器时间不能把服务端旧样本变成新证据。
- [x] 运行 `npm --prefix toxic-order-monitor test -- --run src/tests/TraderContextApi.test.js src/tests/TraderContextPanel.test.jsx src/tests/ContractWhaleMonitor.test.jsx --maxWorkers=1`。
- [ ] 运行 `npm --prefix toxic-order-monitor run build`。人工核对桌面/窄屏、键盘、缩放、长时间断流、页面后台恢复及 reduced motion；如需浏览器交互，遵守仓库 Jev/Brave 路由。

## Task T6：真实回执与结果账本

**文件：** `outcome.rs`、`trader_context_repo.rs`、真实回执接线；测试 `tests/trader_context_outcome_tests.rs`；复用现有 `behavior_evaluation`、TOF 结果与价格来源。

**输入：** 实际平台成功回执、版本化上下文、当时已知参考价、之后真实价格路径。**输出：** 不可变 `ContextAnchor` 和版本化 `ContextOutcome`。

- [x] 写失败测试：B 回执和 A 回执属于同案例但各自时间独立；B 仍不能占原 A/S delivered 锚点；重复回执及编辑原消息不新增提醒或改第一时间。
- [x] 新增 `contract_trader_context_snapshots`、`contract_trader_context_anchors`、`contract_trader_context_outcomes` 三张表及 `(case_id, observed_at_ms)`、`(status, horizon_end_ms)` 索引；新表不改写旧账本枚举。
- [x] 真实消息唯一身份为平台 + 实际 message id，首次投递规则版本不可变；保存阶段来源。编辑或升级规则不能把同一消息算第二次投递。汇总同时提供去重案例数和消息数，避免增强提醒刷样本。
- [x] 新研究详情快照保留 30 天、结果/锚点保留 90 天；新增表总预算 250 MiB。到限不能静默删除 pending 或完整分母；停止新研究采纳、记录 intake_overflow，既有监控/推送照常，报告标记研究覆盖不完整。只按已冻结保留策略清理已成熟到期研究记录。
- [x] 参考价 source/received 不晚于锚点且年龄最多 5 秒。新路径覆盖低于 95% 或最大间隔大于 10 秒记 unknown；不到窗口末端记 pending；不放宽旧结果版本规则。
- [x] 构造方向为空、顺逆均触及但无法排序、总振幅 500 但顺向未达、费用未知、迟到数据、单条损坏、批事务中断的测试。
- [x] 输出 1/5/15m MFE/MAE、终点变化、顺逆 500、首次顺序和覆盖；实际费用/可执行价缺失时禁止利润宣称。
- [x] 运行本目标及 `contract_behavior_evaluation_tests`、`contract_behavior_runtime_tests`、`tof_alert_outcome_tests`、`tof_delivery_evidence_tests`，串行并保留失败记录。

## Task T7：既有 Discord 解释与失效闭环

**文件：** `lifecycle.rs`、`discord_notifier.rs`、现有安全发送客户端的定向编辑能力；测试 `tests/trader_context_discord_tests.rs`、现有 `btc_candidate_alert_tests` 和 `contract_event_tape_delivery_tests`。

**输入：** 仍在有效期内的同源上下文、既有合格通知和真实回执。**输出：** 同一事件的增强解释或已验证原消息的编辑结果。

- [x] 写失败测试：新卡和消息引用同 case/version/asOf；最终重读自身评级；过期上下文不复活；上下文缺失不捏造方向，也不擅自吞掉原有合格候选提醒。
- [x] 先生成影子 payload 并对照旧决策；相同输入的资格、频道、提及、去重和首次发送数量必须相同。
- [x] 通过后仅增加“当前压力、价格支持、位置/时机、失效参考、反证、数据年龄”；保留 B 未确认文案与 A/S 独立阶段。
- [x] 替换/折叠原冗余诊断而非无界追加；按既有客户端的平台消息上限测试边界，不能让新增解释导致原合格通知整条被拒绝。原评级与当前已失效价格方向分栏说明。
- [x] 失效编辑只能使用已持久化、已验证频道和来源的原成功 message id；沿用允许的 webhook 验证，拒绝外部自带 URL/接收者、批量提及和未确认目标。
- [x] C 不新发；没有回执/权限则网页和审计更新，外部状态 unavailable。编辑返回未知时标记 update_unknown，不盲目新发或重复编辑，不重置原结果锚点。
- [x] 通过本目标及现有候选/去重/提及/通知回归；上线不发送测试广播或历史案例。

## Task T8：同预算效果、消融和漏报复盘

**文件：** `scripts/behavior_comparison.py`、`scripts/behavior_case_review.py` 及对应 `test_behavior_*.py`；新增导出报告只包含允许汇总。

**输入：** 冻结规则和真实前向锚点；不能将历史 confirmed、首次发现或旧事件 VWAP冒充收到提醒后的结果。**输出：** 可复算 JSON/CSV 和中文报告。

- [x] 先写失败夹具：重叠案例、候选/确认混合、未知分母、缺少真实回执、开发/留出跨界、未来选样和成本缺失不能生成虚构优胜结论。
- [x] 分别保留现行行为、单纯放量、任务书明确的新“放量且动量”、旧 `volume_momentum_baseline` 原定义及无信号窗口，规则身份不混淆。
- [x] 实现 context_shadow_v1：仅选事件时已知的同源、新鲜、行为/价格共同确认、context_available 条件；只研究，不改变实际提醒。为按结果筛入/筛出的泄漏写反例。
- [x] 同预算主比较每天实时最多 6 个独立案例、相同方向簇间隔 15 分钟，先到先用；保存被预算拦截的全部候选。不得全日结束后用未来信息挑最强 6 个。
- [x] 冻结至少 28 日首轮前向观察计划、分层口径及主指标；按时间留出，隔离跨界 15 分钟标签，按日/行情块计算区间。
- [x] 实盘主指标为真实送达后 15 分钟顺向先于逆向达到 500 美元的比例；基准差值只在下一步骤规定的共同模拟时钟中比较。同步报告 MFE/MAE、提前量、失效、unknown、延迟；逐项移除持续性、结构、盘口和现货证据做消融。
- [x] 实际消息效果独立用真实回执；未发送基准统一在各自本地准入后加 2 秒做模拟，并报告 0.5/5 秒敏感性。模拟数据不得写进真实回执表或标作真实送达，观察性子集比较不宣称政策因果增益。
- [x] 大行情漏报复盘必须使用独立完整价格窗口、预先冻结的 500 美元路径定义及候选/拒绝日志；未覆盖的时间不能记为没有漏报。
- [x] 执行 `python -m unittest discover -s scripts -p "test_behavior_*.py"`；随后在去隐私、固定哈希的观测导出上复算。工程完成不替代统计通过，未证明增益继续 unvalidated。

## Task T9：分阶段发布与交付审查

**文件：** 审核范围内的阶段源码、测试、文档和新的冻结发布清单；复用已有单服务隔离发布保护，不编辑已经准备过的旧发布输入。

- [ ] 阶段 A 只交付快照/诊断；B 交付网页和研究；C 交付既有通知解释/原消息更新；D 交付前向比较。每阶段均能独立测试与回退。
- [ ] 每阶段先运行对应新测试，再运行既有行为、事件流、评级、通知、价格评价和 ETH 回归；前端阶段运行指定 Vitest 及 build。不要在文档尚未执行时填入通过数量。
- [ ] 冻结当前服务器来源和小范围补丁，隔离构建，保护其他服务/配置；构建任务优先让线上采集运行。记录构建期间与构建后时效，不把构建负载下的单次速度当 A/B 因果结论。
- [ ] 正式激活前核对源码、镜像、程序哈希和所有通过记录。激活后检查健康、只读、无历史补发、当前新鲜数据、通知去重、30 分钟性能及入库一致性。
- [ ] 数据库采用向后兼容新增表；回滚应用镜像和对应源码，不回退观测数据库、不重置历史回执、不重复发送已知消息。
- [ ] 提交独立工程审查和策略证据审查。自然候选未出现时明确没有真实新回执，不伪造消息；旧行为 API 仍降级时单列问题，不签全站读取稳定通过。
- [ ] 仅在用户明确要求时提交代码。最终交付源码范围、测试、运行证据、案例、效果报告、已知限制和回滚记录。

## 任务书自查

- 六个用户问题分别对应 T2、T3、T3、T5/T7、T4、T6/T8。
- 快照读取及已有查询降级由 T1/T9 单独验收，不用策略分数掩盖。
- 当前 B/A/S/C 政策、无历史补发、真实回执、研究与生产隔离由全局约束和 T6/T7 保护。
- 新类型/函数只在类型及模块契约中命名，不假装仓库已经实现；执行时逐项补齐并运行明确测试。
- 完整价量数据不足的成交密集区明确为不可用，并列出采集依赖，不用假热区替代。
- 预测能力的结论由 T8 决定，工程通过和样本满额均不能自动迁移评级或推送。

## 执行记录（2026-10-21，本地工程与线上验收分开）

- T0–T4 本地最近整体门禁：Cargo3546，331 单元及 73 集成断言通过。T1 生产 30 分钟性能、采样及旧接口改后证据仍待执行。
- T5 本地 80、服务器权威前端增量候选 85 项通过，两份构建通过。桌面/380 CSS px、键盘、停流、后台恢复及重复旧响应时钟已验证；浏览器 200% 缩放快捷键未生效，明确未覆盖，保留该人工验收项。
- 前端候选只含本任务 7 个文件；原有 71 处本地与服务器差异未带入。公共 mockSignals 源码由服务器单独导出补齐，未用本地不同版本替代。
- T6/T7 本地工程完成。最终完整门禁333单元+47集成=380通过；随后采集冻结/保留检查4目标26通过。真实新消息自然验证仍留给T9，未发送测试广播或历史案例。
- T8 已实现独立前向研究采集/报告，Python50通过，两项独立审查时间边界反例已实际红绿。协议28日、纸钟0.5/2/5秒、每天6例/同向15分钟；真实回执单列。组件移除为观察诊断，上游选择依赖不具备生产因果可识别性，禁止宣称收益增益。研究服务尚未在服务器激活。
- T9 后端43文件已冻结到全新发布目录并完成服务器prepare，隔离构建已启动；尚未切换后端/前端/研究服务，生产30分钟验收未执行。统计仍unvalidated。


### 2026-10-21 04:37 UTC+8 运行验收修复记录

T8工程与导出机制已实现：Python52项通过，生产首份只读报告4文件校验一致，真实新消息0；28日观察仍pending/unvalidated，组件探针不是因果消融。T9后端r1与网页r2、研究r2已激活，首轮390秒检查未验收：旧行为185/395次stale、当前上下文15/395次stale；底层价格≤3.3秒、采样156入库156，但1次写超时。

实测旧候选历史汇总每轮读2万条约30MB，读取与解析超过2秒。后端r2仅1文件，历史任务独立30秒节流、3秒含排队预算、60秒到期；实时路径保留1秒预算。真实失败隔离反例红→6项绿，独立复核无阻断。网页r4仅3文件，明确独立历史时间、渲染时到期清空历史统计，保留当前候选与采样；4条真实红已修复，本地31项、权威候选120项通过。r3未激活保留审查轨迹；r4已上传未stage。后端r2仍在服务器隔离构建，后续必须重新完整30分钟验收，不拼接失败窗口。
### 2026-10-21 06:30 UTC+8 持续验收状态

后端r4及网页r4已上线，后端575/网页126项通过。r4正式窗口455秒后未通过：5次上下文stale、1次跳周期，底层价格<=3.2秒、采样182=182且无新增写错误。保留拒绝记录，不拼接后续窗口。只读SQL/CPU取证后，r5仅5文件：精确时间索引替代现货逐笔一小时ID全表retain；全部pending为空时单调5秒idle探测，队列/任何pending仍250ms。实际红绿、本地372通过，独立复核无阻断；新包隔离构建中。最终30分钟/来源完整性/最终导出/浏览器截图/交付收尾仍待执行，目标继续active。


### 持续运行验收 2026-10-21T07:22:14.237258+08:00

后端r5已上线但运行未验收，395秒窗口保留为拒绝：5次上下文过期、1次独立价格查询超时；158条采样全部入库且无新增丢失/写错误。r6单文件空消息任务修复已通过本地380项及独立审查，隔离构建中。最终完整30分钟、导出和浏览器核验仍未完成，目标继续active，策略unvalidated。


### 持续验收 2026-10-21T07:46:00.830762+08:00

r6因回执测试把单次worker结束误当成持久化完成而未过门禁，未激活。r7运行模块与r6相同，只修正测试按真实250ms调度重试、保留原始ACK和方向计数断言；确定性持锁实际红绿、本地381项通过，独立复核无阻断。r7已冻结2文件并进入服务器隔离构建。线上仍后端r5/网页r4/研究r2；最终完整30分钟和QA仍待完成。
