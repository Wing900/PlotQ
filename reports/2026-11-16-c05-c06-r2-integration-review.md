# C05 / C06 R2 集成前静态复审

日期：2026-11-16  
结论：`BLOCKED_BEFORE_INTEGRATION`。  
本轮只读源码与交接材料；未启动构建、测试、GPU、图像或性能实验。

## 1. C05 R2

### 可保留

- 新增 `chart_convergence.rs`，X/Y 在共享候选矩形上联合求解。
- 新增 `product_cache.rs`，稳定帧返回 Resident `Arc<ChartLayout>`。
- `TickKey` 具备 `Eq + Hash`，负 Grid Index 使用 `i64`。
- 新增 Typed Internal Invariant Error。
- 四边 Fallback 分别消费 Left/Right/Bottom/Top Margin。
- 交接、报告和定向测试记录完整。

### P0：Tick 产品缺少文字 Anchor

`LaidOutTick` 当前保存：

```text
TickKey
label
segment
label_box
horizontal_align
vertical_align
rotation
visibility
```

缺少 `label_anchor` / `baseline_anchor`。

`AxisRoundWork::place()` 已经计算 `geometry.label_anchor()`，随后只把它用于生成 `LabelBox`，没有进入 `ChartLayout`。C06 或最终集成人只能从 Ink Bounds 猜测 Baseline；这会重现 T3 的 Y 标签偏移问题。

修正要求：

- `AxisRoundWork` 保存最终轮 `label_anchors`，与 located/labels/boxes/segments 等长。
- `AxisOutcome` 或装配输入携带 Anchor。
- `LaidOutTick` 公开返回 Display Space Anchor。
- 长度不变量增加 Anchors。
- C06 只消费 Anchor + Alignment + Metrics，禁止从 Bounds 反推 Baseline。

### P1：Round Budget / Fallback 的几何来源可能与发布矩形不同

联合循环中，`place()` 针对当前 `plot_rect` 生成 Boxes/Segments；随后 `plot_rect = next_rect`。正常收敛允许小于 0.5 px 的误差。Round Budget Exhausted 与 Fallback 分支可能发布变化更大的矩形，同时保留上一候选矩形的 Placement。

修正要求：最终发布前执行一次不参与 Margin 推进的 `finalize_placement(final_rect)`；它必须重新生成 Segment、Anchor、Box 和 Visibility，并验证长度。该步骤只发生 Product Cache Miss，稳定帧仍直接命中 Resident 产品。

## 2. C06 R2

### 当前实际修改

产品 Text 目录只包含小幅调整：

- `distinct_buffers` 和 `missing_buffers` 使用 `HashSet`。
- `prepare_cached` 返回 skipped 数量。
- `TextOverlay::encode_into` 增加资源初始化检查。
- `render/primitives/text` 的 CPU/GPU Feature Gate 调整。
- 新增 `c06_text_primitives.rs`，覆盖既有 `TextAreaSpec`、Placement、Stats。

这些改动有局部价值，但没有形成任务书规定的产品协议。

### P0：关键产品类型全部缺失

源码中没有：

```text
TextLabelId { slot, generation }
TextLabelSpec
TextBatchRequest
AxisTextPlacement
PreparedTextBatch
Pending / Resident Text Transaction
Prepare / Commit / Abort
```

因此无法建立稳定身份、增量更新、资源发布和最终 Frame 集成。

### P0：C05 输出仍未被消费

当前 `TextAreaSpec` 只接受已经 Shaped 的文字与手工 GX 坐标。没有 `ChartLayout -> AxisTextPlacement` 映射，也没有中立 Adapter 输入。

### P1：Stable Frame 统计语义仍不充分

`TextRenderStats.shaping_calls` 是服务累计值；它无法直接表达“本帧 Shaping Delta”。`prepare_calls` 每次 Overlay Prepare 都增加，Stock glyphon 稳定帧仍执行 `prepare`。当前接口没有区分：

```text
stable
position/color update
content/font/dpi update
```

### P1：写入边界被越过

C06 轮次修改了多个 `render/backends/**`、`render/core/**` 与 Stroke 文件。可见 Diff 主要是 BOM、Import Order 与格式化噪声，没有集成功能收益。进入集成前应恢复这些无关变化，减少审查面。

### 交付缺失

仍缺少：

```text
reports/2026-11-16-c06-text-product-adapter.md
tmp/c05-c06-parallel/c06/handoff.md
tmp/c05-c06-parallel/c06/review-notes.md
```

## 3. 集成判定

当前无法安全实现：

```text
ChartLayout
    -> AxisTextPlacement
    -> TextBatchRequest
    -> PreparedTextBatch
    -> Ordered MSAA
```

缺少的工作属于 C05/C06 产品协议，工作量超过“最终接线”。在 Backend 中追加坐标偏移和临时 Vec 会形成新的长期债务，因此主审停止集成。

## 4. 最小恢复路径

### C05

只补：

1. Tick Baseline Anchor。
2. Finalize Placement。
3. 对应长度不变量与定向测试。

### C06

必须按 `tmp/c05-c06-parallel/c06/product-correction-task.md` 完成产品协议。现有 Oracle 与测试继续保留。

### 主审

两项完成后，主审负责：

1. 清理无关 Backend 格式化 Diff。
2. 建立 `render/chart/` 编排层。
3. 接入 Offscreen 与 Surface。
4. 统一提交与错误回滚。
5. 写最终目录与交接报告。

## 5. 工作区状态

工作区当前包含：

- C05 R2 产品代码和测试。
- C06-R0 Oracle/Comparator。
- C06 局部 Text 修改和 CPU 测试。
- 性能基线实验与报告。
- 多个无关 Backend 格式化变化。

当前不干净，未 commit、未 push。

