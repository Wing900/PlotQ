# Ordered Route A/B 主审

日期：2026-11-15。审查方式：源码、报告与证据静态检查；主审未启动测试。

## 结论

- A 的直线虚线 Depth 接线：**接受，保留产品补丁**。现有 Dash Compute、三角化与 Cap/Join 数学未改；新增 Depth Render 变体、Typed Rejection 和观测字段，职责边界合理。
- A 宣称的 R1.2：**未完成**。19 场景只生成 Ordered MSAA 候选并做局部探针；缺 Composite Oracle 与 Agg 的同输入图像指标。
- A 宣称的 R1.3：**无效作最终闸门**。对照臂是 `draw_frame_ordered` 单 Pass，缺 Composite 与 Agg；5000 短线还使用 `RendererConfig::default()`，而 `LineInstancing::default()` 为 `Off`，测到的是逐 Artist Legacy 调度。
- B 的 StyleKey：**接受**。当前 `TextStyle` 暴露的整形输入均进入 Key，位置与颜色保持在缓存键外。
- B 的计时 P0：**仍开放**。`completion_ns` 只记录 Submit 之后的等待尾巴；完整完成延迟应记录从帧开始到 Submission 完成。连续帧吞吐还需把最终 Drain 摊回每帧。

因此路线 2 继续冻结为 Oracle，当前禁止删除。

## A：代码审查

### 接受项

1. 直线 Dash 继续复用现有 GPU Scan/Tessellate/Indirect Draw。
2. `depth_render.wgsl`只替换颜色编码、Blend 与 Depth State，没有复制描边数学。
3. 曲线虚线保留`DashCurve` Typed Rejection，能力边界明确。
4. Dash Depth Pipeline 在首次 Dash Prepare 后惰性创建，创建结果驻留。
5. `DepthFrameReport.dash_draws`补齐实际执行观测。

### P0：5000 短线性能臂配置错误

实验构造Renderer时使用：

```text
RendererConfig { ..RendererConfig::default() }
```

产品默认值：

```text
LineInstancing::Off
```

因此`bench-5000-short-lines`没有验证路线1的批量Depth Instancing。正确实验必须显式启用`LineInstancing::On`，并断言：

- `instanced_draws`等于相邻Clip批次数；纯同Clip 5000短线应为1。
- `instanced_instances == 5000`。
- `legacy_line_draws == 0`。
- 稳态无Buffer/BindGroup创建。

Off臂只保留为机制诊断，不进入产品GO结论。

### P0：对照对象错误

本轮`classic`调用`draw_frame_ordered`。它能隔离Depth Attachment成本，适合作为微诊断；它不是冻结路线2，也不是官方Agg。R1.3要求的主表至少包含：

```text
Depth + Instancing On
Frozen Composite Oracle
Matplotlib 3.11.2 / Agg
```

### P0：图像闸门缺失

当前局部像素探针能证明Alpha与Dash Gap机制，不能替代全矩阵。每个支持场景需生成Depth、Composite、Agg三份图像，并输出MAE、RMSE、变化像素、BBox、SSIM、Alpha差异和Hard Failure。

## B：代码审查

### 接受项

`StyleKey`包含字体数据库Revision、物理字号、Weight、Italic与Wrap；`TextAreaSpec`从`ShapedText`取得键；Buffer缓存使用`(text, StyleKey)`。10pt与14pt同文案不会共用Buffer。

### P0：Completion定义仍然错误

当前逻辑：

```text
submit_total_ns = frame start → queue.submit return
completion_ns   = queue.submit return → wait return
```

报告把第二项命名为完整完成时间，导致`completion < cpu submit`。正确字段应分为：

```text
cpu_submit_ns
gpu_tail_wait_ns
frame_completion_ns = frame start → wait return
```

连续帧吞吐需测：

```text
(batch start → N次提交 → wait最后Submission完成) / N
```

逐帧CPU入队耗时可以保留为`enqueue_cadence_ns`，不能命名为GPU吞吐。

### P1：Y轴标签横向位置

标签落在x=91..106，PlotRect左边界为90，说明T2的左轴标签Anchor/Bearing口径有误。该问题属于Axis Layout；T3保持纯消费方，后续由T2修正。

## 删除路线2的剩余闸门

1. 纠正A的批量配置、三方图像对照与三方性能对照。
2. 完成透明背景Premultiplied RGBA。
3. 收口Paint语义，移除对`LayerPaint`的产品依赖。
4. 建立统一`FinalColorTarget`，接通Depth、Text、Surface与Readback。
5. 路线1一致性与性能同时GO。
6. 单独受审提交删除Composite/Coverage、策略开关、Fallback、Feature与活动测试。

