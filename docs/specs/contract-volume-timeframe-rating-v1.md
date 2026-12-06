# 成交量与行情尺度评级 v1

本合同实现用户批准的粗估参考量，不宣称已完成自然样本校准。主等级表达可能对应的波幅尺度；周期不是采集窗口、持仓时长或未来必然持续时间。公开主动成交聚合也不能证明账户身份或完整市场成交全集。

| 主等级 | 行情尺度 | BTC 总量 / 绝对净差下限 | ETH 总量 / 绝对净差下限 |
| --- | --- | --- | --- |
| C | 1m–5m | 200 / 80 BTC | 6,000 / 2,000 ETH |
| B | 15m | 1,000 / 400 BTC | 30,000 / 9,000 ETH |
| A | 1h | 3,000 / 1,200 BTC | 80,000 / 25,000 ETH |
| S 候选 | 4h | 6,000 / 2,500 BTC | 160,000 / 55,000 ETH |

总量与净差必须同时达标。分别评估 Binance 永续最近 300 秒和 900 秒的闭合秒桶，取最高合格档；同档选 300 秒，两个重叠窗口不相加。明确源方向与窗口方向冲突时，该窗口不评级。所有档位为 `rough_estimate`，S 始终 `isCandidate=true`；BTC S 仍含外推，不能解释为必然还有 4h 波动空间。

规则由 `volume_grade` 单点计算，API 和前端不再计算金额门槛。DTO 放在 `impactEvidence.volumeRating`，`policyVersion=volume_timeframe_grade_v1`；主命名空间为 configured version 加 `_volume_timeframe_v1`。旧 `behaviorRating` 保留行为诊断身份。

源截止为 `source.ts + 1`；窗口结束为该截止向下取整的完整秒。至少 80% 活跃秒，边界/内部最大格点间隔不超过 15 秒；不将缺失秒补作零成交。源须为只读永续、质量至少 80、非未来且数值有限；坏数值、冲突重复、方向冲突、长断流或不足参考量输出 UNRATED。完全相同的重复秒只计一次。

实时 materializer 每次只读当前币种 Binance/perp/primary 的最多 900 秒，查询有限行数及时间预算；只给新鲜实时源建立新版决定。首次源决定冻结，维护与 GET 不批量回评历史；后来的量和价格不升级原源。`availabilitySemantics=read_at_assessment_not_historical_receive_time` 明确这是实际读取时的信息，`created_at` 不是历史提交见证。历史没有新版决定时可展示真实旧版；当前新版存在却无效时不能借旧版升档。

`matches_source` 是源绑定、窗口形状、算术、覆盖及选择档位的共同校验。交付要求源截止精确相同；合并展示可带原源较早截止。新版不借 projection/peak/alias 的等级。历史按等级筛选在同一只读快照里先使用此校验，再过滤和分页；完整校验有 10,000 行、每个源/证据 256 KiB、有效 ID 总计 1 MiB 的上限，超过时显式失败。

主等级与通知业务门分开：原显示/推送量门、行为确认、启动时间、质量、去重和真实回执约束保留。`notificationDiagnostic` 冻结原旧策略的等级/状态/质量，仅用于保留非 event-tape 的业务门，不替代主评级；缺失则不允许新版通过该通知路径。C/UNRATED 不获得新推送权限，S 候选不获得交易权限。真实回执可更新发送状态，但不可改变原评级可查询的时间身份。

工程验证入口为 `contract_volume_grade_*` 测试、`trader_context::inputs::volume_grade_context_tests`、既有 contract/behavior/notifier/context 回归，以及前端全套 Vitest 和 Vite build。真实 Rust API 输出另外送入原生前端 normalize 函数核对跨语言合同。所有合成测试仅验证工程规则，不能证明量价预测效果或盈利能力。
