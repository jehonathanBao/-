# 服务内存与卡死：从源码和运行配置审查（进行中）

审查基线：已固定为线上 `8d05e9dada250e45041c163a27b1bc460b4d533e751fcda5b51ae5c723002af2` 的源码镜像；线上配置只读核对。源码风险不等于已证实此次内存增长的根因，需按模块继续验证。

## P0：容器健康检查无法发现服务卡死

- 源码：`docker-compose.yml:149` 的 healthcheck 只执行 `test -x /app/btc-toxic-flow-monitor-rs`。线上 docker inspect 已确认当前容器确实使用这个检查，重启策略 `unless-stopped`。
- 影响：只要程序文件可执行，健康检查就可能通过，即使程序无法处理 HTTP、关键采集任务结束或数据停止更新。Docker 的 restart policy 依据进程退出，不会因为 health status 变为 unhealthy 自动重启。
- 修复方向：分离进程存活、应用就绪和关键任务新鲜度；配置只读且有严格超时的本地探针。自动恢复必须考虑历史任务暂停配置、采集缺口和 SQLite 完整性，避免单一瞬时 API 超时造成重启循环。
- 验收：进程存在但 HTTP 阻塞、采集任务停止、数据超期、数据库暂不可用等情况分别注入，检查状态分类与恢复；不把一次失败当进程退出，不制造无限重启。

## P1：关键后台任务结束后句柄仍占位

- 源码：`src/market_data/flow_window_service.rs:69` 的 `start_with_desk_receiver` 在 `task` 为 `Some` 时直接返回；`src/app.rs:1447` 的 `start_contract_whale_auto_push_loop` 同样只检查 `is_some()`；启动任务异常结束时，句柄仍可能为 `Some(finished)`。`src/app.rs:3890` 的生产者诊断可识别 stopped，但 `readyz` 只依据 runtime_started 和存储写入年龄，不检查该生产者。
- 影响：当任务 panic、广播通道关闭或执行提前退出后，其他任务和 HTTP 可以继续运行，相关采集/信号生成却停止；当前代码本身不证明线上曾出现该故障。
- 修复方向：使用有界退避、单实例的监督机制，处理结束和 panic；处理生产者状态复位、取消与停机竞争，不重复启动采集器。必要时在只读诊断上明确报告关键任务停止。
- 验收：模拟任务异常、通道关闭、停止与重启交叉、并发 start，检查无重复任务、无静默停止、状态可观测。

## P1：实时计算持锁和超时风险

- `src/market_data/flow_window_service.rs:118` 的主消费循环同时执行接收与定时计算；定时分支在读取成交、盘口和价格索引锁期间同步执行全部滚动窗口。主实现 `src/market_data/rolling_windows.rs:70` 是借用成交并构造引用向量，不是逐笔克隆；它仍逐窗口遍历并分配引用向量。配置默认 250ms、四种窗口；高事件量时可能延长锁持有和 Tokio worker 占用，广播 lag 会显式记录，实际影响取决于负载。
- `src/app.rs:3377`、`:3418` 的独立证据桶和写入路径调用 `get_trades_since`，该方法在 `src/market_data/trade_ring_buffer.rs:69` 克隆符合条件的成交，再转换、聚合；调用时持有读锁。此前对滚动窗口生产实现逐笔克隆的说法应以这里更正为准。
- `flow_window_service` 的计算 interval 未设置 missed tick 策略。Cargo.lock 固定 Tokio 1.52.3，库实现默认 Burst；严重调度滞后后可能密集补算。仅由此不能推断造成了实际长期增长。
- `src/app.rs:188` 的自动推送上下文读取等待 `spawn_blocking` 完成而无该层截止时间；底层可能有其他超时，需逐项核查。任务变慢时可能卡住整次自动推送，但不能简单对 JoinHandle 加超时后遗留无限阻塞任务。
- 验收：时间边界、乱序、来源过滤、精度与快照一致；并发下观察队列、锁等待和业务延迟；操作失败需标记未知/不完整。

## P1：历史路径内存上界不随分页生效

- `src/contract_whale_monitor/persistence.rs:1203` 使用每页 500 条游标查询，但 `signals.extend(page)` 将所有页面存入一个 Vec，未设置总条数或字节上限；`:212` 的历史回填将全集送去 materialize，`:377` 的邻接历史范围也先全集读取再在 `:416` 截断。时间范围、配置及数据密度决定实际占用；不能把分页称为内存已受限。
- 已有上下文确认历史回填暂停：保持暂停，不通过该路径构造新负载。实时路径是否实际进入大范围读取及其频次，需要继续核对 session、source 条件与数据库调用链。
- 修复方向：按照业务语义有界分段或流式归并，保留同一 episode 跨分页合并与排序、cursor、失败/断点恢复；无法得到完整证据时显示不完整，禁止把截断当完整数据。

## P1：交易缓存仅时间限制，无独立条数或字节上界

- `src/market_data/trade_ring_buffer.rs:6` 用 BTreeMap/BTreeSet/HashSet 保存成交；`:79` 按时间清理，没有条数/字节硬上限。`flow_window_service` 有周期清理与时间戳过滤；输入速率激增或消费者调度迟滞时，时间窗口本身不能给内存使用提供固定上界。已有短时日志中的缓存条数不能证明该结构造成了当前增长。
- 修复方向：先量化有效成交在极端速率下的峰值和容量，设计有界缓存以及明确的溢出/覆盖缺口语义；不能静默丢弃成交后仍报告完整。

## 已排除或限定的表述

