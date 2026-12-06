# 合约监控策略修复：服务器同步验收

用户于本轮明确授权“同步”。本轮修复已同步到 `5.104.80.120`，验收时间 2026-10-04 17:20:24 UTC+8，三个运行镜像的发布标签均为 `strategy-practicality-20261004-r3`。源码、配置、环境、运行资源和无关服务守卫全部通过；47 个目标文件哈希匹配。

## 实际运行身份

| 服务 | 已运行镜像 | 健康状态 | 重启次数 |
| --- | --- | --- | --- |
| alt | `sha256:3d71f73d60269f72eee7e692087833dc708988420a0fdcf6fa57e16c73faac48` | healthy | 0 |
| backend | `sha256:06d7febd215e6f188dd59973c591bca813d0950ef53177d4086744d937c5ccee` | healthy | 0 |
| frontend | `sha256:24a135410ef7d9b677082425dda1fd5aed82a5786fd8d7e612e8dab96902a6ad` | healthy | 0 |

两个 Rust 服务的运行二进制 SHA256 与隔离构建结果一致。前端共 16 个发布文件通过实际 HTTP 返回字节哈希核验；后端 `/healthz` 返回本轮发布名称，前端 `build-info.json` 返回已核验源码指纹 `957e66813c76cf218a1adc03b3d2609568a6d1f7`。该值是已冻结前端文件路径/字节哈希清单的 SHA256 前 40 位，未声称为 Git 提交。`/readyz` 正常，监控保持只读，执行能力关闭；原环境、资源限制、挂载和无关服务身份保留。

## 本轮变更与实际检查

- 方向与强度使用一致的证据，估算参考风险带要求有限正数价格；无效价位不再显示可用区间。
- V4.2 经济门控加入成本后净均值、净中位数；OPEN/CANARY 共用原子、滚动 24 小时预算，重复事件不重复占用。健康接口标记全局范围；在线版本 `cwm_v4_2_auto_gate_v4_net_edge_budget`，当前样本分组状态汇总 `{}`。样本不足仍保持关闭。
- BTC/ETH 历史事件、B/A/S 查询实测 12/12 返回 HTTP 200；成功请求耗时范围 10–3844 毫秒。逐项响应中的新鲜度/缓存状态保存在证据 JSON，不把缓存或降级冒充新数据。
- 强平代理实际返回 `UNKNOWN`，`forecastSupported=False`。无支撑的波幅和时间窗口为空，未测得的上下方深度缺口为空；深度撤退代理单独标注。
- 山寨监控 `lossScope=process_cumulative`、`windowCompleteness=unknown`，当前分析状态 `degraded`、传输背压 `clear`、输入新鲜度 `fresh`；本进程累计丢弃 18。窗口完整性未知不等于已经恢复完整数据。
- BTC/ETH C 级仍仅展示，山寨 Discord 最低等级仍为 S；自然告警使用原有渠道及去重。未发送合成测试消息，未回放历史事件。

## 实际网页验收

BTC 快捷 B 按钮与事件重要性下拉框同步选择 B，实际显示 21 条 B 级事件；ETH 同样显示 22 条。两个列表均未混入 A/C/S。横向导航、蓝色像素背景及字体通过截图检查；强平页面实际显示 UNKNOWN 和实测缺口不可用，没有无依据的波动幅度/时间预测。山寨页面在已发生丢弃时仍显示降级运行，即使当前背压已清除、行情新鲜，窗口完整性仍为未知。

![BTC B 级筛选实际页面](D:/DevWorkspaces/Documents/有毒订单监控-rs/docs/audits/2026-10-04-contract-strategy-live.png)

另存强平实际截图 `2026-10-04-contract-strategy-liquidation-live.png`，结构化页面证据 `.runtime/strategy-fix-20261004/sync/ui-acceptance.json`。首轮浏览器动态模块下载失败；服务器 16 个静态文件哈希均正确，公网该模块 HTTP 200、517155 字节，完整重新加载后页面恢复并通过上述检查。Jev 执行了重载、重试和 BTC 导航；实时 AX 变化、低置信度和过大快照交回 Codex 后，由实际 DOM 选择器和新状态独立验证，未降低阈值或宣称 Jev 完成全部流程。临时验收页已关闭。

初次 API 检查在 2026-10-04T09:02:44.781025+00:00，上述末次运行状态在 2026-10-04T09:20:24.545677+00:00；不把旧快照作为当前新鲜数据。全局 V4.2 样本分组数量为 0，线上尚未观测到开放的分组或其净边际，相关字段行为由回归测试覆盖。山寨目前 519/519 合约连接、519 个基线就绪；累计 18 条丢弃保留为实际数据质量限制。

## 构建与失败处理

r2 的 Linux 检查发现既存 markout 集成测试用固定 80 毫秒等待异步处理，结果 count=0 而预期为 1，发布在激活前停止。独立复核确认相关生产链路不在本轮叠加修改中。仅把该测试改为等待实际 count=1、最多 5 秒，保留原有币种、价格索引、数量和 100 bps 的精确断言。它修正不可靠的测试同步假设；固定睡眠导致本次失败的具体调度过程未被直接观测。修正后本地 4/4 通过，再以新 r3 身份执行以下完整 Linux 检查。

### compile-alt.log

