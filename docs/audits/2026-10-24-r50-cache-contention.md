# R50：SQLite 页缓存分组争用候选

状态：仅进入候选验证，未部署、未验收通过。线上为回退后的 R48。

## 已验证事实

R49 修正了 WAL 租约资格判断，但上线后的预热在约 94.5 秒失败，正式 1800 秒验收未开始；已保留失败并恢复 R48，数据库未回退。恢复后 PID 3099327/startTicks 43706008，二进制 SHA256 15db2337fc8507bdddc174a470b586074f0a30e0deb9d9301252d88e9bdcc0be。

SQLite 3.46.0 的 bundled 构建强制 ENABLE_MEMORY_MANAGEMENT。该选项令 pcache1 使用统一 PGroup 页缓存管理锁；这不是 SQL shared-cache，也不是事务锁。仅取消此编译宏，保留 THREADSAFE=1 与内存统计，可让通常的连接页缓存分别管理。

任务独占静态数据、4 CPU/1 GiB、交错 unified/private/private/unified、每连接 5 次同一查询。8 连接 P95：原配置 890.212/909.002 ms，取消该宏 244.513/253.690 ms。查询结果均为 153985024；上下文切换、系统 CPU 和 RSS 同时降低，cgroup max/OOM/kill 为 0。原始文件：.runtime/btc-trader-context-20261024-r50-root/cache-group-bench-v3.log。

这是受控负载下的单变量因果证据，不证明线上全部延迟已经归因，更不证明线上 500 ms 门已通过。旧冷缓存扫描速度差不作为证据。

## 最小任务卡

从冻结 R48 编译输入出发，只增加强制 LIBSQLITE3_FLAGS=-USQLITE_ENABLE_MEMORY_MANAGEMENT 的 .cargo/config.toml 与测试。R49 功能修改保留在工作区和归档，不混入本候选。安全宏、内存统计、容量规则、事务、观察时钟、评级和通知政策不变。

1. 原配置先运行新构建契约测试并确认失败。
2. 纳入隐藏 Cargo 配置，清除并归档已验证的 R49 编译残留，验证实际编译选项与 SQLite 版本。
3. 真实 Rust 并发读写核对完整提交、读结果和延迟；完整原测试集与 release，记录所有输入哈希。
4. 独立审查与实际 loader 检查；通过后才部署。
5. 原 1800 秒/5 客户端/5 秒/11 门/producer P95 500 ms 验收，不改门槛，不重复同版本失败窗口。

cache_size 是建议值而非硬配额；必须保留 RSS/cgroup 压力证据。28 日策略效用仍 pending/unvalidated。

## 当前执行证据

旧构建契约测试 RED：ENABLE_MEMORY_MANAGEMENT 实际为 1，其他断言先通过。候选真正重编 libsqlite3-sys、rusqlite 后，2 项定向测试 GREEN。

Rust mixed-RW smoke：8 线程各 5 次读取约 150 MiB 静态表扫描；100 行最终提交完整，读 P95 190356 µs、写 P95 2794 µs。限制：barrier 不强制证明扫描与写入重叠；未逐个外部核对提交前缀；SQL 不是生产完整 namespace aggregate 查询。因此不作为线上性能或业务验收证据。

冻结编译输入 818 文件，sourceRevision 0f796d67187615e9b5d503aa5fd8244b492e2334849e6874e871068b12233d53。与 R48 比较仅 .cargo/config.toml、writer_diagnostics_tests.rs 两路径变化，其余包括容量、通知、观察时钟和评级文件逐字节一致。完整回归和 release 正在执行；线上未改变。


最终本地构建：47 组 1179 项（603 单元 + 576 集成）全部通过，0 failed/ignored/filtered。release 退出 0，5m31s。818 编译输入构建后逐项复核。二进制 SHA256 1082e73f393dd7e2417ad978d9c6a7e0c6ab68ca2271dd1433d15c3cf305fe4c。SDK cgroup peak 8589934592，max 18838，OOM/kill 0；保留压力证据，不称资源无压力。尚未上线验收。

独立发布审查 P2：无扩展名 .cargo/config 原先未完整纳入 staged corpus，已补齐枚举、校验脚本和比较，并以单独 extensionless_extra 反例确认 Docker 前拒绝。17 个发布/验收工具测试通过（含预备脚本使用真实模板且不启动窗口）。


## 服务器发布与新验收

最终14文件服务器pins核对成功。loader owner 7139c33f-4d87-46c6-bd42-0f018a970dd5，应用未启动、独占验证容器已移除。服务器loader JSON原格式与接收副本格式不同，语义逐字段一致后保留原件并统一副本格式；无结果内容变更。

prepare/build/activate均退出0。当前容器627d4b1c0faa1fa6d06ed78be3e1a194fa3823ae8a5961b5cff380b1075b33af，image sha256:72f601968b75515816160e0c84e593370c4fb42de574a3978927919dbf78fc2f，PID3129438/startTicks44200932，实际exe SHA与新包一致。健康、readOnly及sourceRevision核对通过，内存4GiB/总5GiB，切换后服务/网络/源码边界保护通过。收集器误调用切换前guard曾拒绝预期源码变化，已改用既有check_after，不影响实际服务。

新原规格验收仅启动一次：owner3131893/startTicks44226103，protocol bca9aa2456d4a07553faa257390abbe84d1e752827aab3646e21bfad23534dd5，launcher 50701b2d305cf362b36a9924bc2f5237488e1c7f831f8b0d6e4a861aa4d190d4。结果尚未确定；不把部署或健康称为验收通过。未创建定时自动跟进。


## 正式负载早期失败与后续验证边界

正式135.53秒既有performance文件：skippedCycles=3；context fresh78/stale45/timeout2，expiredButFresh2；HTTP context P95 2800.38ms；producer观测P95 1327ms；采样captured48=persisted48，writeErrors/writeTimeouts0。它已包含不可逆的失败，但原1800秒窗口继续完整运行，不能将部分数据当最终11门结果。

MM-off控制实验的收益不足以证明线上修复。匹配同任务：source429ms+capacity530ms≈959ms；另一任务232+802≈1034ms，未加其他不重叠阶段；intake包含capacity，不重复加。generic other callback持锁365–457ms、sampler等待254ms；open532ms位于共享writer mutex之前，不能混淆。慢事件环dropped562，absence不是没有发生。

下一项仅本地的2×2工程实验：R48/R49 helper × MM-on/off，同一冻结任务夹具加入150MiB namespace，先TRUNCATE任务专属fixture再生成35MiB非namespace WAL/RESTART/小提交；确认namespace+完整物理WAL<242MiB。deadline、quota、commit、firstSeen及原业务均不改。每组先两次真实actor任务，失败也保留；若组合有机制收益才扩展租约/冷却周期。它不触碰线上正在运行的验收，也不授权直接部署组合。实验目录.runtime/btc-trader-context-20261024-r51-factorial。


离线2×2结果：四组NS157691904/WAL35386712完全相同，MM编译选项1/1/0/0正确；R48 on/off精确扫描均[1,2]，R49 on/off均[1,1]。两次任务cutoff均推进、firstSeen均1800000025000不变、四次独立探针提交均完整。R48 on工作46/47ms、off47/40ms；R49 on50/6ms、off51/7ms。sourceStageMs均0，单actor且多为溢出页的简化padding缺少真实小行/索引和并发负载。该结果只证明helper复用，不检验生产组合增益；不据此部署，也不靠延长同一简化fixture冒充代表性。独立审查结论一致。
