## 2026-10-24 authoritative current result: engineering acceptance remains rejected

R39 backend is active; optimized artifact build588.803s and original47groups/1147backend tests were verified for that deployed source. The single full1800s/five-client window completed normally with original fixed inputs, unchanged frontend/research and no leftover process group. Original11 gates passed8; context freshness, existing behavior freshness and producerp95<=500ms failed. Actual producerp95=1101ms,85 stale context and10 stale behavior responses out of1800each. Public price360/360 valid/p99age2039ms;718/718 sampling reconciled without added loss/write errors. Historical summary/TOF degradation is separately retained. No performance acceptance or full-site stability claim.

The root-cost audit now includes actual repeated-scan RED in a real producer and an optimistic arithmetic floor: even removing entire intake+archive_write leaves572ms p95, so reducing capacity work alone cannot establish500ms. R40 cancellation and overflow prerequisites are local-only; full producer one-preparation requirement still intentionally fails2-versus1. Main repair, final report/real-receipt reconciliation, native200% UI and final T0–T9 audit remain open. Strategy evidence stays pending/unvalidated. See `docs/audits/2026-10-24-r39-runtime-window.md`; all older current/activation paragraphs below are historical checkpoints.

## 2026-10-23 当前状态：R30/R31已同步，研究新鲜度短窗通过，整体仍未完成

已修复重复初始化写锁导致的启动退出，并将研究CPU上限从四分之一核改为一核。服务器194项源码测试及8项资源更新测试通过；真实25样本窗口取得25个不同成功tick，最久3839ms，无新增gap及采集错误/丢失，前后端R38、原协议及所有SQLite句柄身份保持正确。没有改评级、推送政策或历史数据。

仍有独立的后台数据库瓶颈：上下文生成p95为867ms、研究准入每轮延期，账本失败计数仍增长。正式1800秒验收、完整UI/200%检查及报告/真实通知核对未完成。详见`docs/audits/2026-10-23-delivery-delay-root-cause.md`。目标继续进行，28自然日前向效果仍pending/unvalidated。

## 历史R23状态：已同步，持续新鲜度检查失败

R23候选已真实切换，owner2508571/child2508572实际退出0，workerPID2508945。固定24项输入的服务器182项测试通过、无跳过；输入指纹6a675b...，四源码、原单元/C8和实际SQLite文件句柄匹配。前后端R38身份健康、100ms写入/1000ms总预算、资源限制和通知政策均不变。回退仍恢复安全FD的R16源码，新增模块私有隔离；没有回退数据库或重置研究协议。

完整120.319秒/25次被动观察未通过：17个不同成功心跳，年龄125–29225ms，4次超过10秒，gaps1188→1189、overflow0；进程稳定、所有身份保护通过、无观察错误。实际仍有准备冲突、原生SQLITE_BUSY及写入预算失败。不能用上线成功或182项测试替代持续运行验收；不重跑相同版本窗口，不启动正式1800秒窗口。

另一次公开接口200/fresh、232.044ms，18个案例均已expired，2条历史Binance合约价格响应有完整观测来源（24/24与23/24槽）。这补充真实接线路径证据，不证明当前有效方向或跨交易所覆盖。完整UI/原生200%、最终报告/真实通知核对及逐项验收仍未完成，目标继续进行中，28自然日前向效果pending/unvalidated。证据目录`.runtime/btc-trader-context-research-20261023-r23/`；全部旧失败窗口保留。

## 历史状态：R16 已同步，持续新鲜度尚未验收

R16 已实际激活，退出码0，服务器164项测试通过；生产清单实际仅容量辅助模块变化。取消了保守容量上界已足够时仍因 WAL 超64MiB反复全扫的开销，242/250MiB容量线、数据一致性、100ms写入/1000ms总预算、通知政策不变。同资源诊断三个周期均到达提交检查后强制回滚，容量检查约1–2ms；这不是策略效果或连续性能验收。

上线后完整120.4秒、25样本观察仍未通过：健康年龄243–24320ms，13个成功时点，gaps1029增至1034；来源、单元、协议、真实SQLite句柄全部匹配，进程稳定无重启。后端/前端仍为原R38且健康。仍需解决研究并发冲突及调度/预算超时，暂不启动正式1800秒窗口；完整UI/原生200%、真实报告和通知核对也未完成。目标保持进行中，28自然日前向结果仍pending/unvalidated。详见2026-10-23完成缺口与容量成本审计。

## 2026-10-23 最新覆盖状态：R13锁修复已上线，持续运行仍未验收

研究程序R13已真实激活，owner2442448/child2442449实际退出0；同一固定21文件的服务器161项通过，本地157项通过、4项Linux检查明确跳过。直接关闭主库文件的P1已改为SQLite管理连接生命周期，绑定真实连接的main/WAL/SHM身份；身份丢失与恢复失败均停止复用连接。原数据库、28日协议、单周期1000ms/写入100ms和资源配额不变；失败恢复保持旧R10停止，不自动启动已知有问题的旧版。

