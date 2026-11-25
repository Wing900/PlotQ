# C10：按需重绘、移动合并与有界确认队列

## 结论

**DEMAND_SCHEDULING_VERIFIED，C10 整体尚未结项。** 交付原生窗口按需请求帧、拖点移动单槽合并和 Rust 拥有者模拟队列上界。延迟确认不再依赖持续绘制；输入事件与实际 source 上传分离。

计划：[C10 Demand Scheduling](../docs/superpowers/plans/2026-11-25-c10-demand-scheduling.md)。前置：[固定拓扑局部上传](c10-local-upload.md)。

## 改动边界

- 核心新增 `interaction::MotionMailbox`：只保存最新一份有限物理像素坐标，常量存储；诊断记录接受、覆盖、消费及取消丢弃次数。它不保存 press/release，也不吞掉滚轮增量。
- `Demo::queue_motion` 在拖点时覆盖待处理坐标，`flush_motion` 在绘制前消费；松手前强制消费，再发出提案。取消、相关源更新及新捕获清理旧坐标，避免上一轮拖动污染下一轮。
- `CursorMoved` 不再直接调用 GPU upload。点编辑和高亮变更在 RedrawRequested 中执行一次 shadow diff 和局部上传。相机拖动/滚轮仍按每个事件更新轻量 CPU 状态，但绘制合并到帧。离散 CSV R 重载保留原有事务性 install 路径，没有改成异步文件读取。
- 新增窗口示例内的纯策略 `FrameGate`：同一帧最多一个应用 redraw 请求；无脏状态/动画时 Wait；有确认或重试期限时 WaitUntil。显式动画、CSV smoke 和 soak 驱动仍持续请求帧。
- `about_to_wait` 处理到期拥有者模拟结果并安排唤醒；GPU 绘制留在 RedrawRequested。忽略的旧结果不标记 dirty，不单独触发新帧。
- 非零目标取帧 Skipped 时，应用重试等待至少 16 ms；零尺寸或遮挡停止应用绘制请求，保留 dirty 状态和确认计时，恢复时请求帧。外部 OS exposure redraw 仍被处理，未承诺 OS 永远不发送 redraw。
- 模拟确认队列最多 **8** 项，含已经取消但尚未到期的请求。满载时取消新释放的本地预览并报告背压，不丢弃已有项，不留下无法确认的 Pending。队列按期限排序；峰值和拒绝数可查询。
- 普通 smoke watchdog 15 秒；soak watchdog 为获准 soak 秒数 +15 秒，避免截断原有 60 秒等长测。

本机 API 依据为固定依赖 winit 0.30.12 的 `event_loop.rs::ControlFlow` 和 `application.rs::about_to_wait` 注释：等待线程直到输入/期限，实际渲染响应 RedrawRequested。本轮未安装或下载依赖。

## 验证结果

| 项目 | 结果 |
|---|---|
| 无 GPU lib | 17/17（含新增 MotionMailbox 3 项） |
| native3d_window 示例 | 23/23（输入、队列、重叠、方向及策略） |
| 相机合同 | 5/5 |
| 真实 GPU 合同 | 10/10 |
| all-features check | 通过 |
| 无 GPU 核心严格 Clippy | 通过 |
| DX12 debug picking smoke | 两轮通过 |
| CSV 128→256 同窗 smoke | 通过 |
| CSV 10 秒短 soak | 通过，程序计数 585 次提交、4 次反复替换 |

共 **55 项不同测试通过**。全 GPU 严格 Clippy 的上轮未关闭项继续保留；本轮不宣称该检查通过。

### 真实窗口观察

两轮 picking smoke 都完成：

1. 控制器注入 1,000 个移动坐标，合并 999 次、消费 1 次。对应端点帧仍只写 scatter 32 bytes + line 16 bytes；索引和 uniform 独立记录，资源创建为零。
2. 在停止持续重绘后，事件循环按确认期限唤醒并绘制拥有者修正。日志观察 **600.4 ms**，包含预设 600 ms 延迟，只是定时器观察，不代表输入到显示延迟。
3. 确认显示后，受控空闲区间 **至少 350 ms** 内，主窗口提交计数不变、应用 redraw 请求计数不变，data line/scatter 全部 transfer/resource counters 不变。

这证明该受控区间内应用未继续提交或上传；未测 CPU 利用率、功耗、scanout 或后台其他进程的 GPU 工作。额外 OS exposure/用户输入会使受控空闲断言失效，烟测通过不构成任意桌面条件下的永恒零帧保证。

### 确定性策略/状态测试

- 最后一份坐标在下一帧之前松手时仍进入提案。
- 取消丢弃待消费移动，新拖动不会重放旧坐标。
- 8 项已取消队列满载，第 9 个新编辑本地取消；到期排空后可再次接受。
- 人工非单调时间戳仍按最早期限处理，不堵住较早结果。
- 忽略旧确认不要求一帧；相同 dirty 重复请求合并。
- 动画停止、零尺寸恢复、Skipped 16 ms 退避、确认与重试最早期限、15/75/3615 秒 watchdog 预算正确。

上界与背压由确定性控制器测试验收；常规真实窗口 smoke 队列峰值为 1、拒绝为 0，未将它冒充真实 OS 高频取消压测。Skipped 退避/零尺寸 gate 通过纯策略测试，窗口烟测另保留渲染器 suspend/resize 验证，未注入完整 SurfaceLost/OS 最小化故障矩阵。

## 文件及复跑

- 核心：`src-core/gx-engine/src/interaction/{motion,motion_tests}.rs`
- 宿主：`examples/native3d_window.rs`、`native3d_window/{scheduling,picking,picking_tests}.rs`
- 证据：`output/c10-interaction/demand-{red,window-red,core-tests,window-tests,window-smoke,gpu-regression,csv-smoke,short-soak}.log`

```bash
cargo test -p matplotlib-gx-core --offline --lib
cargo test -p matplotlib-gx-core --offline --features gpu-text --example native3d_window
cargo run -p matplotlib-gx-core --offline --features gpu-text --example native3d_window -- --picking --smoke
cargo run -p matplotlib-gx-core --offline --features gpu-text --example native3d_window -- --smoke --data output/c09-native/points-a.csv --smoke-update output/c09-native/points-b.csv --soak-seconds 10
```

## 开放项

百万点拾取和 P95 端到端延迟、通用共享数据关系、透视拖动、完整真实鼠标/失焦/DPI/关闭矩阵、跨进程拥有者、Python 产品接入、GPU residency 长测仍开放。此队列只约束 Rust 示例的模拟拥有者，不代表未来 Python/IPC 的容量协议已完成。

指针移动仍可触发 hover 重绘，即使最终候选不变；本轮没有声称最少可见帧数或减少 OS 输入事件数。保留原有用户演示进程及无关文字实验，没有覆盖正在运行的 release 演示。

下一阶段按 C10.6 逐级放大拾取规模，实测选择 CPU 扫描/索引或 GPU 拾取路线；不将单槽输入成本外推为百万点交互整帧成本。
