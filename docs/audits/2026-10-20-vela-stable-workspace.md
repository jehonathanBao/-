# K线刷新界面一致性修复

用户反馈：刷新先展示一套UI，数秒后整个K线区域切到完整UI。范围仅订单流页图表展现，不改交易、认证、通知、后端或资金费率计算，不自动Git提交。

## 根因与方案

首个根因是上一轮为提前出图增加的`FastPricePreview`：它以SVG绘制一套自己的OHLC、网格、价格轴和提示，真实Vela工作区就绪后卸载并换成不同工具栏/布局/默认可视范围的iframe。两者消费相同行情，仍存在明显视觉交接。已去掉运行依赖和previewRange交接，仅保留一个真实Vela iframe；固定图表区域未就绪时使用同色、无假行情的加载占位，真实非空loaded后原位显示。顶部实际行情、HTML预加载、公共行情缓存、历史分页及原生交互继续工作，没有增加固定等待时间。

后续线上测量又确认全局`.workspace-content`的`room-enter .35s`入场动画从`translateY(7px)`移动到原位。首轮加载/就绪stage宽1206、高489.59375一致，但y从444.51800537109375变为438.59375。补充修复只对`.workspace-route-binance-orderflow .workspace-content`关闭该动画；选择器优先级高于全局规则，保留其他页面与子组件动画。第二轮本地真实浏览器加载/就绪的x32、y438.59375、宽1206、高489.59375完全一致，始终1个iframe、无SVG预览。

## 回归与边界

旧5项首图交接测试改为6项单工作区测试：加载/就绪同一iframe和固定区域、跨市场旧loaded拒绝、提前补读队列、历史focus传递、原生range联动、空图到有数据原位恢复。先运行新断言，旧实现3失败/3通过，首个失败明确抓到旧SVG；删除双绘制后通过。候选与原工作区7相关文件31/31通过；独立审阅另一组7文件32/32通过。原工作区既有主题/代理等脏修改保留，两次源文件合并均限定本任务文件，未全量同步。

首轮服务器26文件121/121、构建、主图/原生资源预算和Nginx检查通过，发布`vela-stable-workspace-20261020`，镜像`sha256:4f74c909ae4c53198025ea6933b93de979bec8df9a62d6623d745ed7c2cecf1d`，sourceRevision`231d0587afbe674847bb208fefd4bfcb4f13aa60`。发布后107份静态文件逐一SHA核对一致，后端及受保护配置不变，服务healthy。真实线上1m/1h切换为同一工作区、开关隐藏/恢复Delta、历史150→650已验证。

首轮组件/测试与第二轮单行CSS分别独立复审，无P0–P2。676份生产基线及各轮before/after哈希逐一匹配。

## 证据位置

- 首轮`.runtime/vela-stable-workspace-20261020/`：red/green测试日志、manifest、build-proof、verification-01、online-loading-to-ready、online-1m、online-history。
- 第二轮`.runtime/vela-stable-workspace-20261020-r2/`：单文件CSS manifest、local-loading-to-ready、构建/部署及最终线上验收。

修复有明确取舍：首次载入以最终工作区就绪为准，期间顶部行情读数可先显示；不再以另一套临时可交互K线提前出图。普通加载提示到真实数据的填入仍存在，不能把此修复称为无网络等待或数据秒开。最终线上位置稳定性与部署一致性以第二轮发布后记录为准。

## 最终线上验收：PASS

最终版本`vela-stable-workspace-20261020-r2`，镜像`sha256:65a2b0ac7340d1defc236c5835bf0881d9d4372c72cb5f4c58b66efe4f08ce1c`，sourceRevision`8970637de5f116398f1d3380b6690f467dafb6f3`。第二轮只发布已复审的单行局部CSS。服务器26文件121/121、父构建、原生/主图预算与Nginx校验再次通过；主图路径12资源144569B gzip，较修复前R4的146767B略减。新增CSS没有新增依赖、请求或等待时长。

最终线上新进入及普通reload各观察了一次完整的loading=true→false：两次的加载/就绪区域均为x32、y438.59375、width1206、height489.59375，前后完全一致；均为1个iframe、preview=false。普通刷新未使用缓存清理或cache-busting参数。证据`online-loading-to-ready.json`、`online-normal-refresh.json`及`online-loading.png`、`online-final.png`在第二轮运行目录。这里证明的是本次桌面宽度下图表加载交接无位置/尺寸漂移，不推导所有设备/网络的加载耗时或整个网站零CLS。

最终发布后107份当前静态文件逐一SHA一致，前后端healthy，前端restartCount=0，后台其他服务/受保护配置未变化；14份分市场清单、28组历史月份分页及只读/缓存检查通过。详情见`verification-01.json`。没有Git提交，没有改交易/资金执行路径。临时本地预览进程与测试标签页在交付时清理，用户原有线上页保留。

用户原有窄屏线上页也已刷新确认新stage存在：宽565、高680、1个iframe、preview=false且ready；保留该页，未关闭用户原始标签页。Jev完成周期/开关/历史动作后由新的AX/DOM状态独立验证；最后原页刷新时Jev达到步骤上限但实际执行0步，随后由Codex直接reload并确认新版就绪，没有降低辅助工具的置信阈值。临时4178/4179预览只按匹配工作目录和命令行的精确PID终止。
