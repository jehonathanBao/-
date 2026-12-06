# R21 候选：合并同参数的并发 TOF 结果读取

范围：T1已有只读接口可靠性修复。TOF本地13项专项与第一轮42组983项回归通过；随后加入刷新错误隔离和producer私有读取lease，共六文件的17项专项已通过，最终完整回归待执行。服务器仍R20，未部署本候选，不代表T9通过。

已知：5客户端各请求同一个TOF结果页，而原共享数据库读取名额为4。只有四个真实读取实际重叠时，第五个才确定被拒绝；客户端数量本身不保证拒绝。实测4次storage_unavailable可能来自名额、200ms SQL busy或其他读错，尚未逐次分类。新候选只解决重复查询造成的可避免容量拒绝，不宣称是全部尾延迟根因。

实现边界：仅TOF typed `(OutcomeSummary, OutcomePage)`；每个AppState独立registry，key为规范化后的limit/offset；不跨数据库。仅合并正在进行的读取，不保留完成缓存；原SQL、只读事务、四个共享名额、两秒绝对截止不变。每个HTTP保留自己的serverTime。不同key不排队；固定最多4个key、每个flight最多32次加入。过期但仍运行的同key不接纳新工作或晚结果；HTTP取消不取消底层工作，也不提前归还permit。完成、SQL错、panic均关闭entry，错误只用固定分类。

先验证真实route反例：暂停已执行summary的真实只读事务，五个重叠相同请求原实现会出现unavailable且多次执行SQL；目标五个均fresh且仅一次读取。再覆盖不同参数、不同AppState、完成后新数据必须重读、首个/全部HTTP取消、SQL错误/panic、共同绝对截止及晚结果、固定容量、参数规范化、响应字段和独立时钟。

来源：修改前冻结服务器AppState和route源码，保存本地独立副本。AppState逐字匹配R20；route仅LF/CRLF差异，逻辑完全相同，未覆盖其他工作。新模块原不存在。构建及发布前仍需逐文件manifest、独立复核、全部相关回归与原完整运行协议。

真实TOF RED：修正缺失表的fixture后，五个重叠请求执行四次SQL并有一次unavailable；GREEN仅一次SQL、五个fresh。完整13项覆盖共享/独立key和AppState、参数、取消、绝对期限、错误、panic和容量。最初矩阵的shutdown测试错误地假定Tokio必然取消未开始blocking任务，12/13；改为真实显式abort且仅cfg(test)保存句柄后13/13。该失败日志保留，生产仍分离HTTP取消与底层工作生命周期。

附加连接开销修复：`visible_contract_event_tape_signals`同一同步producer投影局部使用既有私有autocommit lease，后续source/grade/outbox检查保留原store。不缓存结果、不改SQL或评级；真实ETH规范评级fixture先证明14次打开，修复后1次，且与独立legacy路径序列化结果逐字段相同，后续提交的评级立即被下一次调用观察。该证据只证明减少连接打开，不等同服务器整体性能改善。
