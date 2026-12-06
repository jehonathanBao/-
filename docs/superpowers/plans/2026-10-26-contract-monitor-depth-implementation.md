# 合约监控深度优化实施计划

依据：`docs/superpowers/specs/2026-10-26-contract-monitor-depth-optimization-design.md`。用户于 2026-10-26 授权依任务卡顺序实现并作为持续目标。

工作目录：`D:/DevWorkspaces/Documents/有毒订单监控-rs`，现有分支 `codex/main-force-behavior-v4`。基线有 565 项未提交记录，必须按当前文件内容增量修改，不能用 HEAD 覆盖或创建缺失这些功能的新基线。初始状态与 P0-1 文件副本保存在忽略目录 `.runtime/contract-depth-20261026/`。

## 全局约束

- 只读行情、观察和离线研究；不自动提交、部署、重启生产服务、发送消息或改变正式评级/通知。
- 保留 q/nq、场所/市场/价格来源、真实接收和提交可知时间；保留原容量、截止时间、500ms 和原运行门禁。
- 每项先运行适合的现有基线；新增行为用有意义的失败测试驱动，完成后定向回归与独立审查。
- 同任务只由一个实现者修改相关文件；测试和审查产物写入 `.runtime/contract-depth-20261026/`。
- 完成工程实现、服务器原运行验收和自然前向效果验证分开记账。不得生成或虚构自然样本与真实回执。

## P0-1 来源阶段归因

- [x] 核实本地/隔离 Linux 的构建入口和资源边界，运行既有相关基线。`p01-baseline`：6 passed，0 failed，8GiB/4CPU/0swap，网络隔离，829 个冻结编译输入；证据在 `.runtime/contract-depth-20261026/p01-baseline-result.json`。
- [x] 编写 RED 测试：真实 RED 为 5 passed / 4 failed，失败均为缺失诊断断言；原 SQL/调度路径执行，未因编译失败产生 RED。
- [x] 在 `behavior_read_model.rs` 增加固定区间单调计时、最近运行与最近失败；未增加 SQL、逐笔日志或 payload 扩张。
- [x] 同 handoff 截点的快照进入 context 工作诊断，旧入口、绝对 deadline 和 source 含 queue 的总计保持。
- [x] GREEN：来源 9、context runtime 38、非空截止点 1，共 48 项通过；独立审查无 P1/P2，root 复核三文件 SHA 与审查一致。
- [x] 归因能力已由真实调度/错误/队列测试证明；真实负载分布及服务器 P95 未复测，不宣称 500ms 或原运行门通过。证据为 `.runtime/contract-depth-20261026/p01-*-result.json` 与审查报告。

## P0-2 来源与价格路径

- [x] 核对真实调用链并执行现有 price observer/path 基线；原始 parser、bus、service、SQL/activation、inputs/confluence 已由同一合成样本贯通。
- [x] 新增收益/price eligibility 元数据、raw parser 数量与原生时间、迟到 cutoff/flow upsert 和实际 overflow 组合反例。metadata RED 为真实缺字段；调试中的夹具/编译错误与实际 bug 已分开记录。
- [x] 发现并局部修复内部价格 JSON 反序列化 1 ULP 问题：仅 raw_value 能力与价格字段精确解析，原 storage payload/SHA/身份/时钟校验字节不变；独立复算入口与合成样本已交付。
- [x] 最终 Rust 131、前端 27 + build、Python 11 通过；独立审查两个复算器 P2 已修并批准，832 个最终编译输入与当前字节一致。合成 flow SQL 接缝及未验证线上/自然样本在报告明示。

## P0-3 按测量选择一项性能修复

- [x] release 两档非空合成来源真实调度测量：观察 64 + 主 ABBA 128，共 192 样本全部保留，预实验编译错误与锁拒绝独立记录，不算性能样本。
- [x] 仅将 handoff 后不再使用的 `complete.clone()` 改为 move；A/B 833 个编译输入唯一差异为该一行。
- [x] 冻结 A/B 二进制同入口 ABBA；128 样本输入/内容/锚点一致，计时闭合。200 来源/2 cases 档 copy 均值下降 0.412622ms；整体 source 观察差不能全归因该改动。
- [x] B 来源 9、context 38、耦合 1 共 48 回归通过，独立审查无 P1/P2；原线上 500ms/11 门保持待验收。证据在 `.runtime/contract-depth-20261026/p03-*`。

## P1-1 行为证据深化

