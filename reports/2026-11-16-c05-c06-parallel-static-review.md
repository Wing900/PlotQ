# C05 / C06 并行交付静态主审

日期：2026-11-16  
审查范围：C05 坐标轴产品组装、C06 文字产品适配。  
执行边界：本轮主审只读源码与交接材料，未启动构建、测试、GPU、图像或性能实验。

## 总结

| 任务 | 判定 | 可保留成果 | 返工重点 |
|---|---|---|---|
| C05 | `PARTIAL / CORRECTION_REQUIRED` | `ChartLayout` 产品模型、Y 轴左右侧 Placement、Visibility 输出、家具槽位、测试骨架 | 双轴联合收敛、稳定帧 Product Cache、Tick Identity、内部长度不变量 |
| C06 | `SCOPE_MISMATCH / PRODUCT_NOT_IMPLEMENTED` | 中立场景、Agg Oracle 草案、Candidate Adapter、Comparator | 正式 `TextLabelSpec` / `PreparedTextBatch`、产品 Text Primitive、三类更新路径、C05 Placement 消费 |

C05 已形成可继续修正的产品骨架。C06 当前属于验证基础设施，尚未完成任务书要求的产品适配。

## C05 审查

### P0：X/Y 独立收敛后缩小 PlotRect，最终 Tick 与 Visibility 可能失真

`layout/assembly.rs` 当前流程：

1. X、Y 分别针对原始 `available_rect` 调用 `AxisLayoutCache::layout`。
2. 合并两轴 Margin。
3. 生成更小的最终 `plot_rect`。
4. 只调用 `place()` 重放标签位置。

最终矩形宽度受 Y Margin 影响，高度受 X Margin 影响。宽高变化可能改变：

- Locator 的 Tick Density。
- Label Collision。
- Density Reduction。
- VisibilityMask。
- Formatter 在 TickSet 变化后的输出。

当前最终 `place()` 沿用收敛前的 TickSet 与 VisibilityMask，没有针对最终矩形重新执行上述状态。代码注释中“两个轴互不影响”的前提缺少数学保障。

要求：增加共享 PlotRect 的联合收敛层。每轮使用同一个候选矩形求解 X/Y，合并 Margin 后产生下一候选矩形；最多三轮，Margin 单调增长，稳定条件包含 TickSet、Visibility 与矩形变化。最终产品只能来自最后稳定轮。禁止在 glyphon 侧补偿。

### P0：稳定帧仍逐标签执行 Placement 与 Measurement

`ChartLayoutSolver::layout` 即使 X/Y Cache 均命中，仍然执行：

```text
x_work.place(...)
y_work.place(...)
assemble_axis(...)
ChartLayout clone
```

`place()` 会遍历标签并调用 `LabelMeasurer`。现有测试只断言六状态 Revision 没有增加，没有断言 Measurer Call、Placement Call 与临时分配归零。

要求：建立 `ChartProductKey`，至少覆盖 X/Y `LayoutKey`、`TickStepHint`、Y Side 与影响产品输出的家具字段。Key 命中时直接复用 Resident `ChartLayout`；禁止逐标签重放。部分失效时只更新受影响轴，并通过联合收敛确认共享 PlotRect 是否变化。

### P1：TickIdentity 无法安全充当缓存键

当前 `TickIdentity`：

```text
value: f64
step: f64
segments: u32
```

问题：

- 类型只有 `PartialEq`，缺少 `Eq` / `Hash`，消费者无法按交接建议直接建立稳定 Map。
- 负 Tick 的量化结果经 `i64 as u32` 发生回绕。
- 大坐标可能发生整数饱和与截断。
- `value` 已参与相等判断，`segments` 没有提供额外稳定保证。
- `-0.0`、非有限数和 Locator 浮点漂移的规范化契约缺失。

要求：由 Locator 输出稳定的整数 Tick Index，或建立经过有限性校验与零值规范化的 `TickKey`。对外身份必须能够安全实现 `Eq + Hash`。数组下标继续只承担当前帧位置。

### P1：内部长度不一致被静默伪装成合法 Tick

`assemble_axis` 对 `located`、`boxes` 使用 `unwrap_or(0.0)` 与零面积 LabelBox，对 Segment 使用 `Option`。内部数组长度一旦错位，产品会生成值为 0 的伪 Tick 或缺失 Geometry。

