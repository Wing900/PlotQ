# Complete Chart Frame

## 交互窗口

```powershell
cargo run --release --manifest-path experiments/2026-11-16-chart-frame/Cargo.toml --bin interactive
```

左键拖动平移，滚轮以视图中心缩放，Space 切换动画，R 重置，Esc 关闭。三条 2048 点曲线随数据范围采样；超出 Y 范围的样本以 NaN 分段，属于此玩具的裁剪近似。窗口尺寸小于 240×200 暂停绘制。当前 DPI 固定 100。

标题 FPS 是当前 Present Mode 下的实际提交帧率。窗口宿主调用 `set_vsync(false)`，优先 Immediate，其次 Mailbox，不支持时显式报错；默认产品构造仍是 Fifo。实际模式打印到 stderr 的 `PRESENT_MODE=` 行。因此 FPS 口径取决于实际模式：Immediate 下是提交速率，Fifo 下受显示器刷新率限制。CPU frame 包含布局更新（发生时）、文字准备、绘制编码、Acquire 与 Present，不是 GPU Timestamp。稳定帧复用 Scene，交互时更新 Line2D Revision，禁止相同 ID/Revision 替换数据。

### SF01 窗口观察

最小化/恢复依赖窗口管理器，只能人工触发。设置 `GX_SF01_TRACE` 后，宿主把每次 resize 与每次重绘各记一行 JSON，记录窗口尺寸、常驻文字目标尺寸、二者是否相等、以及累计跳过帧数；F9 或关闭窗口时落盘。

```powershell
$env:GX_SF01_TRACE="output/2026-11-17/c05-c06-closure-160937/sf01/trace.jsonl"
cargo run --release --manifest-path experiments/2026-11-16-chart-frame/Cargo.toml --bin interactive
```

操作顺序：等首帧稳定 → 最小化 → 等 2 秒 → 恢复 → 拖动窗口边缘改变尺寸一次 → 关闭窗口。然后检查：

- 最小化期间 `window_after` 变为 `[0,0]` 或极小值，`text_after` 保持最后一次真实尺寸；
- 恢复后 `text_matches_window` 全部为 `true`；
- `skipped` 单调不减，且只在跳帧时增加。

当前交互宿主是实验代码，未执行自动事件回归，不替代正式交互验收。

2026-11-16 人工预览确认 Immediate 启动成功，一次静止窗口观察约 1564 提交 FPS / 0.60 ms CPU frame；这是瞬时观察，未构成统计性能验收，也未代表屏幕实际刷新率。

使用真实 TextService 测量、C05 ChartLayoutSolver、ChartTextAdapter、C06 Batch Transaction 与 Ordered MSAA Offscreen Frame。固定 DejaVuSans 文件及 SHA-256；800×600 / 100 DPI。

示例包含曲线、Spines、Ticks、Title、X/Y Axis Names（Y 名称 90°）。`--offset` 使用大坐标以触发 Formatter Offset。

授权运行后，从仓库根执行（输出目录须预先存在，PNG 必须为新文件）：

```powershell
cargo run --release --manifest-path experiments/2026-11-16-chart-frame/Cargo.toml -- output/chart.png
cargo run --release --manifest-path experiments/2026-11-16-chart-frame/Cargo.toml -- output/chart-offset.png --offset
```

程序在绘制端点后显式 Readback 并输出 PNG；打印 Submit、Label、Glyph 计数。窗口宿主可以调用 `SurfaceRenderer::prepare_depth_text_batch` 与 `draw_frame_depth_with_text_batch`；窗口生命周期仍归宿主。

已授权运行普通与 Offset 图，证据见 `output/2026-11-16/chart-frame-final/` 和 `chart-frame-offset/`。静态测速由 `--bench` 提供：20 帧预热、100 帧静态绘制，分别记录 CPU Submit 与 Submission Completion，排除 Readback。`--bench` 只在 `main` 二进制上存在，`interactive` 没有测速入口。完整性能矩阵（冷布局、数据更新、平移缩放、Resize、DPI、标签规模）尚未建立。Agg 对照脚本：

```powershell
.venv-baseline/Scripts/python.exe experiments/2026-11-16-chart-frame/compare_agg.py output/2026-11-16/chart-frame-final --bench
```

当前未提供完整图像或性能验收 PASS。图像阈值、自动交互矩阵与完整性能矩阵均待补；详细端点与剩余验证见 `reports/2026-11-16-chart-frame-integration.md` 与 `reports/2026-11-17-c05-c06-closure.md`。
