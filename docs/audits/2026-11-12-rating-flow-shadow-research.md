# 量价响应影子研究工具

`scripts/ops/rating_flow_shadow.py` 是独立、离线的研究程序，不读取生产数据库，不联网，不下单、不推送，也不接入当前字母评级。输入全部来自调用方；程序不能验证成交来源、窗口完整性、单位、时钟或市场环境是否真实。结果中的 `promotionEligible` 固定为 `false`。

## 支持范围

- 仅接受调用方声明的 Binance BTCUSDT USDT 永续、BTC 数量、5 分钟或 15 分钟窗口；`binance_btc_perp_v1` 是本工具的研究口径名，不代表线上主评级版本。Bitfinex 和多所合计不进入本工具，不能把断连来源按零相加。
- 只接受调用方标记为 `complete` 且在决定时可获得的流量。这个标记仍是**未经验证的声明**；其他状态输出 unavailable，不把缺口补零。
- 输出每秒总量、每秒净量和净量占比。价格响应只接受同一来源、产品、标的的窗口两端精确时间的最新成交价，且两点均须在决定时可获得；无法满足时价格响应和方向标签为未知。成交价不是可执行报价。
- 策略明确给出最小总量、净量占比和价格响应门槛。顺向推动、承接、方向分歧和双边活跃均为未校准假设；这些输入阈值必须由研究者事先确定，程序不能证明其预注册，也不提供预测胜率、概率或交易建议。

## 基线与限制

基线每条须带唯一 `id`、相同来源身份、相同窗口和 BTC 单位，并在事件开始前完成且可获得。优先选择在各自窗口开始前已知的相同时段和波动状态；数量不足时回退到同来源、同窗口基线，明示 `source_window_fallback`。每个范围仅选择时间上不重叠的窗口；这不能证明样本经济独立，程序标记 `sampleIndependence=not_proven`。

当前研究门槛为至少 20 条，不能把这一工程下限视为统计充分。百分位使用低于当前值的比例加半数相等值；稳健分数使用中位数和 MAD，MAD 为零或计算不稳定时返回 null。环境字段缺失或到事件开始后才可获得时只允许回退，未来基线不会参与计算。输入最多 2,048 条基线、4 MiB；重复基线 ID、非有限数字和重复 JSON 键不会产生可信结论。

单条事件工具不建立真实基线快照、发行模型或自动调参。必须先验证来源、覆盖、可用时间、政策版本和样本独立性，再进行独立的样本外研究；没有这些证据时不得推广为在线评级。

## 合成或调用方样本的分布汇总

`scripts/ops/rating_flow_shadow_report.py` 读取 `{ "samples": [...], "baselines": [...], "policy": {...} }`，其中每个样本为 `{ "id": "唯一标识", "event": { ... } }`，事件格式与下方相同。它只聚合各标签、观测状态、基线状态以及 5m/15m 各自的计数；不输出样本 ID、胜率或盈亏。未知样本保留在计数中，不被当成无风险或零成交。事件 ID 唯一不证明事件之间独立，也不能证明输入涵盖全部事件。

汇总最多接受 128 个样本和 512 条共享基线；事件之间可能重复使用历史基线，结果不能作为独立样本的证明。标准输入最多 4 MiB，重复样本 ID、重复 JSON 键、非法数字及超限输入直接拒绝。命令行输出输入原始字节 SHA-256 与字节数，用于核对相同输入；它不保存原始输入，也不能证明来源真实性、数据未被替换或历史可用时间。用户需自行保护和留存研究输入。汇总固定标记 `promotionEligible=false`，不触发生产计算。

## 调用格式

从标准输入提供一个 JSON 对象，包含 `event`、`baselines` 和 `policy`。示例中的门槛、价格和成交量都是虚构的，不应作为生产参数：

```json
{
  "event": {
    "symbol": "BTCUSDT", "venue": "binance", "product": "usdt_perpetual",
    "sourcePolicy": "binance_btc_perp_v1", "unit": "BTC", "windowSec": 300,
    "startAtMs": 1700000000000, "endAtMs": 1700000300000,
    "decisionAtMs": 1700000301000, "flowAvailableAtMs": 1700000300500,
    "coverage": "complete", "totalBtc": 6000, "netBtc": -2500,
    "session": "asia", "volatility": "quiet", "contextAvailableAtMs": 1700000000000,
    "prices": {
      "symbol": "BTCUSDT", "venue": "binance", "product": "usdt_perpetual", "basis": "last_trade",
      "start": {"price": 100000, "atMs": 1700000000000, "availableAtMs": 1700000000000},
      "end": {"price": 99900, "atMs": 1700000300000, "availableAtMs": 1700000300000}
    }
  },
  "baselines": [],
  "policy": {"version": "flow_shadow_research_v1", "dominanceMin": 0.2, "responseMinBps": 2, "minTotalBtc": 100}
}
```

`baselines` 为空时无法计算历史分位和稳健分数。基线行除来源身份、`windowSec`、`coverage`、`totalBtc` 外，还需 `id`、`startAtMs`、`endAtMs`、`availableAtMs`；若要参与环境分组，还需 `session`、`volatility`、`contextAvailableAtMs`。
