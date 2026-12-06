# R45 私有容量会话：已部署，运行验收待完成

2026-10-24。用户要求固定版本完成构建与服务器同步，未追加评级或推送策略变更。工程目标尚未完整验收，策略继续unvalidated，promotionAllowed=false。

## 真实发布结果

- 冻结816个公开编译文件，限定6个Rust变更，source revision `c5cb5f8c4169c6896125a2ede00be7d51cb10fbf90e1fe6c9a7e94a1459c148c`。
- Linux原生专项8/8，包括跨真实producer周期仅一次精确扫描、Unix路径重定向拒绝后续事务、已提交prefix保留及actor退出/异常恢复。
- 原完整后端47组：1166通过、0失败/忽略/过滤（590单元）。不把之前Windows574项与后续2项窄测拼成一次全库结果。
- release一次实际编译成功，43507400字节，SHA `9e35a909dfabce0cfbefdacb2dab52bb74ac03011dfc330641052891be2170d7`；无OOM，所属构建容器已删除。前两次发布尝试在资源/引擎前置检查退出，没有编译，原失败均保留。
- loader在旧R40实际运行镜像中通过，应用未启动，所属loader容器已清理；服务器只导入同一二进制，不再编译。
- prepare/build/activate实际均exit0。新镜像 `sha256:6fe45ba31fbb646f38ff4fe534cf4ad49b85e17cf941e4084bf130ac264e417f`，后台容器 `a9d5ea54ff04904c174b9aabc7eadcaec5e5cbdecc008b526f9c50036c802568`，PID2829117。
- 独立读取`/proc/2829117/exe`摘要匹配；正确`http://127.0.0.1:8000/healthz`返回冻结source revision及readOnly=true；release input/check_after全过。首次额外检查使用错误`/api/health`路径失败，已记录并按真实路由重查，不是部署健康失败。
- 前端和其他服务/网络/配置均通过原守卫，研究采集PID2551029/NRestarts0保持；历史数据库未回退。旧R40作为前驱保留。

## 运行验收仍待证据

新的R45完整窗口沿用原11个门、1800秒、5客户端/5秒、producer P95<=500ms及1000ms原预算，独立来源360分母/未知按无穷处理不变。不拼接R40失败窗口，不把上线成功当性能通过。

新protocol SHA `d324bae3ce38bb0e2d8dc2f047325967b9b0276230fd2337ba4ce71a5d606058`，launcher SHA `d53d58ff21e10dba87eccfd49189990486f782f3be9e3a76de797034b97adebf`，研究守卫仅重绑实际新后台身份，SHA `6c127b13f6a2b444818f9a7ee63761b0a87f3b5798545e0eae55b127971b6369`。原21项本地控制检查18通过/3仅Linux跳过，研究守卫2通过；Linux真实进程组控制检查与窗口派发结果后续补记。

证据在`.runtime/btc-trader-context-20261024-r45`及`...r45-implementation`。本机Docker损坏AF_UNIX端点复发与恢复另见docker-engine-recovery记录，不能称永久修复；本轮不再重启本机Docker。


## 新完整窗口已实际派发

Linux真实所有者/进程组5项全部通过（0.472秒、0跳过）。新窗口只启动一次，launcher PID2832765/startTicks39407257，runner PID2832766/startTicks39407265；两者会话/进程组身份绑定。远程独立检查launcher仍活且startTicks匹配，warmup实际exit0/ready=true/10.26秒，performance.json已开始生成。dispatch及live-verification保留在r45-acceptance目录。

最终30分钟11门及运行身份仍待终态，不能据此宣称性能达标。观察时只读取进程和已生成文件，不增加窗口外HTTP/SQL探测。
