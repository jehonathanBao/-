# R45 原30分钟窗口：已完成，拒绝验收

2026-10-24。新窗口真实运行1800秒，5客户端/5秒，三路各1800请求，无跳周期。监督和runner均已终态、原进程组不存在，原始7文件已完整取回并重新按原11门评价；7/11通过，不是性能验收通过。

## 实际结果

- context：1735 fresh/65 stale，HTTP P95/P99 228.82/592.28ms。
- behavior：1785 fresh/15 stale，HTTP P95/P99 159.65/375.69ms。
- TOF：1800 fresh，HTTP P95/P99 126.06/430.74ms。
- 三路HTTP错误均0，旧历史误标fresh均0。
- producer P95=1062ms（原目标500ms），最大1751ms。
- 独立来源360/360有效、无未知/错误，P99年龄上界3114ms。
- 采样captured718/persisted718，无overflow或missing slot；但writeErrors=1且writeTimeouts=1，原零错误门失败，不能称丢失718条或把同一错误重复算为两条。
- 失败门：currentContextFresh、existingBehaviorFresh、noSamplerLossOrWriteErrors、contextProducerP95Within500ms。

342个独立producer截点：312 published/30 over_budget。阶段P95：capacity_preflight356ms（嵌套在intake366ms）、source405ms、archive_read155ms、snapshot98ms。219周期容量阶段<=5ms不等于219个真实cache hit（包含跳过写入的0ms）；不得相加阶段百分位，也不把与R40不同时间输入的窗口称因果A/B。

## 已开始后续故障定位

末尾原始诊断中确实存在behavior_evaluation持共享writer锁5172ms、callback5170ms；相邻price_sampler等待3560ms、总3569ms。源码behavior_evaluation_runtime.rs的该写回调同时执行候选审计、猎手案例观察、控制样本及pending outcomes评估。可确认长共享锁是实际阻塞证据；尚未证明其中哪一子步骤占主导，不能直接改为禁用研究、改变评级或删除历史。

下一任务限定为定位并缩短此回调持锁时间，保留真实观察时钟/首次锚点/独立COMMIT前缀/错误可见性及所有策略推送政策。先固定原始证据、逐子步骤归因/可复现反例与同输入验证，再实施审查；不重开相同窗口、不重启服务、不降低门槛。R45仍为已上线健康版本，当前证据不足以把差异归因为版本回归并盲目回滚。

证据：.runtime/btc-trader-context-20261024-r45-acceptance/terminal-collection.json、terminal-evidence七文件、terminal-phase-summary.json、writer-contention-evidence.json。整体T0–T9未完成，策略unvalidated/promotionAllowed=false，真实28日数据仍pending。
