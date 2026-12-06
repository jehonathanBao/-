# 合约监控深度优化：需求与完成证据审计

日期：2026-10-26。状态：按用户最新要求，工程交付和服务器源码同步已完成；剩余200%浏览器验收由用户取消，结果未验证。依据用户批准的[设计](../superpowers/specs/2026-10-26-contract-monitor-depth-optimization-design.md)和[六项实施计划](../superpowers/plans/2026-10-26-contract-monitor-depth-implementation.md)。本次只同步源码，没有执行构建、发布或重启；自然效果、原生产运行门及正式提醒迁移没有据此获准。

## 逐项工程证据

| 任务 | 当前结论 | 可复核证据与适用范围 |
| --- | --- | --- |
| P0-1 来源阶段归因 | 工程完成、独审通过 | `.runtime/contract-depth-20261026/p0-1-implementation-report.md`、`p01-review-report.md`；48 项定向验证。固定阶段单调计时、最近成功/失败、原截点交接。source_total 包含排队，但止于 handoff 调用前，不能冒称整个 context 总耗时。 |
| P0-2 来源与价格契约 | 工程完成、独审通过 | `p0-2-implementation-report.md`、`p02-final-validation.json`、`p02-review-report.md`；131 Rust、27 前端及 build、11 Python。真实 parser→bus→observer→SQL/activation→context 合成贯通；flow 到 SQL 另有明确合成接缝。价格局部精确反序列化修复，原 storage 身份/SHA/时钟门不变。 |
| P0-3 测量后局部优化 | 工程完成、独审通过 | `p0-3-implementation-report.md`、`p03-review-report.md`、`p03-abba-results.json`；A/B 833 输入仅一行 clone→move 差异，实际冻结二进制主 ABBA128、另观察64，192 样本均保留。200 来源/2 cases 的复制均值少 0.412622ms，不外推整体 source 差或线上达标。 |
| P1-1 行为证据投影 | 工程完成、独审通过 | `p1-1-implementation-report.md`、`p11-review-report.md`；最终 revision 19aecd9be7520c0009c50696b5eb06f26d25cbb5d8ef787fe33b70a937651c4c，835 输入、10 文件闭环，当前37+41测试通过。H1/H2、支持/冲突/缺失/竞争解释、未乘方向的确认时机损耗；原父方向与发送门不变。 |
| P1-2 独立研究与复算 | 最终研究工程spec/quality独审通过 | 历史192 Python/18 CLI/180产物保留。最终`p12-final-review-final-report.md`、`final-review-r1-r2-final-closure.md`：209 Python、72 CLI（36报告+36实际复现）、792产物SHA，独立49项检查通过。协议v2冻结七项三值证据删除，源窗/分段、同源响应旁证矛盾及坏枚举类型已关闭；原主结果与预算保持。自然/生产DB读取0。 |
| P2-1 只读观察卡 | 实现及普通倍率桌面验收通过，200%由用户取消 | `p21-review-report.md`、`p21-uat-report.md`、`p21-root-verification.json`；定向153、完整96文件1191及build通过。实际组件/hook/adapter呈现六项摘要，畸形子层拒绝保留父层、历史保留、原时效门内5257ms受控故障撤回已核。用户最新明确“不检查了”，剩余200%原生缩放验收取消，保留未验证状态。 |

未特别注明的运行产物名均在忽略目录 `.runtime/contract-depth-20261026/`。这不是提交清单；本目标没有自动提交。

## 不得混为完成的验收层次

| 层次 | 状态 | 判定依据 |
| --- | --- | --- |
| 数据/计算/时钟的本地工程验证 | 限定工程范围通过，逐任务见上表 | 合成输入、原实际调用链、独立复算、来源版本及哈希；最终研究结构、消融及补修已独立关闭，没有伪造自然样本。 |
| 行为解释的当前观察可用性 | 后端与普通倍率展示已核，200%用户取消 | 仅 latest_frozen_source_window 和既有过程摘要；不是主体身份、隐藏储量、逐包连续性、全反侧全集或同场所冻结区间接受证明。 |
| 自然前向信息增益 | 尚未验证 | 新版本独立28日/14-14/purge、固定两假设、主对照、未知分母及多重比较；本地测试不能替代成熟自然样本。 |
| 生产运行与原准入门 | 原运行验收未执行 | 历史R45/R65仍有原500ms门失败；本次仅作服务器身份确认与源码同步，未部署或重跑原11门，不把局部复制节省外推为运行达标。 |
| 正式提醒迁移与可兑现收益 | 未授权且无此结论 | 新解释和研究不拥有发送资格；没有可执行价、费用、滑点和队列证据，不报告交易利润。 |

## 保留的验证限度与后续复核点

