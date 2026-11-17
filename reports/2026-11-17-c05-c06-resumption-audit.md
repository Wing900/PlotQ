# C05 / C06 中断恢复核对

日期：2026-11-17。方式：只读源码、Git 历史与既有产物；本轮仅新增此报告，未构建、未启动测试、GPU、窗口或测速。

后续派发入口：[C05/C06 基础切片收尾执行任务书](../docx/29-c05-c06-closure-execution.md)。执行助手按 A–E 顺序推进；2026-11-17 用户已明确授权运行验证，组 1–组 3 与组 5 已执行。

## 本轮收尾记录

收尾执行已按 [任务书](../docx/29-c05-c06-closure-execution.md) 的 A–E 顺序推进，记录目录 `output/2026-11-17/c05-c06-closure-160937/`，结论见 [C05/C06 收尾执行报告](2026-11-17-c05-c06-closure.md)。

2026-11-17 获得运行授权后已执行。当前判定 `REVIEW_REQUIRED`。23 项清单：19 项 `PASS`、2 项 `MANUAL_REQUIRED`（`SF01`/`SF02`，需真实窗口）、1 项 `BLOCKED`（`SC01`，`gpu_fill_contract` 属 Fill/Image 轮次）、1 项 `DIFF`（`OR01`，残余差异全部为 ink）。

组 1 CPU 契约 175 项全过；组 2 T3 GPU 31 项、`gpu_image` 28 项（5 项 DX12 门控）通过；组 3 oracle 四步跑通，`compare` 结论 `DIFF`，0 `structure_fail`。非 ink 字段（identity、`style_key`、metrics、`glyph_id`、`face_index`、`advance`、位置、bucket、`faces`、`used_fallback`）全部一致。

本轮修复了一处产品缺陷：空字符串行盒被均分（`text/service.rs` 的 `runs == 0` 是死代码，改为 `glyphs.is_empty()`）。

## 当前判定

`INTEGRATED / PREVIEW_MEASURED / FULL_ACCEPTANCE_PENDING`

C05/C06 基础图表切片已集成，已有普通图、大坐标 Offset 图与人工窗口预览记录。完整验收尚未闭合；GX-T 的 T4–T6 仍为后续工作。需要分别维护功能、验收、性能阶段状态。

核对基准：HEAD `170cc75`，另有 Fill/Image 产品接入等大量未提交改动。本轮未修改或恢复这些改动。历史测试与性能数字仅引用既有记录，不能代替当前工作树验证。

## 已落地，勿按旧阻塞报告重复开发

| 项目 | 当前落点 |
|---|---|
| 联合 X/Y 布局、最终 Placement 与标签 Anchor | `solve/axes/layout/assembly.rs`、`axis_work.rs`、`chart.rs` |
| Title / Axis Name / Formatter Offset 的 Placement | `solve/axes/layout/assembly/furniture.rs`、`ChartAxisLayout::offset_text_slot` |
| 稳定标签身份、权威 Generation Registry | `render/chart/text.rs`、`render/primitives/text/identity/registry.rs` |
| Alignment、Visibility、Clip、Quarter-turn Rotation | `render/primitives/text/identity.rs`、`clip.rs`、`rotation.rs`、`batch.rs` |
| Prepare / Encode / Commit 协议 | `TextBatchTransaction` 与 Backend 帧编排 |
| Offscreen / Surface 文字帧入口 | 两类 Backend 的 `text.rs` 与有序帧入口 |
| 拖动、缩放、动画实验宿主 | `experiments/2026-11-16-chart-frame/src/interactive.rs`、`scene.rs` |

关键提交：`072b885` 集成布局与文字协议；`2a3164c` 补齐标签 Placement 和文字帧；`207205a` 添加交互宿主；`46e4b20` 提供非 VSync 预览模式。

`2026-11-16-c05-c06-integration.md` 的 MissingOffsetPlacement、Clip、Y 名称旋转、Surface 待接线描述已被后续实现覆盖。任意角度旋转仍未实现；当前支持 90°、180°、270°。

