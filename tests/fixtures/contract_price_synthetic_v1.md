# 合成价格契约固定样本 v1

本样本由本地工程测试构造；不是交易所自然采样、真实回执或盈利证据。`runId`、epoch、RX、observed、提交见证、confirmation callback 和 cutoff 均是合成时钟。SHA256 只核对文件身份。

运行：`python scripts/contract_price_recompute.py tests/fixtures/contract_price_synthetic_v1.json`。标准库独立解析原始 `aggTrade`，不导入生产计算、不访问网络或数据库、不写 CSV。输入最多 1 MiB、2000 原始包和 2000 gaps；重复 JSON key/身份、非有限数、来源或元数据冲突、无效时钟均拒绝。

62 个 raw 包包含 61 个每秒实际事件及一个首槽较后事件。首包 q=100/nq=0、price=100000，首槽后包 nq=10、price=100001；每 2500ms RX 槽首条保留，实际得到 25 个价格点。总 q=6200、nq=610，两者 USD 独立复算；闭合60秒 q 进入现有聚合器为6100 BTC。末端实际 price=100100；last 简单收益约10 bps，独立 composite 对数收益约9.995003330834 bps。`composite.flow` 的800万/200万美元是另一份明确的合成压力量，用来验证600万美元净额效率1.665833888472，不冒充 raw q 的净额。

Rust 组合测试 `raw_parser_bus_service_sql_cutoffs_and_dual_conventions_match_independent_oracle` 读取同一原始 JSON 并验证 SHA，与 `.expected.json` 中独立脚本输出逐项核对 q/nq/USD/simple/log/600万美元效率；另验证原始 parser、bus、PriceObservationService、实际价格 SQL 两阶段确认和 input/confluence。流量 q 使用真实 general bus 输出及现有 `aggregate_1s_buckets`，但在内存 SQL 中以合成 created_at 写入：此接缝不等于生产 collector 或 repository 写线程全链实跑。

`activationFenceMs=175000`：旧165000截点不可用，174999不可用，真实 confirmation callback 后175000可读。后来 flow upsert 的 created_at 晚于旧截点时，旧流量可以退为缺失，不允许读到后来量。精确旧快照只由冻结测试输入/快照证明，未增设历史表。

大变动100000→110000反例仅用于区分 simple1000与log953.101798；不修改任何生产阈值。UI 中文口径展示留待P2。

独立审查后补充：raw p/q/nq须为ASCII十进制字符串（拒绝JSON数字、空白、下划线、Unicode数字）；m须为bool；st缺失兼容，存在时须为整数1。composite总流量为0或非有限时log及效率未知，不能借价格端点单独产生压力响应。
