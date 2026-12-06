# R61：合并已证实修复，观测精扫失效路径并同步

目标：把R59零写入缓存复用、R60可取消精确扫描同步至服务器，并通过现有缓存接口取得下一层瓶颈证据。不得将本地测试或发布当作原性能验收通过。

## 不变量

1. 诊断不能产生容量权限；固定枚举仅解释已有检查路径，hit不是写入回执。
2. 原检查的求值顺序、SQL/native观察次数、事务提交、失败回退均不变；否则诊断本身会改变待观察对象。
3. 保留同连接/路径/WAL证明、首次观察时钟、独立提交、242/250MiB、1000ms预算与500ms/11门验收。
4. 只部署冻结允许路径，保留服务器其他服务、前端、配置、资源与数据；不发送测试Discord、不新增定时任务、不自动提交。

## 假设与决定

| 假设 | 检验/决定 |
| --- | --- |
| 慢预检全由writer_busy引起 | R58只有29/348 busy但100/348慢预检，不成立，必须继续归因 |
| 缓存hit表示已提交 | 不成立；与status/error/deferred一起解释 |
| 诊断需要额外SQL探测 | 不需要，仅记录已有短路检查结果 |
| native WAL失配只能是换代 | 还可能main moved或物理尺寸缩小，统称wal_identity，不伪造更精确归因 |
| 加缓存即可解决精扫 | R60无关提交使大缓存重新出现13747 pager miss，不能作为充分修复 |
| 编译成功即服务器性能通过 | 不成立；本地资格、加载、发布、真实运行和原验收独立 |

## 实现

新增固定10类容量检查路径：no_seed、seed_check、schema_changed、layout_check、native_transaction、native_observation、wal_identity、native_layout、conservative_upper、hit。原schema→layout→native事务→已有WAL观察→身份→native布局→保守上界的短路求值不新增查询/文件读取；epoch/COMMIT/最终身份与deadline仍执行原规则。只向既有ContextWorkDiagnostic增加可缺省字段capacityPreflightReason，原JSON缺字段仍可读取，不输出SQL、路径、事件ID或私有错误。

真实两actor任务RED：JSON缺少no_seed而失败；GREEN验证首次无seed、下一任务hit，并保留扫描次数1、首次锚点和真实archive提交。实际WAL TRUNCATE后的wal_identity和外部DDL后的schema_changed都重新精扫，未引入新准入。独立审查未发现新增P1/P2，明确hit不代表持久化成功。

## 发布范围和步骤

R58→R61仅5个源路径：storage/sqlite.rs、storage/trader_context_repo.rs、storage/sqlite/research_session_tests.rs、contract_whale_monitor/trader_context/runtime.rs、contract_whale_monitor/trader_context/types.rs。本地脏树其余改动不打包。真实服务器R58文件原始哈希已只读核对与R58编译基线一致。资源仍4GiB内存/5GiB含swap；构建用既有8GiB离线原生SDK，不使用故障Docker Desktop。

完成冻结源完整回归及release、同源12轮代表性资格、实际运行库加载检查和发布控制测试后，再按实际R58进程身份执行prepare/build/activate。发布之后单一已拥有观察进程每5秒读取现有缓存接口60次，360秒外部上限、2MiB响应、固定字段清理，额外SQL=0。原30分钟/5客户端/5秒/11门/500ms窗口不改、不重跑旧版；只有实际新变更且诊断支持后再启动新正式窗口。

## 当前边界

完整回归、构建、资格及发布已完成，R61已上线，真实观察进行中。R58原窗口5/11拒绝仍保留。自然28日和T0–T9整体UAT仍pending/unvalidated。观察只用于归因，不是策略预测有效性或性能准入证据。


## 实际发布证据

源5257b240f17731f3ab621b42404129f3d6635d49c6c191d8d23b9e950fb41b8b，47组1217项通过（641+576）、825输入复验；binary3b9ecc1c0a1564171731e648888c7879a50d3a5b0310587ca20fc8460702b460，native日志fe3bd882322a51906856a201a34343e5eb49b912a4e5ae7dff9a614a95e78c59。同源资格12/12、独立failures=[]、首次155700锚不变、并发1329=1329。实际loader应用入口未启动、所属容器已移除、基础镜像R58身份一致。30项发布保护/观察工具测试通过，独立最终artifact/pin审查通过。

服务器prepare/build/activate均exit0；服务器没有重新编译。R61镜像57740c93071cf65ef544c01afbbce2c4cad0988dc04325f0b119ebab1bd3bfdb，容器a803201034680cd206f259a55e92f1a0cbb043e80c0b10ae30b338a83f75a771，PID3486881/start49709506。实际exe hash和health sourceRevision匹配，healthy/readOnly=true，4GiB/5GiB边界与保护项复验通过。

已启动一次有界诊断observer：supervisor3488363/start49724393、独立pgrp/session同PID，scriptSHA c1626a36a055e592e9b53027f8253c89cd8615ab57d75472f95f46bc203b13e0。60次单客户端缓存GET/5秒、360秒上限、无SQL探测、非正式验收、无定时任务。未重跑任何旧窗口。最终运行验收仍pending，不能从发布成功推导原11门通过。
