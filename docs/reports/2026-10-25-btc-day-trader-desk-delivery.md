# BTCUSDT 日内观察台本地交付

> 后续服务器同步已完成，见 [服务器同步与验收记录](2026-10-25-btc-day-trader-desk-server-sync.md)。下文保留本地阶段的原始验证范围。

范围：按审查修订后的任务卡依次实现，保留公开数据、只读、原评级/推送规则。完成本地工程和合成验收；未部署、未自动提交、未启动生产采集或通知。服务器当前版本与自然样本未在本轮验证。

## 已交付

1. 候选计数/筛选在截取显示行之前完成；默认交易事件不混系统心跳。过期/失效案例默认折叠，已观察到的失效仍可见。总览自然小时 Delta 明确标注形成中/已闭合。
2. BTC 顶栏独立展示最近公开盘口中间价与原始年龄、完整秒滚动 60 秒/5 分钟/60 分钟净主动成交、当前观察摘要、毒性分数与后端有效门槛。报价、成交流、行为各自失效。
3. 大额聚合成交带、固定 USD25k/150k 金额分桶、同源全部/大额 CVD；同样使用 q（含 RPI），不当作账户或母单识别，不改 nq 被动执行链。
4. OI 保留实际来源端点、原数量和存储已知时钟，与同交易所/合约/窗口的价格响应及主动成交严格关联，输出相容情景，无账户开平仓概率。
5. 毒性候选读取后端权威 inbox；门槛动态读取。分数、当前发送资格、历史送达分别显示，不从 WARN 恢复数据或分数过线推断发送。
6. 窗口积累显示已观测时长与部分净量；源缺口、广播丢失、重连和停止不会续期完整覆盖。新报价不会使旧行为判断重新有效。

## 验证结果

| 验证 | 结果 |
| --- | --- |
| 前端最终相关 8 文件 | 150 passed，0 failed |
| Rust `--locked -j 1 --lib btc_desk` | 20 passed |
| Rust `--locked -j 1 --lib oi_window_tests` | 10 passed |
| Rust HTTP desk integration | 1 passed |
| 原上下文 assembly / confluence / contract integration | 2 / 5 / 6 passed |
| 原 Discord 闸门 / inbox / Binance ingress 单元回归 | 19 / 4 / 8 passed；部分与上述命名过滤有重叠，不加总为独立测试数 |
| 实际 Rust 序列化 JSON → 前端解析器 | 5 passed，包含在前端 150 项内 |
| 前端生产 build | 通过；另检查生产包不含合成回放 fixture |
| 静态独立复核 | 最终无未解决 P1/P2；已修复复核发现的问题 |
| 浏览器合成回放 | fresh/stale/warming/empty/offline 五态通过；桌面及 390px 内嵌视口检查通过 |

HTTP 回归确认 GET 不启动运行时、不打开 SQL 连接、不增加通知出站任务。总线订阅回归验证真实进程内执行事件、启停与 generation fence，而非只手填 DTO。既有 Binance ingress 测试核对原 q/nq 与 T/E/接收时钟。

核心 Rust 44 项与前端 150 项由主代理最终重跑。验证命令：

```powershell
cargo test --locked -j 1 --lib btc_desk -- --test-threads=1
cargo test --locked -j 1 --lib oi_window_tests -- --test-threads=1
cargo test --locked -j 1 --test btc_desk_routes_tests --test trader_context_assembly_tests --test trader_context_confluence_tests --test trader_context_contract_tests -- --test-threads=1
```

```powershell
cd toxic-order-monitor
npm test -- src/tests/BtcDeskApi.test.js src/tests/BtcDeskModel.test.js src/tests/BtcDeskRustContract.test.js src/tests/BtcTradingDesk.test.jsx src/tests/TraderContextApi.test.js src/tests/TraderContextPanel.test.jsx src/tests/MonitorFlowDashboard.test.jsx src/tests/ContractWhaleMonitor.test.jsx
npm run build
node --check scripts/preview-btc-desk.mjs
```

完整最终本地日志：

- `C:\Users\byhdo\AppData\Local\Temp\btc-desk-frontend-final.log`
- `C:\Users\byhdo\AppData\Local\Temp\btc-desk-rust-final.log`
- `C:\Users\byhdo\AppData\Local\Temp\btc-oi-rust-final.log`
- `C:\Users\byhdo\AppData\Local\Temp\btc-desk-http-contract-final.log`
- `C:\Users\byhdo\AppData\Local\Temp\btc-desk-build-final.log`

前端父页面测试会输出既有画布组件的 JSDOM Canvas 未实现信息，测试仍通过；新观察台使用 SVG 路径并另经浏览器检查。Rust 仍有既有 dead-code 警告。未运行全仓 all-targets / clippy，未宣称全仓清零。

## 实际序列化证据

`btc-desk-synthetic-dto-2026-10-25.json` 来自真实 Rust 观察器测试的合成输入，不是线上行情。SHA256：`8ab48d196f6d90b35a4f324b7e31e0be58caae99172bb42b750e900b8a1b5bdb`。

- 完整小时 60s/300s/3600s 净量分别 45/225/2700 BTC。
- CVD 为 62 点，初始零点，末端全部/大额分别 2700/3600 BTC；每个完整秒仍参与累计。
- warmingUp 与 disabled 均经前端实际解析器接收，不伪装为完整成交窗口。

## 仍需区分的边界

- 本地合成回放不是线上自然样本；没有证明持续生产时效、资源占用或交易效果。
- 报价显示路径已独立接到公开盘口；原行为存储/容量/生产延迟问题不通过新报价绕过或宣称解决。
- 没有已存毒性候选时仍显示不可用；不会用系统日志或默认 0 制造当前毒性分数。
- OI 已知时间沿用实际端点 SQLite `created_at`，不宣称原始网络接收时刻或跨市场因果领先。
- 现有 544 条初始工作区改动保留，本轮未切分/提交整仓，也未修改部署配置或开启新通知资格。

使用口径与回放入口见 `docs/runbook/btc-day-trader-desk.md`。上线仍需独立授权及服务器版本、真实流、窗口积累、行为时效、通知配置和资源验收。