- market-data broadcast、主动流 recorder 和 liquidation channel 在对应构造处有容量；不能把所有队列笼统称作无界。
- 既有故障前 allocator 日志的可见起点（非本轮新采集）约为 arena 2,645.4 MiB、报告空闲 2,487.1 MiB，空闲约占 arena 的 94%；这是 `mallinfo2` 的分配器会计值，并非同一时刻实测 RSS 或可立即归还的内存。它表明本次必须将“仍被业务对象持有的内存”和“释放后仍被 allocator 持有的地址空间/页”分开分析：永久去重集合及排队任务确有缺陷，但不能直接将该空闲数全部归为存活集合，也不能只修集合后宣称解释了此次所有内存压力。该历史日志窗口缺失上涨开始时刻和可靠的分配调用栈，因此没有锁定谁制造了峰值。
- `BtcRealtimeSessionState.sources` 具有 4 小时淘汰与 1,024 项保护，不能称其为无界。
- trader-context 数据库有 8 个内置 trigger 导致现有安全布局检查不通过，触发精确容量扫描及 seed 无法保留。扫描与进程长期 arena 保留之间的因果仍未证明。
- 固定源码逐项核对：`ArchiveBudgetProof::layout_supported` 因任一主库 trigger 拒绝生成 token；`NativeIntakeBaseline::prepare` 需要 token，故默认内置 trigger 存在时其 fast seed 无法形成。研究写入的当前调用闭包中，清理和写入涉及 `contract_trader_context_*` 表，venue-price 明细也使用该命名空间，部分内部外键具有级联删除；但 `IntakeCapacity::write_retained` 接收一般连接闭包，类型系统并未将写目标限制为该命名空间。不能只看 8 个 trigger 所在表便删除全部 trigger 检查，必须同时约束闭包、证明所有相关外键和触发器链不会改变外部 B-tree，审计 temp trigger、attach、schema 改变及同连接扩展函数；在此之前保留精确扫描和容量失败关闭语义。
- 所有修改尚未完成、尚未编译或部署；编译、完整运行和长期稳定均未验收。

## P1：普通 SQLite 写入先开连接，再无限期等待store 实例内写锁

- 固定线上源码 `src/storage/sqlite.rs:495`：`with_ordinary_writer` 在 `lock_write()` 之前打开/准备连接，再使用 `std::sync::Mutex::lock()`；此锁的等待没有操作级 deadline。`:14`、`:647` 的 SQLite busy timeout 为 30 秒，仅作用于 SQLite 锁竞争，不限制 Rust mutex 排队，也不是整次事务的总超时。`:16`、`:656` 将普通连接 SQLite 页缓存设置为 32 MiB 上限；这不是每个连接的预分配或实际驻留值。
- `src/storage/contract_whale_repo.rs:654` 的实时合约流桶写入调用普通写入路径，持全局锁并事务化逐桶写入；`src/contract_whale_monitor/persistence.rs:1706` 在 `spawn_blocking` 等待此写入。慢操作可以在锁前积累已开连接和阻塞任务，并延迟实时桶写入；实际并发数量、慢锁持有人与内存增长关联仍未证实。
- 对比：research 路径使用 `try_lock` 和自身截止机制，不能笼统认为所有数据库访问都会排队。也不能简单超时后重发非幂等写入：`spawn_blocking` 中已启动的闭包不会自动取消。
- 任务卡：按写入角色量化锁等待、排队数、持锁时间与连接生命周期；限制入队及内存，对可丢弃工作显式失败或退避，实时成交采用有界、可追踪缺口/恢复的机制；跨进程 SQLite busy 与进程内锁分别处理。任何改动必须保留事务提交语义、幂等键和历史暂停配置。
- 验收：持锁任务卡住、SQLite busy、写入失败/取消和重试并发时，队列/连接有界，实时采集覆盖状态正确且数据库可恢复；不产生后台无主写入。

## P2：现货采集的部分任务失败无法单独由 start 恢复

- `src/spot_whale_monitor/service.rs:127` 的 `start` 遇到任务列表中任意一个未结束句柄即直接返回。某一交易所采集任务结束而其他任务仍在运行时，即使外部再次调用 start，也不会仅重建该任务；这不证明线上该状态已经发生。
- 应对每个交易所独立监督、退避和健康状态，防止重复消费者；不因单所异常重置其他所。现货服务已有 120,000 条成交与 500 条信号上限（`:32`），不能称全部现货缓存无界。

## P1：主动流落盘串行等待时有界队列会溢出

- `src/market_data/active_flow_recorder/worker.rs:104` 使用 8,192 项 bounded channel；`:195` 左右每秒将状态复制后等待 `spawn_blocking` 的数据库保存完成。在等待期间同一消费者不处理接收，生产端 `try_send` 满时置 overflow、source_interrupted 并标记 `queue_overflow`。这是有界并有缺口标记，并非无限队列；但持久写锁或磁盘延迟超过队列可吸收时间时会产生数据覆盖缺口，恢复以后也不能把这段显示为完整。
- 首次加载 `:116` 失败以 1–5 秒退避重试，期间 sender 已发布、队列可持续填满。需要区分初始化失败、队列容量、保存排队/持锁/提交及来源接收时延，并保留缺口先后顺序。
- 验收：模拟持续写锁、磁盘慢及初次加载失败时，队列/内存有界，缺口不丢失、无顺序反转，恢复后源状态与历史覆盖如实展示；不能以扩队掩盖无界等待。

## P2：部分现货网络连接没有显式读超时和消息边界

