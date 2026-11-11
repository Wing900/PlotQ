# 窗口 present 路径：一致性与速度诊断

日期：2026-11-11。范围：GX 窗口直显路径（`SurfaceRenderer` + `gx-window-demo`），应用不做 CPU 像素读回。结果用于性能诊断，不是验收结论。

## 1. 问题

新内核用 `get_current_texture → stroke.submit → queue.present` 直接显示，删除了离屏 readback。需要回答两件事：

1. 画面是否仍然正确：出图、动画、resize、最小化恢复。
2. CPU 帧时间是否改善，是否还出现此前 3–8 ms 的 readback/fence 停顿。

## 2. 被测路径

- `src-core/gx-engine/src/render/surface.rs`：`SurfaceRenderer`，`PresentMode::Fifo`，4× MSAA，无 readback。
- `src-core/gx-engine/src/render/stroke.rs`：共享描边提交；记录 pack、write_buffer、queue.submit。
- `experiments/gx-window-demo`：1000×700、240 点动画；新增 `--bench N` 与 `--points N` 诊断入口。
- `SurfaceRenderer::draw_timed`：仅测量用，返回 acquire、pack/write/submit、present、total；默认 `draw` 路径不返回 timing。

## 3. 证据目录

`output/2026-11-11/101059-surface-present/`

- `run.json`：命令、源码哈希、环境、正式测试状态。
- `raw/bench-240-1.log`、`raw/bench-240-2.log`、`raw/bench-16384-1.log`、`raw/bench-16384-2.log`。
- `verify/verify.log` 与截图：外部屏幕捕获。
- `analysis.json`、`summary.md`：派生统计。

命令：

```text
cargo build --release -p gx-window-demo --locked
gx-window-demo.exe --bench 300 --points 240
gx-window-demo.exe --bench 300 --points 16384
powershell.exe -File experiments/gx-window-demo/verify-window.ps1 -Exe ...\gx-window-demo.exe -OutDir ...\verify
python experiments/gx-window-demo/analyze_bench.py output/2026-11-11/101059-surface-present
```

## 4. 一致性

`verify-window.ps1` 用外部屏幕捕获，不经过应用 readback：

| 检查 | 结果 |
|---|---:|
| 初始客户区 | 978×644 |
| 初始暗像素 | 6989 |
| 动画变化像素 | 15117 |
| resize 后客户区 | 738×484 |
| resize 后暗像素 | 5303 |
| 最小化观察 | True |
| 恢复观察 | True |
| 恢复后暗像素 | 4516 |

线可见，动画前后画面有变化，resize 生效，最小化暂停、恢复继续绘制。该检查是外部截图一致性，不是像素级 Baseline 验收。

## 5. 速度

每个点数量两轮 300 帧；窗口 1000×700、4× MSAA、Fifo。`cpu_active` 为 update + geometry + pack + write + queue.submit + present，不含 `acquire` 的 vsync 等待。单位 ms。

| 点数 | 中位 FPS | acquire p50/p95 | CPU active p50/p95 |
|---:|---:|---:|---:|
| 240 | 60.00 | 15.194 / 15.973 | 1.245 / 3.085 |
| 16,384 | 60.13 | 11.739 / 13.515 | 4.518 / 7.702 |

分段中位（两轮范围）：

| 点数 | update | geometry | pack | write | queue.submit | present |
|---:|---:|---:|---:|---:|---:|---:|
| 240 | 0.006–0.007 | 0.024–0.028 | 0.009 | 0.487–0.623 | 0.461–0.473 | 0.170–0.193 |
| 16,384 | 0.310–0.362 | 1.068–1.303 | 0.951–1.082 | 0.960–0.975 | 0.790–0.827 | 0.204–0.205 |

## 6. 结论

- **一致性通过**：窗口出图、动画、resize、最小化恢复均被外部捕获确认。
- **速度**：两个规模都维持约 60 FPS；`acquire` 的 11.7–15.2 ms 是 Fifo 等 vsync，不是 CPU 计算。
- CPU 活跃段 p95 为 3.085 ms（240 点）与 7.702 ms（16,384 点），均低于 16.7 ms 的显示间隔，没有出现此前离屏 readback 的 3–8 ms 停顿。
- 这不是与离屏 readback 的严格 A/B：旧数据为 640×480、128/16,384 点，本 run 为 1000×700、240/16,384 点。旧路径 p95 3.9/6.6 ms 中含 3–4 ms readback/fence 等待；新路径的 CPU 活跃时间不含该等待。
- Fifo 把可观察 FPS 锁在刷新率。若要看 60 FPS 以上的原始吞吐，需要 Immediate/Mailbox 或关闭 vsync，并单独定义呈现语义。
- 正式测试：NOT_RUN；本报告是诊断，不构成性能或图像验收。

## 7. 未完成项与下一步

- 未做与离屏 readback 的同画布、同点数严格配对；需要时增加同网格的 present/readback 对照。
- Surface 路径尚未接入 GPU timestamp；当前只有 CPU 分段与 Fifo 帧节奏。
- 未测 Immediate/Mailbox、帧在飞数量、掉帧与呈现延迟反馈。
- 未做窗口遮挡、设备丢失、长时间稳定性和多窗口隔离。

## 8. 严格同条件对照（后续补充）

同一 1000×700 画布、同一生成 mesh、4× MSAA、每轮 300 帧；测试内同时跑旧离屏 readback（仅测试基线）和新窗口 present。每点数两轮，取中位。单位 ms。

| 点数 | 旧总时间 p50/p95 | 旧 readback 等待 p50/p95 | 新 CPU 活跃 p50/p95 | 旧总时间 − 新活跃 p50/p95 |
|---:|---:|---:|---:|---:|
| 240 | 3.764 / 6.215 | 1.551 / 4.362 | 1.312 / 2.713 | 2.397 / 4.994 |
| 16,384 | 3.870 / 6.895 | 1.073 / 2.981 | 3.077 / 4.553 | 1.097 / 3.742 |

新 `CPU 活跃` 为 pack + write + submit + present，不含 `acquire` 的 Fifo/vsync 等待；旧总时间含 draw + readback prepare + wait + copy。结论：同条件下，新 present 路径的 CPU 相关时间更短，主要收益来自去掉 readback 等待；16,384 点的工作量本身与旧路径接近，旧路径叠加 readback 后总时间更高。FPS 仍受 Fifo 限制在刷新率，本对照测的是 CPU 相关时间，不是 60 FPS 以上的吞吐。

证据：`output/2026-11-11/103519-surface-compare/`。
