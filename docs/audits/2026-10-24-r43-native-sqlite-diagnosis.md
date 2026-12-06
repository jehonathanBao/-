# R43 / R44：实际依赖与并发假设核对

当前生产仍是R40，未发布任何配置或性能代码变化；原30分钟验收仍9/11拒绝。以下均为诊断，不是新验收窗口。

## R43 真实依赖分项

在只读数据库上使用当前R40实际release依赖rootlib97640f…70d、rusqlite06d47b…00c7，以小型rustc程序复用，未调用Cargo或重编译父项目。原read_sources函数逐字从冻结R40编译快照提取；其他加载器和构建函数调用原public接口，捆绑SQLite3.46.0。二进制SHA7c77ece63d1c57aed0537a8da67b6d2d24bd0ed1870a1d3016d009322be17124。

实际单次不可变来源观察：11条事件源、171条影子源、2049310序列化字节、2878条价格、19个执行过程。来源连接0.38ms、事件读取解码5.10ms、影子读取解码19.48ms、价格1.72ms、过程构建14.72ms、序列化与key9.66ms。独立三组容量连接每组两次：默认缓存167.07/162.25ms；32MiB缓存202.10/186.99ms；160MiB缓存357.61/48.95ms。约141.98MB namespace在每组同一快照内一致。总1211ms包含六次容量扫描，不能拿来与单周期生产生成时间或P95等同比较。固定顺序不同连接和不同实际截点，不足以证明扩大缓存的生产收益。

生产分支固定路径、OPEN_READ_ONLY及query_only，SQL progress8秒，外层独立GNU timeout15秒并整组回收，最多384MiB地址空间、core0。未输出订单行、ID、回执或私有环境。探针前后没有改监控代码或配置。

### 后置守卫失败必须保留

首次探针本身exit0、jobCompleted=true，但父诊断进程错误地把384MiB硬限额施加给其后检Docker CLI，原server-result.json如实保留postGuardVerified=false、probeSucceeded=false。独立新进程随后运行input_guard/check_after/research.guard全部通过，实际R40容器PID2731431、程序摘要、研究PID2551029和健康均保持；另用同一384MiB限额实际复现docker version退出2及Go内存预留失败。不能将原失败覆盖为成功或把它当完整验收通过。

本地控制修复为固定Python exec shim只限制叶进程，父限额不变。原进程回收6项与intent/异常/脱敏/限额隔离4项，共10项Linux测试通过且无跳过；独立审查无P1/P2。新启动器SHAb1a939a44d8416c29d7ed4546107ea49e3a1630e48abdf7541f13cbda495961b尚未替换服务器原控制文件，没有重复运行同一SQL探针。

此前独立公开fixture编译首次失败于模块super路径，原函数未修改，仅增模块wrapper；随后fixture已通过但/tmp tmpfs在容器结束后消失导致提取失败；最终使用独立输出挂载保存产物，fixture真实通过。所有失败日志保留，不把失败包装成pass。

## 原数据库身份和WAL观察

进一步独立核对：容器/app/data是host data目录的bind，后端实际11个已开DB描述符、挂载路径和host DB均是device2049/inode559814，同一3770359808字节文件。不是测了另外一份历史数据库。

不打开任何SQLite连接、只读32字节WAL头及文件元数据，20秒201次：WAL缺失0、观察到1个inode/头代际、代际/存在变化0，物理大小16937352字节不变。该观察不支持“监控正在频繁丢掉最后连接并重建WAL”的解释；没有据此添加通用anchor连接。同时，它表明同代际跨周期复用原不可变容量证明有真实机会，仍需严格连接所有权与失效证明，不能用时间缓存代替容量事实。

## R44 全局内存状态锁假设

SQLite官方文档解释MEMSTATUS可以控制分配统计，但只能在初始化前配置，且会禁用若干统计接口；不能在生产上试改或关闭线程安全互斥。[内存管理](https://www.sqlite.org/malloc.html)、[配置接口](https://www.sqlite.org/c3ref/c_config_covering_index_scan.html)。

本地隔离公开fixture134541312字节，使用同一R40 SQLite依赖、4CPU/4只读工作线程、每次三轮完全相同dbstat扫描。独立进程按on/off/off/on只改变启动前MEMSTATUS：整组耗时286.67/275.90/242.14/235.91ms，结果字节逐次相同；on统计非零、off统计为0确认实际开关。结果顺序预热效应明显且没有一致方向，未证实该开关是主要瓶颈；不发布该设置。不宣称本地tmpfs可代表服务器WAL、IO或混合负载。

## 下一项实现调查

当前证据应转向“同一个私有连接内跨生产周期复用原不可变精确容量基线”，并在原生WAL代际、文件移动、schema/layout、溢出、异常/取消和接近上限时可靠回退精确扫描。无需保留160MiB页缓存，也不引入全局连接池或改业务规则。仅减少容量工作仍不保证500ms；完整混合负载新窗口必须最终验证。

证据目录：R43 `.runtime/btc-trader-context-20261024-r43-native-profile/` 内server-result/postguard-recheck/source-binding/database-identity-inspection/wal-observer-summary及原始文件。R44 `.runtime/btc-trader-context-20261024-r44-memstatus-profile/` 实际日志f7f9dd2821c5c5d43743c8a34130125718046b189072f3f2aac653f712eb6fe3，退出0、无OOM、已回收所属容器。