- `src/spot_whale_monitor/collector_binance.rs:37`、`collector_coinbase.rs:18`、`collector_bitfinex.rs:17` 使用 `connect_async` 默认配置；当前钉住 tungstenite 0.24.0 的默认限制为消息 64 MiB、单帧 16 MiB，并非无限制，但对低内存服务可能偏大。实际消息大小与并发尚未测量，不能据此断言它导致本次增长。
- 三个现货消费者均直接等待 `read.next().await`，没有同一位置的显式空闲 deadline；半开连接、无消息时任务可能长时间等待，是否可由其他健康状态及时判为陈旧需继续核对。Bitfinex 订阅发送错误仅退出订阅 for 循环，随后仍进入 read 循环，可能延迟重连。
- 另有专用 Bitfinex 合约和订单簿连接设置了帧/消息限制，不能把所有交易所连接归为同一配置。
- 验收：正常订阅、安静市场的心跳、半开、发送失败、超大帧、异常重连和来源状态均正确；按协议选择保守大小，不丢弃交易所合法快照，不同时重启多个健康来源。

## P0：历史接口在 Tokio 异步线程中同步查 SQLite

- 固定线上源码 `src/api/contract_whale_routes.rs:1828` 的 `/api/contract-whale/history` 在 async handler 内直接调用同步 `store.query_contract_whale_signals`、事件构建和 `decorate_v3_signal_grades`。`:6152` 的单页 limit 上限为 500；`src/api/contract_event_routes.rs:2343` 对各 signal 逐项解析 V3 评级（请求内仅缓存命中的结果），V4 预测为批量读取。普通 store 读取可以创建 SQLite 连接，见 `src/storage/contract_event_grade_repo.rs:163` 和 `src/storage/sqlite.rs`。
- 这条处理路径未看到自己的 blocking 隔离/并发门/操作级 deadline；慢 SQL、磁盘等待或并发请求可能占住 Tokio worker 并影响同一进程的定时任务。单页条数限制不等于 SQL 时间或总并发有界。该代码事实不证明本次现场卡死由该接口触发；其他事件投影路径已经有独立缓存与保护，不能混同。
- 修复方向：把数据库及投影工作迁到有界 blocking worker，限制并发/排队并由操作拥有 SQLite 中断/截止；返回可辨别的 unavailable/stale，不在 HTTP timeout 后释放 permit 而让底层任务失控。设计批量评级读取必须保持 alias、版本与回退语义，并保留页面排序、筛选及部分数据质量提示。
- 验收：并发、慢查询、客户端断开、阻塞线程池饱和和可中断长 SQL；拒绝/超时后后台任务与连接有界，BTC 输入延迟与页面结果正确。

## P0：事件水位快照无界派生后台写任务

- `src/app.rs:3256` 的 `filter_contract_whale_emissions` 在每次非空 emitted 后克隆整张 watermarks map，释放内存锁后为每次调用启动独立 Tokio task，再派生 `spawn_blocking` 调用 `upsert_contract_whale_emission_watermarks`；未见此路径上的任务数量或快照等待上限。`:2883`、`:3015` 是生产调用点。`src/storage/contract_whale_repo.rs:2250` 将每份快照逐项写入普通 SQLite writer，同一 SqliteStore 及其克隆共享的写锁之前连接已创建。
- 若事件持续产生而写入慢于生产，等待的闭包及各自完整 map 副本可以积累；任务上限、每份快照体积与发生频率尚需量化，不能把它直接当作线上内存增长已证实根因。存储 upsert 无条件覆盖；如果并发快照先后完成顺序与产生顺序不一致，旧水位可能覆盖新水位，可能影响去重，需具体证明及保护。
- 修复方向：单 owner、容量受限的合并写入器；仅携带按 key 合并的最新水位，以明确顺序/版本进行单调写入，处理断电、写失败重试和优雅退出。不得静默丢弃最新状态或改变 Discord 投递语义。
- 落地设计约束：写入者必须在持有同一水位写锁时给变更分配递增代次并按代次发布，否则两个并发调用释放锁后反序发布仍可能把新值覆盖成旧值。可用单消费者合并通知：仅保留正在写的一份和最新待写快照，失败时保留最新待写状态并退避重试；不可为每次失败再次派生后台任务。只按 `last_emitted_at` 比较不能保证正确顺序：系统时钟回拨或同毫秒内多次变更会使时间戳倒退或相等，而 severity、分类、分数等内容仍可能不同。进程内代次不能直接作为跨重启的数据库永久顺序，需确保旧进程写任务退出后才启动新进程，或使用可持久化的进程代次与原子条件更新。
- 合并通知最多只界定排队快照的份数，并不自动界定 map 大小：`emission_key` 包含 symbol、window、signal type 与 direction，必须核对允许的 symbol/window 来源并为非预期 key 设置明确 admission 上限或质量降级。优雅退出应等待已接收的最新代次落盘并有明确超时/失败状态；现有代码本身是异步落盘，崩溃时尚有未持久化窗口，不能声称合并方案天然消除了这个窗口。BTC 事件先持久化再提交水位的顺序及现有通知语义必须保留。
- 最低回归矩阵：慢写期间并发发布 A/B/C，完成后重载必须为 C；同毫秒与时钟回拨不逆序；写入失败后又有更新时最终持久化最新快照；停止/重启交叉、任务 panic、存储关闭和 key 超限都有明确状态；短时队列中最多固定份数的快照和固定数量 worker。任务需要实际服务器验证，当前尚未实现该 writer。
- 源码范围进一步核对：生产调用方从已启用的 `contract_whale_runtime_config().symbols` 生成待处理 symbol，但配置加载允许扩展表项，历史数据库的水位加载又没有按当前配置过滤或数量限制。正常运行中的 key 种类受配置和枚举影响，不应将单次新事件直接等同于新 map key；历史表或配置错误仍需纳入 map 预算。主要积压风险是**每次非空批次**产生一份完整副本和一个独立任务，而非已经证明 map 在正常 BTC 行情下持续按每笔成交扩张。
- 验收：模拟长期 writer 被占、持续产生和重复更新同一 key，待处理内存/任务数有界，释放后每个 key 不倒退、最后状态可持久恢复；失败与停止场景、去重结果受控，BTC 采集不受阻。

