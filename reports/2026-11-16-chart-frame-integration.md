# 完整 Chart Frame 接入

状态：OFFSCREEN_PREVIEW_MEASURED / FULL_ACCEPTANCE_PENDING。

## 最终收口更新

用户随后授权真实出图与性能对照，已运行普通图与大坐标 Offset 图。原始预览暴露的轴名称重叠、名称间距与范围外刻度问题已修复：名称消费最终可见 Label Bounds；范围外 Tick 保留身份，Geometry/Label 均不绘制。

解耦：`assembly/furniture.rs` 独立持有 Title/Axis Name/Offset Slot Placement；`text/identity/registry.rs` 独立持有 Slot Generation。未扩展 Fill，临时 Fill 任务书已撤下。

证据：

```text
output/2026-11-16/chart-frame-preview/  # 修复前，保留作对照
output/2026-11-16/chart-frame-fixed/    # 初次修复图
output/2026-11-16/chart-frame-final/    # 修复图与静态测速
output/2026-11-16/chart-frame-offset/   # 大坐标 Offset 图
```

静态 Release 帧，20 帧预热、100 帧样本：

| 端点 | p50 ms | p95 ms |
|---|---:|---:|
| GX Text Prepare + Stroke/Text Encode + Submit | 0.2279 | 0.3333 |
| GX 上述端点至精确 Submission 完成 | 0.5887 | 1.6483 |
| Agg canvas.draw | 14.7049 | 18.0782 |

GX 复用已生成 ChartLayout、TextBatchRequest 与静态点；含每帧 TextBatchRequest Clone 和 glyphon Prepare。Agg 重用 Figure 并调用 canvas.draw。两边均无计时内 Readback/PNG。此项是两种引擎的静态重绘成本，未包含 GX 冷布局、数据更新、平移缩放，也没有 GPU Timestamp。单轮初步测量，未冻结性能门槛，不据此声明完整产品加速倍数。

两张比较图共享字体、DPI、数据和 GX 最终 Plot Rect，分别使用各引擎的 Label Placement。视觉检查确认重叠和越界刻度已消失；MSAA4 与 Agg AA 边缘仍有可见差异。没有批准图像阈值。

前轮测试编译遗留问题已修正：Frame Plan 私有状态回归迁入 Plan 子模块；Upload Trace 设备无关测试入口限制为父模块可见。全部核心测试 target 静态编译通过，未执行单元测试。

Surface 仅完成静态接线，窗口运行、Resize、中文、反向坐标和完整交互矩阵仍待验证。C04/C05/C06 当前范围尚未宣布正式 PASS。

## 实现

- 保留并修正工兵 OffsetTextSlot 与 Clip 实现；Clip 使用 GX 自有 TextBounds，避免设备无关 Feature 引用 glyphon。
- Quarter-turn Rotation 经 glyphon 0.12 公共 CustomGlyph / prepare_with_custom 接入同一个 TextAtlas；旋转后的 Bitmap 为缓存派生产物。支持 90°、180°、270°；其他角度仍 Typed Reject。
- Label Pen Origin 围绕 C05 Anchor 旋转，Bitmap Quad 包含 Glyph Y Offset。
- 旋转文字使用空 Cosmic Buffer，防止原始文字与 Custom Glyph 重复绘制。
- Surface 持有持久 TextResources，Resize 更新 Viewport；Text Pass 在 Depth Resolve 后、Present Bridge 前编码，Frame 仅 Submit 一次。
- 新增完整 Chart 示例源码：`experiments/2026-11-16-chart-frame/`，包含普通与大坐标 Offset 两个输入。

## 参考

旋转 Bitmap 使用标准 Quarter-turn 索引变换。Atlas 集成直接参照本机锁定 glyphon 0.12.0 的 `custom_glyph.rs`、`text_render.rs` 公共 API。未复制第三方实现代码。Glyph Raster 复用 GX TextService / Swash。

## 初始接线阶段记录（后续更新见上）

- 产品 gpu-text + experimental-depth cargo check：通过。
- 产品 gpu + text cargo check：通过。
- 严格产品 Clippy：通过。
- 完整 Chart 示例 cargo check：通过。
- C05 / C06 定向测试源码 cargo check：通过；未执行。
- 全部测试源码编译暴露既有 Stroke frame 私有字段、缺失 import 与 Upload trace 方法可见性错误；独立于本轮文字接线，尚未修复。

遵守用户约束，未执行 cargo test、GPU、图像与性能实验。尚无最终 PNG 或窗口截图，不能声明视觉验收通过。Surface 公共接线完成；窗口示例宿主和自动截图尚未补齐。

## 修订（2026-11-17）

已有人工窗口预览，自动交互验收待补。`--bench` 只存在于主二进制，没有交互式 bench；此前"未实现自动截图或性能测量"的说法已过期，静态 Release 帧数据见上表。

最小化/还原（`SF01`）需要人工观察，自动化无法替代，在 C05/C06 收尾清单中标记 `MANUAL_REQUIRED`。自动化交互矩阵仍未建立。

本轮收尾记录：`output/2026-11-17/c05-c06-closure-160937/`，结论见 `reports/2026-11-17-c05-c06-closure.md`。

2026-11-17 获得运行授权后，组 1 CPU 契约 175 项、组 2 T3 GPU 31 项与 `gpu_image` 28 项均通过；`gpu_fill_contract` 因 Fill/Image 轮次未完成的 `SceneFrame` 改动无法编译，`SC01`（文字与 Fill/Image 同帧）标记 `BLOCKED`。窗口交互仍需一次人工会话。

## 后续验证

明确授权后运行示例，检查 Y 名称 Pivot、Offset 位置、Glyph Bearing、半透明 Clip 边缘。Quarter-turn Mask 缓存沿用 Glyph Identity；连续角度、自有 GPU Transform / T4 持久实例仍属后续任务。
