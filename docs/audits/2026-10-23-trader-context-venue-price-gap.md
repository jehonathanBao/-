# T4 交易所同窗价格响应：生产接线缺口与修复边界

状态：静态确认缺口，尚未实现；R35冻结构建进行中，不改其Rust源码。

## 原始要求

2026-10-20 implementation.md 第126行要求按同窗计算主动成交和价格响应，保留各来源年龄。现有 types.rs 的 venue_price_responses 默认空；confluence.rs 只消费；inputs/runtime 从未赋值。手工注入字段的测试不能证明生产接线。当前输出为 unavailable，没有伪造值，但属于工程缺口。

## 可复用的现有路径

- migrations.rs 680附近的 contract_reference_prices_1m 已存 Binance futures_last/spot，现有采集链已请求这些公共报价；无需新feed。
- src/contract_whale_monitor/collector_binance.rs 418–514 已有三腿HTTP请求与normalize（不是同名spot_whale_monitor模块）。app.rs 2073在所有HTTP前生成fallback_ts，再用作received_at；futures_last/spot没有原生event时间时也用此值。因此不能原样宣称真实已知时间。
- contract_whale_repo.rs 1098–1106 按分钟覆盖价格并对时钟取MAX；该表只能提供最新版本，不能倒填出过去cutoff时已知的不可变双端路径。
- contract_flow_1s 的vwap是成交均价，不是交易所last；综合mid也不能充当单一交易所last。

## 候选修复（待评审与失败回归）

1. 保留现有请求数量和来源。每腿响应体完整接收/解析后记录本地收到时间；使用原生事件时间时保留原始来源。无原生时间的ticker明确为本地观察sample clock，不宣称谁先发动。
2. 从今后的真实样本开始保留可核对的不可变观测版本及本地入库已知时间；不从旧分钟覆盖行回填“早知”历史。优先复用现有写入事务，新增表须纳入现有容量与保留限制，不能绕过242/250MiB或阻塞既有监控。
3. 真实inputs适配按同venue、同market、同闭合窗口的两端报价计算bps；校验source/received/persisted-known<=cutoff、端点最大年龄、正有限价格与完整覆盖。缺端点/迟到/冲突均明确unavailable。Binance已接来源可显示，OKX/Bybit缺原始last路径继续明确缺失，不能宣称全市场。
4. 仍只追加观察解释，不改变行为B/A/S/C、发送资格/去重、账户与执行边界。

## 必须先验证

- 延迟的三腿响应不能共享HTTP请求前的接收时间；无provider时间时明确sample语义。
- 真实collector→持久化→inputs路径能生成匹配的同窗响应；不是只手填ContextInputs。
- 同分钟后来的报价、迟到落库、原生时间回退、未来接收/来源、缺失/过期端点不能改写早cutoff的响应或补造早知。
- venue/market错配、spot缺完整同窗flow、VWAP/composite误用全部拒绝。
- 相同输入原有评级/通知回归、容量/保留/并发/回滚与性能门槛保持。工程验证、自然样本、策略效果分别报告。

R35当前只处理归档写锁性能，不代表本T4缺口已补齐；最终目标需包含此项并重新核对完整验收范围。

## 冻结窗口中的进一步静态核对

app.rs的既有市场背景轮询默认15秒，允许配置范围5–120秒；本修复不能暗中增加请求频率或把它标成2.5秒采样。尚无原生ticker事件时间的腿，应明确本地观测时钟与未估计网络延迟，继续禁止跨来源因果领先结论。

后续实现必须公开实际两端观测时间、接收/持久化已知时间及端点距离，不能只将Metric.sourceAtMs设成目标窗口末端而隐去真实取价时刻。窗口覆盖应按既有真实轮询计划和缺失记录计算，与成交活动槽覆盖分开；没有可靠轮询计划/版本时覆盖为未知。严格端点年龄条件不满足时保留不可用，不能通过前填、VWAP或提高轮询频率来制造完整窗口。具体新增观测表、清理与读取均须落入既有命名空间容量/预算并先经反例验证。

## 既有公开成交流的更强来源候选（待技术复核，未实现）

进一步源码检查：contract_flow_1s只有vwap，没有last；通用NormalizedTrade也没有明确market与原接收时钟，不能直接把所有venue转换为可比合约last。另有既有subscribe_execution通道：ExecutionProvenance明确BinanceUsdsPerpetual、原provider symbol、epoch、received/event/transaction时钟，VisibleExecutionTrade保留真实成交价。它目前只证明Binance合约；不得据通用Venue枚举扩充OKX/Bybit/spot覆盖。