## P1：三个全局通知去重集合按新 ID 单调增长

- 确认源码：`src/contract_whale_monitor/discord_notifier.rs:118,133` 与 `src/spot_whale_monitor/discord_notifier.rs:84,107` 在成功发送后，将信号 ID 放入 `OnceLock` 所持有的 `BTreeSet<String>`；模块内没有对应删除、TTL 或条数限制。信号 ID 由各自 detector 包含事件时间生成，持续产生不同成功推送时，集合可随进程运行时间增长。
- 第三处 `src/binance_alt_contract_monitor/discord.rs:41,63,252` 在 dry-run 的 would-send 路径也加入全局 `sent_signal_ids` 且无 ID 淘汰；`sent_events` 时间数组另有 prune，不能混为同一容器。是否启用及增长量取决于运行配置和实际事件数，不能把集合大小等同总 RSS，也不能仅凭代码把它们归因为此前数 GiB 增长。
- 合约事件带还有 durable outbox 和 `signal.discord_sent`，但不同通知路径、并发检测和发送后持久化失败的语义并不相同。不得直接按固定数量/时间删除 IDs 或直接清空集合，否则可能重复通知，尤其在并发发送、失败重试与重启后。
- 修复任务：明确各通路的权威去重窗口和持久键；在发送前做有界、原子 admission 与持久去重，严格定义 sent / retry / unknown，再用可恢复的有界内存缓存加速；对 dry-run 的去重也明确时效。需评估合约 BTC 事件别名与历史旧 ID、现货和 alt 各自持久记录的覆盖范围，不能假定它们已有相同 outbox。
- 验收：大量不同 ID 长时间运行时内存/状态有明确上界；重复 ID、并发同 ID、网络超时后结果未知、回执写入失败、重启重试均不得产生未授权的重复真实发送；测试必须使用无实际外发的机制，符合用户不做隔离测试的限制。

## P1：订单流缓存持全局锁等待无期限上游请求

- 固定源码 `src/api/binance_orderflow_routes.rs:206` 的 `fetch_binance_klines` 在持有全局 `AsyncMutex<HashMap<...>>` 时等待 Binance `.send().await` 与响应 `.json().await`；所有 symbol、interval、limit 共用这把锁。固定 Cargo.lock 使用 reqwest 0.12.28，本地同版本实现默认 connect/read/total timeout 均为 None，当前路径用 `Client::new()` 且未设置请求级 deadline。上游连接或响应半开时，不同 key 的请求也可能一起排队；缓存最多 64 项限制的是已缓存条目，不限制等待 HTTP 请求的数量或总等待时间。
- 相同 handler 在上游完成后为每个请求启动并等待一项 `spawn_blocking` overlay；该位置未看到并发门/独立队列。它把同步 SQLite 工作移出 Tokio worker，但不能只凭此认为排队资源有界。上游 `.json::<Value>()` 和错误 `.text()` 未见此路径上的独立字节限制，需核查合法 Binance 响应上限并保留合法 1,000 根数据。
- 修复方向：受限总连接/响应/体积，先在缓存锁内检查/注册每 key 单飞任务，网络 I/O 和解析锁外进行；限制不同 key 并发、等待者数量和总 deadline；超时返回明确不可用/带来源时间的陈旧缓存，不伪装为新鲜。下游 overlay 的 permit 跟随真实 blocking 任务直到退出。
- 验收：网络不响应、半响应、超大体、不同 key 并发、相同 key 风暴、客户端断开；不同 key 不互相无限阻塞，受控退避，缓存数据 asOf 与原语义正确。

## P2：现货成交去重只按 1 小时淘汰，未受 120,000 条成交上限约束

- `src/spot_whale_monitor/trade_dedupe.rs:5` 存储独立 `ids` 和 `expirations` 两套索引，`admit` 依时间 cutoff 清理；`src/spot_whale_monitor/service.rs:32` 的 `MAX_TRADES=120000` 只用于成交 VecDeque，而去重 cutoff 使用 `TRADE_RETENTION_MS=3600000`。因此高成交速率的一个小时内，去重索引项数可超过 120,000，虽有时间淘汰但缺少独立数量/字节上限；不等于线上已增长或必然无穷增加。
- 重复命中会在 prune 之前直接返回，因此只有重复输入时旧去重项会一直保留到下一次非重复 admission；这是有条件的残留，不产生新的独立 ID。修复应设计有界去重窗口与准确的溢出/重放语义，不能静默减小时限而把重复数据算作新成交。

## P1：Tokio 阻塞任务的全局预算与容器线程限制未统一

- `src/main.rs:8` 用默认 `#[tokio::main]`；钉住的 Tokio 1.52.3 源码默认 `max_blocking_threads=512`。线上容器 Docker `PidsLimit=256`，一次只读快照有 26 个线程；这是上限配置对比，不是已经出现线程爆满。Tokio 1.52.3 的 blocking pool 在没有空闲线程时先把任务压入内部队列，再尝试增线程；遇到临时 OS 线程创建失败但已有线程时，任务留待已有线程处理。具体任务排队、外部内存占用、pids 事件和最终故障仍须验证。
- 与前述无界派生水位写任务和 SQLite 写锁等待组合时，慢写可让多个 blocking 任务持有各自 payload/连接并等待；即便线程达到限制，排队 payload 也不自动有界。不能直接把 pool 上限调低并当作修复：`src/contract_whale_monitor/read_deadline.rs` 的取消路径也会使用 `spawn_blocking`，且现有测试明确考虑 blocking pool 饱和；低阈值可能使中断与实时工作互相饥饿。
- 任务卡：先对业务入口设置独立有界 admission、分级预算、取消与 drain；关键采集、SQLite interrupt 和恢复任务有保留资源；按总内存/栈/数据库连接数配置服务级预算，采集线程数、队列深度、排队时长及拒绝计数。保持历史任务暂停设置。
- 验收：线程/锁/磁盘饱和和外部 DB busy 下，每类队列容量和 payload 内存均有界，关键读写/interrupt 仍能推进；拒绝或覆盖带明确缺口，恢复不重复写/发送。

