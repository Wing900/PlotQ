# GX Resident 默认迁移：第一批有序 Surface

范围：交互 Chart Frame 已调用 `SurfaceRenderer::draw_frame_depth_with_text_request`，合格的文字批次默认走 Resident，无需测试开关。全局迁移仍在进行。

| 调用链 | 状态 |
|---|---|
| Chart Frame `src/interactive.rs` → Surface 有序线条、路径和文字 | 已切换至自动选路。 |
| Chart Frame `src/main.rs` | 仍显式使用 T3；待验证非交互输出和计时语义。 |
| Chart Frame `src/matrix.rs` → Offscreen 有序混合图元 | 仍用 T3；待补混合图元、颜色与导出验收。 |
| Chart Frame `src/perf.rs` 与历史 glyphon 实验 | 保留显式 T3 端点，便于对照。 |
| 公开的 prepared batch 与 overlay API | 保持兼容；调用者仍可显式选择 T3。 |

Resident 使用独立的有序 resolve 格式 overlay。编码顺序：有序几何 → 文字 → present bridge → 提交。容量不足、分数裁剪边缘、Resident atlas/arena 压力及 staging 无空闲槽时走 T3；T3 保留自己的输入校验。Resident 内部错误和无效 staging 不静默回退。两条路径共用同一个窗口帧提交点。

## 复验

- Release 检查：交互 Chart 和无 `gpu-text` 的 depth 构建通过。
- 37 项 Release 回归通过：Surface Resident 帧、T3 渲染和 Surface acquire。新增有序窗口用例覆盖默认 Resident、显式 T3、ID 容量回退及两种尺寸的逐像素一致性，另独立检查有色墨迹的裁剪边界。
- 原可见窗口门槛原样复跑两次。每次 12,600/12,600 帧提交、53/53 个快照零差异。该门槛针对既有普通 Surface 路径，不能作为 Chart 有序路径的性能结果。

| 原门槛场景 | 第一次 p50/p95 | 第二次 p50/p95 |
|---|---|---|
| 0.25 px 平移 | 0.434 / 0.780 | 0.352 / 0.470 |
| 1 px 平移 | 0.436 / **1.133** | 0.372 / 0.746 |
| 全量更新 | **1.119 / 1.188** | 1.049 / 1.087 |

第一次性能未达标，第二次通过；尚无足够证据判定波动原因或稳定余量。日志、原始帧和快照分别保存在 `output/text-core-ordered-acceptance/` 与 `output/text-core-ordered-recheck/`。下一批补交互 Chart 实机运行与成对计时，再推进 Offscreen / 混合图元。

```bash
GX_GPU_TESTS=1 cargo test --offline --release -p matplotlib-gx-core   --features gpu-text,experimental-depth,test-hooks   --test gx_surface_resident_frame_contract --test gx_t3_text_render_contract   --test surface_acquire_contract -- --test-threads=1
```

原 5000 标签门槛的参数和环境变量见 [文字内核验收报告](gx-text-core-acceptance.md)。
