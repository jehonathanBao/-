# R35 归档容量成本调查与修复（尚未上线验收）

## 当前事实

- 正式 R34 已拒绝，不能用本次只读诊断替代 30 分钟验收。
- 最新只读服务器核对：R34 镜像681f97557673，进程2036544运行；旧正式探针2037907已退出。
- 实际 namespace 为97,288,192物理字节（约92.8 MiB），一次完整 dbstat 计数98.65ms。first_observations主表及三个索引合计67,215,360字节。只取表名/页体积，未读取业务payload或修改数据库。
- 本地 bundled SQLite 3.46.0 的243MB合成namespace单次精扫约122ms，稳定operation-local证明约35us；外部无关提交导致再次精扫。该测量仅为诊断，不能外推生产因果或称修复通过。
- 实际 runtime archive_write 在 try_with_write_connection 的共享writer内调用 archive_context_observations；该函数新建独立ArchiveBudgetProof，初次allows必须精扫。整个写入连接另有100ms截止时间。此路径与 intake 已做锁外preflight不同。

## 待审查方案

首选评估为 archive 使用现有 with_research_preflight：在同一operation/同一连接只读精确准备，随后尝试writer并验证epoch/schema/temp_schema/own-changes。保留原baseline事务与逐case独立提交；外部变化不得把旧证明当作新证明。未知layout、近限和增长仍精确检查，不放宽242/250MiB，不把读写预算改大。

不使用跨connection token，不使用全局容量缓存，不把 DBSTAT 的VM步数当物理读取成本，不采用已否定的IN到JOIN SQL改写。

## 必须证明

1. 真实生产入口归档精扫时，其他writer仍能取得共享锁；确定性失败回归先于实现。
2. 实际相同输入baseline/current/history payload、首次观测/transition、已提交前缀和过期行为保持一致。
3. 外部提交发生在准备/BEGIN间、两个case间，schema/temp变更、freelist复用、unsupported与近限均不接受过时allowance。
4. 预算取消、锁繁忙、错误/中断清理保持有界且对外明确降级。
5. 独立审查、本地原47组、服务器原47组及镜像/源码绑定后，重新按冻结协议验收；本次调查不构成发布批准或性能通过。

## 证据

- .runtime/btc-trader-context-20261020/r35-live-namespace-cost.json
- .runtime/btc-trader-context-20261020/capacity-scaling-experiment/result.json
- .runtime/btc-trader-context-20261020/t9-capacity-scaling-diagnostic-executed.log
- src/contract_whale_monitor/trader_context/runtime.rs 的 archive_write 分支
- src/storage/trader_context_repo.rs 的 archive_context_observations 与 IntakeCapacity

## 独立方案复核（实施前）

审查建议采用独立 archive preflight；不在 intake→archive 两阶段之间跨连接携带证明。它只移除 writer 内强制的首次精扫，不代表总扫描消失或已经达到p95目标。

实现必须保持以下细节：

- 不照搬 intake 的 BEGIN IMMEDIATE；原 baseline 和逐case DEFERRED 事务及独立提交顺序原样保留。
- 锁取得时验证一次并不够；还要验证每个原事务实际固定的snapshot与提交后epoch。归档中途有外部变化时明确defer，保留此前已提交prefix。
- 现 ArchiveBudgetProof::after_transaction 返回false时，旧归档调用方未将其作为defer，后续可再次exact；prepared archive需要私有guard适配器把失效显式转为defer，不得直接复用旧调用方而忽略false。
- 候选接口为私有 ArchiveCapacity<'c>，借用同一连接，持有operation-local证明，并复用原 archive_context_observations_with_budget 的业务顺序。unknown/unsupported/near-limit保留原精确fallback。

下一步先写实际runtime归档精扫期间并发writer可用的确定性失败回归，再实现；不能仅靠源码位置或人工sleep推断锁外执行。

## 已执行的实现与验证

已修改两个后端文件：归档阶段使用自身fresh连接锁外preflight；同连接FrozenArchiveBudget保留baseline/逐case原事务，并在每次容量检查及提交后校验固定epoch/schema。失效直接defer，不走原fresh-exact fallback。1秒总预算、100ms writer预算、242/250MiB阈值和评级/通知政策均未改。

- 实际runtime scan内部writer竞争反例：旧实现1项失败（writer被占用），改后通过。
- 审查指出的epoch失效后锁内重扫反例：实际5项中4过1失败，精扫数1与预期0不符；改后通过。
- 最新针对性8项实际通过：真实INSERT后安全defer、完整五列history与current/baseline相同输入对照、case间变化保留已提交prefix、同连接DML/main/temp DDL/open transaction拒绝、48种Frozen边界组合等。测试日志t9-r35-archive-matrix-green.log。
- 独立只读源码审查未发现剩余P1/P2，批准冻结后跑原47组；这不是性能批准。
- 源码绑定：repo LF SHA256 7c8abbf09fa5e04fa723ece2128de82fdb70bb024903f8deaa151a7f26ebb962；runtime LF SHA256 07de1ded73d95dd079d7fb46fd42f63387c57e3bb838077315176afa2e411bca。
- 原47组完整回归已启动；未将尚未完成的结果记为通过。生产仍R34，R35尚未部署；T9与策略验证均未完成。

## 服务器隔离构建已启动

本地原47组全部完成，513单元＋571集成＝1084项通过，原始日志与逐目标结果均已保存。精确源码、发布工具和验收工具经独立复核。prepare执行时本地/服务器九个相关文件一致性核对通过；新manifest/tar严格两文件，其他R34文件未纳入补丁。

服务器prepare实际exit0，R35隔离build runner PID2058697；已实际核对runner命令及编译容器运行。此时服务器测试、release构建和镜像核验尚未完成，未激活R35、未开启正式窗口。线上仍R34；T9仍未通过，不能将本地测试与服务健康当成运行或策略验证。
