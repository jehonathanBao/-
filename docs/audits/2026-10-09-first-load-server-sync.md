# 首次加载优化服务器同步验收

2026-10-09，用户明确请求“同步服务”。已完成生产前端发布 `frontend-first-load-20261009-r2`。验收地址：`http://5.104.80.120:5173/contract-whale/btc`、`/contract-whale/eth`、`/dashboard`。

## 发布范围与保护

只同步生产基线中已验证的五个前端文件：Dashboard.jsx、monitorFlow.js、spotWhale.js、scanLogs.js、MonitorFlowDashboard.jsx。没有将主工作区的其他未同步改动上线，没有提交代码。服务端阶段测试夹具独立打包，仅进入隔离构建目录，不替换生产源码测试文件。

后端未重建或重启，容器 ID、镜像与 READ_ONLY 保持原样；包含后端在内的 26 个受保护服务，其 ID、镜像、环境摘要、运行配置与状态逐项守卫通过。受保护配置与 compose 文件哈希不变。评级、事件门槛、Discord、交易执行和 WebSocket 采集行为未修改。

生产源码指纹 `6b21972591e2131b5a93367399415b22f735a840` 是五文件内容生成的发布标识，**不是 Git 提交号**。CRLF/LF 仅在冻结内容验证后规范化；服务器五文件哈希、镜像内新静态文件、公开 HTTP 资源均匹配发布清单。

前端镜像：`sha256:da8c4879aec9bdc64f798a74bc583e7dc659b2f3a39d2495c51cb4d880754a4c`。前后端健康状态均 healthy、重启次数 0。新入口 `/assets/app-DI6KaUpk.js` 已在实际 Chrome 独立验收页确认。

原前端容器停止并保留为 `toxic-frontend-rollback-frontend-first-load-20261009-r2`，镜像标签 `toxic-frontend-rollback:before-frontend-first-load-20261009-r2`。原环境私有备份留在服务器权限受限目录，没有复制到本地或写入公开报告。新镜像保留旧哈希资源，已打开的用户标签仍可使用旧版资源。

## 检查结果

- 本地完整候选：691 项通过；主工作区移植：740 项通过；两者构建通过，见性能报告。
- 发布辅助守卫测试：9 项通过。并发状态核对、范围限制与仅前端回滚均有覆盖。
- 服务器隔离阶段：19 个文件、360 项相关测试全部通过；生产构建成功。构建限制为 1 CPU、1200 MiB，未占用后端构建或重启路径。
- 新静态文件全部公开 HTTP 200 且 SHA256 匹配；BTC、ETH、总览入口与新 index 一致，公开 build-info 与发布指纹匹配。
- 最终服务器只读复核通过：五文件、配置、其他服务、静态哈希、健康和回滚对象均符合守卫。

首轮 r1 在规范化基线检查与三项测试失败处停止，没有激活生产。三项失败分别为单 CPU 下懒加载等待时限、加载提示与预览 toast 共享 status 角色、未来时间测试在收集阶段取时间导致等待后过期。修复仅涉及隔离测试夹具的等待/精确定位/取时间位置，保留不发送消息、不改信号状态、未来或过期数据不驱动动画的断言。三文件本地 89 项通过，随后 r2 全部 360 项通过；没有跳过失败测试。

## 实际页面和数据

Chrome 独立验收页加载新入口，BTC 显示 26 条历史事件，ETH 显示 3 条历史事件及真实买卖量；总览观察到 BTC/ETH 等已返回模块先显示、BTC 现货仍 pending，随后显示 LIVE、4/4、HEALTHY 和 57 条已加载事件。BTC/ETH 总览源时间与数量实际推进。没有改变用户原标签、显示密度、动态效果或其他设置。

公开 GET 两轮间隔 28.21 秒，10 次请求全部 200；再跨过缓存窗口补采 ETH 两次也为 200。BTC 源时间 17:59:23.668 → 17:59:54.167，ETH 17:59:49.702 → 18:00:22.678，主动买卖量相应变化。期间 ETH 历史出现一次 `stale / contract_projection_refresh_in_progress`，随后恢复 fresh；更早检查曾出现一次 503。不能据此声称所有历史接口全程 fresh，也不能将刷新中的空结果当成市场无事件。

浏览器初次连接存在问题：内置浏览器停在资源连接错误页；Chrome 新标签首次主样式未正确应用。主 CSS 与冻结旧版逐字节相同，公开资源 200 且 MIME 正确；独立标签一次重载后恢复蓝色像素主题和完整图表样式。未为此改代码、放宽浏览器保护或宣称已确定连接问题根因。有限 console 检查只看到第三方 Chrome 扩展 `crypto.randomUUID` 错误，没有本应用 warn/error。Jev 两次导航因快照超过其大小上限停止，未调低保护；随后使用 Codex 已观察的语义导航完成独立验证。

## 首屏资源变化与限制

实际部署 JavaScript 静态依赖闭包，使用同一 Python gzip level 6 / mtime 0，不含 CSS、字体及接口数据：

| 页面 | 原 gzip JS | 上线后 gzip JS | 减少 | 首屏图表库 |
| --- | ---: | ---: | ---: | --- |
| BTC 合约 | 604,858 B | 213,179 B | 64.8% | 不含 ECharts / zrender |
| 总览 | 604,858 B | 159,914 B | 73.6% | 不含 ECharts / zrender |

没有冷缓存瀑布或 FCP/LCP 计时，字节缩减不能换算成同百分比加载提速。后端历史刷新和网络连接仍可能造成局部等待；分来源加载避免它们阻塞所有已返回模块。

## 可追溯证据

运行目录 `.runtime/first-load-performance-20261009/`：`sync-online-final.json`、`sync-public-verified.json`、`sync-live-api-final.json`、`sync-activate-result.json`、`sync-r2-build-result.json`、`sync-r2-guard-tests.log`、`fixtures-focused-tests.log`、服务器构建与失败保留日志，以及 `sync-browser-*.json`、`sync-live-*-final.png`。

冻结候选包与部署状态分别保存；`sync-final-validation.json` 记录最终发布和验收结论，不将原候选元数据改写为部署证据。