要求：装配前一次性验证 `located.len == labels.len == boxes.len == segments.len == visibility.len`。失败返回 Typed Internal Invariant Error，禁止生成降级产品。

### P1：极小窗口 Fallback 没有分别消费四边 Margin

`fallback_of` 只读取 Left 与 Bottom，然后对宽高做对称扣减。Top、Right 的实际需求被忽略。右侧 Y 标签、标题或不对称家具可能越界。

要求：分别约束 Left/Right/Bottom/Top，保证最终矩形为正，同时保留各边优先级与确定性降级规则。

### C05 可保留项

- `ChartLayout`、`ChartAxisLayout`、`LaidOutTick` 的设备无关方向正确。
- Y 左右侧 Placement 放在求解层，职责位置正确。
- Visibility 与 Tick Geometry 分开表达，接口清晰。
- Title / Axis Name 使用独立槽位，便于 C06 消费。
- C05 文件所有权整体遵守任务边界，没有修改 Render、Text 或 WGSL。
- 用户已明确授权 C05 执行测试；交付报告中的 135 项执行记录可保留，主审本轮没有复跑。

## C06 审查

### P0：交付范围偏离产品任务

当前新增内容全部位于：

```text
experiments/2026-11-16-c06-text/
```

产品目录：

```text
src-core/gx-engine/src/text/**
src-core/gx-engine/src/render/primitives/text/**
```

没有 C06 Diff。当前 README 明确声明 GPU Drawing、Glyph Atlas、Placement 与 Image 均不在该切片范围，并且 Candidate Adapter 不消费 C05 Anchor Geometry。这与 C06 任务书的核心交付相反。

要求：把当前实验重新标记为 `C06-R0 Text Oracle Infrastructure`，保留为验证工具；另行完成产品任务。

### P0：规定交付物缺失

缺少：

```text
reports/2026-11-16-c06-text-product-adapter.md
tmp/c05-c06-parallel/c06/handoff.md
tmp/c05-c06-parallel/c06/review-notes.md
```

因此无法审核公共输入类型、Prepared 产物、资源 Owner、Commit/Abort、Frame 接线清单与 Feature Boundary。

### C06 产品返工范围

必须落地：

1. 设备无关 `TextLabelSpec` / `TextBatchRequest`。
2. C05 `ChartLayout` 到文字请求的显式 Adapter。
3. `PreparedTextBatch` 或现有同职责类型，作为 Render Primitive 的唯一输入。
4. Stable、Position/Color、Content/Font/DPI 三类更新协议。
5. 样式完整 Cache Key；位置与颜色不得进入 Shape Key。
6. 批量 Draw 与稳定 Painter Order；禁止逐标签 Render Pass。
7. Feature Gate、Typed Rejection、Prepare/Commit/Abort 生命周期。
8. Atlas 不可观察指标保持 `None / NOT_AVAILABLE`。

共享 `render/backends/**` 与 Frame Coordinator 继续保持只读，由后续唯一集成人接线。

### C06 可保留项

- 23 个中立文字场景与 11 个拒绝场景。
- Matplotlib 3.11.2 身份检查与 Oracle 草案。
- Candidate Identity 与源码哈希设计。
- Comparator 的结构失败、缺失输入和未冻结阈值状态。
- Shape Cache Hit 不重复 Shaping 的候选自检。

以上成果属于验证设施，不能换算为 C06 产品完成度。

## 下一轮人员与写入边界

继续使用两名工兵：

```text
C05 Owner -> 只修 solve/axes/** 与 C05 契约源码
C06 Owner -> 只写 text/**、render/primitives/text/** 与 C06 契约源码
```

两人完成后，由唯一集成人负责：

```text
ChartLayout
    -> TextBatchRequest
    -> PreparedTextBatch
    -> Ordered MSAA Final Color Target
    -> Offscreen / Surface
```

集成前禁止修改 Frame Coordinator。性能基线任务保持独立，避免产品返工与测量来源混杂。

## 当前判定

- C05：保留代码，返工 P0/P1 后再审。
- C06：保留实验设施，产品任务重新执行。
- C05/C06 联合产品切片：`NOT_READY_FOR_INTEGRATION`。
- 工作区：存在未提交产品代码、实验与报告，当前不干净。

