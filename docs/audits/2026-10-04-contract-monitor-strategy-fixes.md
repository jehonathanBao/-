# 合约监控策略实用性修复：本地审计与发布边界（2026-10-04）

## 当前状态

本轮修改已在本地脏工作区完成工程验证；**未部署、未重启服务、未发模拟 Discord 消息、未进行交易或历史回放**。监控仍为只读，`executionEnabled=false`。通过测试只能证明当前代码的局部行为，不能证明生产延迟恢复、自然通知送达、Linux 容器兼容或策略盈利。

## 整轮修复内容

| 范围 | 修复后用于看盘的含义 |
| --- | --- |
| 方向与参考价 | 多空相等或差异很小时保持中性；单条证据不再自动变成 100% 的方向强度。规则强度以 `/100` 表达，不称为获利概率。价格带在替代交易模块和实际 intelligence 页面路径均标为估算，无有效报价时显示不可用。 |
| V4.2 观察门控 | 成本参数必须有限且非负；加权观察净均值和净中位数都为正才满足该项资格。毛方向命中达标但成本后不合格时关闭。保留因果截止、成熟度、episode 去重、有效样本量、覆盖、质量和操作门控；历史来源改称 `historical_observed`，旧记录读取也统一语义。 |
| 每日预算 | OPEN 与 CANARY 共用滚动 24 小时上限；一次选中的事件原子保留一个名额，其他预测周期不重复扣预算，重试保持幂等。重试记录当前诊断但不再次计费，原预算记录与首次计费评估的关联保留。跨版本旧记录保守计数，SQLite 增量迁移和并发争用测试已覆盖。 |
| 事件读取与统计范围 | 同一次请求中只复用完整身份、规则版本、币种、窗口和阈值配置均相同的成功评级读取；缺失和错误不缓存。增加分阶段汇总耗时与命中计数，汇总接口明确 `scope=global`。仍保留原有并发、缓存时效和冷请求等待限制；线上延迟改善需发布后实测。 |
| TOF 与短时有毒订单 | VPIN 及其相对分位属于同一成交证据，独立确认还需真实盘口风险。候选、发送和文案均检查来源、可用性、资格及实际时间；过期信息不再描述为当前观测。小时结构证据区分未观察到、未支持、未开启、过期和低于条件，79 分挤压路径仍低于原有 80 分门槛。 |
| 强平与山寨诊断 | 买卖占比不冒充放量，盘口不平衡不冒充实测深度缺口；有来源的深度撤退仅作为代理，缺失特征和不支持的预测保持未知。山寨明确区分本进程累计丢失、近期背压、数据新鲜度和未验证的窗口完整性；本进程记载过丢失时，传输恢复也不把整体分析状态宣称为正常。 |

完整本轮清单见 `.runtime/strategy-fix-20261004/release-files-all.txt`。初始采集遗漏的一份既存山寨测试已由未变更的 pre-task4/pre-task5 副本补齐，且规范化哈希与服务器一致；证据见 `baseline-supplement.json`。不能把当前 Git HEAD 的全部脏差异作为本轮修复包。

Task 6 的准确变更范围和哈希见 `.runtime/strategy-fix-20261004/task6-product-manifest.json`；相对于已保存的 `pre-task6` 源码差异见同目录 `task6-product.diff`。共九个文件：`src/contract_whale_monitor/trading/mod.rs`、四个 `src/contract_whale_monitor/intelligence/{mod,liquidity,opportunity,signal_compression}.rs`、`tests/contract_whale_routes_tests.rs`、`toxic-order-monitor/src/components/ContractWhaleMonitor.jsx`、`ContractWhaleMonitor.test.jsx` 和 `ContractWhaleApi.test.js`。后两个测试包括复核后补充的真实缺失/零价位回归。更早任务的源码及测试以初始保存基线为准，不能用当前 Git HEAD 代替本轮基线。

## 行为与边界