真实外部心跳已推进，实际文件句柄均对应当前路径；后端/前端R38身份与健康不变。完整120108ms/25次被动检查中，文件/源码/单位/协议检查全部通过、PID稳定，14个不同成功心跳，但年龄1394–12025ms、gaps947→954，≤10秒持续新鲜性明确未通过。准备冲突及读/写预算失败仍在，正式1800秒窗口未启动；完整UI/原生200%、最终生产报告和通知核对仍未完成。目标T0–T9继续进行中；自然28日继续pending/unvalidated。详见2026-10-23完成缺口及SQLite锁修复记录。

## 历史覆盖状态：研究程序因P1已停止，工程未验收

R10实际连接持有已删除的WAL/SHM，程序内部成功时间与独立读取的心跳不一致；150项通过不足以证明跨进程写入可见，先前容量证明审查结论撤回。已私下保留孤立文件取证后仅停止研究服务，实际MainPID0；未恢复数据库、未回放孤立WAL、未调用检查点。后端/前端R38实际身份与健康保持一致。见完成缺口记录及R10的sqlite-fd-identity.json、orphan-containment.json。

正在用独立临时库验证容量助手直接关闭主库文件是否释放SQLite进程锁，并重做实际连接的文件身份校验。修复、Linux反例、独立审查与持续运行证据完成前不恢复研究服务、不启动正式验收。下文R9/R10“正在运行”均为历史记录。原自然28日协议不重置，继续pending/unvalidated；T0–T9目标未完成。

## 2026-10-23 历史交付状态：R38已部署，运行验收未完成

后端及前端R38已完成真实构建和切换：后端47组1131项、前端7文件130项通过；镜像、实际程序与冻结来源已核对。该部署结果不等于30分钟性能窗口或全站UI验收通过。下文各“未部署”段落保留为当时历史，当前状态以本节及`docs/audits/2026-10-23-trader-context-completion-gaps.md`为准。

研究程序R9已真实激活，146项本地与服务器测试通过；但两分钟25次检查只有17个不同成功心跳，最后年龄14.389秒，持续新鲜性未通过。因此没有启动正式R38窗口，也没有生成最终生产报告。

R10仅增加固定失败分类和阶段耗时，保留所有SQL/事务/预算/重试规则；两个确定性同输入场景与R9的SQL及八张研究表结果完全一致。150项本地与服务器测试通过、独立审查通过；owned2422836/child2422837实际退出0，三文件匹配、原协议不变。正在进行一次有限的被动分类观测，尚未得出导致长间隔的原因，不称持续健康。

原生浏览器200%、完整生产页面、正式1800秒窗口、真实通知回执/报告核对及逐项最终核对仍待完成。固定28个自然日前向观察继续pending/unvalidated；不扩大推送资格，不宣称策略优势。

## 2026-10-23 合成组件浏览器验收（原生200%仍未覆盖）

- 在独立loopback Vite夹具挂载实际TraderContextPanel、API映射及生产样式；页面明确合成工程预览、非实时行情。不连接真实行情、账户或Discord。不是完整App壳/线上页面验收。
- 实际CUA浏览器确认：Binance路径覆盖/24槽/最大间隔/端点时钟显示正确；OKX未知；Enter键展开；陈旧快照撤回当前强方向与价格判断；浏览器error日志0。
- 窄屏inner380/client370/scroll370；桌面inner1280/client1270/scroll1270；实际CSS zoom=2时client1260/scroll1260，均无横向溢出。截图见ui-price-path-qa/price-path-{380,desktop,stale,css-200}.png。
- **原生浏览器200% NOT_COVERED**：IAB ctrl+plus未改变DPR/visualScale/innerWidth。CSS200%不能替代原生200%。保留此项缺口，不因其他UI检查通过而关闭。
- Jev使用配置的typesafe/jev-1.14.0，3轮7决策2执行，2次低置信度交回；Codex以新鲜语义定位/截图/只读DOM独立核实，没有降低阈值。先前夹具knownAtMs漏平移及CSS替换未实际生效已修正后才采信结果。
- QA窗口override已reset，临时tab已关闭，fixture server已停止。源码本轮无产品变更。检查点t4-price-browser-checkpoint.json；其他原发布/性能/服务器/自然前向缺口仍在，未部署。

## 2026-10-23 本地：真实时钟合成总线→指定生产case→HTTP

