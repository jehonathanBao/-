# R53：可合作 SQL 截止检查

状态：本地定向测试通过，完整回归/构建中；未部署。线上已恢复 R48，PID3145720/startTicks44453232，实际exe15db2337fc8507bdddc174a470b586074f0a30e0deb9d9301252d88e9bdcc0be；健康/只读/source/4GiB与原边界核验通过。未回退数据库、未发测试Discord、未创建自动跟进。

## 原则与边界

三个事实：执行SQL会占用blocking pool；取消也排到同一pool时可能等在SQL之后；SQLite只能在可合作位置检查中断，不能把迟到结果当有效事实。五个待验证假设：同pool取消是37秒事件主因（未证实）；VM检查可修复递归SQL取消（已定向证实）；dbstat C聚合可及时合作（已发现限制）；逐页查询开销可接受（尚不能从一次探测认定）；本补丁能通过500ms/11门（未验证）。

## R50保留失败

原1800秒/5客户端/5秒窗实际1802.94秒，身份及文件核验通过、owner/runner/group结束，原门重算3/11拒绝。context1725次：P951679.17ms、16timeout、551stale、2expiredButFresh；producerP951731ms；跳周期16；captured672=persisted672，但writeErrors/writeTimeout1。原始8文件1604531字节已通过gzip取回并核对哈希：.runtime/btc-trader-context-20261024-r50-acceptance/terminal-evidence-transfer2。未压缩传输等待1100秒后超时，仅为证据传输失败，不代表测量进程未结束；不重跑窗口。

观察到行为callback2190ms：audit1597/control528/hunter63；另一2151ms由controls1983主导。预检37064ms对应同任务totalWork37156ms。不能追溯断言旧R45同因，也不能把other/open等成本都称为同一锁。61次资源样本最高3.42GB，cgroup max/OOM/kill0；CPU PSI有持续压力，缺cpu.stat/reclaim明细不能进一步归因。

## 可复现缺陷与最小候选

R52 RED：Tokio worker1/maxBlockingThreads1，真实递归SQL、25ms截止，旧取消任务排在SQL之后；SQL约520ms正常结束而非SQLITE_INTERRUPT。std线程原型5项通过但未部署，因资源面更大归档。

R53仅从冻结R48修改Cargo.toml启用rusqlite hooks和read_deadline.rs。每1000个VM操作，在SQL执行线程检查原绝对Instant和原cancelled Arc；无锁、SQL、分配及额外线程。Connection持有callback；取消后callback恒false。保留原Tokio fallback、同连接retire barrier、阶段前后截止检查和迟到拒绝。

7项deadline+5项r26不同定向测试通过，含单blocking线程、到期后才开始首SQL、取消callback惯性、关闭锁、独立连接和在途屏障。另补同连接旧阶段退役后新阶段仍可取消测试，进入完整回归。

不承诺中断阻塞I/O或长C UDF；未修改aggregate容量SQL、quota算法、时钟、评级或推送规则，不称37秒或500ms问题已解决。

## 真实数据库查询形状探测

原窗口终态且R48恢复后，20秒上限/CPU1/Nice10/256MiB/PrivateNetwork的只读独立探测。SQLite3.46、MM1、THREADSAFE1；先预热，再同快照交错aggregate/pagewise，四次精确值均176771072字节。aggregate观察wall338/145ms、CPU169/142ms；pagewise1267/280ms、CPU846/232ms。5ms独立中断：aggregate39.423ms才返回，pagewise6.595ms；均SQLITE_INTERRUPT且无完整值，不作容量事实。样本存在负载波动，不能给固定加速比例；当前候选不引入逐页开销。证据.runtime/btc-trader-context-20261025-r53-sql-probe/result.json。

## 后续门

完整原测试、release0、编译输入复核、独立审查和实际loader后才允许候选部署；新原规格验收仍须1800秒/5客户端/11门/500ms，不能拼接R50或降低门槛。28日效用仍pending/unvalidated。


## 完整回归与组合验证进度（2026-10-25）

R53 冻结源码 51441e7f94cfaee91d6cb452c7409be1d1507016914343a84140b95218dbe379：47 组、1181 项通过；release exit 0，二进制 SHA 2b403745fa7b99452b942c2334c1525524be0b9a60d6c9dd09672c1e33bbb61c。817 个输入复核。最终 memory.events 未在 WSL 退出前取回，明确 unknown，不能补零。候选尚未激活，线上恢复的 R48 未变。

R54 将 WAL 当前代资格修复与 VM 截止检查组合，先做离线完整公开评估入口验证。匿名物理形状构造的合成数据不是自然行情或策略验证。首次编译因测试 flow 函数漏闭合括号失败，原 source/inputs/log 已以 before-syntax-fix / syntax-failure 保留；仅补测试括号后冻结 d46deff980dd5f26ac5e643493286e198f9fd8c23748a497c5cb3e4aa2aac403 继续。没有因这次编译失败重启生产或重开线上窗口。
