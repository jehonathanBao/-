# 从第一性原理定位 R45 writer 阻塞

> Superseding checkpoint: R47 cache enlargement was falsified by the external-commit experiment and was never deployed. R48 bounded read-only WAL retention plus stage diagnostics passed 1177 native Linux tests and was activated on the server. Original 1800-second/five-client/11-gate acceptance is running, not passed. See 2026-10-24-r48-writer-root-fix.md. Older states below are historical.


> 当前状态：同一个 R45 PID 的资源对照已完成，后端运行限额暂为 4GiB、总 memory+swap 为 5GiB，swap 可用额度保持 1GiB。3GiB 造成的回收压力已取得直接对照证据，但短样本仍有超过 500ms 的周期，不能称完整修复或原30分钟验收通过。R47 私有缓存与分阶段诊断增量正在独立 WSL Linux SDK 中验证；594 单元测试实际通过，发布构建/集成验证未完成，尚未上线。

## 不可违反的事实

1. 同一 SQLite 数据库同时只有一个写事务能够推进；增加生产者并不能消除这项串行约束。
2. 程序持有共享 mutex 时，其他受该 mutex 保护的任务无法写入；持锁代码内部等待 I/O 或 SQLite 锁的时间同样阻塞它们。
3. 历史观察时间和首次锚点属于已经发生的事实，性能修复不能重置它们；否则得到的是另一份评价数据，无法证明原逻辑被正确优化。

目标是缩短实际串行区间，并保持相同输入对应的业务结果、独立提交前缀及失败可见性。降低门槛、放宽超时、跳过研究或删除历史都不能作为此目标的证明。

## 可证伪假设与取证

- 计算/重复 SQL 主导：使用有界真实公开市场快照的隔离副本，运行原生 Rust 的相同子函数，分别计时。副本不复现原服务器负载或原慢回调时刻，因此不能直接证明全部 5172ms 的来源。
- 数据库锁或 I/O 主导：核对连接 busy_timeout、其他写入者、事务/检查点边界，并与 CPU 和 wall-clock 时间区分。配置值本身不是发生等待的证据。
- 诊断改变业务：通过真实数据库测试已确认原始错误仍返回、前一阶段已提交前缀仍保留，panic 和早退有记录；阶段记录不保存 SQL、输入或原始错误。

当前 SQLite busy_timeout 是 30 秒，不是凭 5.17 秒即可推断的固定 5 秒等待。自动检查点阈值 4096 页，尚无证据证明它是慢回调来源，暂不改变设置。

## 测量状态

五阶段诊断基础 3 项测试通过。隔离副本导出的首次直接传输超过 SSH 60 秒观察上限，未产生本地副本；检查后没有残留旧 stdin Python 作业。后续改为服务器私有压缩文件落盘、哈希核对后单独传输，避免重新导出补偿网络传输超时。生产数据库只读，结果不进入正式研究账本或 Discord。

## 后续实际结果

- SCP 传输 180 秒后超时，部分文件保留；同一份服务器私有产物通过既有 pinned SSH 直接读取成功，未重新导出，压缩 SHA256 与冻结证明一致。原始副本 138518528 字节，SHA256 `2b902c1c6e1c58bd3b5a763ef0d82c3c663ff51c1cc8076275f1e1a58dd92758`。历史对象实际是 view，补充只读导出证明冻结时间范围内有 0 条，测试仅在工作副本中物化为空表。
- 实际 Windows Rust 离线测试：85 个来源、15 个过程，三轮 callback 59/38/35ms，candidate_audit 37/21/20ms，hunter_cases 21/16/14ms；controls 无真实 flow、due pending 没有工作，不能把它们的 0ms 当成原窗口达标。原副本不变，变更只进入单独工作副本。没有复现原 5170ms。
- writer 回归 10 项、行为 runtime 回归 7 项通过，离线 profile 显式测试另计 1 项通过。新增最初 2 项及后来 3 项是重叠测试，不累计成 5 项。
- 服务器固定 30 秒 /proc+cgroup 样本：CPU 无 quota 限流，后端读取字符 2331058905 字节，物理读取 591679488 字节；有 I/O 等待。不能从这份进程总量直接归因到某个 callback。
- 内存限制 3221225472 字节，实占接近上限，anon 约 2.72GB、file 约 487MB。10 秒 direct reclaim 57216 页、file refault 54052 页，memory max 事件增加 918、无 OOM。这是实际资源争用证据，不是仅看到缓存占满就推断泄漏。
- smaps：匿名映射 RSS 2580728KiB，主 heap RSS 74152KiB；没有配置 MALLOC_ARENA_MAX。映射分布不能证明多少字节仍在使用、多少只是分配器保留，不据此断言泄漏或立即改变分配器参数。
- 有界只读 SQL：namespace 精确核验约 156MB、单次读约 149MB；候选审计历史与 outcome 历史聚合分别在 2 秒预算被中断，后者读取约 108MB。Python SQLite 与原生应用版本不同，不能替代原生运行验收。
- cache 同一连接快照 A/B：32MiB 每轮仍读约 149MB，耗时 127–176ms；192MiB 首轮 271ms，后两轮约 54ms，仅读 103 字节。源码与默认连接实测都确认 ResearchSession 实际默认约 2MiB。该试验证明读放大可以复现，不能证明增大应用缓存可以解决总体 500ms。