- 新增默认必跑库测试app_trader_price_e2e_tests：围绕预选UTC闭合分钟，以真实时钟每2.5秒向既有bus发布25笔合成成交；既有observer接收/真实intake与确认/实际BehaviorEvaluationRuntime.tick/生产信息卡/真实loopback HTTP完整贯通。固定三个真实未来tick，不循环挑选有利结果。
- HTTP只接受synthetic-last及由精确源计算的expected process/case身份，要求fresh、asOf落在第三tick真实范围、evidenceCutoff一致，且该case的Binance perp路径可用。端点必须来自实际发布的native时刻；没有真实送达anchor。
- 这是**合成工程证据**：composite/closed-flow/source均为隔离夹具，显式tick模拟已暖机状态；不证明自动生产调度、真实市场采集/回执、预测或策略优势。未启动AppState.start或外部连接器，不发送Discord。
- 初次运行虽通过77.87s，但审查发现分钟准入/任意case/最新快照断言不足，已作废为验收依据并保留initial-weak日志。修复两项P2后严格专测1通过/123.87s；独立复审无剩余P1/P2。
- 去掉ignore后纳入默认完整库门禁：最终553 passed / 0 failed / 0 ignored，173.91s。完整日志t4-price-bus-http-full-green.log；源码哈希与范围见t4-price-bus-http-checkpoint.json。准备过程的文件路径、JSON宏深度、缺少Duration编译问题均修正后才进入运行，不算链路失败/通过证据。
- 未部署，原T4/T9最终验收仍未关闭；浏览器/原生200%、自动调度的正式运行证据、报告发布清单、原producer性能门槛与服务器同步仍待完成。自然前向继续pending/unvalidated。

## 2026-10-23 本地：生产输入、公共信息卡与前端价格路径接线

- runtime在原intake结束后冻结当前cutoff授权，经同只读事务的inputs adapter读Binance perp价格路径；相同tick/window复用读取结果。不新增来源、写入或改变评级/通知门槛。
- confluence优先实际路径并重新验证端点/时钟/质量/响应数值；无效路径不退回旧tuple。公开pricePath仅允许端点与覆盖汇总，不含run/trade身份。其他venue没有路径仍未知，实际源时间不改标成窗口末端。
- 前端严格投影端点和质量，未来fence、coverage不一致、长间隔、响应算不上的数据保持未知；页面展示实际价格、T/E/RX/observed、提交见证、activation fence、覆盖与最大间隔，说明RX首笔采样与native覆盖区别。
- 实际RED→GREEN：真实SQL已激活样本经adapter进入confluence；近边界端点、OKX未知、公开JSON不含run/trade身份、只读不写库均通过。前端新增2项先失败后通过；此前一次测试准备相对路径错误未写入测试，不算RED。
- 最终库552/552；4个信息卡/聚合/接口目标共16/16；前端2文件24/24；生产构建1055模块，5.62s。独立静态审查无P1/P2，检查点t4-price-input-checkpoint.json。
- **尚未部署，不关闭T4/T9最终验收。** 实际bus→有内容生产case→HTTP/browser端到端、原生200%视觉验证、发布清单/原完整测试、原producer性能门槛及服务器同步仍未完成。自然前向仍pending/unvalidated。

## 2026-10-23 本地：已确认成交价格窗口读取

- 新窗口证据结构保留真实成交端点T/E/RX/observed、sample commit witness、activation fence、边界距离、native槽覆盖/实际槽数/期望槽数/最大间隔；采用last executed trade，非VWAP/composite mid。
- 仅同run/epoch/segment、真实端点距边界不超过5s、覆盖至少95%、最大间隔不超过10s且无相关断档可用；缺失与未确认均不可用，不改标签冒充目标边界。
- 私有构造PriceReadAuthority只授权当前运行周期成功回调后已到fence的批次；SQL确认表存在不等于激活。只读SQL有2048批次/2000样本/8192断档与既有截止时间限制，核对canonical JSON/hash/metadata，不写库、不增加网络来源。
- 实际RED→GREEN覆盖正常窗口、真实SQL确认顺序、迟到末端同ID改价的pending/持久化两种路径。独立审查发现处理时钟传播界限不足，已同时修复实际端点后10s守门和目标末端后15s SQL预取；复审无剩余P1/P2。
- 最终源码完整串行库回归552 passed / 0 failed，64.67s。完整日志t4-price-read-full-green.log；检查点t4-price-read-checkpoint.json。
- **尚未接入生产inputs/confluence/API/UI，尚未部署。** 原T4与T9不勾选完成；下一步接线并明确其他交易所未知，之后完整发布/原性能验收。自然前向仍pending/unvalidated。

### 断档阶段审查收尾

独立只读审查发现initializer截止错误名不在原deferred_write分类内；确定性过期截止测试实际RED后，统一复用原context_write_budget_exceeded，35项容量/并发/截止测试通过。审查者复核当前源码无剩余P1/P2。完整库545通过在该两处错误名修正之前，修正后35项定向通过，不将两次计数相加冒充完整回归。未部署；剩余窗口读取/DTO/生产和UI接线与正式发布验收不变。

## 2026-10-23 本地：独立持久化价格断档

- 已实际RED：Reset后没有新成交，原PersistenceWork不变；修复后断档独立进入现有intake事务，不依赖后续价格样本。
- 有界队列4096、每次64；满队列只合并冻结前缀之外的尾部，并将整个区间标为gap_queue_overflow；成功外层提交回调才移除前缀。记录包含run、sequence、处理时钟区间、epoch、原因与事件数。
- gap表与样本同savepoint、同命名空间容量检查；相同身份的不同内容明确冲突，失败不覆盖原事实。两日清理使用独立64候选keyset游标，保护未消费回调，并与删除一起回滚。
- 完整串行库回归545 passed / 0 failed，测试耗时63.92s；包含真实SQL回滚/重试/重复写入/冲突、队列溢出及受保护前缀清理。检查点t4-price-gap-checkpoint.json。独立审查待返回，尚未部署。
- 原T4仍未完成：已激活窗口读取、端点/覆盖DTO、生产inputs与confluence/API/UI接线待继续；服务器性能门槛未通过，策略自然前向仍pending/unvalidated。

