# C06 R2 产品协议静态复审

日期：2026-11-16  
判定：`CORRECTION_REQUIRED`。  
本轮没有启动构建、测试、GPU、图像或性能实验。

## 可保留

- CPU/GPU Feature Gate 分层。
- `TextLabelSpec`、`TextBatchRequest`、`PreparedTextBatch` 的模块位置。
- `AxisTextPlacement` 作为 Solve 与 Render 之间的中立协议。
- Shape Cache Key 继续复用 `ShapedText::style()`。
- `HashSet` 去重与真实 skipped 统计。
- Oracle/Comparator 设施。
- Atlas 不可观察指标继续返回 `None`。

## P0-1：Registry 槽位复用会产生相同 ID

当前 `TextLabelRegistry` 只保存：

```text
next_slot
free_slots
```

回收槽位后，`allocate()` 总是返回 `generation=0`。因此：

```text
old = {slot: 3, generation: 0}
retire(old)
new = allocate() -> {slot: 3, generation: 0}
```

旧句柄与新对象完全相同。`refresh()` 只计算返回值，没有更新 Registry 权威状态；重复 retire 也会把同一 Slot 多次放入 Free List。

修正：Registry 必须持有每个 Slot 的 Generation 与 Occupied 状态。Allocate/Refresh/Retire 验证当前句柄；复用前递增 Generation；过期、重复回收和未知 Slot 返回 Typed Error。Generation 溢出必须有明确策略，禁止静默回到旧值。

## P0-2：每帧重新分配 ID，稳定身份协议失效

`AxisTextPlacement::into_batch_request()` 当前对每个标签调用 `registry.allocate()`。同一稳定图表每帧都会生成新 Slot，Resident Cache 无法复用，Registry 持续增长。

修正：

- `TickLabelPlacement` 与 `NamedLabelPlacement` 直接携带由集成人解析好的 `TextLabelId`。
- `into_batch_request()` 只转换 Placement，禁止分配身份。
- 集成人使用持久映射：`TickKey -> TextLabelId`。
- Title/XName/YName/Offset 使用稳定 Role Key。
- 标签离场时显式 Retire；内容或 Style 改变时 Refresh。

## P0-3：Alignment 字段未参与坐标转换

`TickHorizontalAlign` 和 `TickVerticalAlign` 目前只存储，`into_batch_request()` 直接把 `anchor_x_px` 当作 Pen Start，把 `baseline_px` 当作 Baseline。

C05 的 Anchor 语义包括 Center、Right、Top、CenterBaseline。忽略 Alignment 会让：

- X Tick 的 Center 对齐偏移半个文字宽度。
- 左 Y Tick 的 Right 对齐整体右移一个 Advance。
- Y Tick 的 CenterBaseline 产生错误垂直位置。

修正：建立唯一 `resolve_pen_origin(anchor, align, metrics)`：

- 水平使用 `advance_px` 或已经批准的 Ink/Advance 规则。
- 垂直按 C05 `VerticalAlign` 的精确定义转换为 Baseline。
- 结果再交给 `GlyphonPlacement::from_gx_baseline`。
- 增加 Left/Center/Right 与 Top/Center/CenterBaseline/Baseline/Bottom 的契约测试。

## P0-4：Commit 发生在 Encode 之前

当前 `commit()` 返回 `(PreparedTextBatch[Resident], TextOverlay)`，调用方随后才 Encode。Encode 失败时，Metadata 已经宣称 Resident。

修正状态机：

```text
new
  -> prepare [Pending]
  -> encode_into
  -> commit_after_encode [Resident]

任一步失败
  -> abort [Aborted]
```

`TextOverlay` 在 Transaction 内保持所有权，直到 Encode 成功。Commit 只发布元数据。Prepare 对 Glyphon Cache/Atlas 的单调副作用允许保留，但文档必须写清：Abort 撤销逻辑批量发布，不回滚已经进入共享 Glyph Cache 的无害缓存项。

## P1：Rotation、Clip、Painter Rank 与 Visibility 缺失

任务协议要求这些字段明确存在。当前类型没有 Rotation、Clip、Painter Rank、Visibility。

首版可采用：

- `rotation_degrees == 0` 才接受，其他值返回 `UnsupportedRotation`。
- Visibility=false 的标签不进入 Batch。
- Clip 与 Painter Rank 进入 `TextLabelSpec`，为后续 Barrier/Ordered Draw 提供身份。
- 单一全目标 Clip 也必须显式表达，避免未来 ABI 破坏。

## P1：测试 Target 门控过宽

`c06_text_primitives_contract` 标称 CPU-only，却要求 `features=["gpu", "text"]`。设备无关协议测试应只要求 `text`；GPU Transaction 另建 `gpu-text` Target，真实设备项继续 Gate。

## 交付缺口

缺少：

```text
tmp/c05-c06-parallel/c06/handoff.md
tmp/c05-c06-parallel/c06/review-notes.md
```

报告已经存在，但需要在 R3 后更新状态机、Registry 和限制说明。

## 集成条件

以下条件满足后进入主审集成：

1. 旧 ID 无法访问复用 Slot。
2. Stable Frame 沿用相同 ID。
3. Alignment 真正决定 Pen Origin/Baseline。
4. Encode 成功后才能 Commit Resident。
5. Rotation/Clip/Rank/Visibility 有明确协议。
6. Handoff 与 Review Notes 齐全。

