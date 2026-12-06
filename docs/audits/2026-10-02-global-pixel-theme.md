# 全站像素字体与深蓝主题

2026-10-02 北京时间 01:42 发布主题，01:47 补齐订单流指标字体。用户先要求所有界面字体同步强平观察 B 风格，随后明确把所有白色背景也改为同款深蓝色。

## 改动
- 共享本地 Monitor Pixel 字体：中文标题加粗，关键数字使用像素字体，表格/图表使用紧凑等宽文字。
- 8 份既有样式仅替换颜色为共享语义变量；新增全局深蓝背景、网格、文字/控件配色。保留绿色买入、粉红卖出和琥珀告警。
- ECharts 提示框、轴线、标签、K 线和资金费率曲线适配深色，数据逻辑不变。
- 修正键盘跳转链接对比度以及 hover/disabled 类名被基础颜色选择器误匹配的问题。
- 没有更改 API、阈值、等级、通知和后台采集；未修改主检出中的既有用户文件，未提交 Git。

## 证据
- 字体阶段完整前端回归：501 项通过。
- 配色阶段相关回归：6 文件 86 项通过。首次 2 项旧颜色断言失败；仅更新旧白色提示框及交易所灰色断言，数据和连续性断言不变。
- 发布器单测 14 项通过；最终生产构建成功。
- 8 份旧 CSS 与基线比较：非颜色 token 保持相同。
- 本地合成数据检查：总览、BTC/ETH 合约、ETH 现货、山寨、新币、信号、系统、强平；未检测到大块白色面板。390px 合约页面无横向溢出。
- Jev 执行合成数据页面导航；部分完成判断置信度不足后由 Codex 接手并独立检查。未向外部模型发送生产页。
- 线上 15 个页面路由返回正确页面壳；152 源文件及 16 静态文件哈希全部吻合，公共 build-info 对应最终源码。
- 真实浏览器总览显示 LIVE 和 BTC/ETH 实时读数；字体为 Monitor Pixel，面板为 #0b2030，未发现白色面板或横向溢出。
- 图片：2026-10-02-global-pixel-theme-live.jpg；2026-10-02-global-pixel-orderflow-live.jpg。
- 后台与山寨容器身份和启动时间保持不变；三个服务均 healthy。

## 发布和回退
- 源码目录：.runtime/pixel-type-20261002/frontend
- 最终包：.runtime/pixel-type-20261002/font-finish/upload
- 发布名：pixel-type-20261002-blue-v3
- 源码标识：c28d7a8c1e2fe50447c039aa0501abbabe45f811
- Manifest SHA256：9cad27c5d70cef1f35e5813fe03a315198ce0c8c770a8455a5399122f4fe4ed7
- 前端镜像：sha256:a872e792b46f9f9b2de508537a065501423e8cf784e24a296f6f9042b9299f08
- 前端容器：a8c453954a2176fb27663dac475944adad7227822440563477a973e25d4df751
- 回退标签：toxic-frontend-rollback:before-pixel-type-20261002-blue-v3
- 发布器：/opt/toxic-order-monitor-rs/.runtime/pixel-type-20261002-blue-v3/deploy-frontend.py
- 回退使用同目录 manifest.json 及上列清单哈希调用 rollback；保留原源码与镜像。
- 发布状态：/opt/toxic-order-monitor-rs/.runtime/releases/pixel-type-20261002-blue-v3-publish/state.json

字体单独候选仅上传、未发布；第一版深蓝候选仅 prepare。blue-v2 发布全站主题，blue-v3 仅补齐订单流 .research-readouts 数字字体，并再次核对 152 源文件、16 静态文件及后台身份。v3 回退到 v2；v2 的回退输入及旧 B 版镜像也仍保留。
