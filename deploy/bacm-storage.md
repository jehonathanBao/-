# 山寨异常监控的独立存储与资源边界

本目录提供配置和检查工具。仓库默认服务关闭、通知关闭；服务器启用状态由专用配置文件控制，不能从默认值推断。只有实际配额和 cgroup 检查通过后，才能说限制已生效。2026-09-19 的授权上线结果见 [上线验收记录](../docs/audits/2026-09-19-alt-anomaly-deployment.md)。

## 预算

150GB 使用十进制：150,000,000,000 字节。新增数据卷通过一个向下对齐到 4096 字节的 149GB 文件承载 ext4；文件实际长度 148,999,999,488 字节，元数据、SQLite 数据/WAL/临时内容均在这个有界文件系统内。文件预分配，创建时保留至少 20GB 主机空闲空间和 1GB 外部预算。主机文件系统仅接受 ext4/xfs，避免快照或写时复制导致底层物理占用失真。

外部 1GB 预算包括最多 48MiB 的 Docker 轮转日志、宿主文件系统的镜像 extent 元数据及少量容器运维元数据，剩余为保留余量。镜像宿主 extent 元数据最多接受 16MiB，从这 1GB 中扣除，不额外增加总预算。容器根目录只读、禁止 core dump；16MiB `/tmp` 使用计入内存限制的 tmpfs，SQLite 临时操作使用内存。禁止把备份、导出、历史数据或额外日志写到这个预算之外。镜像构建缓存应在开发机处理；本配置不在服务器自动构建、清理或部署。

`mkfs.ext4 -E nodiscard` 不保证普通文件在初始化后仍完整预分配，因此创建脚本在格式化后再次执行保留内容的普通 `fallocate`。检查工具通过 Linux FIEMAP 逐批确认所有逻辑字节都有私有物理 extent：接受已预分配但尚未写入的 UNWRITTEN，拒绝稀疏洞、共享块和延迟分配。`stat` 的分配字节可能包含宿主 extent 元数据，不能以它严格等于文件长度判定成功；输出 `allocation.allocationOverheadBytes` 和 `allocation.externalReserveRemainingBytes` 表明该开销与剩余外部预算。`bacm-allocation-check.py` 必须与 shell 脚本一同部署，服务器需要 Python 3。

新建与重挂载使用 `nodiscard`，并在核对 loop 设备与专用镜像的对应关系后，仅将该 loop 的 `queue/discard_max_bytes` 设为零，阻止主机定期 TRIM 再次释放预留块。`--check` 只读验证此值，不修改主机设置。此设置不影响其他磁盘，loop 重新创建时由 `--mount` 恢复。

`diskUsedBytes` 是目录实际分配字节，`diskReservedBytes` 单独表示预留的外部 1GB。两者合计用于预算门槛，不使用历史写入累计计数。Linux 使用文件分配块数，Windows 离线测试使用 `GetCompressedFileSizeW`；文件扫描包含 WAL、SHM、临时内容和陌生文件。100/120/135/145GB 分别表示提醒、回收到 100GB、暂停补历史和紧急回收、暂停普通行情写入；事件和投递状态可使用最后的保留空间。149GB 文件系统空间是最终写入边界。应用的预估拒写不是硬配额替代品。

内存上限为 1536MiB，交换空间禁用，单独服务隔离于原后台。`bacm-resource-check.sh` 验证 Docker 设置和实际 cgroup v2 文件，不把 Compose 文本当作运行证据。

部分 runc/systemd 组合在禁止 swap 时仅写入内核 `memory.swap.max=0`，却保留 systemd scope 的 `MemorySwapMax=infinity`，导致 systemd 重载后丢失限制。部署单元的 `ExecStartPost` 调用 `bacm-pin-resources.py`：仅选择 Compose 项目和服务均为 `bacm-anomaly` 的唯一运行容器，核对完整容器 ID、宿主 PID 的 cgroup 以及 systemd scope 后，向该 scope 写入运行期 `MemoryMax=1610612736` 和 `MemorySwapMax=0`。随后重新核对 Docker、systemd 和内核值。脚本不读取或输出环境变量，不更改 Docker 全局配置或其他容器。