## 2026-10-23 本地：初始化容量检查原子回滚

- 已复现：64 KiB SQLite 页、接近 250 MiB 的真实命名空间占用，旧初始化仍成功建表；新增回归测试先失败。
- 修复：IntakeCapacity 初始化在 BEGIN IMMEDIATE 后重新校验原连接/epoch/schema，DDL 与精确容量检查在同一事务内；超过 250 MiB 或截止时间则回滚，提交后保留原有外部写入检测。
- 验证：`cargo test --locked --all-features -j1 --lib storage::trader_context_repo::r19_archive_tests -- --test-threads=1`：34 passed，0 failed。包含真实超限回滚、正常冷初始化、外部提交及原容量边界。首次修复编译因缺少 Instant 类型引用失败，已改为完整类型路径并重新通过。
- 仍未部署，未完成全范围发布验证；T4 断档持久化、生产价格响应接线、性能验收及 T0–T9 最终逐项验收仍未完成。不得据此宣称策略有效或完成同步。

## T4 两日保留/保护下界/事务游标（本地，未部署）

清理接入原分钟cleanup与intake配额/时限。只处理max_observed严格早于两日的批次，保护当前observer pending+awaiting最小observed下界，包括SQL确认成功而callback未消费的批次。先按完整排序索引/keyset读最多64候选，再过滤保护并删除；cursor推进和删除同外层事务，回滚不推进，空轮重置后下一轮回绕，不让长protected前缀饿死后方可删项。64父批次最多4096身份及64确认子项，不能据父项上限认定100ms已验证。

实际RED覆盖缺少清理及长protected前缀越过64候选；27项过滤测试通过，含85批次两日边界/级联/回滚、真实SQL确认但未callback保留、128受保护前缀后可删尾部、零删除游标推进与回绕。增量cursor/retention审查无剩余逻辑P1/P2；证据`.runtime/btc-trader-context-20261020/t4-price-retention-checkpoint.json`。

另发现配额接线P2须先修：IntakeCapacity.initialize在autocommit创建新DDL，随后242MiB拒绝分支可提交overflow而不走250MiB硬postcheck，近限/大page升级可能先超硬限。下一步必须真实反例与原子升级/物理postcheck回滚，不称当前服务器已超限。持久化断点、窗口DTO/前端及完整服务器验收仍未完成，未部署。

## T4 真实后台intake提交回调接线（本地，未部署）

App启用同一observer后绑定现有context runtime；active work在preflight前冻结，SQL仍在原IntakeCapacity.write内，未放宽100ms writer、1秒总预算或242/250MiB配额。仅外层写返回intake=true且无pending后取得真实now_ms调用core提交回调。SQL入口及回调再次检查active/run；已进入写入后stop的尾部可能完成，但停止run不能激活。Work/Batch/Witness发布构造字段已私有，SQL只读getter，测试造坏输入工厂仅cfg(test)。

真实总线→后台→批次→下一轮确认的RED先得到0行而非1行；修复中4处getter迁移编译失败日志保留并修正。最终24项过滤测试通过，含强制SQL ABORT、失败计数+1和failed/intake/storage_unavailable诊断、冻结前缀保持/不激活、同身份重试成功、下轮确认以及原cutoff不可读取新激活。测试临时连接/任务排空后清理，仅忽略NotFound。独立增量审查无剩余P1/P2。证据`.runtime/btc-trader-context-20261020/t4-price-intake-checkpoint.json`。

持久化断点与两日有界清理、实际窗口DTO/inputs/confluence/UI仍待补，不能将本项称为线上价格响应已完成。新数据尚未部署；原性能门槛与完整发布验收仍需通过。

## T4 不可变批次SQL与真实事务顺序（本地，未接runtime）

新增命名空间内batch/identity/confirmation三表及索引；批次canonical JSON/SHA和窗口列不可改写，同run/epoch规范化成交ID唯一，跨批重复拒绝，首次sample-commit witness不刷新。写入要求外层事务与FK开启，savepoint普通失败保留调用者其他行，SQLite中断自行回滚全事务时不能承诺保留调用者前缀。只由原初始化创建表，目前没有后台write_work调用。

实际RED缺少表；23项过滤测试通过（17观察器/状态、schema、4个SQL、1个既有spot测试），独立增量审查无P1/P2。新增真实SQLite回滚/提交→core callback→下一确认事务回滚/提交→严格next5s激活，使用合成时钟，不冒充生产回调证据。证据`.runtime/btc-trader-context-20261020/t4-price-sql-checkpoint.json`。