- 实际显示的 `intelligence.tradeIdeas`、流动性行为和机会区统一只接受有限正数报价。主报价无效时使用有限正数市场价；两者均不可用、区间溢出或舍入后不为正时，不显示可用价格带。
- 百分比生成的价格带明确写作“估算参考风险带（需确认）”；风险边界是按锚定价和百分比估算的参考，不宣称测得吸收位或压制位。流动性行为说明改为推断语气；无价格区间显示“参考价不可用”。实际桌面端避免对已带估算文案的标签再次加前后缀。
- **Task 6 本身**未再改变等级、显示/通知门槛、全局预算、去重、经济门控、通知资格或执行路径。整轮前五项任务已对观察净边际、TOF 原始证据门槛等做过独立修复，不能把这些说成整轮未变。BTC/ETH C 级仍仅展示，山寨币通知仍限 S 级；事件重要性与方向质量分别判断。
- 前五项任务的观察净边际、共享滚动 24 小时事件预算、独立证据和输入完整性诊断仍保留；当前 Task 6 没有再次修改这些规则。BTC/ETH C 级仅展示、山寨 Discord 仅 S 级继续生效。

## 本地证据

Windows Rust 使用 VS2022 BuildTools `VsDevCmd.bat -arch=x64`，Cargo 全部 `-j 1`、测试 `--test-threads=1`，没有并行编译。Task 6 回归首先在实际 intelligence 构造函数中复现 NaN 锚点和非有限参考区间，日志分别为 `task6-red-trade-idea.log`、`task6-red-intelligence.log`；桌面估算文案重复的红灯为 `task6-ui-red.log`。修复后 `task6-green-intelligence.log` 为 2/2，通过实际路由的 `task6-route-green.log` 为 1/1；`task6-ui-green.log` 为 1/1。

整合检查的 `task6-lib-all-features.log` 为 290/290；`task6-integration-green.log` 覆盖 11 个后端集成目标共 224/224，包括 API 安全、事件投影、等级与持久化、BTC/ETH C 级通知抑制、山寨币 S 级路由、经济/通知门控、TOF、清算代理和合约鲸鱼路由。`task6-cargo-check.log` 中 `cargo check -j 1` 成功。`task6-rustfmt-final.log` 为对本轮六个 Rust 文件执行 `rustfmt --check` 的成功记录；只格式化本轮新增代码，保留既存文件的原有换行约定。`task6-local-frontend-test.log` 为五个相关文件 152/152，`task6-local-frontend-build.log` 为 Vite 构建成功；构建仍提示已有的 ECharts 分块超过 500 kB。这批整合检查先于下述最终门控诊断补修；补修后执行其覆盖的 37 项校准回归及两文件格式检查，前端逻辑未变。

山寨独立服务最终套件为 114/114（`task5-review-alt-suite-green.log`）。较早任务还分别完成校准 36 项、迁移 1 项、事件读取 48 项、TOF 与通知以及强平的专项红绿回归；这些与后续套件有重叠，不相加成唯一测试总数。各任务报告记录了初次失败、修正及最终通过的日志。部分既存文件的整文件格式检查在保存基线也失败，已保留证据并仅处理引入的代码；当前 Task 6 六个 Rust 文件的专项格式检查通过。

Task 6 复核后的两个小项已补齐：实际成功的最终格式检查日志，以及缺失/零价格带通过公开 API 规范化后仍不可用的测试和桌面展示测试。最新覆盖日志 `task6-review-ui-final.log` 为本地 API/监控 117/117，`task6-review-server-candidate-ui-final.log` 为合并候选 122/122。这次只新增测试和证据记录，产品逻辑未变，未重复执行已经通过的 Rust 整合套件和前端构建。

整轮独立复核另发现一处重要的一致性问题：事件 A 合格、同组事件 B 因成本关闭、再重试 A 时，状态虽为 A 的 OPEN，健康接口却可能读取 B 的负净边际。`final-gate-fix-red.log` 已复现成本 30 与预期 15 不符。补修让每次状态更新都保存同一次诊断，重试的评估不计费且不改原预算关联；`final-gate-fix-green.log` 为 37/37，覆盖 A→B→A 的成本、净均值/中位数、样本、时间与状态对应，以及仅一份预算/计费记录。此次未放宽经济或通知资格，只针对该后端风险重跑校准套件。

## 服务器候选与发布前核对

控制端只读校验的九个服务器漂移文件保存在 `.runtime/strategy-fix-20261004/server-current`，原始哈希见 `server-current-hashes.json`。基于“服务器现状、初始本地基线、本轮本地修复”的三方合并候选在 `server-merge-preview/merged`；九文件的具体候选哈希、逐文件处理说明在 `server-candidate-manifest.json`，服务器现状到候选的差异在 `server-candidate.diff`。四处文本冲突已逐段解决：保留服务器的 V4.2 门控状态解释与像素布局/资源抽屉测试，同时纳入本轮净收益门槛、清算代理和丢包完整性提示。另一个无文本冲突的测试文件合并后重复导入，已仅在候选副本中去重。候选只存在于本地工件，不覆盖产品源码或服务器。

