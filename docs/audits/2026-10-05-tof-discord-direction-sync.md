# TOF Discord 方向同步验收

用户明确要求“同步”后，已将 TOF 方向文案上线到 `5.104.80.120`。最终运行核验时间为 **2026-10-05 12:02:34 UTC+8**，版本 `tof-direction-20261005-r1`。后端健康、就绪，网页代理接口可用；实际运行文件与已验证构建文件一致。

后续新 TOF 卡片的标题与“短线压力方向”显示 **偏多、偏空、中性或方向未确认**，“方向依据”显示当前主动买卖差占比及买盘/卖盘撤离观测。成交和盘口冲突、来源失效或缺少证据时明确说明；方向表示当前短线压力，不表示未来趋势或获利概率。历史 Discord 消息不修改，不从历史 VPIN/TOF 分数补猜多空。

生产源码覆盖严格限于三项：`src/api/discord_notification_routes.rs`、`tests/discord_notification_routes_tests.rs`、`docs/runbook/tof-anomaly-evidence.md`。以服务器现有源码为基线，仅覆盖已审阅的三文件；本地其他未提交改动未打包。其余源码、配置、环境、资源限制、挂载及无关服务检查通过。前端与山寨容器 ID 和镜像保持不变。

| 验证项 | 结果 |
| --- | --- |
| Linux 相关测试 | 库 291；5 套集成 31、9、10、1、3，共 **345 通过、0 失败** |
| 发布保护与镜像编号兼容测试 | **29 通过**，包含原有 19 项和新增 10 项 |
| 新后端容器 | `30b106afc59a97c6b74ad8662761d247051d67390ca13bff2c2c23be7e613aa1` |
| 新镜像 | `sha256:4047623e42a226df2c1ead72fe10e3eef8ec8d792103b469fcf0459c7e18054d` |
| 运行文件 SHA256 | `f5c4baaf98b076f3c025f23e8b2c545ada426d9f2e8e8588d74efa39662413c7` |
| 后端启动时间 | `2026-10-05T04:00:50.465168181Z` |
| 最终边界 | `ready=true`、`readOnly=true`、`executionEnabled=false`、`runtimeModified=false` |
| 三服务存活 | 后端、前端、山寨容器均 healthy；核验时 restartCount 均为 0 |

TOF 原触发策略保持：VPIN 70、相对 VPIN 90、TOF 75；方向盘口阈值 35。TOF 通知仍启用；`DISCORD_AUTO_PUSH_CACHED_ON_BOOT=false` 保持。BTC/ETH C 级不推送、山寨仅 S 级推送的既有源码及配置保持。此次没有新增交易能力、存储迁移、依赖或前端构建；未自动提交。

初次切换在停止后端之前失败：当前容器使用完整 `sha256:...` 镜像编号，旧发布逻辑尝试把该编号作为标签目的地，服务器返回 `refusing to create an ambiguous tag using digest algorithm as name`。自动恢复已恢复三项源码，但在同一标签操作上报错，因此留下恢复待检查标记。独立核验确认旧后端 ID、镜像、环境、资源及三项源码全部与原基线一致，服务一直正常，停机/重命名/创建日志为空。

兼容修复作为单独、校验值固定的发布辅助文件保留，原冻结发布脚本、核心保护文件、三文件补丁及编译镜像均未修改。修复对固定镜像编号不执行重新打标签；原编号必须继续对应原镜像，实际运行镜像仍必须严格等于新构建。只改变一项引用检查表达式，命名标签漂移、源码/环境/资源/挂载/无关服务保护及恢复时的容器所有权检查保持。先观察到旧逻辑回归失败，再完成 10 项兼容测试及原有 19 项；服务器再次运行 29 项通过后，归档首次失败记录，复用同一镜像和同一运行文件完成切换。

第一次 Windows 上传调用因输出编码报错，未写入服务器；改用标准输入传输后成功。一次只读进程查询缺少 PID 字段，修正后恢复读取。两项辅助错误及发布失败证据均保留，没有把失败记录覆盖成成功。

回滚资源位于服务器 `/opt/toxic-order-monitor-rs/.runtime/tof-direction-20261005-r1`，旧后端容器及镜像保留，镜像标签为 `toxic-backend-rollback:before-tof-direction-20261005-r1`。首次失败记录保存在该目录的 `failed-attempt-1`；容器及配置原始备份仅保存在服务器私有目录，未下载或输出凭据。恢复需要使用此次兼容修复后的受保护发布器，不把固定镜像编号当作可改标签；不回退数据库或删除市场记录。

**数据质量限制必须与进程健康分开。** 最终后端 `marketDataQuality=healthy`，当前与历史 laggedEvents 均为 0。山寨进程未替换，但 12:02:34 的统计为累计丢失 2045、当前背压 active；12:04:37 补查为累计 2069、背压仍 active，输入 fresh，窗口完整度 unknown。累计数无法确定某一个窗口的具体损失，也不足以归因于本次发布。山寨 S-only 规则保持，但不能据此宣称山寨分析数据完整或所有监控数据质量健康；该问题记录为独立待处理事项。

未发送人工或合成 Discord 测试消息，未补发历史消息。新格式的编译、模板断言及实际运行身份已验证，**自然触发消息的实际 Discord 送达与显示仍未验证**。

本地安全证据：`.runtime/tof-direction-20261004/sync-20261005/final-live-evidence.json`、`quality-followup.json`、`preactivate-verification.json`、`reference-failure.json`、`reference-fix-all-green.log`、`retry-activated.jsonl`。原本地实现与消息样例见 `docs/audits/2026-10-04-tof-discord-direction.md`。同一套重复执行不叠加测试数量；本记录仅声明本次相关验证通过。
