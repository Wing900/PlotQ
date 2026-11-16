# Complete Chart Frame

## 交互窗口

```powershell
cargo run --release --manifest-path experiments/2026-11-16-chart-frame/Cargo.toml --bin interactive
```

左键拖动平移，滚轮以视图中心缩放，Space 切换动画，R 重置，Esc 关闭。三条 2048 点曲线随数据范围采样；超出 Y 范围的样本以 NaN 分段，属于此玩具的裁剪近似。窗口尺寸小于 240×200 暂停绘制。当前 DPI 固定 100。

标题 FPS 是 Fifo/VSync 下实际提交帧率；CPU frame 包含布局更新（发生时）、文字准备、绘制编码、Acquire 与 Present，不是 GPU Timestamp。稳定帧复用 Scene，交互时更新 Line2D Revision，禁止相同 ID/Revision 替换数据。

当前交互宿主是实验代码，未执行自动事件回归，不替代正式交互验收。

窗口启动调用 `SurfaceRenderer::set_vsync(false)`，优先 Immediate，其次 Mailbox；不支持时显式报错。默认产品构造仍为 Fifo。实际模式写入 stderr。2026-11-16 人工预览确认 Immediate 启动成功，一次静止窗口观察约 1564 提交 FPS / 0.60 ms CPU frame；这是瞬时观察，未构成统计性能验收，也未代表屏幕实际刷新率。

使用真实 TextService 测量、C05 ChartLayoutSolver、ChartTextAdapter、C06 Batch Transaction 与 Ordered MSAA Offscreen Frame。固定 DejaVuSans 文件及 SHA-256；800×600 / 100 DPI。

示例包含曲线、Spines、Ticks、Title、X/Y Axis Names（Y 名称 90°）。`--offset` 使用大坐标以触发 Formatter Offset。

授权运行后，从仓库根执行（输出目录须预先存在，PNG 必须为新文件）：

```powershell
cargo run --release --manifest-path experiments/2026-11-16-chart-frame/Cargo.toml -- output/chart.png
cargo run --release --manifest-path experiments/2026-11-16-chart-frame/Cargo.toml -- output/chart-offset.png --offset
```

程序在绘制端点后显式 Readback 并输出 PNG；打印 Submit、Label、Glyph 计数。未实现自动截图或性能测量。窗口宿主可以调用 `SurfaceRenderer::prepare_depth_text_batch` 与 `draw_frame_depth_with_text_batch`；窗口生命周期仍归宿主。

已授权运行普通与 Offset 图，证据见 `output/2026-11-16/chart-frame-final/` 和 `chart-frame-offset/`。`--bench` 执行 20 帧预热、100 帧静态绘制，分别记录 CPU Submit 与 Submission Completion，排除 Readback。Agg 对照脚本：

```powershell
.venv-baseline/Scripts/python.exe experiments/2026-11-16-chart-frame/compare_agg.py output/2026-11-16/chart-frame-final --bench
```

当前未提供完整图像或性能验收 PASS。详细端点与剩余验证见 `reports/2026-11-16-chart-frame-integration.md`。