隔离前端位于 `.runtime/strategy-fix-20261004/server-candidate-frontend`；仅复用既有 `node_modules` 连接，不复制 `.env`、凭据或运行数据。七个服务器独有的组件/样式仅在该隔离副本中作为**未变更依赖**使用，已按 `server-full-dependency-hashes.json` 核对；准确路径与暂存哈希在 `server-candidate-dependencies.json`，不包含在修复叠加包内。隔离候选的 `task6-server-candidate-frontend-test.log` 为五个相关文件 159/159，`task6-server-candidate-frontend-build.log` 为构建通过，同样有大于 500 kB 分块警告。候选九文件补丁针对服务器只读 LF 快照执行 `git apply --check` 通过。

合并后的 Rust 漂移测试 `tests/contract_event_routes_tests.rs` 在独立 `.runtime/strategy-fix-20261004/server-candidate-rust` 中、搭配当前本地产品源码与公开编译期静态资源运行，`task6-server-candidate-rust-test.log` 为 46/46。首次隔离编译缺少 `web` 和 `docs/usage-guide.md`，只将这些公开资源补进测试副本后成功。服务器原有的该测试文件相对于初始本地基线删除或迁移了部分测试，因此本地目标是 48 项，候选目标是 46 项；两者的通过数不能互相代替。此验证仍不是 Linux 服务器编译或部署验证。

发布需要另行授权。在任何发布前，逐文件核对服务器现状哈希与候选清单，对未解释漂移停止；保存实际服务器文件、配置和镜像身份，应用仅包含已审阅源代码/测试的叠加包，随后做 Linux 容器构建、页面实际显示、只读 API、安全门槛、延迟和自然通知回执核验。回滚以保存的服务器文件和镜像身份为准；已有预算保留相关迁移为增量数据变更，不能通过删除或倒退生产数据库来“回滚代码”。

尚缺冻结规则下的 shadow 样本、含成本的观察净收益与方向校准、自然事件通知回执、服务器实际页面/时延及 Linux 候选构建证据。因此当前不得称策略盈利、可实盘或已完成生产验收。

## 最终复核与交付

六项任务均通过独立规范与质量复核。整轮复核读取了完整初始基线差异及九份服务器合并差异；发现的重试诊断一致性问题已用红绿回归修复并复核关闭，最终结论为 **Ready for local reviewed source candidate: Yes**，无剩余可操作问题。原问题与关闭证据均保留在 `.runtime/strategy-fix-20261004/final-review.md`，不能把此前 `With fixes` 的原始结论误当作当前状态。

交付分为 `release-candidate.zip`（本地基线）和 `release-server-candidate.zip`（已合并服务器差异的候选）。两包各包含 47 个 after 文件、45 个 before 文件，以及清单、补丁、README 共 95 个条目；其中 45 个为源码/测试，另 2 个为新增审计文档和 TOF 操作说明。不包含配置凭据、环境文件、数据库、运行数据、构建产物或二进制。服务器独有的七份未变更前端依赖不进入叠加包。包内 `before/` 用于补丁验证，不能替代实际生产配置、数据库与镜像的备份。

两份补丁对各自保存的 before 快照执行 `git apply --check` 通过；归档步骤逐条核对清单、源文件哈希、ZIP 路径与 ZIP 解压字节哈希。最终归档身份记录位于包外的 `release-candidate-archive.json`、`release-server-candidate-archive.json` 及 `final-release-verification.json`，避免在归档内嵌其自身哈希。2026-10-04 12:00:46 UTC+8 的服务器只读核对共 47 个路径，无新漂移（45 个既存文件、2 个预期不存在的新文档）；发布时仍必须再次核对，任何新增漂移先解决后应用。

当前交付完成的是本地修复、相关测试、独立复核及可审阅候选包；服务器尚未应用这一轮修改。依用户提供的全局 AGENTS.md 第 1 条，部署需要明确授权，授权后再执行实际服务器备份、Linux 构建与运行验收。
