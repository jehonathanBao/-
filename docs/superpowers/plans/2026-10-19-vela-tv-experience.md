# Vela TV-like Experience Implementation Plan

**Goal:** 完成审查中C1–C10修复并以线上首次出图、切换、历史和交互实测持续迭代。

**Architecture:** 保留用户选择的Vela工作台，先消除市场/请求竞态和主线程重复工作，再让原生核心提前并行加载、副图后置。每一轮独立测试和可回滚发布；若首次出图仍不达标，依据网络/浏览器证据改进出图路径，不用重复缓存测试代替目标。

**Tech Stack:** React19/Vite7、Vela0.8.4/Vite8/Rolldown1.2.14、Vitest4、Python3标准库发布守卫、Nginx静态gzip。

## Global Constraints

- 用户已要求持续优化并部署；顺序执行，不自动提交Git，不等待例行方案确认。
- 从239文件生产哈希重建候选，逐块移植授权修改；不覆盖既有主题/VPIN收起功能。
- 保留Binance来源、真实历史缺口、只读边界、仅1h严格|Delta|>1000、隐藏开关、资金费率来源说明。
- 不触碰账户、交易、认证、通知、监控评级、防火墙或代理。后端是否需要修改由证据决定，不能全量同步脏工作区。

## Task 1: Request lifecycle and correctness

Files: `src/api/binanceOrderflow.js`, `src/components/BinanceOrderflowChart.jsx`, `src/tests/VelaExperience.test.jsx`, existing API/merge tests.

- [x] 写回归：慢150根跨过5秒3根tick仍补齐；晚历史合并不回退新价格；跨市场旧响应拒绝；卸载/换周期Abort；null VPIN仍null。
- [x] `npm test -- --run src/tests/VelaExperience.test.jsx src/tests/BinanceOrderflowApi.test.js src/tests/OrderflowMissingDelta.test.jsx --maxWorkers=1`，确认目标断言先失败。
- [x] 市场epoch只在身份/模式失效时变化，独立请求不相互取消；每类只允许一个在途请求，取消信号传入axios/降级，过时历史只补缺失时间。
- [x] 同命令通过，再验证VelaMarketSwitch、资金费率和原有图表测试。

## Task 2: Rendering and market bridge

Files: parent chart, `src/charts/velaProtocol.js`, `vela-chart/src/main.ts`, renderer and regression tests.

- [x] 回归标记不格式化10000个日期、时钟不重建标记，旧/新市场桥接严格匹配。
- [x] 直接扫描异常标记并`useMemo`；共享日期formatter。
- [x] 原生市场选择通知父层；拒绝不支持的周期并恢复有效市场；父层一次原子setMarket，固定本次请求深度。
- [x] viewport事件用requestAnimationFrame合并，保留真实未来留白，去掉空转200ms；用户到左缘才补读，历史异步失效不污染新周期。
- [x] 原生构建及桥接/缺口/历史测试通过；浏览器内部菜单和外部周期按钮分别验收。

## Task 3: Critical resource path

Files: parent `vite.config.js`, chart loader, Vela build config, `index.html` build hook, bundle-budget check.

- [x] 保存当前冷资源基线和依赖图；只读探针不与计时浏览器并发。
- [x] 在HTML阶段仅订单流路由预加载Vela入口及同步依赖；拆分稳定库模块，保留Pine按需。
- [x] 副图使用ECharts最小类型注册，在原生首次出图后才加载；构建不能把完整ECharts通过手工公共chunk拉回首屏。
- [x] `npm run build` 两级构建通过；自动检查入口可达gzip、最大同步模块和未提前加载Pine/完整副图引擎。
- [x] 真正的新哈希资源线上首次出图计时；没有达到验收线则分析阻塞段，继续优化出图路径。

## Task 4: History cancellation and bounded state

Files: `src/api/binanceHistory.js`, `VelaPriceChart.jsx`, history tests.

- [x] 测试旧市场取消立刻释放UI槽，取消不启动降级，公共并发读不被单消费者取消误杀，整体截止在桥接等待内。
- [x] 有界重试/统一截止，传递signal，检查epoch而非仅symbol/interval防止A→B→A旧数据污染；共享清单失败可恢复。
- [x] 覆盖500根页、跨月、全日线、2019起点/缺口、滚动窗口、日期跳转与返回实时。

## Task 5: Release, measure, iterate

- [x] 沿用发布guard，生成最小hash manifest，构建/测试通过后发布；保留旧容器和源码备份。
- [x] 验证当前静态文件SHA、gzip/immutable/HTML更新、只读归档、前后端健康、无其他服务/受保护配置漂移。
- [x] 浏览器记录首图、两币七周期、热切换、历史、拖缩/未来留白、隐藏Delta与真实实时推进；截图保存在证据目录。
- [x] 更新审查每项状态与测量，存在未通过体验项继续下一轮；达到目标且无必需遗留才标记goal complete。

## 执行结果（2026-10-19）

已完成审查和四轮迭代并上线`vela-tv-experience-20261019-r4`。上述完成勾选指代码任务、针对性回归、两级构建/资源预算、只读发布和实际交互验收已执行，不能据此推导所有争取的公网耗时都达标。

最终服务器26文件120/120通过，107份运行静态文件两次SHA核对一致，后端及受保护配置不变。BTC/ETH各七周期已在浏览器逐一验证；2019起点、全部日线、500根补读、平移/缩放保持范围、买卖差隐藏与恢复、ETH新分钟实时加入已取证。相关独立复审问题（失败历史重试、首图交接范围、首次资金库为空后的恢复）均修复并回归。原工作区既有主题和其他代理保留，无自动Git提交。

交互目标已实现为优先可交互真K线、增强工作区接管、已访问周期约222–242ms、不被轮询重置的范围及可继续左移的历史。最终一次刷新到完整图2391ms，第三轮三次暖刷2252–6176ms；首次未访问周期仍有网络波动，1.5秒暖刷和2.5秒未访问周期的争取线尚未稳定达到。最终版全部清缓存冷启动未覆盖，不宣称完全达到TradingView的所有性能水平。完整证据与限制见`docs/audits/2026-10-19-vela-tv-experience.md`。
