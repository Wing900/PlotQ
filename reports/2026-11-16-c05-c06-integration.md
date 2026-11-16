# C05 / C06 产品集成收口

## 状态

`STATIC_INTEGRATED / RUNTIME_NOT_RUN`

C05 已输出完整的设备无关 `ChartLayout`：共享最终 Plot Rect、Spines、稳定 TickKey、Label Anchor、Alignment、Visibility、Title/Axis Name Slot、Revision 与 Product Cache。

C06 已输出正式文字协议：Stable Label ID、Shape Handle、Placement、Painter Rank、Prepare/Encode/Commit Transaction。`render/chart/` 负责跨模块编排，Primitive 与 Backend 继续保持单向依赖。

## 最终数据流

```text
Axes Request
  -> C05 Joint Layout + Product Cache
  -> ChartLayout
  -> ChartTextAdapter (persistent identity + shape reuse)
  -> TextBatchRequest
  -> TextBatchTransaction
  -> Ordered Stroke Encode
  -> Text Encode
  -> Queue Submit × 1
  -> Commit Stroke + Text
```

## 主审核心修正

1. C05 Final Rect 发布前重做 Placement；Anchor 与 Box 不再属于不同候选矩形。
2. C06 Alignment 按 Ink Bounds 解算，消除 Bearing 误差。
3. Registry 拒绝退役 ID Refresh，并检查 Slot/Generation Overflow。
4. X/Y Axis Name 使用复数集合，稳定 Painter Rank 排序。
5. Rotation 与 Clip 不再成为“字段存在、执行忽略”的伪能力：Rotation 进入请求并 Typed Reject；Clip 当前 Typed Reject。
6. Ordered Offscreen Frame 采用同一 Encoder 与一次 Submit，Encode 成功后发布 Text Batch。

## 明确剩余边界

- C05 仍需发布 Formatter Offset 的 Placement Slot；当前返回 `MissingOffsetPlacement`。
- glyphon 基线尚无任意 Rotation；Y Axis Name 返回 `UnsupportedRotation`。
- Per-label Clip 尚未映射为 glyphon `TextBounds`；当前返回 `UnsupportedClip`。
- Surface Frame 接线等待以上两项闭合，避免形成第二份坐标与 Capability 分支。
- T4–T6 的持久 Glyph Instance、Atlas 生命周期、动态数字快速路径仍属后续模块。

## 验证

遵守用户“未明确要求不得启动测试”的约束，本轮未执行测试、GPU、图像或性能实验。

静态编译已通过：Default、`text`、`gpu-text + experimental-depth`。`git diff --check` 无内容错误，仅报告现存 CRLF 提示。