SQL existing只证明当前snapshot可见，不独立证明prior commit。接线前仍须私有witness/work构造权限、实际外层commit成功回调与inactive写入门禁、持久化断点、既有intake配额/两日清理，以及真实窗口/DTO/UI和正式性能验收。尚未部署，T4未关闭。

## T4 批次与提交状态核心（本地，尚无SQL接线）

新增冻结inflight及两阶段确认状态。失败/无回调保持同批次；样本成功只把pending前缀移到awaiting，并继续占用4096合计行预算；确认成功后才设置严格下一5秒cutoff的activation fence。确认每次最多涉及64行样本；坏run/时钟/前缀/重复非空回调不变更队列。inactive读取不返回已激活批次，未来SQL入口也必须禁止inactive新写。

实际RED复现缺少提交转换及stop后批次仍可读，修复后17项聚焦测试通过，增量状态核心审查无剩余P1/P2。此测试手动调用内存成功回调，不能冒充真实数据库提交证据。日志与哈希`.runtime/btc-trader-context-20261020/t4-price-commit-state-checkpoint.json`。SQL批次/确认/断点、既有intake/capacity、实际窗口与UI未接通，未部署，T4及整体验收继续未完成。

## T4 既有execution总线与生命周期接线（本地，未部署）

观察器已接已有execution总线并由App启停，不新增连接。每次运行有独立UUID，stop使旧engine失活，旧任务不能越过run边界。Reset（含同epoch）/真实小容量bus Lagged均切连续段并设置处理时刻RX下界；保留原pending前缀，未持锁跨await。此时断点只是内存段和计数，尚无持久化窗口证明，不应作为完整线上价格响应。

实际RED确认同epoch Reset被忽略；修复后12项聚焦通过，再补真实lag反例并运行完整串行后台库：527通过、0失败。增量独立审查无P1/P2；哈希/日志索引`.runtime/btc-trader-context-20261020/t4-price-stream-checkpoint.json`。持久化批次/提交见证/activation fence、真实窗口DTO与confluence/UI仍未完成；原R35性能失败和全目标未验收结论不变。

## T4 有界真实成交价观察器核心（本地，尚未接入生产）

新增私有venue_prices核心，严格使用既有VisibleExecutionTrade的BTC/Binance合约来源校验并收紧T/E≤RX。每2.5秒真实接收槽保留首条，有界4096待处理、64行批次与8192近期身份见证；不填静默槽。实际RED覆盖未来native、跨槽重复/同身份冲突、溢出后同槽替换、缓存过期旧身份改写；修复后9项聚焦测试通过，核心独立审查无剩余P1/P2。未知旧ID保守拒绝并计断点，不代表来源保证有序。

此模块尚未接bus/app、持久化或inputs，不提供线上价格响应；断点当前只有核心计数，尚无持久化窗口事实。完整计划docs/superpowers/plans/2026-10-23-trader-context-venue-price-path.md保留后续提交见证/activation fence/DTO与原性能门槛，证据t4-price-observer-core-checkpoint.json。未部署、T4和全目标仍未完成。

## T8 基准元数据接线增量（本地，尚未同步）

闭合60秒真实成交基准保存baseline类别，并从已冻结WindowFlow的source/venue、时钟及至少95%活动槽覆盖提取来源。重复venue、来源身份不一致、已知时间不匹配及低覆盖保持未知。legacy旧规则只保存baseline类别，无可靠来源证据继续unknown。未改基准规则、准入时钟、预算、聚簇或首次保存语义。

实际RED复现类别未知；完整Python89项通过，增量静态审查无P1/P2，随后仅补拒绝边界测试。证据 `.runtime/btc-trader-context-20261020/t8-baseline-strata-checkpoint.json`。T8完整发布工具/产物严格核验与服务器同步仍待完成，T4真实价格路径、producer性能及全目标验收未关闭。

## T8 真实回执分层增量（本地，尚未同步）

新增真实回执60/300/900秒的行为/来源分层及actual-receipt-strata.csv，仅使用发送时冻结的contextAtDelivery。关联核对case/execution/source/grade及事件时间，要求event≤known≤asOf≤send≤ACK、发送时未过期、快照不足15秒；缺失/不匹配保持unknown，身份不可核实时停止输出分层并沿用父级不可用分母。各期限沿用首条真实消息案例批次，不用后续确认替代。

实际RED复现缺少分层功能与CSV；Python完整87项及直接hardening20项通过，独立增量审查无P1/P2。聚合CSV白名单保留空未知、不导出消息/频道身份。证据 `.runtime/btc-trader-context-20261020/t8-receipt-strata-checkpoint.json`。完整报告现在10文件（含manifest）/9摘要，未来发布collector必须同步严格核对新清单；未变更旧R35验收器。基线元数据、T4价格路径、producer性能及完整上线验收仍未完成。


## T8 影子策略分层接线增量（本地，尚未同步）

context_shadow_v1 从本次冻结上下文提取公开行为类型及证据截止前已知的活动来源，通过真实 accept/admit 链保存。来源活动覆盖需至少95%，双时钟、窗口和有限数值通过检查；不代表全市场数据完整率。原策略准入与通知政策不变。