- ``Finished `test` profile [unoptimized] target(s) in 3m 54s``
- ``test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.45s``
- ``test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s``
- ``test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s``
- ``test result: ok. 24 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s``
- ``test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s``
- ``test result: ok. 29 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s``
- ``test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.11s``
- ``test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s``
- ``test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.69s``
- ``test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.64s``
- ``test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s``
- ``test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 14.02s``
- ``test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s``
- ``test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s``
- ``Finished `release` profile [optimized] target(s) in 9m 16s``

### compile-backend.log

- ``Finished `test` profile [unoptimized] target(s) in 8m 49s``
- ``test result: ok. 291 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 94.46s``
- ``test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 16.25s``
- ``test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s``
- ``test result: ok. 46 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 80.43s``
- ``test result: ok. 31 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.84s``
- ``test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.95s``
- ``test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s``
- ``test result: ok. 42 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.17s``
- ``test result: ok. 25 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s``
- ``test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.31s``
- ``test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s``
- ``test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s``
- ``Finished `release` profile [optimized] target(s) in 11m 45s``

### frontend-build.log

- ``✓ built in 26.26s``

### frontend-tests.log

- ``Test Files  6 passed (6)``
- ``Tests  167 passed (167)``
- ``Test Files  1 failed | 5 passed (6)``
- ``Tests  1 failed | 166 passed (167)``
- ``Test Files  6 passed (6)``
- ``Tests  167 passed (167)``

山寨服务首次离线构建发现旧缓存仅含 quinn 0.11.9，而原 Cargo.lock 锁定 0.11.12，激活前停止。保留全部依赖版本和锁文件，以单独容器补齐公开的锁定依赖，再按原审核路径关闭网络编译。首次缓存镜像快照超过 300 秒时限，失败路径仅清理拥有的构建容器，未激活服务；随后改用独立公开依赖目录，原构建镜像保持不变。下载容器只挂载山寨包源码和公开缓存，以 tmpfs 屏蔽基础镜像的 /app 与 /root，检查敏感环境变量名及已知 Cargo 凭据/配置文件均不存在，不注入生产凭据。编译只读挂载 registry，15697 个依赖文件的路径/字节合并 SHA256 `9044c79a6db52c1337ac092f1f7b6e53046c725fc264412e3bbd1d3a8e54d2dc` 在编译前后及切换前一致；基础构建镜像、锁文件与 manifest 哈希、下载范围及离线编译证明均在安全证据中核验。补充 helper SHA256 `98d1360cc9fd3acc412caa4bda8798d0659023b088e1605c84a22e85172b99f4`，独立复核见 `sync/alt-registry-review.md`，其保护测试本地与服务器均 6/6 通过。

发布保护测试本地与服务器均 17/17 通过；独立复核覆盖 durable journal、原容器保留/重启、并发源码漂移保护和仅清理拥有的构建容器。构建按顺序隔离进行，未挂载生产数据库；公开依赖下载与配置、运行数据隔离。

前端首次 167 项测试通过，但打包被原 `public-build-provenance` 插件拒绝：本轮人类可读发布名称不满足 40 位十六进制格式。保留 Vite 校验和全部源码，用冻结前端输入清单 SHA256 的前 40 位作为公开源码标识，替换隔离 Node 构建命令中的公开 `VITE_GIT_SHA` 值。第一次重跑有 166 项通过，主评级 A 的既存完整交互测试超过默认 5 秒时限；该测试涉及实际渲染、打开/关闭详情和筛选多个步骤。改为单 worker 串行执行六个原测试文件，每项保留 15 秒有限超时；没有删除测试、缩小目标范围或修改断言。挂载、内存/CPU限制、安装/测试/打包与资源哈希检查保持原路径，随后完整重新构建通过。该次时限不足的具体调度过程未直接观测，重复运行的同一套测试不叠加计数。完整前端源码指纹 `957e66813c76cf218a1adc03b3d2609568a6d1f735860f97c443c8fcfa3c19f2`，补充 helper SHA256 `4e008224b7bb84364fe13476c678e28f6d36476786abf2abd3f85fc3725ab368`，6 项保护测试本地和服务器通过，独立复核见 `sync/frontend-identity-review.md`。

## 发布来源与恢复

- 最终源代码包：`.runtime/strategy-fix-20261004/release-server-candidate-sync-r3.zip`，SHA256 `8905ec733c864473339427a3177fd9ec61f0237f92db7847c5a1345439275d60`。95 个条目，47 个目标路径；相对初始已审阅候选只补充上述一处测试同步修正。
- 发布 helper SHA256：`676e9dad3d86caeeef9c70dcea84c532fc20206a07da2735ec809db88addf828`。复核记录见 `sync/deployment-helper-review.md` 与 `sync/flow-test-review.md`。
- 服务器备份及 journal：`/opt/toxic-order-monitor-rs/.runtime/strategy-practicality-20261004-r3`。私有配置与容器备份只保留在服务器，未下载或输出。三个旧容器按原 ID 保留为停止的 rollback 容器，并保留原镜像标签。恢复必须先通过漂移检查，不得倒退或删除生产数据库。
- 安全验收证据：`.runtime/strategy-fix-20261004/sync/r3-live-evidence.json`。原本地审计与 r1/r2 失败记录保留，未改写成成功；未自动提交。

服务器部署、工程测试和自然 Discord 收到新合格事件是不同证据。本次证明前两项；自然推送回执以及冻结规则后的含成本样本仍需实际事件验证，不据此宣称策略盈利或实盘准入。
