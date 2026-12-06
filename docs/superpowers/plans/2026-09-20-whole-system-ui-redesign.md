# 全系统浅色专业终端实施计划

> **For agentic workers:** Use subagent-driven-development for independent implementation, then root integration and independent final review. No automatic commits.

**Goal:** 实现已批准的全系统 UI 设计，验证后仅发布前端到现有服务器。

**Architecture:** 以当前服务器前端源为基线，在 `.runtime/releases/ui-redesign-20260920/frontend` 隔离编辑。共用布局、主题、可访问详情容器；模块保留原有数据与业务逻辑。发布采用独立镜像、已有环境和代理配置，并保留旧镜像与源码备份。

**Tech Stack:** React 19 / Vite 7 / Tailwind 3 / ECharts 5 / Zustand / npm / Vitest。

## Global Constraints

- 设计来源：`docs/superpowers/specs/2026-09-19-whole-system-ui-redesign.md`；用户 2026-09-20 明确批准实现和推送。
- 15 个入口、旧 URL、各模块原生等级、Discord 资格与回执保持；不改后端、资源限额或通知策略。
- 不重置脏工作目录，不提交，不输出任何环境密钥，不发送测试告警。
- 状态按模块归属，缺失不补零，不把估算强平代理当真实清算。
- 主体 14px，表格 13–14px，辅助至少 12px；浅灰白底、石墨正文、蓝色导航、青绿／玫红方向。

## Task 1：核验与隔离发布源

- [x] 核对公开 build-info 和运行容器，导出白名单前端源和现有部署参数的脱敏摘要。
- [x] 解包为独立 frontend 目录；本地 node_modules 可建立 junction；不包含 secrets/runtime 数据。
- [x] 保留基线压缩包、源文件清单与发布前容器标识。

## Task 2：全局外壳与统一主题（root）

**Files:** `src/components/Sidebar.jsx`、`src/main.jsx`、`src/index.css`、新 `src/styles/terminal.css`、`src/pages/Dashboard.jsx`、`src/pages/BinanceOrderflowRoute.jsx`、`src/components/WorkspacePageHeader.jsx`。

**Interfaces:** Sidebar 保留原 props 兼容，但只展示导航和界面偏好；模块状态不在全局外壳泛化。共用详情容器 `EvidenceDrawer({title, subtitle, children, onClose, labelledBy})`，由 root 提供 `src/components/EvidenceDrawer.jsx`，支持 Escape、焦点回退、外层滚动锁与可访问对话框。

- [x] 用原路由表构建分组侧栏，持久化收起／密度偏好，窄屏可开关；保留 skip link。
- [x] 退役旧 control-room/instrument-desk 运行时导入，统一语义色与字级，保留仍使用的布局类。
- [x] 去掉独立模块的无关全局 Header；订单流页不再伪造 Discord 未配置。
- [x] `/rules`、`/discord`、`/settings` 改为各自只读工作区，用现有数据；原有推送动作保留权限与确认。
- [x] 验证全部导航、键盘抽屉、密度切换和未知状态；相关 Vitest 测试应通过。

## Task 3：合约／现货／总览（frontend agent）

**Files:** `ContractWhaleMonitor.jsx`、`SpotWhaleMonitor.jsx`、`MonitorFlowDashboard.jsx`，新增专用展示组件及测试、`styles/market-workspaces.css`。

**Interfaces:** 使用原有 payload 和 grade/notification helpers；详情可用 EvidenceDrawer。自己拥有命名为 market-* 的局部样式，不修改全局 shell 文件。

- [x] 首屏改成连续指标条、真实双边主动成交流、紧凑筛选及事件表；删除首屏装饰性几何展示。
- [x] 压力组件只接受同标的窗口的有效双边数值，缺项显示原因，不回放历史事件为实时流。
- [x] 合约／现货事件详情变为侧边抽屉，完整证据保留；列表优先级、原生评级、分页不变。
- [x] 总览写明覆盖范围和有界快照；不增加跨模块聚合或伪造全市场成交。
- [x] 验证 BTC/ETH 隔离、等级/推送、缺失状态及详情关闭；运行受影响测试。

## Task 4：山寨／订单流／新币／强平（research agent）

**Files:** `AltAnomalyMonitor.jsx`、`BinanceOrderflowChart.jsx`、`NewTokenWatch.jsx`、`LiquidationCascadeDashboard.jsx`、局部样式和对应测试。

- [x] 山寨表格精简主列、三阶段分区、侧边完整详情；当前与峰值等级、成熟度、OI跨度和回执均保留。
- [x] 资源正常时紧凑，异常可展开；150GB磁盘与内存限制分开，配置和已核验分开。
- [x] 订单流图表使用浅色主题，资金费率时间语义和共同缩放保留，增加可读的单位与来源。
- [x] 新币紧凑布局保留原有权限／确认；强平明确代理快照、估算、不参与通知。
- [x] 运行各模块原有测试，加有价值的抽屉／图表状态回归。

## Task 5：综合验证与审阅

- [x] 在隔离目录运行 `npm run test:full` 和 `npm run build`，失败先定位，不能带失败宣称通过。
- [x] 独立审查关键代码差异，检查数据语义、权限、订阅释放、组件副作用和遗漏路由。
- [x] 本地只读代理预览，Jev 默认执行允许的机械浏览动作，Codex 独立截图与结果核验；不操作推送或修改按钮。
- [x] 检查宽屏和窄屏、路由、筛选、详情、空态／失败态；若浏览器工具受阻，记录真实限制并用可用工具完成可验证部分。

## Task 6：发布与上线验收

- [x] 部署前再次核对活动版本，避免覆盖并行更新；保存旧 frontend 镜像和源码包。
- [x] 上传新源码／静态构建与 manifest，只构建并重建 frontend，不重启 backend 或山寨采集器。
- [x] 检查容器健康、build-info、主要页面和 API、敏感信息不泄露；确认后台容器保持原 ID/启动时间。
- [x] 保存版本、测试结果、验证范围、回滚办法；最终说明已发布地址与未覆盖的验证限制。

## 验收判定

完成要求是实际可访问的新 UI、正确模块语义、全量相关测试与构建通过、只变更授权前端部署。视觉稿与示例数字不会进入正式数据路径。