- [x] 以现有过程和状态为基础，固定 H1/H2 解释投影接口；阶段、方向与质量分开。
- [x] RED：持续压力但弱响应不能冒充承接；分侧补量可支持 H2；失守先撤销原解释；缺数据不是反转；迟到不改旧截点。
- [x] 增量实现支持、冲突、缺失、竞争解释、失效和首见至确认时机损耗，不修改正式分数或发送门。
- [x] 相关过程/API 回归与独立审查。

最终 revision `19aecd9be7520c0009c50696b5eb06f26d25cbb5d8ef787fe33b70a937651c4c`；原 151 项与修复后当前 78 项证据保留。独立复审关闭 v2/v3 字段信任边界，确认可选解释及拒绝码不会挤掉原本合法的 64KiB 父记录，MAX_CASES20 和旧门不变。root 核对 835 编译输入、10 文件与最终日志 SHA；见 `.runtime/contract-depth-20261026/p1-1-implementation-report.md` / `p11-review-report.md`。

## P1-2 独立研究与复算

- [x] 复用 comparison/case_review/trader_context 原脚本，冻结新实验协议和独立复算输入格式。
- [x] RED：预算的因果分配、未知及未匹配分母、分组不确定性、两个主假设校正、价格/阶段/版本隔离与 CSV 安全。
- [x] 实现有界离线报告与最小复现命令；已有 28 日协议不改写，新版本另立 cohort。
- [x] 运行脚本定向回归、真实固定样本复算及独立审查；自然样本状态单列。

最终独立关闭审查 `p12-closing-review-report.md` 批准；修复 R1–R7、R3 后绑定残留与 H2 摘要一致性。192 Python + 最终 Rust DTO 1 项、18 CLI 正/负/复现及 180 产物 SHA 核对。最终 revision `7d6b99a7d97c44f54fb0add6f02d41ecc40a6f6151fb3d83b9fb31712119943b`；source/price 域、唯一预算、分阶段描述、协议/输入/复现和文件预算均有界，旧脚本原字节保持。自然 DB 实际检查数为0，不是证明没有自然样本。

上述为整体复审前的历史版本。最终整体复审补齐源窗/分段结构、协议v2中的七项三值证据删除、同窗响应旁证一致性和JSON枚举坏类型处理。当前四文件指纹 `40b9f7e084f861f3162b834ad93891dba7239ae83f9018751ac33dc5fcb71f45`，源码SHA为`e17666c3673129bdda4821075c8e53542e2bcf8b0edf3a1b228b154da8b492cb`；209 Python、72 CLI（36份报告及36份实际复现）和792产物SHA通过，独立49项检查批准R1/R2。见`final-review-r1-r2-final-closure.md`、`p12-final-root-verification-final.json`。原版本、失败和产物均保留；自然与生产验证未执行。

## P2-1 只读观察卡

- [x] 读取前端规范并定位现有 observation card/DTO。
- [x] RED：支持/冲突/缺失/失效、时间及来源口径可读；不可用时强结论撤回；缺失字段兼容；无新增执行入口。
- [x] 按现有样式增量展示六项关键信息。
- [x] 定向153项、完整96文件1191项与build通过，任务独审批准；普通倍率桌面及受控故障撤回已验证。用户最新要求直接同步服务器并取消剩余检查，200%原生缩放记录为用户取消、未验证，不能记为通过。

## 最终交叉审查修复

- [x] R1：研究层源窗整秒及H1生产支持窗的预期分段关系；拒绝标签仍保留原候选、预算和未知分母。最终独立反例复核已关闭。
- [x] R2：新版本协议中的固定单要素消融与全部尝试记录，复用一次全cohort预算；原始要素不可识别时明确未知。匹配价格旁证矛盾和坏类型不产生组件结论或丢候选，最终独审spec/quality批准。
- [x] R3处置：用户最新明确“不检查了”，本轮剩余200%验收取消；保留未验证状态，不作为本轮完成条件。

首轮整体独审为REQUEST_CHANGES，三项P2、无已确认P1，见`.runtime/contract-depth-20261026/final-review-report.md`。最终`final-review-r1-r2-final-closure.md`已批准R1/R2，R3随后由用户明确取消，未验证而非通过；原记录保留。之前各卡批准是对应版本与限定范围的历史证据，不替代整体验收。

## 收尾

- [x] 重新核对本轮增量、规范和相关安全边界，受影响模块的验证与独立审查日志已保存；200%及原运行门不由此项替代。
- [x] 已写工程交付与未完成运行/自然样本验收清单；用户取消本轮剩余浏览器检查的范围变更单独记录。
- [x] 按用户最新范围完成38文件服务器源码同步及回执，不执行构建、发布或重启；服务器合并版本未重跑测试。见docs/reports/2026-10-26-contract-depth-source-sync.md。