实际 RED 复现分层未知；完整 Python 报告回归 84 项通过，增量静态审查无 P1/P2。新增边界断言覆盖95%/略低、NaN、布尔时钟及未知来源标签。证据索引 `.runtime/btc-trader-context-20261020/t8-context-strata-checkpoint.json`。真实回执已存在不可变 contextAtDelivery，可供后续严格身份/时钟验证后使用，但报告分层尚未接入；旧基线元数据等缺口仍保留。未部署、未称整体验收通过。

## T8 来源分层接线增量（本地，尚未同步）

候选首次捕获现在保存已验证行为过程的类型，或通过原准入检查的持续买卖压力未归属标签；来源集合只统计存在有限、非负、合计一致的正成交量且成交笔数大于零的公开合约交易所贡献，不等同来源质量或完整率。保持首次证据不可变，不回填旧记录，不调整评级与推送。

实际 RED 已复现缺失字段及报告标签被过滤；修复后后台契约 6 项通过，Python 81 项通过，含真实 tick→首次 admission 元数据冻结链路。增量审查无 P1/P2。证据索引 `.runtime/btc-trader-context-20261020/t8-source-metadata-checkpoint.json`。context_shadow 分支、真实回执分层、T4 价格路径与整体验收仍未完成，线上仍为 R35，原性能失败结论不变。
当前权威状态（R35完整窗口已结束，优先于下方历史记录）：1800秒正式窗口已完整执行，三接口各1800请求，零跳周期/HTTP错误；上下文及原行为全部fresh。上下文p95/p99为103.78/227.63ms，原行为81.75/188.86ms；新增采样718=718、零新增溢出/写错/超时/缺槽；独立来源360检查完整、p99为2040ms。唯一未过门禁为上下文producer p95=959ms，高于500ms；整体accepted=false，禁止同候选机会重跑。自有探针2079561退出已核对，完整原始记录/判定/拒绝摘要分别为performance-final-r35.json、acceptance-final-r35.json、r35-full-runtime-rejection.json。

正式窗口之后一次已审只读测量显示，真实数据库逻辑大小3,770,359,808字节，研究命名空间101,838,848字节；连接局部1GiB mmap的扫描101.756/86.533ms，对照0映射120.567/96.604与91.468/94.759ms，收益不足以支持上线，不改变生产设置。不能将本机合成扫描收益当作服务器收益。报告工具四个精确已审文件已合回scripts（测试文件按项目命名），全部test_behavior_*.py共79项通过，仍未部署；服务器研究仍R2。T3/T4/T8剩余真实接线与最终T9仍待完成，策略unvalidated。

最新进度（2026-10-23 UTC+8，本段优先于下方历史记录）：R34已上线，但正式窗口525.15秒后被拒绝并已核对身份停止自有探针。上下文530次请求中45次陈旧、既有行为530次中30次陈旧；均无HTTP错误，最大快照年龄约59秒。209条采样全部入库，但出现1次新增写错误/超时，不能用最终入库抹去该失败。后台生成p95为1176ms，新增8次预算超限。原始失败和停止证据已固定；本地与服务器47组1076项回归通过只证明工程回归，不能算运行验收通过。T9继续修复，策略仍unvalidated。

R35最新进展：归档容量精扫移出共享写锁，外部变化立即延后；两文件修复经独立复核，八项针对性及原47组共1084项本地回归通过。服务器隔离构建exit0、同组1084项通过；九文件源码、两文件发布范围、镜像与程序已核对，实际激活健康。镜像992c601ca1807dfd555a830369fc5502101ce3fd1ebd09593da0c7fe2f1ba651，程序d9ea343285c1217d3a9b4a78c476db0dd0d965b2ac881f24a78780eda0209819。已完成三次连续更新检查，正式1800秒探针2079561针对后端PID2077552运行中，T9尚未验收。服务器测试为合并日志目标集合及计数多重集核对，不声称逐目标数量归属已证明。

完整目标复核仍有T3结构覆盖输出、T4真实同窗交易所价格响应接线、T8多期限/真实分层与导出缺口，详见2026-10-23-trader-context-completion-gaps.md。下方历史“T0–T8工程已实现”是当时判断，已被此次逐条核对纠正，不能作为当前完成结论。

历史激活进度（R34，2026-10-23 UTC+8）：R34已完成本地与服务器各47组1076项回归、七源及镜像/程序指纹核对，并已健康切换。实际后端PID 2036544，镜像681f975576734fe455e7cde661629d7b35069c9b4e642a82862850b3e496534d；已启动独立1800秒正式探针PID 2037907，验收仍pending，不能据初始新鲜或健康状态称通过。原R33失败窗口保留；最终生产页面、自然准入/真实回执缺失说明及完整交付核对待完成，策略仍unvalidated。

