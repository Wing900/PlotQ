# C10 Windows 输入验收

**PASS / 声明域内最终脚本复核完成。** 初轮与最终三点/十万/百万各12项检查均通过。初轮120样本性能数据与最终ChecksOnly功能矩阵分开保存；后者不产生P95。

## 环境与保护

Windows11家庭中文版10.0.22631，i9-12900H/20逻辑处理器；surface显式使用DX12。系统枚举Intel Iris Xe（31.0.101.4502）及GameViewer Virtual Display Adapter（15.6.5.199），未把GPU计数器LUID映射到具体设备。OS只枚举一个2560×1600工作区、144DPI/scale1.5显示路径，环境含虚拟显示驱动。

Release窗口初始framebuffer960×720 physical pixels，4×MSAA，22px散点、14px命中半径。脚本使用新启动的PID和所属HWND；按下/滚轮前验证前台及鼠标下方根窗口，正常release验证Win32 capture。异常/失焦/最小化/关闭后的MouseUp在仍属测试窗口的capture内释放，或路由到PID核实、自有capture的辅助窗口，避免向失去目标的窗口发送清理输入。辅助窗口由脚本创建并销毁。

SetCursorPos移动，SendInput发送按钮/键/滚轮；窗口API执行Resize、最小化/恢复和WM_CLOSE。临时线程DPI awareness下保存与恢复物理指针，最后恢复焦点与线程上下文；未改变系统DPI、下载依赖或关闭已有演示。已有Trace目录拒绝复用，保留历史记录。请让脚本短时独占桌面。

## 最终实际 OS 矩阵

下列每项在三档规模均通过，另有ready检查，共每档12项。输入经过Win32/OS/winit，未用直接Editor调用代替；拥有者由窗口内Rust模拟。

| 检查 | 收到事件及结果 |
|---|---|
| 按下/移动/松开 | Dragging→Pending→Idle/Accepted；GetGUIThreadInfo确认鼠标capture |
| 窗外松开 | 移动至client right+24px，收到release/Pending，随后Idle/Rejected，无残留Dragging |
| 失焦 | 焦点转交自有辅助窗口，收到focus_off/Idle/Cancelled；恢复后可再捕获 |
| Resize | 拖动中改变尺寸，resize/Idle/Cancelled |
| 最小化/恢复 | 实际取消事件后恢复非零尺寸并提交Idle帧 |
| Pending滚轮 | wheel/Pending，首点投影未变，相机锁定 |
| Esc取消 | key/Idle/Cancelled |
| 迟到确认 | 取消后开始新拖动，观察实际旧回复到期；新request仍Dragging且不变 |
| Idle滚轮 | wheel/Idle，相机路径继续可用 |
| 重叠Tab | O构造重叠后Tab改变非空稳定ID |
| 拖动中关闭 | close/Idle，测试进程exit0 |

最终归档：[三点摘要](c10-data/os-input/final-3-summary.json)、[十万摘要](c10-data/os-input/final-100000-summary.json)、[百万摘要](c10-data/os-input/final-1000000-summary.json)。配套`final-*-events.csv`、`final-*-checks.csv`包含完整事件/检查，复核了19列、严格递增序号及各12项PASS。measured=0、P95=null明确表示ChecksOnly。

额外Rust适配测试覆盖scale1/1.5/2只换算一次、零视口拒绝，以及focus/resize/scale/occlusion/close清capture与MotionMailbox。ScaleFactorChanged/occlusion取消已接线并有适配测试；没有实际跨不同DPI显示器迁移证据，也未用伪造消息冒充该证据。最小化收到实际resize/focus取消，未宣称所有系统均发送occluded。

## 缺陷与恢复记录

