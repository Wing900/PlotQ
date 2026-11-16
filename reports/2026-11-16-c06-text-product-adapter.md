# C06 Text Product Adapter — 2026-11-16 (R3)

## 结论

C06 R3 返工完成。R2 复审的 4 个 P0 和 2 个 P1 全部修复。产品协议现在包含权威 Registry、稳定 ID 复用、Alignment 参与坐标转换、Encode 后 Commit 的事务状态机，以及 Rotation/Visibility/Clip/Painter Rank 字段。

## R3 修复项

### P0-1：Registry 槽位复用权威状态

**问题**：回收后 `allocate()` 总是返回 `generation=0`，旧句柄可能误中新标签。

**修复**：Registry 持有 `HashMap<u32, SlotEntry { generation, occupied }>`。回收 slot 后再分配时，generation 递增。`refresh`/`retire` 验证调用者 id 与当前 generation 匹配，拒绝 Stale/Unknown/DoubleRetire，返回 `RegistryError`。

### P0-2：稳定身份，禁止每帧重新分配

**问题**：`into_batch_request()` 每帧调用 `registry.allocate()`，稳定帧的 ID 全部变化。

**修复**：`TickLabelPlacement` 和 `NamedLabelPlacement` 直接携带 `TextLabelId`（由集成人从 `TickKey -> TextLabelId` 持久映射分配）。`into_batch_request()` 只转换 Placement，不再分配新身份。稳定帧两帧的 ID 完全相同。

### P0-3：Alignment 参与坐标转换

**问题**：Alignment 只保存不参与计算，X/Y Tick 产生位置偏差。

**修复**：新增 `resolve_pen_origin(anchor_x, anchor_y, align_h, align_v, metrics) -> (pen_x, baseline)`。水平：Left=identity，Center=anchor-advance/2，Right=anchor-advance。垂直：Top=anchor-ascent，Bottom=anchor+descent，Center/CenterBaseline=anchor+(descent-ascent)/2，Baseline=identity。`into_batch_request()` 对 tick 标签调用此函数后再传给 `GlyphonPlacement::from_gx_baseline`。

### P0-4：Encode 后才 Commit

**问题**：`commit()` 在 Encode 之前宣布 Resident，Encode 失败后状态错误。

**修复**：状态机改为 `prepare [Pending] → encode_into → commit_after_encode [Resident]`。Transaction 持有 `TextOverlay` 所有权直到 `commit_after_encode` 成功。`encoded: bool` 标记 Encode 是否完成。未 Encode 或 Encode 失败时 `commit_after_encode` 返回 `NotInitialized`。任一步失败可 `abort [Aborted]`。

### P1-5：Rotation/Visibility/Clip/Painter Rank

**修复**：`TextLabelSpec` 增加 `rotation_degrees: f64`、`visible: bool`、`clip: Option<ClipRect>`、`painter_rank: u32`。`TextBatchRequest::has_rotation()` 检测非零旋转。`TextBatchTransaction::prepare` 遇到非零旋转返回 `UnsupportedRotation`。`TickLabelPlacement` 和 `NamedLabelPlacement` 也携带这些字段；`into_batch_request` 过滤 `visible=false` 的标签。`TextRenderError` 增加 `UnsupportedRotation { degrees }` variant。

### P1-6：测试拆分

**修复**：新增 `tests/unit/c06_text_transaction.rs`（6 个测试，`required-features = ["gpu-text"]`），覆盖 Transaction 状态机的非设备路径：未 Prepare 时 Abort/Commit 行为、encoded 标记、请求暴露。CPU-only 契约测试 `c06_text_primitives.rs` 扩展到 41 个测试。

**限制**：`c06_text_primitives_contract` 仍需 `["gpu", "text"]`（render 模块门控需要 `gpu` feature 才能编译）。降为 `["text"]` 需修改 `render/mod.rs` 和 `lib.rs`，在 C06 文件边界之外。

## 产品类型清单（R3 最终版）

```text
TextLabelId { slot: u32, generation: u32 }          — 稳定身份
RegistryError { StaleId | UnknownSlot | DoubleRetire | GenerationOverflow }
TextLabelRegistry                                  — 权威 slot/generation 管理
ClipRect { left_px, top_px, width_px, height_px }   — 裁剪矩形
TickHorizontalAlign { Left | Center | Right }
TickVerticalAlign { Top | Center | CenterBaseline | Baseline | Bottom }
resolve_pen_origin(anchor, align, metrics) -> (pen_x, baseline)
TextLabelSpec { id, shaped, placement, color, rotation, visible, clip, rank }
TickLabelPlacement { id, anchor, align, shaped, color, visible, clip, rank }
NamedLabelPlacement { id, anchor, baseline, shaped, color, visible, clip, rank }
AxisTextPlacement { tick_labels, axis_name, title, offset_text }
TextBatchRequest { labels, target_width, target_height } + has_rotation()
BatchState { Pending | Resident | Aborted }
TextBatchStats { labels, glyphs, buffers_built, distinct, delta, skipped }
PreparedTextBatch { ids, state, stats }
TextBatchTransaction::new -> prepare -> encode_into -> commit_after_encode | abort
TextRenderError + UnsupportedRotation { degrees }
```

## 测试结果

| 检查 | 结果 |
|---|---|
| `c06_text_primitives_contract` (41 tests) | ✅ 41/41 passed |
| `c06_text_transaction_contract` (6 tests) | ✅ 6/6 passed |
| `gx_t1_text_contract` (32 tests) | ✅ 32/32 passed |
| `cargo check --features "gpu text"` | ✅ |
| `cargo check --features gpu-text` | ✅ |
| `cargo clippy` (C06 targets) | ✅ 零警告 |
| `cargo fmt` (C06 files) | ✅ |

## 写入边界

本轮严格在以下文件内操作：
- `render/primitives/text/identity.rs`（重写）
- `render/primitives/text/batch.rs`（重写）
- `render/primitives/text/error.rs`（修改）
- `render/primitives/text/mod.rs`（修改 re-exports）
- `tests/unit/c06_text_primitives.rs`（重写）
- `tests/unit/c06_text_transaction.rs`（新建）
- `src-core/gx-engine/Cargo.toml`（新增 test target）

**未修改**：`render/backends/**`、`render/core/**`、`render/primitives/stroke/**`、`solve/axes/**`、WGSL、Cargo.lock。

## 预存问题

1. `solve/axes/layout/assembly.rs:422` `assemble_axis` clippy `too_many_arguments`（禁区）。
2. `gx_t3_text_render_contract` 19 个编译错误在 stroke/frame 测试模块（并发编辑，与 C06 无关）。
3. `render/backends/**`、`render/core/**` 无关格式化 diff（主审清理）。
4. CPU-only 测试理想门控为 `["text"]`，受 `render` 模块门控限制暂不可达。