此脚本与服务单元必须一同部署；每次由本单元启动都会执行。对手动重建的容器也应重新执行该脚本。验收应在 `systemctl daemon-reload`、本模块容器重启和健康检查之后再次运行 `bacm-resource-check.sh`，同时确认实际 `docker-<完整ID>.scope` 的 `MemorySwapMax=0`。如果验证失败，不能把服务单元处于活动状态或启动时的 API 布尔值当作限制持续生效的证据。

生产 Compose 固定 `BACM_REQUIRE_HARD_LIMITS=true`，已启用服务在真实文件系统配额或 cgroup 检查未通过时拒绝启动。仅开发机公共行情只读烟测可以显式设为 false；这个本地例外不允许真实 Discord 通知，也不能作为生产限额验收。

## 部署前准备（必须另外获得实际部署授权）

以下命令只用于授权后的运维，不应在开发验收中执行 `--provision` 或启动服务。

```bash
# 先检查；不会创建文件或修改挂载。
bash deploy/bacm-quota.sh --base /srv/bacm-quota --check

# 仅在首次创建时，明确新建资源；已有 /srv/bacm-quota 时必定拒绝。
sudo bash deploy/bacm-quota.sh --base /srv/bacm-quota --provision

# 主机重启后，对已标记镜像重新挂载；不会格式化或编辑 fstab。
sudo bash deploy/bacm-quota.sh --base /srv/bacm-quota --mount
sudo bash deploy/bacm-quota.sh --base /srv/bacm-quota --check
```

工具不能接收裸磁盘，不格式化已有文件，不移动旧数据库，不覆盖既有目录。首次准备失败会保留现场，下次 `--provision` 拒绝复用；必须人工核查失败原因。它不自动删除任何资源，也不自动启动容器。

### 分配校验的回归验证

纯逻辑测试使用 `python3 -m unittest discover -s deploy/tests -p test_bacm_allocation.py -v`，覆盖 UNWRITTEN、稀疏洞、尾部空洞、共享/延迟分配及预算扣除。Linux 上另在全新临时目录创建小型测试镜像，先预分配、格式化、再次普通 `fallocate`，再用 `python3 deploy/bacm-allocation-check.py <测试镜像> <原始字节数>` 验证；该工具对正确的完整预分配应成功，对新建稀疏文件或测试副本中打出的空洞应失败。禁止在正式镜像做打洞测试。

授权首次上线时，实际镜像须在挂载、创建和删除测试文件、重挂载后分别通过 `--check`；另确认真实 loop 的 `discard_max_bytes=0`。验证无需重新格式化、缩小、改写 marker 或改动镜像逻辑长度。对已经格式化的镜像恢复预分配，先停止本模块并卸载，验证拥有标记、镜像长度、路径及主机空间，再对原长度使用普通 `fallocate`；不要使用 zero-range、punch-hole 或 truncate。

设置 `BACM_QUOTA_BASE` 指向已核查的目录。容器 `/data` 对应 `data/worker`；`/quota-host` 只读映射专用主机目录，用于区分主机空闲空间和数据卷剩余空间。程序应通过 `BACM_HOST_SPACE_PATH=/quota-host` 执行主机空闲检查。挂载不存在时禁止启动，否则普通主机目录不能提供硬配额。`BACM_QUOTA_VERIFIED` 只能在当前检查通过后设置，它本身不是证据。

服务仅内部暴露 3011，必须将 `BACM_NETWORK` 设置为已通过只读检查确认的现有前端容器网络名，以便网关使用 `http://bacm-anomaly:3011`。正式启动前，由主任务配置现有只读网关与该服务的连接；没有增加公网端口。使用这个独立 Compose 文件，不要与主文件合并 `-f`，否则 build context 相对基准会改变。通知必须显式启用，并只配置 BACM 专用频道。

```bash
# 仅验证配置格式；不会启动。
BACM_QUOTA_BASE=/srv/bacm-quota BACM_NETWORK=toxic-order-monitor-rs_default docker compose -f deploy/bacm-anomaly.compose.yml --profile bacm config --quiet

# 已获得启动授权并完成启动后，再检查真实内存/日志边界。
bash deploy/bacm-resource-check.sh <实际容器名>
```

## 生命周期与故障行为

### 授权上线后的开机恢复