## P0：周期归档、全表更新、多表清理和 WAL 截断共占一把写锁

- 固定源码 `src/contract_whale_monitor/persistence.rs:2111` 在启动后 30 秒及之后约每小时调度一次保留任务。`:2177` 将任务送入 blocking pool；`src/storage/contract_whale_repo.rs:2908` 的整个维护过程位于同一次 `with_write_connection_tagged(WriterRole::Retention, ...)` 内，因此从前置 COUNT、归档到多表删除及条件 checkpoint 一直占用该 store 实例及其克隆共享的普通写锁。此任务不同于用户要求继续暂停的评级回填与历史校准，不能假设同一开关会暂停它。
- `archive_contract_whale_signals` 的普通归档 `UPDATE contract_whale_signal_archive SET ...` 没有 WHERE，源码会对全表执行；多个字段各自运行关联评级子查询，并将 archived_at_ms 重写为本次维护时间。永久表 UPDATE 用 WHERE EXISTS，但仍可能触及所有满足条件的永久记录。这里没有证明每次更新多少行或耗时，但算法工作量随历史表规模增长。
- 多个 `DELETE ... WHERE ts < ?` 在 `prune_contract_table` 中各自由单条 `conn.execute` 执行，未见每批行数、持锁时间或暂停/取消预算。删除发生后在同一写锁内执行 `PRAGMA wal_checkpoint(TRUNCATE)`；普通连接默认 SQLite busy timeout 30 秒，真实阻塞取决于 WAL 读者与 SQLite 状态。时间锁粒度与每个 SQL 的事务边界不同，不能称整次维护为单一数据库事务。
- 影响：维护持锁期间，实时合约桶和 recorder 等普通写入需排队；前述无界派生的水位写任务也可能携带快照积压。期间广播、队列与数据完整性可能受影响；这是一条明确代码级故障路径，尚未证明是某次线上卡死或内存增长的唯一原因。
- 修复任务：把归档识别/变更读取与写入拆开，只更新新增或评级确有变化的记录；按稳定游标、固定行数/字节/时间分批，锁在每批后释放，维护间让出实时写入；外键/去重/跨档案原子性及中断恢复需逐表设计。checkpoint 改为不长时间持共享写锁的可取消、限时策略，busy 结果可观测并退避；不得删除未归档或永久 A/S 记录，不得更改用户手动累计口径。
- 验收：大历史量、启动后的首轮、长期读事务、磁盘慢、程序退出/重启及评级变更期间，实时写入最大排队时间有界，记录不丢不重、分层保留准确、WAL 可控、存储异常如实呈现。测试遵守用户不做隔离测试与服务器资源约束；未验证前不部署。
- 当前数据库一次独立只读 COUNT 显示 ordinary archive 与 permanent archive 各 0 行（每查询设 150 ms progress deadline）；所以当前这两张表上的全表 UPDATE 不会因既有归档行数导致长时间处理，之前仅为代码规模风险，不能解释本次快照时的增长。不能据此推断过去表内容、其它表 DELETE/归档扫描、维护整体锁时长或将来表变大后的成本。

## P1：山寨监控 outcomes 全量常驻且随行情反复入持久化队列（当前关闭）

- `src/binance_alt_contract_monitor/service.rs:1301` 每接纳一个新 signal 就将其 outcome 按 ID 插入内存 `BTreeMap`；全文件检索 `outcomes` 的更新与 `prune_expired_cache`，没有发现对应 remove/retain/clear。信号 ID 含事件时间，正常持续产生新 signal 时此映射可随运行时间增长；`:1302` 对 1,000 条的限制只用于非 S 级 `signals`，而 `signal_survives_retention` 对 S 级无条件保留，所以不能把 `MAX_SIGNALS` 当作整个服务内存上限。
- `:349` 对每个新 trade 调用 `update_post_signal_validation`；`:1389` 左右收集该 product 的所有历史 outcomes 的克隆并逐项 `persist_outcome`，包括不属于当前 retained signals 的项，未看到按字段是否变化筛选。独立 mark price 入口 `:664` 也进入类似路径。随着历史 outcomes 数增长，单次行情处理成本和持久化命令数量可能上升；持久化 channel 使用 try_send 并有容量/丢弃统计，不是无界 channel。
- 线上本次固定代次的 Docker 非敏感配置 `BINANCE_ALT_CONTRACT_ENABLED=false`，固定源码 `config.rs:1643` 中 env 优先，构造函数在禁用状态不启动该采集业务；因此不能将此处当作当前持续增长根因。SQLite 存在时构造仍会有最多 1,000 条 outcome 的启动读取；不代表 ongoing 增长。未来启用前需修复。
- 另：无 SQLite 的 JSONL fallback `load_persisted_signals` 用 `read_to_string` 读完整文件后才筛选，受文件大小而非 1,000 条输出限制；当前是否使用 fallback 需独立确认，不能断言线上正在使用。
- 任务卡：持久结果保留在数据库；进程内明确只缓存待结算/最近窗口及界限内的保护信号，查询历史走有界分页。按 product 建索引，只对真正变化的 outcome 产生合并写入，绝不以静默丢失代替覆盖提示；解决 JSONL 的有界倒读或流式加载。S 级永久保留作为持久化策略，不应要求永久常驻 RAM。
- 验收：持续唯一信号、高速 trade、S 级数量增长、重启恢复、数据库不可用/队列满、相同 ID 重放与历史查询；内存、单次工作及待写有界，保留等级和结果不丢不重。