历史构建进度（R34，2026-10-23 UTC+8）：R34 的刷新隔离及实际 blocking 尾部所有权修复已完成本地独立审查，原47组回归共1076项通过。服务器已核对R33父镜像、四个既有文件和三个新增文件缺席状态，并启动R34隔离构建（自有runner PID 2017546）；尚未切换运行版本，服务器测试、程序/镜像核对、激活和完整1800秒运行验收仍待完成。当前运行R33的695.06秒失败窗口完整保留，不能算通过。T9仍未完成，策略仍unvalidated。

历史进度（R33，2026-10-23 UTC+8）：后端R33已同步，实际镜像及程序与已审两文件源码核对一致，本地与服务器各47组1070项测试通过。独立正式窗口运行695.06秒后被拒绝：上下文及既有行为各700次请求中20次陈旧，最大年龄约33秒；两者均无HTTP错误，278条采样全部入库，无新增写错、超时、溢出或缺槽。独立价格检查140次中1次SQL中断；后台生成p95为919ms，仍高于500ms目标。已核对身份停止本轮自有探针并保留原始失败记录，不拼接或重跑同版本以取得通过。T9仍未完成，最终生产页面核验及完整交付核对待完成，策略仍unvalidated。当前仅做失败后的有界取证，不能据健康状态或局部响应速度宣称运行验收通过。

历史进度（R20）：后端R20已同步并健康运行，本地与服务器各42组970项回归通过。R20只增加分阶段写入诊断，尚未解决T9性能验收。完整900秒轻负载观察中，两类缓存各180次均新鲜、新增358条采样全部入库且无新增写错/缺槽；历史汇总仍28次不可用，并捕获约1.1秒写入等待。下一步固定版本做原并发负载的非正式定位；不能将单客户端轻负载观察当正式通过。T0–T8工程已实现，T9未完成，策略仍unvalidated。

历史进度（R19）：本地与服务器各42组960项回归通过并健康激活；535.08秒运行窗口被拒绝：上下文540次中25次陈旧、旧行为540次中15次陈旧，214条采样全部入库但有1次新增写错误/超时；生产p95为638ms。已核对身份停止并保留失败证据。

当前状态更新（2026-10-22 UTC+8）：R18已同步，但1785.11秒运行窗口未通过：1790次上下文中10次陈旧；既有行为1790次全部新鲜；714条采样全部入库，但发生1次写错误/超时；生成p95为609ms。验收进程核对身份后停止，失败证据保留，T9继续修复中。不能以最终入库抹去当时写超时，不能据不完整窗口汇总布尔值误称旧行为已出现陈旧。

# BTC 交易员上下文交付记录

当前状态（2026-10-22 UTC+8）：后端r18已完成正式构建及健康激活，本地和服务器各42组944项回归通过，预热10.18秒三次均新鲜；自2026-10-21 16:22:06 UTC启动独立完整30分钟窗口，仍在验收中。T9尚未完成，策略仍unvalidated。

状态（2026-10-21，r17 运行验收拒绝、继续定位上下文生产）：T0–T8工程已实现；当前后端r17、网页r4、研究r2已同步且健康。r17本地21组692项、服务器42组936项、正式构建与独立复核通过。连续就绪15.59秒通过（首条陈旧保留、随后3次全新鲜）；正式窗口945.34秒因上下文950次中5次陈旧被拒绝，既有行为950次全部新鲜，378条采样全部持久化，无新增写错误/超时/溢出/缺槽，独立价格最大3986ms。上下文p95/p99为242.82/587.60ms，生产p95为823ms。不能因多数指标改善而改称通过；已核对自有进程停止、归档窗口，accepted=false。新20秒19Hz采样213样本丢失0，包含时间不作因果比较；继续验证上下文内部读取和统计成本。最终运行、完整性和生产页面核验仍待完成，策略unvalidated。

R18 后续进展：本地及服务器各42组944项回归与独立源码、发布、运行脚本复核通过，正式构建完成并健康激活，完整运行窗口进行中。修复真实采集局部期限错误被误计为整轮失败的分类缺口，增加固定分类的阶段耗时及最近8次失败记录，并以相同物理命名空间汇总空间核算。实际8项针对性测试证明已有案例更新、新案例延期准入与正常恢复、隐私反例和核算等价。不能据此追溯认定R17全部失败原因，也不能视为新运行窗口通过；详见[诊断说明](../audits/2026-10-21-trader-context-r18-runtime-diagnostics.md)。

## 本次实现

- BTC页面新增行为/方向压力、价格支持、位置与空间、失效参考、支持与反证、数据时间；详数和过程时间线可展开。
- 主动买卖量、名义净量、同窗价格响应与事前同口径分位；不以金额直接认定主力身份。
- 冻结事前结构和真实执行VWAP；当前对侧距离与首次冻结距离分开；成本或分价成交缺失时保留未知。
- 同窗现货/合约、可比较持仓与分类费率背景；不同单位不能直接相加，不恢复账户或开平仓身份。
- 真实Discord成功回执独立冻结参考价和1/5/15分钟结果；失效只编辑已验证原消息，保留原评级、时间和去重。
- 28日独立前向研究：14日开发/14日留出、15分钟隔离，每规则每天最多6案、同向15分钟，真实回执与0.5/2/5秒模拟严格分开。保存拒绝与漏报复盘，禁止自动晋升正式评级/推送。

