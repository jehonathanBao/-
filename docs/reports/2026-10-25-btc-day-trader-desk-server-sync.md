# BTCUSDT 日内观察台服务器同步

已部署：`btc-day-desk-20261025-v1`，前端补丁 `btc-day-desk-20261025-v1-css1`。最终接口核对时间：2026-10-25T21:09:53.830000+08:00。

页面：http://5.104.80.120:5173/contract-whale/btc

## 实际运行证据

- 后端/前端 Docker 均 healthy，重启计数均为 0；运行二进制 SHA 与离线 Linux 发布包一致。
- `/healthz`：readOnly=true、runtimeModified=false；新接口 analysisOnly=true、executionEnabled=false。
- 最新公开盘口中间价 `80407.45` USD，源年龄 `115` ms，状态 `fresh`。仅为此时样本，不是当前报价承诺。
- 已观测大额聚合成交 `10` 条，CVD `10` 个点；实际 Rust DTO 通过生产前端 normalizeBtcDesk。净量等式和分桶加总检查通过。
- 本轮启动初期记录 `4` 次缺口；后续样本缺口计数未增加，60 秒/5 分钟连续覆盖完成。缺失不会补零。
- `/btc-desk?symbol=ETH` 和未知参数均返回 400；首页 build-info 与入口资源 SHA 匹配新构建。
- 浏览器实际服务器页面确认：顶栏报价、净主动成交、后端有效毒性门槛 80、大额带、CVD、行为/历史折叠区。发现深色主题状态栏对比不足后，发布了仅前端样式补丁并重新截图；后端进程未重启。
- 行为上下文另行取样：dataState=`fresh`，cases=20，forecastStatus=unvalidated。没有足够有效的同窗证据时仍保留未知，不用新报价续期旧方向。
- inbox 自然样本为 `0` 条，未人为制造候选或发送 Discord 来证明界面。有效发送资格/实际送达的自然样本未在本轮覆盖。

| 滚动窗口 | 状态 | 已观测覆盖 |
| --- | --- | --- |
| 60 秒 | fresh | 60.000 秒 |
| 300 秒 | fresh | 300.000 秒 |
| 3600 秒 | warming_up | 481.029 秒 |

60 分钟窗口需从连续观测起点累计满一小时；当前部分值明确标注，不能视为完整小时统计。

## 发布身份

| 项目 | 身份 |
| --- | --- |
| 后端源码指纹 | `d4c171640d48d5828089c56482f80b102ed98b2cfc9dcc634b5ee409b86c8098` |
| Linux 二进制 SHA256 | `3697319797e21f4c4d4a4ff16a79be3bd7c13944abdcfb4d622414d965048896` |
| 后端镜像 | `sha256:5bc85ccdcd599d68723fb1f1140aa74c9d09e2e2d662d60473badf94b812ebb0` |
| 后端容器 | `ccecc940c9bf6e2f952bea81fc2267f535e5579a83447f00ffa526666b14a807` |
| 最终前端 sourceRevision | `825bf05e4008353760548efe6aba7f6f56476512` |
| 最终前端镜像 | `sha256:7fd3f90c1be2ce92ba458350d62894ff4f08185e7b37c8ec93ce37d516b01f08` |
| 最终前端容器 | `e34534cf046ee47a697b1c8b370a16ab30e9658d16ed72c214c6b5f55463928e` |

## 验证范围与未通过项

- Linux 单元测试：675 passed，0 failed/ignored/filtered，包含真实时钟总线→生产案例→HTTP 路径测试。
- 沿用 R65 已验证的 46 个集成测试目标，加 BTC desk HTTP 目标：47 组、579 passed，0 failed/ignored/filtered。
- 两部分合计 1,254 个通过测试。829 个编译输入在运行前后核对；离线 locked release 构建通过，服务器镜像内动态加载器与二进制 SHA 校验通过。
- 服务器前端基线加任务改动的最终 8 文件：141 passed；生产 build 通过。样式补丁重新 build，并以实际服务器截图核验。
- **全仓广泛命令未通过**：`config_source_tests` 的评级版本断言仍固定 `cwm_impact_v3_2`，而冻结的服务器配置为 `v3_5`；首项失败产生环境互斥锁毒化连锁失败，且编译输入快照不包含 `.env.example` 文档夹具。该目标显示 1 passed/13 failed。配置和该测试的 SHA 与 R65 冻结基线一致；没有修改生产配置或旧断言来消除失败。不能把本报告称为全仓测试全绿。
- 本轮没有复测或宣告解决 R65 的端到端 500ms 性能准入问题；上述工程测试不替代该项验收，也不证明开平仓归因或交易效果。

## 同步与配置边界

仅发布 13 个后端任务文件和 10 个前端生产文件。服务器已有页面存在尚未同步的本地改版，因此从服务器前端基线接入本次任务差量，没有整目录覆盖本地脏工作树。依赖锁和服务器现有页面框架保留。

`.env`、config/default.toml、compose、Dockerfile 的 SHA 均保持；全部容器环境变量哈希和 HostConfig 保持。后端内存 4 GiB、内存加 swap 限制 5 GiB 保持；现有通知/只读/演练标志保持，其他服务容器身份保持。没有数据库迁移、真实交易路径启用、自动 git 提交或全局 Docker 清理。

构建期间 D 盘耗尽使专用 WSL 出现 I/O 错误，已将 `CodexRustBuilderR46` 迁至 `C:\Users\byhdo\.codex\runtime\btc-desk-builder-20261025`，恢复磁盘空间并重验输入后续跑。一次 SSH 建连超时后连通性恢复，重传经 SHA 核对。失败原始日志均保留，没有将中断当作通过。

## 回滚与证据

服务器证据根：`/opt/toxic-order-monitor-rs/.runtime/btc-day-desk-deploy-20261025`。private/containers.json 和源码备份仅保留在服务器的受限目录，不导出原始环境变量。

保留旧镜像及停止的旧容器。完整回滚顺序必须先 CSS1 再主版本：先以 server_release.py 的 WORK 指向 css1、RELEASE 指向 css1 版本，调用 rollback(css1 的 switch-journal.json)；再用主版本 WORK/RELEASE 调用 rollback(主版本 switch-journal.json)。直接跳过 CSS1 会与当前前端身份冲突。回滚只处理任务拥有的容器和源码，不回退数据库。当前没有执行回滚。

本地证据目录：`.runtime/btc-day-desk-deploy-20261025/`，包含发布前后元数据、原始失败日志、测试选择清单、构建日志、源码/资产清单及运行快照。最终截图：`C:\Users\byhdo\.codex\visualizations\2026\10\25\01a17294-e578-7be2-89e9-6521130d6efb\btc-desk-server-live.png`。
