# R60：精确容量扫描的取消覆盖缺口

状态：隔离SQLite及实际中断复现完成；Rust生产入口RED确认后，四项GREEN通过；47组完整相关回归1216项通过。服务器未改动，仍不得宣称500ms达标。

## 问题与公理

问题：保留精确 namespace 容量统计，同时让已有截止/取消检查有机会在大树遍历过程中运行，而不是等整树结束。

1. 容量值必须覆盖同一事务快照的表和索引物理页且不得返回中断后的部分和——否则容量准入依据错误，不能再分解为实现偏好。
2. 外层检查只有获得执行机会才能取消——不会执行的检查不能限制内部循环，这是控制流事实。
3. 原首次观察时钟、独立提交、242/250MiB阈值、1000ms预算、500ms目标和11门验收不变——改变任一项会改变已授权任务定义。

## 假设检验

| 假设 | 为何质疑/公理 | 结论 |
| --- | --- | --- |
| VM操作数少就意味着计算工作少 | SQLite虚拟表可在一步中遍历整树；公理2 | 否，必须量内部工作 |
| 每1000步progress可以取消任意扫描 | 旧查询整次不足1000步；公理2 | 否，有实际零回调复现 |
| 去掉aggregate会改变物理字节值 | 相同快照、相同页范围；公理1 | 同输入数值一致，仍需Rust全语义回归 |
| 逐页统计总会更快 | 会多执行VM和分配路径；公理2不等于更快 | 否，热CPU明确增加，必须报告取舍 |
| pager cache miss等于实际磁盘读取 | OS缓存、WAL、mmap可改变I/O行为 | 否，仅称SQLite pager cache miss |
| 本地取消缺口等于线上11395ms全部原因 | 缺少该次page/OS归因；公理2只能证明机制 | 否，不能据此排除pager/OS/调度延迟 |

## 原生隔离证据

固定SDK libsqlite3-sys0.30.1、SQLite3.46.0；静态库和C源码哈希见 `.runtime/btc-trader-context-20261025-r60-probe/authority.json`。独立117MB测试库、namespace105455616字节，含普通表、唯一索引、WITHOUT ROWID和非namespace大表。mmap=0/cache64KiB仅用于此夹具，不修改生产配置。测试库位于Windows挂载盘，墙钟绝不外推为服务器性能。

同输入精确值均105455616：progress间隔1时，aggregate两检查间最大12028个pager-cache miss，逐页最大2；64 miss触发取消时，旧读12029/约1891ms才中断，新读64/约11ms即中断。原生产间隔1000时，旧查询完成、零次callback，新查询在162 miss/约25ms后OperationInterrupted。旧raw结果在零callback下gap=0仅是观测字段默认值，尾段实际13747 miss，绝不是零工作。

热交错ABBA同输入只读8样本：aggregate CPU约11–17ms，逐页约21–37ms；逐页VM154537，aggregate89。本修复用额外的小步VM开销换取取消机会，不宣称减少热CPU或已使服务器P95达标。原R18“VM下降15%”断言是已经被反例证明不充分的代理指标，将保留其历史证据，替换为真实字节等价与取消粒度回归；不放宽任何原服务器验收门。

## 最小改法及验证任务

候选仅去掉 namespace bytes SQL 的 aggregate=TRUE；名称筛选、表/索引范围、事务、上限、WAL凭据、缓存和时钟均不改。不修改SQLite、不换驱动、不延长WAL pin、不关闭生产mmap。

先直接通过真实repo::bytes写RED：包含尾段的pager-cache miss检查间隔上限、原1000VM间隔的OperationInterrupted、绝不返回partial sum；再保留空库、未提交/删除/回滚、只读快照、overflow/index/WITHOUT ROWID与容量边界测试，跑完整相关回归。额外CPU成本明确报告。源码改变前原RED必须失败，历史日志不得覆盖。

后续发布和正式验收仍独立：R59工程资格不等于R58服务器验收通过；若新变更通过测试，再决定窄范围上线验证。自然28日与策略有效性仍pending/unvalidated。


## Rust入口RED/GREEN与错误假设纠正

RED源e14d6f7dca8d6442b72f6a9ee1f00ac8e399873761853a259c546b52bf30b48a，直接调用repo::bytes，真实初始化namespace、overflow/index/WITHOUT ROWID夹具：精确值17309696等于旧oracle；两检查间最大2054 pager-cache miss，原1000间隔取消读2908页才OperationInterrupted，回归失败。

