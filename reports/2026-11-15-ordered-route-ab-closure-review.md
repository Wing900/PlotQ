# Ordered Route A/B 收口主审

日期：2026-11-15  
方式：源码、交接、实验工具与证据静态审查。主审未启动测试。

## 总判定

| 项目 | 判定 |
|---|---|
| Raw MSAA Resolve Probe | PASS |
| Premultiplied Stroke Contract | PASS |
| MSAA4 双闸门实验 | CONDITIONAL PASS |
| Feature Gate | PASS（按源码静态核对） |
| Single Submit Coordinator | CONDITIONAL PASS |
| FinalColorTarget 颜色真源 | FAIL |
| Text × Premultiplied Target | NOT VERIFIED |
| 统一验收接线 | NOT DONE |
| 路线 2 删除 | BLOCKED |

当前状态：`REVIEW_REQUIRED / PRODUCT_CUTOVER_BLOCKED`。

## 已接受成果

### A

1. 独立 Raw Probe 不依赖 GX Helper，直接读取 Resolve Texture。
2. 24 组输入支持 RGBA 逐通道平均，推翻旧的 Alpha 除法结论。
3. Stroke、Instanced、Dash Depth 已恢复 Premultiplied Fragment 与 Blend。
4. PNG 二次 Demultiply 根因已经定位。
5. 双闸门拒绝全局 Alpha 档位白名单；10 个正例通过，18 个合成负例被拒绝。

### B

1. `prepare → encode depth → encode text → submit → commit` 的协调方向正确。
2. `gpu-text` Feature Gate 已补齐。
3. Depth 与 Text 已进入同一个 Encoder 和一次 Submit。
4. Feature Matrix 工具具有长期价值。
5. 单提交后的性能数据明显改善。

## P0-1：颜色真源仍声明 Straight

当前实际产品行为：

```text
Fragment = encoded * alpha
Blend    = Premultiplied Source-over
Resolve  = per-channel average
Storage  = PremultipliedEncoded
```

当前 `render/output/mod.rs`：

```rust
pub const DEFAULT_REPRESENTATION: ColorRepresentation =
    ColorRepresentation::StraightEncoded;
```

Shader 与 Contract 已经漂移。后果：

- `FinalColorTarget::new()` 宣称 Straight。
- `ExportMode::for_representation()` 会跳过去预乘。
- `TextBlend::for_representation()` 选择错误分支。
- 单元测试把错误常量固化成期望。

### 修正原则

产品 Depth Target 只有一个 ABI：`PremultipliedEncoded`。建议把真源放在 Depth 模块：

```rust
pub const DEPTH_COLOR_REPRESENTATION: ColorRepresentation =
    ColorRepresentation::PremultipliedEncoded;
```

`FinalColorTarget::new()` 读取该常量。禁止保留“等 Probe 再翻转”的注释；Probe 已经完成。

## P0-2：B 的实验仍按 Straight 导出

`experiments/2026-11-15-gx-t3-glyphon/src/main.rs` 当前逻辑：

```rust
let depth_image = renderer.readback_depth()?; // raw premultiplied
straight_rgba(..., ExportMode::FinalStraightEncoded)?;
```

这会把 Premultiplied Raw Bytes 当成 Straight。当前场景背景不透明，最终 Alpha 多为 255，因此错误被遮住。

修正：

```text
方案一：readback_depth_straight()
方案二：ExportMode::for_representation(target.representation())
```

随后增加透明背景 + 半透明文字场景。Opaque Chart 只能证明单提交与不透明画面。

## P0-3：TextBlend 契约没有驱动产品行为

`TextBlend::for_representation()` 当前只存在于描述与测试。`TextResources::new()` 始终调用 `atlas_color_mode()`；该函数固定返回 `glyphon::ColorMode::Web`。

Glyphon Pipeline 使用 `ALPHA_BLENDING`：Straight Glyph Source 会由 Blend Factor 乘 Alpha，写入 Premultiplied Destination。因而 Premultiplied Target 不需要 Fullscreen Conversion Pass。

当前 `TextBlend::PREMULTIPLIED_ENCODED` 的注释声称 Glyph Color 需要在 Fragment 前预乘，`needs_conversion_pass()` 又返回额外工作；实际代码没有执行该转换。这套抽象会误导维护者。

### 修正原则

- 固定 Target：`PremultipliedEncoded`。
- Glyph Source：Encoded Straight。
- Glyphon Blend：`SrcAlpha / OneMinusSrcAlpha`，结果进入 Premultiplied Target。
- `needs_conversion_pass()` 应为 `None`；若该抽象没有控制行为，删除它或改成只读 Contract Snapshot。
- 添加透明背景、半透明文字、文字覆盖半透明线条的 Raw RGBA 验证。

## P0-4：Encode Error 的 Abort 有两个 Owner

`encode_depth_into()` 在 Compute/Route Error 时已经调用 Abort；外层 `encode_depth_frame()` 与 `draw_frame_depth_with_text()` 收到错误后再次调用 `abort_depth_frame()`。

当前 Abort 看起来具备幂等性，职责仍然含混。长期维护时很容易出现双释放、错误 Token 或 Report 状态漂移。

修正选择一个模式：

```text
A. encode_depth_into() 只编码并返回错误；Coordinator 统一 Abort。
B. encode_depth_into() 完整 Abort；外层错误分支只清协调状态。
```

推荐 A：Frame Coordinator 是事务 Owner。

## P0-5：证据目录被覆盖

B handoff 写明首个 v5 异常运行目录被后续 `v5-run1` 覆盖。该操作破坏证据链。

规则：

- 每次运行必须生成唯一时间戳目录。
- 异常样本必须保留并标记 `ANOMALOUS`。
- 报告只能引用不可变目录及源码哈希。
- 禁止用后续干净运行覆盖旧目录。

现有 v5 图像结论降级为 `MEASURED_NOT_AUDITABLE`；单提交结构与性能趋势仍可参考。

## P1：MSAA4 双闸门尚未进入统一验收

A 的 Gate 目前位于实验脚本，阈值硬编码在 Python 中。下一步需要：

1. 建立冻结 Standard JSON。
2. 固定 Matplotlib/Agg 版本、字体、DPI、场景输入与 Baseline Hash。
3. 保存 18 个负例及其预期失败原因。
4. 将 Semantic Gate 与 AA Gate 接入统一 Runner。
5. Runner 报告 `engineering / semantics / image / resources / performance`。

完成前，Composite/Coverage 继续保留为冻结 Oracle。

## P1：Handoff 已经过时

B handoff 仍声称：

- 默认 Representation 是 Straight。
- Shader 存在 Debug Constant。
- Probe 尚未报告。

当前 Shader 已恢复，Probe 已完成。交接必须按最终源码重写，避免下一位开发者重新走错路线。

## 建议返工边界

本轮需要 B/集成人完成，主审不直接修补：

1. 固定 Premultiplied 唯一真源。
2. 修正 T3 Export 与透明文字验证。
3. 清理或落实 TextBlend Contract。
4. 统一 Abort Owner。
5. 用唯一目录重新产出可审计证据。
6. A 将双闸门接入统一 Acceptance。

完成以上六项后再进行最终静态审查；随后由 Owner 明确授权测试。路线 2 的删除单独提交。