## P1：Markout 样本没有硬容量，未来时间可绕过淘汰

- 固定源码 `src/toxicity/markout_service.rs:42` 启动后接收 MarketDataBus 成交（匹配配置 symbol），直接调用 `MarkoutEngine::on_trade`，未调用 `is_ingress_timestamp_acceptable`。`src/connectors/binance.rs:530` 将 normalizer 返回的 trade 发布到公共 bus；`src/normalizers/trade.rs:137` 的 `build_trade` 校验价格和数量，但未限制时间戳未来偏差。不同连接器仍需逐一审查，不能推断线上出现过异常时间。
- `src/toxicity/markout_engine.rs:39` 每个不同成交和 horizon 创建独立样本，默认 3 个 horizon，`:252` 清理只判断 `trade_ts >= now - max_age_ms`，没有数量/字节上限，也未排除未来样本。因此多条拥有不同 ID 的异常未来成交可长期驻留；普通有效行情在 120 秒窗口内的峰值也只受输入速率、horizon 数限制，不是固定内存预算。读取状态会过滤未来样本，不等于它们已从内存移除。
- `markout_service` 默认每 250ms 在 Tokio task 内持 engine 写锁遍历整个样本集合解析并 retain；样本大时会反复 O(N) 扫描，可能影响锁等待和订阅消费。interval 未设 missed tick 策略，Tokio 1.52.3 默认 Burst；超时后可能紧密补算。当前实际 sample 数、合法输入速率和累计内存需要量化，不能据静态代码确定其导致本次 arena 增长。
- 修复任务：在统一可信边界校验交易时间，拒绝/记录过远未来值，使用事件时间单调水位和绝对时限安全淘汰；用有限容量的到期索引/队列按 horizon 解析，设置样本数和字节预算，超限明确质量降级与缺口，不用零伪造 markout。避免 `i64` 时间加法溢出，审视排序和同 ID 去重，interval 在适当语义下跳过过期 tick。
- 验收：正常、乱序、重复、超前、溢出、时钟回拨、行情突发和价格源缺失；内存和每轮工作有界，处理与丢弃可观测，合法样本的 markout 和 UTC 截止语义不变。相关修改未编译、测试或部署。
- 工作区候选：在 `src/toxicity/markout_service.rs` 对接收成交增加与 FlowWindowService 相同的未来偏差校验；在已有 `tests/flow_state_api_tests.rs` 末尾追加一条回归用例，检查前后合法成交被处理而远未来成交未进入引擎。该候选只阻止新增超过现有 120 秒门限的未来异常样本，不清除已存在样本，不提供条数/字节上限，也不证明它是当前长期增长根因。`git diff --check` 通过；用户要求不进行隔离测试且服务器构建多次受资源保护中止，测试没有运行，候选未编译、未集成到冻结 8d 产物、未部署。主工作区包含大量既有修改，包括 `markout_engine.rs`，不得把整个工作区直接覆盖线上。
- 当前生产代次 Docker 中非敏感设置 `SPOT_WHALE_ENABLED=true`，固定源码 `src/config/env.rs` 将其作为现货监控启用配置，因此该 deduper 路径属于已配置的当前服务；不证明连接实际有多少成交或该索引占用多少内存。`MarketDataQualityTracker` 未见对 Markout 特有的未来时间拒绝/容量丢弃质量字段，`MarkoutQuality` 目前只有 pending/resolved/expired 与 has_price_index，`toxic_service` 用样本数判断 has_markout；因此工作区新增未来时间过滤候选尚缺拒绝计数及质量传播，不能上线，不能只增加隐式丢弃和继续显示完整方向。

## P1：当前毒性事件的语义去重集合永久增长

- `src/app.rs:886` 会在监控启动时启动 ToxicService；`src/toxicity/toxic_service.rs:37,109` 为进程生命周期维护 `BTreeSet<String>`。`:251` 的 `push_event` 为事件插入 `toxic_event_semantic_key`；持久化成功后没有淘汰逻辑，持久化失败才移除。`:270` 限制的 `recent_events` 只是另一份 Vec，默认上限 100，不限制该 set。
- `toxic_event_semantic_key` 包含 symbol、direction、window、venue、severity 与时间桶；`:220` 的事件创建使用新 UUID，事件时间来自当前结果，长期反复触发就能产生新时间桶和新 set 项。每 250ms 调度不等于每 250ms 产生一次事件；实际增速由是否触发、方向、窗口、severity 决定，当前集合大小和占用未测量。该项是线上启用代码的明确长期无界状态，不能独自证明此前几 GiB 事故原因。
- 重要边界：`src/storage/toxic_events_repo.rs` 按事件 UUID 执行 INSERT OR IGNORE，而不是以语义键唯一。因此简单限制 set、以最近 100 条替代或清空它，会改变相同时间桶重放、时钟回拨和通知去重语义；不能把 UUID 的数据库唯一性当作等价保障。`push_event` 持有 recent_events 写锁执行同步 DB insert，慢写可能延迟状态读取；实际是否导致卡顿需测。
- 修复任务：先定义语义键有效期、延迟数据和时钟回拨行为；以持久语义键/原子 admission 或其他经证明的有界机制控制内存，迁移时保留现存事件与防重复承诺；失败时维持现有可重试、不能发送未持久事件的边界。将 DB I/O 和状态锁分离但维持并发原子性及提交顺序。
- 验收：长时间不同时间桶压力、同桶重复、跨窗口/严重度、乱序与时钟回拨、DB busy/失败、并发读写和重启；内存有明确上限，历史事件和 alert 去重不退化，失败重试不生成重复事件。

