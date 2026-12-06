# 后端发布源码核对

部署前，先固定目标源码清单、源码包及当前线上版本，再核对准备构建的目录。不要用旧目录覆盖线上版本，也不要修改清单来掩盖不一致。

服务器 Linux 示例（将尖括号及内容替换为实际路径或标识）：

```bash
python3 scripts/ops/release_source_guard.py \
  --manifest '<已冻结候选目录>/candidate.json' \
  --archive '<已冻结候选目录>/source.tar.gz' \
  --workspace '<准备构建的源码目录>' \
  --expected-revision '<预期源码标识>'
```

Windows PowerShell 示例：

```powershell
python scripts/ops/release_source_guard.py `
  --manifest '<已冻结候选目录>/candidate.json' `
  --archive '<已冻结候选目录>/source.tar.gz' `
  --workspace '<准备构建的源码目录>' `
  --expected-revision '<预期源码标识>'
```

- 返回码 `0`：源码包和清单一致，且检查范围内的构建目录与清单一致。
- 返回码 `1`：源码包校验通过，但构建目录存在改动、缺失、额外文件或不安全链接。保留原工作目录，先逐项合并并重新冻结、构建和测试。
- 返回码 `2`：清单、源码包、预期标识或读取过程不可信，不得继续使用该结果。

工具不会修改源码，不读取文件内容以外的运行数据，也不会打印文件内容。额外文件检查覆盖输出中列出的源码、测试、配置等目录及根构建文件；它不等于对整个工作区进行了穷尽检查。此工具也不验证编译环境、容器配置、数据库、实际二进制或线上健康状态，发布仍须分别核验这些项目。

2026-11-11 已上线的后端源码标识为 `c12aabc9a0de9851f718faccd4e09c9a54d905571b0a5f3aa527b96552535c11`。当前任务的冻结清单和源码包在本机 `.runtime/memory-index-binance-calibration-borrow/`，对应完整源码在 `.runtime/memory-v4-inflight-source/`；服务器发布包在 `/opt/toxic-order-monitor-rs/.runtime/sre-memory-c12-20261111-backend/`。上线标识会随之后的发布变化，使用前应以当前服务器实际运行版本及其受信任清单为准。

已发现两个常用本机工作区及服务器源码目录都不等同于该版本；这可能包含有意保留的未提交工作，不能简单覆盖或删除。需要开发时，以冻结源码为基准逐项核对、合并，再产生新的清单和测试结果。单独执行本工具并不会自动拦截其他旧发布脚本；所有未来发布入口必须显式调用并检查返回码。
