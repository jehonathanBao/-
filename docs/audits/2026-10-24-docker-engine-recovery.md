# Docker Linux 引擎恢复记录

2026-10-24，用户授权重新启动本机Docker。线上服务器未操作。

## 确认的故障

Docker正常启动与官方restart命令均未恢复引擎。用户截图明确指向Inference manager无法移除`Docker/run/dockerInference`。本机检查得到Windows错误1920；该文件及同目录另外两个端点均为0字节ReparsePoint。单个端点Move-Item同样失败。Docker当时已经退出，无Desktop/backend/build进程。

这与Docker项目的[同类原始报告](https://github.com/docker/desktop-feedback/issues/554)一致。报告只作为排查参考，本机实际恢复结果单独验证。

## 实际修复

确认目录不为reparse point、内容仅为允许列表中的0字节端点、目标绝对路径在指定本地应用目录内，且没有Docker进程后，保留并改名父目录，而非尝试删除损坏端点：

- `%LOCALAPPDATA%/Docker/run` → `run-stale-20261024-091053`。
- `%LOCALAPPDATA%/docker-secrets-engine`（仅`engine.sock`一个0字节端点）→ `docker-secrets-engine-stale-20261024-091115`。

随后建立空的原路径并正常启动Docker Desktop。此前单文件移动失败创建的空备份目录保留，未递归清理。未执行factory reset、镜像/卷清理、VHD修改、WSL注销或全局WSL shutdown，也未修改凭证配置或上传诊断。

## 恢复证据与后续

本机`docker info`第一轮即exit0，Linux、23GiB、16CPU、14镜像、0运行容器。由此可见，先前Stopped的辅助服务及无法启动它不是这次无法启动的最终根因；损坏运行端点是本机已复现并通过恢复验证的故障点。

原R45 linux-v3候选测试随后创建容器，但在进入Cargo前因payload.sh为CRLF而exit2（`set: Illegal option`），非OOM，所属容器已删除，原失败日志保留。linux-v4仅将控制shell脚本规范为LF、使用新owner/目录，816个冻结源码摘要不变，revision仍`c5cb5f8c4169c6896125a2ede00be7d51cb10fbf90e1fe6c9a7e94a1459c148c`。v4已确认容器真实Running、非OOM；最终测试结果尚待收集，不能称Linux验证通过。


## 恢复后的真实Linux验证

官方`docker desktop status`已exit0且Status=running。linux-v4终态exit0、非OOM，测试容器已实际删除。原生8项全部通过，0失败/忽略，测试0.64秒，编译99秒；原跨周期RED（两作业精扫2次）现通过原断言（仅1次），真实归档cutoff和业务结果保留。两个Unix路径重定向测试均真实通过，包括已提交prefix保留而suffix body未执行、新库未写入。日志SHAb55b22f310f2e72d4c6af3ae77c1e849dcc741cff02ea0874093d06f978b1f53，verification.json已逐项核实关键case。

随后已在新独占linux-full-v1目录启动原47组完整矩阵，保留原>=1158/47组判定及所有参数、资源和清理边界，仅切换候选来源和本轮owner/完成标记。会话42600，尚未收集终态，不可称完整回归通过或服务器性能验收完成。没有部署生产候选。


## 正常关闭后的复发与交付状态

完整测试后Windows可用内存约7.66GiB而WSL内部可用22.07GiB，触发原>=10GiB主机资源前置门，release-v1未编译。只回收Linux页缓存/compact未明显归还Windows内存；确认无本地运行容器后官方正常stop成功，主机可用升至16.81GiB，但再次启动仍复现同一端点1920故障，release-v2亦未建立构建容器。这证实旧目录改名是恢复绕过，不能声称Docker/Windows端点问题已永久消除。

正常停止在崩溃状态超时后，仅按已验证安装路径/进程身份关闭Docker应用，保留新故障目录`Docker/run-stale-20261024-092704`及`docker-secrets-engine-stale-20261024-092704`并重建。恢复后不再重启Desktop，原内存门通过，release-v3实际编译成功/无OOM/357.883秒监督总时长。发布构建产物已同一份导入服务器并激活R45；原完整运行验收现进行中。没有factory reset/卷删除/镜像清理/WSL注销。