## P1：上游窗口停更时毒性状态仍可刷新自身时间

- 固定生产源码 `src/toxicity/toxic_service.rs:189` 在每轮读取 `FlowWindowService` 最近一次状态后直接计算，未见针对 `flow_state.updated_at` 的新鲜度门槛；产出 `ToxicState.updated_at` 使用本次计算时钟，而 `src/toxicity/toxic_volume_engine.rs:177` 的结果及事件时间来自窗口的 `now_ts`。当行情窗口任务卡住或退出而毒性计算仍运行时，结果可以源自旧窗口，但外层状态的更新时间继续前进。`quality.has_flow` 只检查窗口是否含成交，不是窗口新鲜度证明。
- `src/alerts/alert_service.rs:289` 的门槛检查 `has_flow` 和 sweep 的 `stale_venues`，没有在该函数直接比较 flow 的时间；其它消费者或通道仍可能有独立保护，不能仅凭此断言实际发出了过期警报。语义去重在同一时间桶通常会挡住重复事件，但不能当作新鲜度保障，也不能因为它目前挡住重复，就随意替换或淘汰去重项。
- 任务卡：保留计算时间和上游观测时间两个字段，明确未来时间、时钟回拨、初始化及超过阈值时的未知/失效状态；向所有告警与界面消费者传播该质量状态，禁止旧窗口被标成有效实时观测。配合任务退出探测和受控恢复；不得通过重启或重置掩盖缺口。
- 验收：窗口停更、任务 panic、上游断连、系统时钟变化和恢复时，旧数据不会因下游计算而变新；不得生成新方向结论或对外发出以旧窗口冒充实时的通知，恢复后按真实来源时间推进。该风险为源码路径分析，尚未证明是本次线上卡死的直接原因。

- 去重持久化边界补充：运行时保留策略会清理约 30 天前的 `toxic_events`，而现有进程内集合的键一直保留到进程退出；按现存事件表查询或构建短期 TTL 都不能等价覆盖长时间回拨/重放。UUID 是主键，不是语义键。任何有界方案必须明确防重时间范围、过期重放处理和存储失败策略；若要永久等价去重，则需要独立持久权威且磁盘随唯一事件增长，不能同时声称无限期精确去重与磁盘恒定有界。
- 并发边界：`push_event` 的 read 检查和 write 插入是分开的，且没有依据 `insert` 的返回值判重；若同时有多个调用，同键可通过检查并各自进入持久化。当前常规监控启动由 `AppState::ensure_monitoring_started` 的 lifecycle mutex 串行化，毒性循环也逐次 await 自己的 blocking 计算，因此不能把这个并发漏洞称为线上已经发生的重复。后续迁移不能依赖单调用者假设，必须让语义 admission 和事务提交具备并发原子性。另 `alerts/deduper.rs` 有按时间窗口 retain 的逻辑，与上述永久集合不同，不应混为同一个无界集合；它的 HashMap 高水位容量也不必然随 retain 立即返还给系统。

## P1：停止监控不等待已经开始的毒性 blocking 工作

- 固定源码 `src/toxicity/toxic_service.rs:139` 每轮 `spawn_blocking` 后等待其返回；`:150` 的 stop 只 abort 外层异步任务并取走句柄。Tokio 的 blocking 闭包一旦开始运行，取消等待它的异步任务不会停止闭包；闭包仍持有 `ToxicService` clone，可继续执行 `compute_once`、数据库事件插入和 `latest_state` 写入。`AppState::ensure_monitoring_stopped` 的 lifecycle mutex 串行化启停调用，但此处没有等待该 blocking 闭包终止，故不能保证停止返回时旧计算已经离场。
- 如果数据库慢、人工或管理端停止后又启动，旧计算与新代次计算可能重叠；这为前述“检查/插入分离”提供了具体并发入口，也可能让较旧状态在新状态之后落地。是否发生过需独立证据；不能据此认定当前内存增长由启停导致，也不能断言已经发生重复发送。
- 修复必须在提交边界绑定代次与停止语义：异步协调器停止接收新工作，保存并排空正在运行的 blocking 工作，或以能够与数据库事务及状态发布同步的代次栅栏拒绝旧代次提交；单独在函数入口读取一次布尔值不够，因为关闭可能发生在检查之后、DB 写之前。不能在 Tokio 工作线程同步等待数据库；超时应如实报告尚未排空，不得伪称完全停止。若提交已发生，按真实状态处理，不可假装撤销。
- 验收：用真实受控数据库锁阻塞旧计算，在 stop/start、停止超时、进程关闭及数据库恢复的交错下核对代次、写入、最近状态和语义去重；包括旧闭包在 stop 之前已提交与尚未提交两种情况，不得阻止或清空 BTC 实时数据。尚未进行该测试或部署。

## P1：零周期配置可让后台任务 panic 而就绪检查不知情