## 验证证据

- 最新服务器后端门禁：337单元+23集成目标，共572项通过。
- 最新权威网页候选：120项本地测试及构建通过；最终网页服务器126项及构建通过。
- 研究Python52项通过；服务器研究r2独立13项通过。
- 首份生产只读导出4文件校验一致；实际新消息0，状态pending_28_natural_days/unvalidated。
- 已验证桌面、380CSS像素窄屏、键盘、停流与后台恢复、CSS内容200%缩放；未覆盖浏览器原生200%缩放。
- 首轮生产390秒检查未验收，记录保留：当前上下文15/395次stale，旧行为185/395次stale；底层价格最大年龄约3.3秒，采样156入库156，但1次写超时。
- 诊断发现每5秒全量读2万条约30MB历史审计，单次SQL2109ms+Python解析673ms。已将历史统计分离：独立30秒节流、3秒含队列预算、60秒到期，当前行为仍独立1秒预算。真实阻塞反例红→6项绿，网页4个反例已关闭，独立审查未留阻断项。修复后须重新完整30分钟，不能拼接原失败窗口。

## 发布范围

| 部分 | 首轮上线 | 后续修复 |
|---|---|---|
| 后端 | btc-trader-context-20261021-r1，43个增量文件 | r2历史隔离及r4刷新隔离已上线；r5五文件性能修复构建中 |
| 网页 | btc-trader-context-ui-20261021-r2，7个增量文件 | r4，3个时间/显示/测试文件，已上线 |
| 研究 | btc-trader-context-research-20261021-r2 | 已启用独立低权限服务 |

服务器权威来源构建，未带入原有71处本地前端差异。保留原横向导航和蓝色像素风格。无交易执行、新执行按钮、历史补发或测试广播。BTC C不新发，ETH和山寨既有政策保留。

## 仍需自然证据

28日观察尚未完成；真实通知及失效编辑需自然新消息验证，不伪造样本。观察性等数量比较与组件移除不构成生产策略的因果优胜或盈利证明。可执行价、成本、真实分价成交量及可靠同窗来源缺失时保留未知。一小时窗口7天最多168个独立样本，达不到200项分位门槛。

## 恢复

先停止独立研究服务，再按依赖逆序恢复网页r4、后端r2、网页r2、后端r1。恢复镜像和对应源码，保留观测数据库、历史回执及幂等记录；每一步都核验当前来源和容器身份，遇漂移停止，不覆盖他人后续改动。

当前生产来源核验：最近一小时持久化原始成交桶只观察到 Binance 合约；现货仅有告警记录表，没有完整可比的同窗主动买卖流。因此现货交叉确认当前保持不可用，不用现货告警冒充完整成交流，也不在本任务中增加新的行情连接。

## 06:30 性能验收进展

r4服务器575项通过并成功激活，正式运行455秒后检查被拒绝：当前上下文5次stale、一次轮询跳周期；底层价格最大年龄约3.2秒，采样182条全部入库，无新增丢失/写错误/写超时。该窗口完整保留，已停止，不与后续窗口拼接。

取证显示主进程有CPU调度压力。只读SQL大多几毫秒到十几毫秒，10秒CPU采样识别出反复SQLite模式读取及现货逐笔去重全表清理。原始栈采样仅留服务器、权限0600，未导出。

r5改为按时间索引精确清理现货ID，保留原查重/清理顺序及到期语义；只有成功读取证实全部pending为空时，回执账本采用单调5秒空闲探测，新queue及任何pending继续250毫秒调度。两项实际失败测试已复现并修复。本地342单元+21现货+4回执+5运行=372项通过，独立复核无阻断；最终生产30分钟仍待执行。


### 持续运行验收 2026-10-21T07:22:14.237258+08:00

后端r5已上线但运行未验收，395秒窗口保留为拒绝：5次上下文过期、1次独立价格查询超时；158条采样全部入库且无新增丢失/写错误。r6单文件空消息任务修复已通过本地380项及独立审查，隔离构建中。最终完整30分钟、导出和浏览器核验仍未完成，目标继续active，策略unvalidated。


### 持续验收 2026-10-21T07:46:00.830762+08:00

r6因回执测试把单次worker结束误当成持久化完成而未过门禁，未激活。r7运行模块与r6相同，只修正测试按真实250ms调度重试、保留原始ACK和方向计数断言；确定性持锁实际红绿、本地381项通过，独立复核无阻断。r7已冻结2文件并进入服务器隔离构建。线上仍后端r5/网页r4/研究r2；最终完整30分钟和QA仍待完成。

独立完成度复核新增T4缺口：venue_price_responses只有类型/消费者/手工测试注入，inputs/runtime没有生产赋值。当前输出明确不可用，没有伪造响应；但这不满足计划中的同窗各来源价格响应接入，修复前不能宣称T0–T8全项工程完成。R35冻结构建仍只含容量写锁修复，未将该缺口改成自然样本pending。
