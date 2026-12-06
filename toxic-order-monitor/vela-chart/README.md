# Vela 永续订单流嵌入

源自用户提供的 `vela-chart.zip`，上游 Vela 的 LICENSE/NOTICE 随源码保留。
保留中文翻译与 OBV、WTT、布林大法原生指标实现；使用同源消息接收父页面永续行情，替换附件默认现货 provider。

在本目录运行 `npm ci --ignore-scripts`，然后 `npm run build`。产物写入 `../public/vela/`，随主站 `npm run build` 一同发布。本次使用 Node 24。

父页面拥有币种、周期与数据刷新；消息必须同时满足同源、预期窗口、支持的市场身份。嵌入不调用交易、签名、钱包或通知接口，不接收认证令牌。