- 固定源码 `src/config/env.rs:169` 将 `FLOW_COMPUTE_INTERVAL_MS`、`MARKOUT_RESOLVE_INTERVAL_MS`、`SWEEP_COMPUTE_INTERVAL_MS` 和 `TOXIC_COMPUTE_INTERVAL_MS` 通过通用 `parse_u64` 解析，该函数接受 0，没有最低值校验。flow 与 markout 等任务将这些数值用于 `tokio::time::interval(Duration::from_millis(...))`；锁定的 Tokio 1.52.3 源码明确对零周期 assert panic。具体任务的实际可达性还取决于各自 start 配置与生命周期。
- panic 在异步子任务内发生；现有一些 start 只检查 task 句柄是否存在，`/readyz` 检查 runtime_started 和 storage，而 `/healthz` 固定返回 healthy，并不直接检查这些任务是否存活。因此错误配置可能表现为主服务仍在线、部分行情或计算停更。当前没有证据表明生产这些配置值为零，也未证明此路径造成过事故。
- 修复：启动前统一验证所有作为 interval 周期的配置为正，并对极端小周期设置明确的操作预算与错误提示；不要静默把不合法值改为任意周期。就绪状态单独反映关键任务退出与数据新鲜度，恢复流程必须与停止代次及采集缺口语义协同，防止重启风暴。验收覆盖 0、非法输入、边界值、任务 panic、正常启停及显式禁用，并确认不泄露配置中的敏感字段。

## P1：同一 SQLite 文件存在独立写锁与分散诊断

- 固定源码 `src/app.rs:496` 为 shared_store 打开 `config.sqlite_path`；`src/toxicity/toxic_service.rs:85` 又以同一路径调用 `SqliteStore::open`。`src/storage/sqlite.rs:251` 的每次 open 均创建新的 `Arc<Mutex<()>>` 和 writer diagnostics；clone 才共享该锁。因此前文“全局写锁”仅适用于同一 store 克隆族，毒性服务与主 store 的普通写入不由同一 Rust mutex 仲裁，而是最终在 SQLite 层竞争。先前日志中的某个 store diagnostics 也不能自动代表另一个实例的所有等待。
- 在对应 SQLite 连接普通 busy timeout 30 秒及后台 blocking 任务组合下，一个实例的慢事务可令另一个实例停留在 SQLite busy；不能据此证明当前发生了冲突或断言 SQLite 违反事务隔离。需进一步核对所有服务是否还有自己的独立 store 和独立路径。
- 修复任务：统一同进程同一数据库的 writer ownership 或跨实例协调，同时保留 reader 生命周期、诊断隔离、历史暂停、外部进程竞争与 kill/restart 语义；不能仅替换一个 `Arc` 而引入跨异步的死锁。
- 验收：同一文件经独立打开及克隆、别名路径、长事务、外部写锁、失败/取消、数据库重建替换时，写入等待及内存有界，实时优先级可验证，SQLite 原子性、幂等和业务证据不退化。

## P1：普通 SQLite 连接配置内存临时存储，查询预算需单独核实

- 固定源码 `src/storage/sqlite.rs:643` 的普通连接设置 `cache_size=-32768` KiB，同时设置 `temp_store=MEMORY`；前者是 SQLite 页缓存设置，不可当成对整个连接、临时排序结构、返回 payload 或并发连接总和的 32 MiB 硬上限。`with_connection` 对非复用场景调用 `open_read_connection`，不同连接的缓存也不是一个共享的全局预算。现有一次 SQLite allocator 快照小，不能排除此前短时峰值；也不能用配置推断实际内存用量。
- 一个需要重点核实的具体查询是 `src/storage/trader_context_repo.rs:1673`：它按带 cutoff 参数的 CASE 表达式和多个字段排序，最终 LIMIT 1。LIMIT 1 并不单独证明只会访问一条候选记录，也不能仅从 SQL 文本证明实际使用临时 B-tree、排序规模或发生过内存峰值；须在真实 schema、统计信息与数据分布下用只读 EXPLAIN QUERY PLAN、限时计数和分配指标确认。不要通过大查询或压力测试影响 BTC 采集。
- 修复方向：按具体 SQL 和索引选择降低候选扫描量，给重查询并发、执行时间、结果字节及数据库总内存设置可验证预算；评估磁盘临时存储时须同时验证磁盘余量、延迟、WAL 和写入竞争，不能未经测试全局改 pragma。任何超限应报告不可用或部分，不得用零替代。

## P0：运行时清理虽分批，批次间仍持有整个 store 的写锁

- `src/storage/runtime_retention_repo.rs:129` 在单次 `with_write_connection` 中顺序调用多张表的 `prune_table`；每表默认最多 100 批、500 行/批，每表时长预算 5 秒（磁盘压力时升至 12–15 秒），但 `prune_table` 只在两批之间检查时长，单条 SQL 本身不由该检查打断。批次间 `std::thread::sleep(5ms)` 仍在外层 writer scope 内，未释放同一个 store 家族的 mutex；最后的 PASSIVE checkpoint 也在该 scope 内。
- `src/storage/snapshot_service.rs:90` 的快照任务等待清理 blocking 任务结束后才能继续正常快照；`src/contract_whale_monitor/persistence.rs:2111` 的合约保留任务也在启动后 30 秒开始，且 AppState 通常给 snapshot 和合约服务传同一 shared_store 的克隆。两项起始时间可能接近，实际是否重叠、哪项持锁及耗时需针对同一生产代次验证，不能仅根据代码认定某次事故成因。毒性服务独立 store 不共享 Rust mutex，但仍会遇到 SQLite 层写竞争。
- 与 `contract_whale_repo` 的未分批维护相区分：runtime retention 已限制每批和每表总批数，但没有在批次/表之间释放该锁；不能把每表 5 秒说成一次任务全局 5 秒硬截止。
- 修复任务：将工作拆为持锁极短、每批单事务的独立 admission；每批释放锁并让高优先级实时写入获得公平机会，给维护任务总时长/中止条件；检查停止与重启时的进度、WAL checkpoint 与保留策略，禁止无验证删除或改变 A/S 永久保护。
- 验收：多表均有过期待删行、SQLite busy、慢单条 SQL、批次间任务取消与重启时，实时写入延迟受预算约束，维护可续跑、保留/去重无回退，不产生隐式断档。