## 真正待收尾项

### 1. 基础切片验收闭环

- 为当前源码建立 C05/C06 完整联合验收记录，覆盖反向轴、Pan/Zoom、Resize、小窗口、DPI/字号、中文、Offset 与边距降级。
- 对 Quarter-turn Pivot、Glyph Bearing、半透明文字及 Clip 边缘完成图像审核；阈值仍待冻结。
- 验证 Surface 最小化/恢复、尺寸变更、跳帧与失败后的重试，保留实际事件和资源证据。
- C06 独立 `experiments/2026-11-16-c06-text/` 已有输入、Oracle、Candidate、Comparator；其 README 记录执行仍为 NOT_RUN。完整 Chart 预览不能代替独立文字度量对照。
- 当前未提交的混合 Scene 接口已提供 `draw_scene_depth_with_text_batch`；与 Fill/Image 共帧的文字集成仍需按当前源码验证。文字当前采用最终 Overlay，任意 Primitive/Text 交错排序没有形成通用契约。

### 2. GX-T 性能与资源阶段

- T1/T2 已有实现与历史定向验证；T3 有 v3 冷热帧、完成延迟及有界批次测量。不能继续沿用“全部 NOT_RUN”的初始规格状态。
- T3 仍缺 R1.3 所需同端点纯曲线基线、标签规模扩展等证据；Atlas 字节不可观察字段保留 `None`。进入 T4 前先核对并闭合阶段闸门。
- T4：持久 Glyph Instance、Label Transform 增量上传、Atlas 引用及在途安全。现有稳定 Label ID 和 Shape 复用不能证明稳定帧零实例重建/零上传；当前仍每帧执行 glyphon Prepare。
- T5：数字快速路径尚待实现及与通用整形路径对照。
- T6：Atlas / CPU 缓存预算、淘汰与重入策略尚待实现及资源验收。

### 3. 文档与交接

- README 的 GX-T 段仍写样式键和最终颜色目标待修正；后续报告与源码已有修正。
- `docx/20-gx-t-text-and-layout-plan.md` 的初始 T1–T6 状态需增加当前阶段表，保留原始规格作为历史。
- Chart 实验 README 同时出现 Fifo、非 VSync，以及“未实现性能测量”和已提供 `--bench` 的描述，需要统一。
- Chart 集成报告记录 Surface 仅静态接线；后续实验 README 已记录人工窗口预览。应更新为“人工预览已有，完整自动交互矩阵待验收”。

## 既有证据位置

- `output/2026-11-16/chart-frame-final/`：11 个文件，包含 GX/Agg PNG、对照说明、双方 Bench JSON、窗口日志。
- `output/2026-11-16/chart-frame-offset/`：5 个文件，包含 GX/Agg PNG 与对照说明。
- `reports/2026-11-16-chart-frame-integration.md`：静态帧完成 p50 0.5887 ms 的历史记录；GX 复用已生成 Layout / Request，排除冷布局、更新和交互，无法外推完整动态图表性能。
- `reports/2026-11-15-gx-t3-glyphon-baseline.md`：T3 v3 端点修订与剩余闸门。

本轮确认文件存在，未重新执行生成过程，也未据此授予当前工作树 PASS。

## 建议接续顺序

1. 统一当前状态入口和联合验收清单，按模块区分既有代码与真正缺失能力。
2. 收口基础 C05/C06 切片的图像、交互、资源与独立 Oracle 证据；运行需用户明确要求。
3. 闭合 T3 剩余性能闸门，再推进 T4。持久文字实现复用现有 Chart Adapter / Primitive / Backend 边界，避免并建一套布局或文字系统。
4. 依次推进 T5、T6，分别报告收益、限制和未完成项。

基础切片验收与 T4–T6 优化分别收口，保持 C05/C06 与 GX-T 阶段口径清晰。
