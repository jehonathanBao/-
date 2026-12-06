# 山寨异常监控与 150GB 数据预算实施计划

> 执行方式：subagent-driven-development，当前会话持续实施。用户已要求与前述方案一起开发；不自动提交，不部署覆盖其他并行任务。

**Goal:** 交付独立只读山寨异常服务、可达的 C/B/A/S 规则、页面、可靠通知和受 150GB 磁盘/1.5GiB 内存约束的数据生命周期。

**Architecture:** 新增独立 Rust package `services/alt-anomaly`，避免全币扫描内存计入现有核心后台；复用个人提及处理；独立确认发送器通过本地回执测试。前端现有山寨路由读取独立服务的只读 API；专用目录和专用容器限制资源。

**Tech Stack:** Rust/Tokio/Axum/SQLite、React/Vite/Vitest、Docker Compose。

## 全局边界

- 用户确认 150GB 为十进制磁盘总预算 150,000,000,000 字节。专用有界文件系统镜像最大 149GB，外部轮转日志和运维临时文件最多 1GB。不格式化已有磁盘或移动既有数据库。
- 内存容器上限 1536MiB，900MiB 开始降级，1200MiB 停历史补齐并收缩缓存，1350MiB 持续压力时保存状态后退出，由有退避的监督器释放整个进程内存。队列和每币缓存有条数硬限。
- 数据软阈值：100GB 提醒，120GB 回收至 100GB，135GB 停非必要写入并紧急回收，145GB 暂停普通写入；保留事件状态及运行告警预算。达上限不删除未确认 outbox，不清理其他模块。
- 全币 1m 留 14 天，事件留 90 天，已完成通知状态留 90 天；日分区删除释放真实文件空间，WAL 有界。无全市场原始逐笔持久化。
- 程序代码和规则变更只在本隔离工作区；生产仅已获授权的只读诊断。正式启动前必须验证硬配额与专用频道，不能把只写了配置称为已生效。

## Task 1: 合约、检测、事件归并

- [x] `types.rs` 确定 Bar/Context/Detection/Event/ResourceSnapshot；实现 `engine::evaluate(current: &Bar, history: &[Bar], context: &Context) -> Option<Detection>`，历史严格早于当前，缺口和无效值拒绝，15s/1m/5m 样本门槛 120/60/48。
- [x] 实现 `engine::merge_event(existing: Option<&Event>, detection: Detection) -> Event`；方向逆转/静默 3m 新事件，峰值等级单调、旧事件不覆盖新事件。
- [x] 检测测试覆盖旧 D 档可达、4 类行为、真实周期、零基线、新币 C/B、A/S 资格、缺口、历史禁推和去重。

## Task 2: 存储、配额、自动回收

- [x] `storage.rs`：`Store::open(root: &Path, limits: StorageLimits) -> Result<Store>`；分钟桶分区、参数绑定、单写者批次、幂等事件/outbox、有限分页、按日清理；API 无写入行为。
- [x] 接口：`put_bars(&[Bar])`、`put_event(&Event)`、`recent_events(limit, before_ms)`、`load_bars(symbol, period_sec, limit)`、`enqueue(&Event, now_ms)`、`claim(now_ms)`、`finish(id,state,message_id,reason,now_ms)`、`maintain(now_ms)`、`resource_snapshot()`；错误使用不含敏感数据的枚举。
- [x] 队列记录的 key/event/state 以 Rust 类型定义并报告，调用者据此接线。对于发送超时、不明确回执以及重启时 sending 状态，转 unknown 并禁止自动重发。
- [x] `deploy/bacm-*`：专用目录白名单、quota 镜像安全创建/挂载与验证、Compose 1.5GiB 内存/日志限额；脚本默认只检查，显式 provision 才改变新建资源，不触及现有容器和磁盘。
- [x] 缩小预算的集成测试验证日分区回收、WAL/临时文件计费、低空闲拒绝写、符号链接拒绝、历史/未发送状态安全、崩溃后未知投递和有限恢复。

## Task 3: 前端

- [x] 新 `AltAnomalyMonitor.jsx` 与 API 模块、CSS 和测试，接入现有 Dashboard 山寨路由，冷银灰风格；不添加启动/交易/删除按钮。
- [x] GET `/api/alt-anomaly/summary`、`/events?limit=100&before=...`；summary 为 `{enabled,readOnly:true,executionEnabled:false,status,policyVersion,universeCount,connectedSymbols,baselineReadySymbols,lastDataAtMs,droppedMessages,queueDepth,notificationMode,resources:ResourceSnapshot}`；events 为 `{items:Event[],hasMore,nextCursor}`。
- [x] C/B 观察、A/S 强异常、结束三个筛选，证据与通知原因、资源预算、失联/未启用/起步/降级明确；轮询停止时取消请求，保留带过期说明的上次数据。

## Task 4: 采集与端到端运行（主智能体）

- [x] 固定官方公共域名、产品筛选、限流回填、WS 分片/有界消息、缺口检测、重连、5m 聚合和实时与历史去重。
- [x] 有界滚动缓存与检测调度、独立 SQLite 写线程、只读 HTTP 路由、健康/资源状态，main graceful shutdown。
- [x] 正式通知仅 A/S、启用时刻以后的实时事件、专用 webhook、个人 @、独立确认发送器、小时预算/摘要和未知结果保护。
- [x] `cargo test --manifest-path services/alt-anomaly/Cargo.toml`、该 crate fmt/clippy、前端相关测试及 build；无外部消息的离线压力回放与只读真实行情烟测。

## Task 5: 独立审查、集成与交付

- [x] 独立审查资源上限是否真正覆盖所有写入、内存长跑和工作流连接，修复发现后复测。
- [x] 对照主工作区文件哈希，仅合并本功能新增文件和必要小补丁，保留并行任务所有改动；不自动提交。
- [x] 提供已实现/已测试/未上线清单、启动与回滚说明和剩余需要的专用频道配置；生产发布单独核对最新运行版本。

## 交付验收边界

代码和本地测试完成；主项目集成后再次验证：105 项 Rust 测试、572 项前端测试、严格静态检查、格式检查与前端构建通过。隔离工作区另有 6 项已从主项目删除的旧页面测试，本次未恢复旧页面。真实 REST 基线和服务器只读 WS 探测通过；本机 Rust WS 代理复测被自动审批拦截，不算通过。Linux 镜像、服务器配额创建/挂载、容器硬限及专用频道真实投递尚未执行，不把部署文件当成生产生效证据。详见 docs/alt-anomaly-monitor.md。