首次GREEN（3981fece...）前三项等价测试通过，但新增取消测试实测max-gap17，超过临时16假设而失败。保留原日志，不把3/4说通过。SQLite statDecodePage会跟随页面内各cell的溢出链；C简化夹具的max2不能外推成通用上限。最终以同一固定夹具512个pager-cache miss工作预算验证“检查间隔”和“取消累计工作”，不是硬IO/时间保证；旧2054/2908两项仍明确失败，未改变任何生产阈值/原11门。

最终GREEN源67df5ec3a9e55c560b942cc5de5185fad6d05e03fbd196bd8b8f454574ea4b7d，四项通过：精确17309696不变，max-gap17，取消累计105、1次原1000间隔callback、OperationInterrupted，无partial sum。旧聚合oracle同时保留在空库、未提交/删除/回滚、只读快照语义验证中。生产差异仅一条SQL和解释注释；附加变化都是测试。

## 实际异步中断接口复现

同一SDK库、同一测试DB、每1000VM步progress deadline、独立pthread在20ms调用sqlite3_interrupt（隔离SQLite执行层，非Tokio调度性能测试）：两次aggregate在20.298/20.193ms收到中断请求，却在1939.016/1953.151ms才退出；逐页在20.491/20.588ms退出，仅比中断请求晚0.261/0.319ms。全部返回SQLITE_INTERRUPT。证据timer-result.jsonl。证明及时送达中断本身仍不能立即打断旧C整树循环，不只是progress任务调度问题。

这仍不保证任意单页解码/巨型overflow链或阻塞OS读可以即时中断。修复把不可检查区域从整树缩小，尚未解决必要精扫总成本，也不构成服务器500ms性能准入。


## 排除“只增加连接缓存就能解决”的假设

额外隔离试验把连接缓存设160000KiB（仅夹具），先扫描105455616-byte namespace使其热缓存，再由第二连接仅向非namespace表插入1字节记录。namespace字节数保持不变。提交前热aggregate约11ms/0 pager miss；无关提交后的第一次精扫约2303ms/13747 pager miss，下一次又恢复约21ms/0 miss。说明SQLite数据库级写入可使该读连接页缓存失效；增大缓存不是对并发共享库的充分修复。墙钟仍属于Windows挂载盘夹具，不外推服务器。

raw benchmark中的warm=true仅描述先前已预热这一输入条件，不代表无关提交之后实际仍热；cachebench-analysis.json加入了这一解释并合并真实miss计数，原始记录不修改。所有试验均为自建测试库，没有真实市场或Discord数据。

这使剩余问题更明确：实时生产链仍会依赖历史namespace精扫，共享库里的无关写入又可使缓存失效。下一步必须在生产按缓存失效原因归因（无seed、generation/schema/布局、whole-WAL上界、异常销毁等），再判断如何把必要精扫从实时关键路径分离；不能只调大缓存、延长WAL pin或放宽deadline。当前SQL改动只解决已证明的整树取消覆盖缺口。


## 最终本地验证与线上边界

冻结67df5ec3...、825编译输入再次逐字节核对相符。47组完整相关回归：640单元+576集成=1216通过，0失败/忽略/过滤；资源计数在WSL退出前保存。独立审查未发现新增P1/P2。相对R59仅trader_context_repo.rs一个compiler delta，无新增/删除编译文件；真实原始CRLF字节和冻结LF字节已分别记录。

R60本轮没有重新构建release、没有发布、没有新正式窗口，也没有定时任务。只读核对线上仍为R58 PID3429331/start48837645，镜像04d7444f...、二进制bc0484c9...，容器healthy，4GiB内存/5GiB含swap边界未改。核对HTTP=0、SQL=0、不读取或输出环境秘密。R58原500ms/11门失败仍然有效；本地实验和全测试不构成生产准入。

剩余明确任务：先按生产实际缓存失效原因补充分支归因（不可增加SQL探测或改变准入），再评估把必要历史精扫移出实时关键路径，保持同连接/WAL版本、首次锚点、独立提交和失效可见性；不能盲目加缓存、增预算、延长pin或以stale冒充fresh。自然28日和整体T0–T9验收仍未通过。