`bacm-anomaly.service` 使用固定部署目录 `/opt/toxic-order-monitor-rs` 和专用配额目录 `/srv/bacm-quota`。它依赖 Docker，启动前重新挂载并检查已有配额文件；未通过检查不会启动容器。它不创建或格式化配额、不修改主机磁盘挂载定义，也不启动原项目的其他服务。`PartOf=docker.service` 使通过 systemd 重启 Docker 时同步停止并重新执行本单元，从而再次检查配额。普通进程异常仍由独立容器的有限重启策略处理。

首次准备配额和导入经过验证的镜像之后，将部署变量写入 `/opt/toxic-order-monitor-rs/deploy/bacm.env`，文件由 root 所有、权限 `0600`。该文件必须至少包含 `BACM_QUOTA_BASE=/srv/bacm-quota`、实际 `BACM_NETWORK` 和 `BACM_ENABLED=true`；仅开启监控时明确设置 `BACM_DISCORD_ENABLED=false`。不得将真实通知凭据放入版本管理或检查输出。

```bash
# 以下仅用于用户明确授权的上线；先上传 LF 换行的脚本和单元。
# 第一项为静态校验，不创建挂载或启动容器。
systemd-analyze verify /opt/toxic-order-monitor-rs/deploy/bacm-anomaly.service
install -m 0644 /opt/toxic-order-monitor-rs/deploy/bacm-anomaly.service /etc/systemd/system/bacm-anomaly.service
systemctl daemon-reload
systemctl enable --now bacm-anomaly.service

# 这些状态不能代替真实数据、API、容器和限额检查。
systemctl is-enabled bacm-anomaly.service
systemctl is-active bacm-anomaly.service
bash /opt/toxic-order-monitor-rs/deploy/bacm-quota.sh --base /srv/bacm-quota --check
docker compose --env-file /opt/toxic-order-monitor-rs/deploy/bacm.env -p bacm-anomaly -f /opt/toxic-order-monitor-rs/deploy/bacm-anomaly.compose.yml --profile bacm ps
```

手动执行 Compose 检查或运维命令时，应使用同一份 `bacm.env`（例如指定 `--env-file /opt/toxic-order-monitor-rs/deploy/bacm.env`），并保持 `-p bacm-anomaly` 项目名。服务单元由 `EnvironmentFile` 自动载入该文件。停止并取消开机恢复使用 `systemctl disable --now bacm-anomaly.service`，只停止本模块容器，保留配额与数据。不要以 `active (exited)` 单独判定业务正常；还须核实容器健康、实际 cgroup 限额和 `/api/alt-anomaly/summary` 的连接、时间及错误状态。

只持久化真实、收盘的 1 分钟/5 分钟聚合。行情按 UTC 日期独立 SQLite 文件，默认保留 14 天；事件与完成的通知保留 90 天。分区删除释放文件实际占用，状态数据库使用有上限的增量 vacuum，不生成另一个完整数据库副本。每轮最多清理 4000 条事件和完成通知，增量回收最多 4096 页，后续轮继续；未回收的空页可直接复用。每个 SQLite 文件另设最多 524288 个 4096 字节页（2GiB）的数据库页上限，防止单文件无限增长；WAL 和全部文件仍受专用文件系统总界限。当前日保留；空间压力时优先删最旧历史，页面需显示历史降级。

每批条数、每条 JSON、恢复条数、分页与清理事务均有上限。每个目录只允许一个写者，文件系统祖先、目录内部符号链接/Windows junction 被拒绝。清理只接受拥有标记的目录与格式严格的 `bars-00000000.sqlite` 日分区名；陌生文件计费但不会被清理。

Outbox 使用 `(event_id, grade, policy_version)` 唯一约束，pending/sending 合计最多 512 条，达到上限明确返回 `OutboxFull`。正常回执必须有 Discord 消息 ID。发送超时或重启时还处于 sending 的记录转 unknown，禁止自动重发。pending/sending/unknown 不按保留期删除；若这些状态耗尽预算，明确报告预算不足，不能以删除未确认投递来继续运行。市场更新无法覆盖已保存的投递回执。

停用或回退时停止这个独立服务即可；现有资金费率、TOF、BTC/ETH 等服务与数据库不受这里的脚本更改。保留镜像和目录供核查，不自动卸载、删除或缩小它们。