1. 首轮真实失焦后，cursor清空且恢复时指针未移动，下一次press保持Idle。修复为独立PointerHint，仅在物理窗口原点、大小、scale一致时恢复最近hover；旧capture/preview/mailbox仍取消。视口标签改变使hint失效。无unsafe/平台FFI进入Rust核心。
2. 大场景启动曾被前台保护拦截；改为临时AttachThreadInput激活PID核实的测试窗口，随后仍严格检查。
3. 后续百万点两轮出现脚本未发送的wheel/按键/移动与超时；seq17轮捕获前首点投影311→330，press保持Idle。该轮不作受控验收。日志保留于`output/c10-interaction/os-input-final-million{,-checks}/`。
4. 授权复验出现实时读取`seq="Pending"`错误，而最终CSV完整；原读取器直接消费增长文件并接受未完成行。新增`c10_trace_reader.ps1`读取文本快照，丢弃未完成尾行；完整非法记录直接报错。每个字节截断点、LF/CRLF、引号/逗号、UTF8、缺失文件和非法完整记录回归通过，[结果](c10-data/final-trace-reader.txt)。
5. 修后最终三档矩阵全部通过，提交`9911957`。此前暂停已解除，没有删除旧失败日志，也未跳过百万规模。

## 初轮窗口延迟基线

定义：收到winit move的window_event入口Instant→surface成功提交后的Instant。保留最新待处理事件，合并后仅最新事件与frame配对；全部接收事件仍逐行记录。Trace仅显式启用，计时含其开销。

各一批，160次移动中前12个提交移动帧预热，随后取120个；nearest-rank P50第60个、P95第114个。后台负载未隔离，首次冷拾取不计入。

| 点数 | Picker | 注入间隔ms | 提交移动帧 | P50ms | P95ms | 最大ms |
|---:|---|---:|---:|---:|---:|---:|
| 3 | scan | 35 | 160 | 5.8099 | 8.3096 | 10.1556 |
| 100,000 | tiles32 | 100 | 160 | 6.8422 | 11.3727 | 15.2608 |
| 1,000,000 | tiles32 | 300 | 160 | 41.3400 | 47.0234 | 52.0011 |

初轮[三点](c10-data/os-input/3-summary.json)/[十万](c10-data/os-input/100000-summary.json)/[百万](c10-data/os-input/1000000-summary.json)，以及`*-events.csv`、`*-latency.csv`、`*-checks.csv`保留原始数据。120样本按input_seq匹配move事件并验证时间差。后续十万点批次P95为17.2545ms，未隔离后台，不能以初轮数值承诺稳定延迟；该次[摘要](c10-data/os-input/recheck-100000-summary.json)及[120样本](c10-data/os-input/recheck-100000-latency.csv)已归档。

这些是稀疏节奏下的handler→submit，不含OS投递排队、GPU执行时间或scanout，也不等于持续吞吐。不同picker/间隔不用于统一规模速度比；百万点47ms P95不能承诺60Hz。离屏update/completion、冷拾取与完全重叠另见规模报告（历史记录已归档：`reports/c10-scale-picking.md`）。

CSV的point_x/y为第一owner点投影，用于定位脚本；display_x/y/z在预览时为target预览，否则为第一owner点。它们不构成任意选中对象的业务提交日志，应结合phase/request/target阅读。

## 复跑

仓库根目录PowerShell，每次使用未用过的OutputDir；需要暂时独占指针/键盘。

```powershell
cargo build -p matplotlib-gx-core --offline --release --features gpu-text --example native3d_window
& ./tools/c10_trace_reader_tests.ps1
& ./tools/c10_window_input.ps1 -ChecksOnly -OutputDir output/c10-interaction/check-small-new
& ./tools/c10_window_input.ps1 -ChecksOnly -PointCount 100000 -MovePauseMs 100 -OutputDir output/c10-interaction/check-100k-new
& ./tools/c10_window_input.ps1 -ChecksOnly -PointCount 1000000 -MovePauseMs 300 -OutputDir output/c10-interaction/check-million-new
```

移除ChecksOnly即可采集12+120性能样本。当前脚本显式使用tiles32；初轮三点基线采用scan。跨显示器分支只在OS枚举到不同DPI时执行，未满足条件会在JSON标明缺口。
