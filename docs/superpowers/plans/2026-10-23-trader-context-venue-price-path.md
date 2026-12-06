# T4 既有真实成交价路径实施计划

依据原T4需求及2026-10-23技术审查。只读公开信息层，不改成交数量、评级、预算、通知与网络连接。当前线上仍R35且producer性能验收失败。本计划不宣布T4完成。

1. **有界观察器。** 独立订阅已有execution bus，仅接受Binance USDS BTC-PERP/BTCUSDT、原valid通过且T/E≤RX≤observed的实际成交价。每2.5秒RX槽首条有效成交，不填静默槽。pending最多4096行，既有intake每次取最多64行，溢出丢新并保留连续性缺口；不持观察器锁运行SQL。run UUID与连续段隔离重启/Reset/lag/epoch/冲突；同槽不同成交不是冲突，同一身份不同价为冲突。
2. **持久化与可用性见证。** sample表、确认表和连续性断点全在contract_trader_context_*命名空间。原intake事务写批次；成功返回才移除原pending前缀并记录真实sampleCommitWitnessAt。失败保留同批次身份、顺序和首次时间。下一次既有intake保存该见证；ACK事务成功返回后，在本run注册严格下一个真实5秒cutoff的activation fence。未激活批次不给inputs；旧已发布snapshot不重算回填。sampleCommitWitnessAt不是ACK表自身commit时间，禁止用captured/预估tick冒充提交。重启旧run默认不能参与路径，不悄悄跨run拼接。
3. **容量与清理。** 保留最近2日，最长同窗1小时。表/索引/确认/断点均计入242/250MiB容量，复用原intake与预算，不加精扫热路径，不新增未计时writer。确认失败待重试，队列总上限同时覆盖pending和待确认，超限显式缺口。
4. **真实窗口。** 只读已激活同run同连续段样本，按native时间计算价格槽覆盖，公开RX槽采样选择与native槽覆盖的区别。两端真实成交距目标边界≤5秒、覆盖≥95%、最大间隔≤10秒、无断点/冲突才可用。晚入库/未激活/缺端点/跨断点均不可用。只有Binance perp已证明来源，其他venue/spot继续未知。
5. **DTO与展示。** 用VenuePriceResponse承载窗口、last_executed_trade_price basis、实际两端价格与T/E/RX/observed/commitWitness、activation fence、端点距离、覆盖/最大间隔/状态原因。末端Metric保留实际native时间，禁止再要求等于目标窗口末端。前端投影及页面说明同源端点与未知状态，不新增交易动作。
6. **反例与发布。** 原生未来、乱序、同槽多成交、同身份冲突、Reset/lag/overflow、提交失败/重试、ACK晚写、旧cutoff、重启隔离各写失败回归。真实bus→观察器→既有intake→inputs→confluence→API/UI完整测试；原数量/评级/通知回归仍须通过。独立审查、原完整测试集与正式性能/运行验收通过后才可报告上线。500ms producer p95不放宽。

当前进度：观察器核心实际RED覆盖未来native、重复/冲突及溢出槽替换、身份缓存过期；修复后9项聚焦测试通过，增量核心审查无剩余P1/P2。实际core见t4-price-observer-core-checkpoint.json。高水位拒绝无法核实的旧ID（包括合法未知乱序），不是证明来源必然有序。bus生命周期、持久连续性事实、提交确认、activation fence、DTO与生产接线仍未实现。自然效果始终pending/unvalidated。

阶段证据：既有execution bus/App生命周期已本地接线，真实Reset/Lagged和run隔离测试包含于527项串行库回归（全通过），增量审查无P1/P2。持久化和下游尚未接通，不勾选原T4，不部署。本阶段证据见t4-price-stream-checkpoint.json。

提交状态核心阶段：冻结batch、两阶段回调及严格next5s activation已通过17项聚焦测试/增量审查；只有内存状态验证，没有SQL事务证据。下一步必须将实际SQL成功返回接入回调、持久化连续性断点并通过现有intake容量，不能直接把手动回调视为生产就绪。证据t4-price-commit-state-checkpoint.json。

SQL阶段：三表不可变batch/identity/confirmation与savepoint已本地通过23项过滤测试，含真实SQLite提交顺序；尚未接runtime。SQL可见性不是prior commit证明，下一步收紧witness/work构造权限并把真正外层commit结果接回观察器，同时补持久化断点/配额清理。证据t4-price-sql-checkpoint.json。

实际intake阶段：发布构造权限收紧、active/run门禁、原外层commit成功后真实时钟回调已接线。24项过滤测试通过，含真实总线及SQL故障诊断/同批重试/下一事务确认；增量审查通过。剩余断点、清理、窗口与前端仍须继续，未部署。证据t4-price-intake-checkpoint.json。

Retention阶段：保护真实outstanding下界、两日严格边界、64候选事务keyset游标已通过27项过滤测试。上线前新P2：新增DDL必须原子且物理postcheck失败可回滚，补近250MiB/大页回归；不能用后续242MiB准入检查代替DDL硬上限。其余断点/窗口/前端仍待实现。

断档本地阶段：独立有界gap队列、不可变SQL记录及两日游标清理已接原intake，完整串行库545项通过。上一阶段DDL容量P2已原子回滚修复并包含于此回归；独立审查待返回、未部署。窗口DTO/读取/生产与前端接线仍未完成。

断档阶段审查已收尾：修复initializer超时误分类P2（实际RED后复用原context_write_budget_exceeded），35项相关回归通过；独立静态审查当前无剩余P1/P2。未部署，T4余项继续。

窗口读取本地阶段：价格端点/实际覆盖与连续性验证、私有激活授权、只读有界SQL已通过最终552项完整串行库回归及独立复审（P2迟到冲突已实际RED→GREEN修复）。日志/哈希见t4-price-read-checkpoint.json。尚未接生产inputs/confluence/API/UI，尚未部署，原T4/T9不关闭。

生产接线本地阶段：runtime→inputs→confluence→公开pricePath与前端映射/展示已接线，近边界真实SQL集成、未知venue、公开身份隔离有回归；552库+16目标集成+24前端通过，构建通过，独立静态审查无P1/P2。实际bus→有内容case→HTTP/browser及发布/原性能/服务器验收仍待完成，未部署。检查点t4-price-input-checkpoint.json。

总线→HTTP合成工程门禁：UTC真实时钟25笔采样、固定3tick、指定source/process/case与最新fresh快照断言通过；已取消ignore纳入默认553项完整库回归（0失败0跳过）。初次弱断言结果作废，严格日志/范围/哈希见t4-price-bus-http-checkpoint.json。非真实市场/自动调度/策略证据；浏览器与部署/原性能/正式运行验收继续，未部署。

组件浏览器阶段：实际组件/映射/样式在明确标注的合成夹具通过380px、桌面、键盘、stale和实际CSS200%无溢出检查；原生浏览器200%仍NOT_COVERED（快捷键未生效），不是完整App/线上QA。截图和Jev/host分工/清理证据见t4-price-browser-checkpoint.json。未部署。