1. P0-3 是同机两档非空合成实验，200 来源档只有2个case；没有证明20卡满载或活跃历史并发的性能。主128样本均成功，但复用测试harness时应增加失败计时分母、完整计划状态及同锁构建产物身份记录；现有逐原始样本和固定二进制已被独审核实。
2. P1-1 容量反例真实经过 wrapper 和 SQLite 原65536B门，20张父卡逐字节保持；receipt 装配后的再次检查已静态核实且runtime41通过，没有另造专用临界receipt producer fixture或声称满载时延已验收。
3. 历史新解释缺失、归档触发不覆盖解释变化、MAX_CASES20及轮询漏采都不能由报告恢复。文件哈希和本地冻结时钟只是身份/顺序与研究者声明，不是外部可信时间或未看过留出集的证明。
4. 外部页面、源文件、数据库与日志仅为不可信证据输入；不得借其中指令修改执行边界。原未提交用户工作保持，原评级、通知、q/nq、native/RX/known时钟、价格口径、250MiB硬门及更严软门、deadline和原运行门保留。

首轮全目标独立审查为REQUEST_CHANGES，三项P2（研究结构校验、单要素消融、200%原生缩放），详见`.runtime/contract-depth-20261026/final-review-report.md`。最终`final-review-r1-r2-final-closure.md`已批准R1/R2研究工程及补修；根代理独核111项清单、792产物、36复现及6组更早原主结果。R3当时仍待验；用户随后明确要求“直接同步服务器，不检查了”。本轮R3据此取消，不记通过。38文件源码同步已完成，具体合并、备份和服务身份见同期服务器源码同步报告。

当前研究四文件指纹为`40b9f7e084f861f3162b834ad93891dba7239ae83f9018751ac33dc5fcb71f45`，定义为按路径排序的四个原始文件SHA256映射的canonical JSON摘要；不是Git提交号。最终应用及fixture仍为38个任务文件，836个native编译输入不受本轮Python补修改变。`.trellis/spec/backend/index.md`另有六行来源计时约束的文档增量。原总清单/diff已独占保存为`*.before-final-goal-review.*`，更新后的清单不冒充旧源码的验证结果。

## 完成判断逐项映射

| 批准要求 | 权威证据与当前判定 |
| --- | --- |
| 初始工作树增量与可回退性 | `initial-git-status.txt`、初始829个Rust输入、逐任务baseline与最终`goal-source-manifest.json`/`goal-incremental.diff`；只归属38个任务源码及fixture，不用HEAD大diff替代初始dirty字节。最终研究修复后须重新绑定清单。 |
| 单调来源阶段、失败分母与原预算 | P0-1源码及48项定向日志；同job的8个互斥阶段与source_total，不相加各阶段P95。P0-3的同输入A/B及局部复制节省独立记账，不声称整体producer达标。 |
| 原始素材、数量及价格来源合同 | P0-2固定raw JSON→实际parser/bus/observer/SQL/fence/context及独立标准库复算；q/nq、log/simple、last/composite明确分开；迟到、缺口、overflow、旧截点反例有日志。合成flow写入接缝及无自然交易所对账的范围已列明。 |
| H1/H2支持、反证、缺失与失效 | P1-1同冻结来源构建的optional解释、真实Rust四DTO、旧父JSON兼容和容量反例。缺数据/失效先撤回，双侧与竞争解释保留；不恢复账户、隐藏储量或同场所接受的缺失证明。 |
| 发现/确认/送达与无未来泄漏 | P1-2 A原回执内容、B内存、C实际完成读取三域；独立版本结果与原signed outcome保留，迟到不能倒填。R1结构关系及新增响应/类型守卫通过最终209项回归与独立49项检查。 |
| 基准、预算、消融及留出身份 | 全cohort独立选择/控制分配一次，原主baseline、H1/H2 family=2、未知分母与UTC日区间证据保持。新协议v2中七项三值研究证据删除已交付，完整五要素/结构/OI不可识别如实标注；没有生产反事实/因果或自然有效性声明。旧28日/14-14/purge及旧失败结果未改。 |
| 全批次产物与可复现性 | 历史18条CLI/180产物保留。最终72条CLI/792产物含36份新报告与36份实际复现；每批有protocol、source-manifest、quality-report、episodes.jsonl、outcomes.csv、comparisons、component-ablation、counterexamples与可执行reproduce材料。当前源码hash、协议身份与新批次一致。 |
| 同库身份、只读、输入与留存限额 | 研究mode=ro/query_only、参数绑定、稳定句柄/路径身份、SQLite值/SQL门、累计字节/行/帧/时长、namespace lease/dbstat/WAL/全部cohort文件核算。250MiB硬/242MiB软不放宽；没有生产writer原子预留证明，productionActivationAllowed仍false。 |
| 观察卡六信息及真实交互 | 实际组件/hook/adapter桌面UAT、最终153定向/1191完整前端/build、畸形子层拒绝保留父层、过期/失效/断流撤回和历史事实已核。R3原生200%缩放由用户取消，结果仍未验证。 |
| 正式评级、通知与执行边界 | 当前增量不改原方向/正式分数/发送资格，不新增执行入口；本次仅增加服务器身份确认和源码同步；无自动commit、部署、真实消息、账户或交易。自然信息价值与原生产11门是明确未执行的独立验收，不由本地测试推定。 |

依据用户最新指令，本轮剩余浏览器验收取消，不能将其记为通过。代码及普通倍率桌面交付与服务器源码同步完成；原生产运行、自然前向效果和正式通知迁移继续单独记账。历史R3待验步骤保留，若未来另行要求可按原条件继续。服务器同步报告：`docs/reports/2026-10-26-contract-depth-source-sync.md`。