曾先写一个要求私有 session 192MiB 的 RED 测试，实际失败为 -2000 对 -196608。由于后续确认应用内存已接近 3GiB 限制，**拒绝直接采用增加缓存方案**；该未实施假设测试已移除，失败日志 `cache-red.log` 保留。没有把测试改判成功，也没有在生产扩大缓存或容器额度。

目前明确的故障链为：存在重读与内存直接回收/I/O争用，实时串行写入会暴露给这些等待；尚未证明原 5.17 秒中各子步骤的占比，也尚未证明 2.7GB 匿名内存的具体所有者。下一项必须区分 live allocation 与 allocator retention，再决定削减无效持有、降低临时峰值或分配器回收，不能用盲调参数替代根因。

## 同进程资源对照与后续小范围修复

服务器实际总内存约 8GiB，可用内存约 4.4GiB，容器却限额 3GiB。为验证该限额是否造成直接回收，保持容器、镜像、PID 2829117/startTicks39363842、源码、环境、网络不变，只通过 Docker 更新 Memory 3→4GiB、MemorySwap 总额4→5GiB，swap可用额度仍1GiB。没有服务重启，也没有先清空堆再比较。前后完整来源/配置保护通过，研究守卫另行确认 PID2551029/NRestarts0。

固定前后各30秒、单客户端/5秒、各6请求的**诊断对照**（不是1800秒/5客户端验收）：

| 指标 | 更新前 | 更新后 |
| --- | ---: | ---: |
| memory max事件增量 | 1441 | 0 |
| direct reclaim页数 | 90240 | 0 |
| file refault页数 | 89887 | 15314 |
| 实际物理读取字节 | 369754112 | 67424256 |
| 本段观察到的writer callback最大值 | 230ms | 31ms |

阶段与输入不是历史原窗口的重放，不能把这些最大值称P95或把所有改善归因于同一次旧慢回调。更新后短段仍有 over_budget 周期及1个 stale响应；容量预检仍出现606/692ms，说明单独扩限未完成目标。

此次资源实验不是 allocator 碎片证明。独立审查明确否决未取得live/free证据就部署 MALLOC_ARENA_MAX/trim，也不在程序里加入猜测性的 malloc_trim。回退到3GiB之前须确认实际占用和安全余量，不能无条件缩限触发回收/OOM。

在4GiB明确资源身份下，继续验证**唯一私有 ResearchSession 的192MiB SQLite缓存**，普通连接仍32MiB。此前2MiB→192MiB RED日志保留，因资源前提变化而恢复该候选；新增缓存隔离测试及3项阶段诊断测试Windows实际4通过。代码未改变硬容量证明、预算、首次锚点或评级通知。独立五文件审查未发现阻断代码问题，要求补充Linux稳态cache/RSS/reclaim与原门验证，不把PRAGMA设置正确当运行通过。

首次Docker API 1.41更新被服务器29.1.3拒绝（最低1.44），只读核对确认限额仍3GiB，再以独立v2意图使用已确认支持的1.52成功。原失败/不确定记录保留，没有重复提交不明结果。

## 本机构建链路处理

本机Docker Desktop再次因相同dockerInference通信文件失败；没有恢复出厂设置或删除磁盘。服务器虽有固定编译镜像c503，但历史发布构建峰值7302180864字节，不能把它挤到8GiB生产主机上。

已使用现有五层官方SDK逐层校验diff_id，构建独立任务发行版`CodexRustBuilderR46`。官方配置SHA256为`a3535ab419a167bf1c5acc0ea5d536c358152a9fb8dd8504068ef24bb0f4a1f1`；Rust1.98.0、Linux x86_64、Python3.11.2。只新增任务拥有的WSL环境，设置作业4CPU/8GiB/无swap及独立网络空间，离线构建，不改现有发行版或重启Docker Desktop。594个原生单元测试已实际通过（0失败/0忽略/0过滤），发布构建仍在同一有界作业中。

冻结编译来源为**不可变R45已验证公开语料816文件**加五个批准修改，避免混入当前工作区的私人配置或无关改动。R47 sourceRevision为`daa8bd7a50a24f50d288519cf59eda8c5ebd00de9d5c6717f0e38b2b7606f760`。准备时两次拒绝不一致输入（CRLF合同、工作区config/default.toml不同）均在构建前停止，失败部分tar保留；随后逐个核对R45冻结语料真实字节，再只覆盖批准五文件。发布脚手架15项控制测试通过；尚无发布产物成功或上线声明。
