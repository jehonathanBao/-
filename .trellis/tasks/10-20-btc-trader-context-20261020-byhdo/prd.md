# BTC trader context T0–T9

用户明确授权按已审阅任务书顺序实施、验证并同步，建立持续目标。

## Scope
完整实现六类交易员信息、只读缓存、网页/通知解释、不可变回执与结果、基准及前向报告；保持既有 BTC B/A/S/C、ETH和山寨政策。

## Acceptance
- [x] T0 契约/来源（本地工程验证通过，部署验收见 T9）
- [ ] T1 快照/读取可靠性
- [x] T2 价格控制权（本地工程验证通过，部署验收见 T9）
- [x] T3 结构/时机（本地工程验证通过，部署验收见 T9）
- [x] T4 跨市场（本地工程验证通过，部署验收见 T9）
- [ ] T5 网页
- [x] T6 真实回执/结果
- [x] T7 通知闭环
- [x] T8 比较/前向机制
- [ ] T9 分阶段同步/运行验收

前向自然样本未成熟时为 pending/unvalidated；不伪造回执、未知不称通过。没有账户、资金或交易执行功能，不自动提交。当前 codex 分支原修改保留，以任务范围改前备份和冻结来源隔离。

## Evidence
.runtime/btc-trader-context-20261020/，规格与工程计划位于 docs/superpowers/ 对应2026-10-20文件。

## 2026-10-21 01:59 checkpoint
T1 awaiting production30min; T5 local80/candidate85 andbuilds green, zoom200percent notcovered. T6 pureledger/evaluation implementing after6actualbusinessreds. T7-T9notdone. No serverchanges inthisgoal yet.


## 2026-10-21 R16 服务器构建中

T0–T8机制已实现、服务器已有分阶段版本；T1最终性能及T9仍未通过，不以工程测试代替运行或策略效果。最新R16本地16组654项通过、服务器38组隔离回归及正式构建运行中，线上仍R15；历史早期checkpoint保留。前向研究unvalidated，最终完整性/生产页面核验待通过。
