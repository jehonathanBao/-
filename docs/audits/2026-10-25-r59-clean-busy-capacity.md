# R59：从写入事实区分容量缓存失效

状态：本地窄范围修复通过四项 Linux 原生回归；同源 47 组/1215 项完整相关回归及 release 验证通过，独立审查无新增 P1/P2。代表性回放12/12与独立指标核对通过。线上仍为 R58；不得声称生产性能修复完成。

## 不可改变的事实

1. 完全没有执行写闭包就没有新的数据库写入、案例准入或提交。
2. 容量凭据仅属于原私有连接；不能跨连接、跨文件、跨 WAL 代际无限延长。
3. 容量复用只节省扫描，不得成为持久化成功、首次观察时间或评级/通知依据。
4. 原 1000ms 预算、500ms P95 目标、11 门验收与 242/250MiB 容量边界不变。

## 假设与验证

| 假设 | 证据/决定 |
| --- | --- |
| 大额成交评分是本轮性能失败根因 | 无证据；不修改评分 |
| 写锁竞争必须使容量凭据失效 | 被同输入两任务复现反驳；实际零写入却精扫两次 |
| SQLite BUSY 都能安全复用 | 错误；写闭包执行后即使 SQL changes 为零仍丢弃 |
| 复用缓存可视为研究写入成功 | 错误；原 pending/deferred/计数及案例准入保持 |
| 容量缓存失败应使 degraded 结果变为业务失败 | 错误；仅 optional cache 丢弃，不改原业务结果 |
| 保留连接可忽略 WAL generation 变化 | 错误；真实 TRUNCATE/换代后下一轮必须精扫 |
| 该优化足以使线上 P95 达标 | 尚未验证，不作此结论 |

## R58 原窗口事实（保留失败）

1800.04 秒，5 客户端、5 秒周期，2 个跳过周期，每路实际 1790 个请求；原评价器 5/11 门通过，整体 NOT_ACCEPTED。所有者与 runner 已结束，进程组不存在。八份原始证据及原门重算已取回；没有额外 HTTP/SQL 请求或重跑窗口。

- context HTTP P95 344.17ms / P99 1157.4ms，199 stale、5 次接收时 expired-but-fresh。
- behavior HTTP P95 162.5ms / P99 682.83ms，20 stale。
- producer P95 1247ms、最大 11512ms；348 个独立已观察任务中 66 over_budget。
- capacity_preflight P50 1ms / P95 687ms / max 11395ms；100/348 次至少 200ms。29 次 intake writer_busy，不能将所有容量慢样本都归因于它。
- 采样增量 captured=718、persisted=718；overflow/writeErrors/writeTimeouts/missingSnapshotSlots 增量均 0。
- noExpiredHistoryMarkedFresh 门只评价历史摘要（0 次）；context 的 5 次已进入 latencyAndErrors 拒绝，不能把历史门通过误说成所有响应均无过期误标。
- 写子步骤事件流非完整，不能用缺失慢事件证明保留历史清理已在生产彻底消除。

证据：`.runtime/btc-trader-context-20261025-r58-acceptance/terminal-collection.json`、`terminal-summary.json`、`terminal-analysis.json`、`terminal-evidence/`。

## 根因与小范围修复

旧实现把 degraded 业务状态与连接复用资格绑定：抢不到共享写锁返回 Ok(None)，业务正确标记 pending，但已经完成的精确容量检查也随连接销毁。下一任务重新打开并扫描；与写锁竞争相互放大。

新增内部缓存处置 Committed / CleanNoWrite。prepared 只在真正进入写闭包时消费；只有 gate 精确返回 Ok(None)、预检和取消屏障完成、原预算有效时允许提取 optional seed。保持原 deferred、pending、writeSkipped、initialized、cleanup、archive skip 和真实首次锚点。普通写入路径仍按原强制验证；optional 处置验证失败只丢缓存。相同连接的 total_changes、schema/temp schema、路径、autocommit、原 deadline 重新检查。下一任务继续走原 generation、whole physical WAL、布局及精确容量回退，没有增加宽限。

## 同输入验证

- 原始 RED：实际两轮 actor，首轮真实共享锁阻塞；0 写闭包、0 新锚，扫描 2 次；期望 1 次而失败。
- GREEN：完全相同业务事实，扫描 1 次；新锚在第二轮真实观察时刻、旧锚不续期、第二轮真实 archive 提交。
- 写闭包执行后立即 DatabaseBusy、零 SQL changes：仍丢缓存，第二轮扫描总数 2。
- optional 写入变化、临时 schema、活动事务、过期、callback error/panic：原结果/错误分类保留，缓存均丢弃。
- clean-no-write seed 保存后实际 WAL TRUNCATE 并写新代：下一轮扫描总数 2。

四项窄测试通过（包含多种 fault 子场景）。初次负例夹具未打开 query_only，被原安全检查拒绝；修正夹具后通过，原失败日志保留。未更改生产只读要求。

## 剩余任务

1. 已完成同一冻结825输入的完整相关回归、release、独立代码审查及12轮离线代表性回放。
2. 若通过，复核发布 allowlist、实际身份及资源保护后再同步；不得用编译代替运行验收。
3. 后续实测必须区分 clean-busy 消除的重复扫描与 WAL 换代/容量上界导致的必要精扫。不能仅凭本优化宣称 500ms 已达标。
4. T0–T9 总交付、真实回执/UI 对账仍未结案；28 日样本仍 pending/unvalidated。


## 后续容量扫描边界线索（不冒充已证实生产归因）

固定 SDK 的 libsqlite3-sys 0.30.1 SQLite C 实现显示：dbstat aggregate 模式在 statNext 内用循环遍历整个 B-tree，循环内没有显式 progress/interrupt 检查。现有 SQL 虽然减少了 VM 步数，但 VM 步数不等于物理页遍历成本，也不保证回调能在一次虚拟表调用内部及时触发。这解释了为什么必须额外验证“取消是否能切断单次大 B-tree 遍历”，而不能只观察 VM 操作数。尚未证明服务器 11395ms 那次具体停在此循环还是 pager/OS 等待；不据此直接替换 SQL、放宽 deadline 或延长 WAL pin。源码哈希/函数行位保存于 native R59 final/dbstat-aggregate-source-review.json，下一任务应做相同数据下的可取消性及物理页成本复现。


## 冻结构建结果

825 个编译输入逐字节重验，严格只有 runtime.rs、sqlite.rs、trader_context_repo.rs、sqlite/research_session_tests.rs 四个 delta；没有新增/删除编译文件。源版本 fa89d74d0c6e9e2011113477d32307f356e773165be8c6ea3ba10b5d7ed15544。47 组测试共 1215 通过（639 单元+576 集成）、0 failed/ignored/filtered。release 成功，二进制 SHA256 2d77aa7df0c012f51575bf1b7de78361be5a46de6eefa259908d0ee137dbaede。cgroup peak 达 8GiB 上限、max 事件34767、OOM/kill0；不能把未 OOM 描述为没有资源压力。没有编译器覆盖，没有使用 Docker Desktop，没有自动提交。


## 最终本地资格结果

同源代表性回放运行66.45秒，12/12 qualified，独立检查 failures=[]，825编译输入再次重验相符。仍是 synthetic/offline 证据，productionAcceptance=false。无新服务器发布、无新正式验收窗口、无自动跟进。R59工程修复已完成；服务器500ms性能准入、必要扫描取消粒度和T0–T9总交付均未因此通过。
