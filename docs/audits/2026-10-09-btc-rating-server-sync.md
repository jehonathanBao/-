# BTC 评级依据与影子校准：服务器同步验收

日期：2026-10-09。发布：`btc-rating-evidence-20261009-r1`。

## 结果

已将评级输入保存、逐级条件解释、升级缺项、长窗口样本容量诊断及 BTC 同窗口影子校准同步到 `5.104.80.120` 的现有后端和前端。两端均健康，验收时重启计数为 0。线上 API 已返回保存的新证据；浏览器已独立验证评级列表、B 级筛选和详情。

主评级继续使用 `cwm_impact_v3_5`，候选门槛为独立影子评估，`promotionAllowed=false`。本次没有修改主评级判定、S 级硬证据条件、Discord 通知资格或执行边界。没有发测试通知、执行交易、手动历史重放或数据库恢复。原有启动及定时评级维护保留，因此不能把这次发布描述成“历史数据库完全不写入”。

## 发布范围

以服务器最新生产源码为基线，仅同步 17 个批准路径：11 个 Rust 源码/测试路径、6 个前端源码/测试路径。没有上传整个本地工作区。前端其余 167 个源码文件逐字节保留；无依赖、配置、数据库结构或环境变量变更。

后端范围：`impact_grade.rs`、`impact_episode.rs`、新增 `impact_window_shadow.rs`、`persistence.rs`、`mod.rs`，以及评级、持久化、通知、币种资金门槛、投影和影子校准的相关测试。

前端范围：`contractWhale.js`、新增 `contractWhaleRatingEvidence.js`、`ContractWhaleMonitor.jsx`、API/组件测试及新增评级 fixtures。保留生产页面的横向导航、蓝色像素风、真实数据三维流、事件表及证据抽屉。移植中修正了 ETH 旧流量标签的币种单位，未变更 ETH 主评级规则。

## 构建与测试

所有检查在激活前通过：

| 检查 | 实际结果 |
| --- | --- |
| 发布辅助脚本 | 44 tests passed |
| Rust 13 个测试目标 | 530 passed，0 failed，0 ignored |
| 前端 8 个测试文件 | 245 passed |
| Rust release 编译及前端 Vite 构建 | 成功 |
| 激活前镜像内容 | 后端二进制与前端 16 个静态文件匹配候选产物 |

Rust 集成目标包含事件 API、事件带、WebSocket 成交流、Discord notifier、评级及保存、新影子校准和投影、资金门槛、Discord notification API 与成交流状态。生产基线事件 API 测试为 46 项；不使用脏工作区另一次运行的计数替代此次发布计数。

远程 Rust 编译期间 SSH 客户端断开了一次。独立只读检查确认服务器构建进程继续运行且未 OOM，原协调进程完成两端镜像构建；没有因此重启生产后端，也没有执行另行准备的前端恢复启动器。

## 线上身份与健康

| 项目 | 验收值 |
| --- | --- |
| 后端 image | `sha256:95a59947dce15e6a9b9ce70cbea9b469da151e920ae5c3d272c05be5020388e8` |
| 后端 binary SHA256 | `06bbe2df78ba6cbe16828ce3eaa1adb0805a710bc2c26a92367906ad0c142249` |
| 前端 image | `sha256:c789843436f0669410ee1e50c527fc34542f3821416b21f87963a14a2a904af1` |
| 前端 public sourceRevision | `0922d1c150d6f63db8d20b55106578fae70e819b` |
| 部署的批准源码 | 17 个匹配 |
| 运行镜像静态文件 | 16 个匹配 |
| HTTP index、JS、CSS、build-info | 13 个匹配 |
| `/healthz`、`/readyz` | HTTP 200，`ok=true`、`readOnly=true`、`runtimeModified=false` |

后端实际环境 `READ_ONLY=true` 已明确验证；不把健康端点中缺失的 `executionEnabled` 字段当成 false。两端 Env、资源限制、挂载及网络配置保持；nginx 渲染配置摘要保持。23 个既有无关容器 ID 保持，山寨监控容器身份保持且健康。

## 保存证据与浏览器验收

从现有公开网关读取 `/api/contract-events`，BTC/ETH 两次响应均 fresh。激活后限定抽样的 20 个去重记录中，12 个具有非空 `assessmentInputs`、`gradeChecks`、`nextTierMissing`、`tailSupport`、`shadowAssessment`；12 个影子状态均 evaluated，12 个 `promotionAllowed=false`，0 个 true 或非法值。API 证据充分，激活后未使用只读 SQLite 回退。

较早和其他币种的记录可能缺少新保存输入。保留未知语义，没有强制回填成通过。激活前、后样本分别为 21/20 个，未进行逐条配对，不能用列表计数变化证明全部历史主评级不变。

浏览器从实际生产地址完成独立验收：B 级筛选返回 16 条历史 B 事件；实时快照时间持续前进；展示量来源、评级 episode 输入、诊断双轴、距下一级缺项和保存条件可见。实际示例为主评级 B、Robust Z `2.732678`，主规则 A 要求 Z ≥4；同窗口候选 A 门槛 `2.57952`，影子结果 A，明确显示 `promotionAllowed=false · 仅展示`。这是实际保存事件的可见性证明，不是新门槛晋级验收。

Jev 在首次完整页面快照因内容过大停止；没有降低限制，后续使用已授权的 Codex 浏览器接口操作并独立核对。初次导航超时导致主 CSS 不完整；完整刷新后主样式含 1519 条规则，蓝色像素布局和详情抽屉正常。没有为此变更线上源码或用户已有标签页。仅关闭了本次验收创建的临时标签页。

截图：

- [线上总览](../../.runtime/btc-rating-sync-20261009/r1/btc-rating-live-overview.jpg)
- [评级列表与详情](../../.runtime/btc-rating-sync-20261009/r1/btc-rating-live-table.jpg)
- [影子评估与禁止晋级](../../.runtime/btc-rating-sync-20261009/r1/btc-rating-live.jpg)

## 回滚与证据边界

原 `contract-stream-live-20261008-r2` 两端容器以停止状态保留，原配置、回滚镜像标签和 17 路径源码备份均验证保留。私有备份仅在服务器，数据库挂载保留。没有执行回滚演练或数据库恢复。

独立复核已对本地发布结果作 PASS。该验收证明限定版本部署、构建测试、当前健康和保存证据的实际可见性；不证明新的 Discord 送达、长期稳定性、全量历史配对回归、影子校准适合转正或任何交易收益。没有自动提交 Git。

公开验收记录位于 `.runtime/btc-rating-sync-20261009/r1/`：`activate-result.json`、`test-evidence-result.json`、`preactivate-result.json`、`final-result.json`、`rating-runtime-evidence-gateway-before.json`、`rating-runtime-evidence-after.json`、`browser-acceptance-result.json`。