因此后续优先评估复用此既有通道的真实成交价，而非用15秒HTTP ticker假装精确闭合窗口。候选边界：

1. 不增加网络连接或HTTP请求，不改原q/nq数量、聚合、阈值和送达策略。观察者仅读取通过既有provenance验证且transaction<=received<=本地观测时刻的BTC真实成交价，标为last_executed_trade_price，绝不当mid/VWAP。
2. 在独立有界状态中按2.5秒实际观测槽保留不可变版本，队列/重连/epoch/迟到及溢出都有明确缺口；不把同一旧成交复制成完整活动覆盖。具体队列及每轮工作上限先由测试固定，不能临时加无限历史或隐藏后台工作量。
3. 复用既有context intake事务和容量准备，新增表归contract_trader_context_*，不在原参考价writer热路径另加一次精扫。每条保留provider、实际接收、首次观测和持久化已知时间；只有成功提交才移除队列，失败保留可重试身份，数据库已知时间不倒填为网络时间。
4. 实际inputs只读取各时钟都不晚于cutoff的不可变版本，要求同venue/market、同闭合窗口、真实两端年龄/覆盖/最大间隔，并公开实际端点。首次尚未持久化的价格保持pending/unavailable，不借内存绕过数据库已知时间。没有spot/其他venue真实同窗流时继续明确缺失。
5. 必须测真实既有execution通道→有界观察者→intake事务→inputs→confluence完整路径，不只手填输入；覆盖重连/溢出/乱序/未来native/延迟入库/同clock不同价及早cutoff不回填，保持原评级/去重/推送和性能门槛。

HTTP每腿真实接收时钟修复仍是独立正确性前置，不能据它或此候选设计宣称生产同窗价格响应已经完成。此候选尚需按实际采样/存储架构验证；若不能同时证明来源和预算，不直接接入。

## 接收时钟前置修复实际验证（本地，未部署）

已在原collector抽取私有URLs helper供回环HTTP测试，生产原三URL及顺序不变；每腿JSON完整解析后独立记录本地接收时间。mark/index保留provider事件时间，futures_last/spot仍为本地观测时钟但改用该腿实际接收时间及相应分钟桶，premium_bps原计算保持。测试本地三腿各延迟25ms，真实RED为premium被记在响应之前；修复后GREEN，并验证接收时间小于下一腿响应完成、返回恰好四种来源，服务任务RAII清理。

首次完整库回归误用默认并行，503通过/11共享并发槽测试失败，原日志完整保留。按项目既有门禁命令 cargo test --locked --all-features -j 1 --lib -- --test-threads=1 重跑，514通过/0失败；没有改动这些测试或放宽断言。两份日志和精确源码raw/LF哈希见t4-reference-clock-checkpoint.json。独立复核已批准生产时钟逻辑，补充来源集合断言后的精确哈希待最后核对。T4不可变报价保存及同窗生产输入仍未实现，不能将本项称T4完成或服务器同步完成。

## 收敛实现边界（技术复核进行中，尚未实现）

现有PassiveExecutionService已展示可复用的bus订阅/幂等start/stop/lag-reset生命周期。新价格观察者应独立订阅同一execution通道，不耦合其匹配计算，不改变数量或事件。候选上限：2.5秒真实接收槽内首条有效BTC成交、4096待入库行、每次既有intake最多64行、仅保留最近2日（当前同窗最长1小时），全部仍受原242/250MiB容量和总工作预算约束。此数值尚待技术审查，不是已获运行证明。

每个样本必须可追溯epoch/provider/native/event/received/observed/persisted-known，原native允许RX+1秒而本价格路径应更严格禁止未来native；同槽不同真实交易只选择首条，不能当冲突，但同一交易身份不同价应显式冲突。reset/lag/overflow必须有持久可见的窗口缺口，不能仅清队列而把原窗口称完整。写入事务commit成功后才确认队列前缀，失败可重试且不倒填known；老cutoff不能读取后来入库的样本。

当前producer p95失败不能以此增加的新队列掩盖，仍需原500ms门槛；不将样本处理移到不计时的后台来假称优化。最终DTO需公开实际端点及各自时钟/距离/活动槽覆盖/最大间隔，原tuple Metric不足以表达这些信息，不能只注入一个bps。
