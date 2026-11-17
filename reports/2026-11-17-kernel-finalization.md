# C05/C06 内核修正与性能交接

状态：`STATIC_CHECKED / RUNTIME_NOT_RUN`。本轮不承诺性能达标，不启动测试、窗口或测速。

## 已完成的内核修改

1. `TextBatchRequest::drawable_labels` 统一隐藏/空 Clip 的过滤。Area Specs 与旋转 Custom Glyph 使用相同标签序列，消除直接构造 Batch 时隐藏标签导致的对应错位。
2. 非法旋转返回实际非法标签的角度。合法 90° 标签位于非法 45° 标签之前时，不再误报 90°。隐藏和空 Clip 标签不参与实际绘制能力校验。
3. 有序 Surface 增加 `OrderedSurfaceTiming` 与 `last_ordered_timing()`，单独记录 Acquire、Stroke Prepare、Encode、Submit、Present、Total。`encoder.finish()` 计入 Encode。CPU 时间不充当 GPU 执行时间。
4. 失败/跳过的有序帧清除旧回执；切换普通/混合入口清除旧的有序计时。
5. 有序 Surface 的 Compute/Stroke Encode 出错后显式 Abort 计划，与文字和 Bridge 错误处理保持一致。

这些修正保留现有 Revision、Frame Plan、上传池、Ordered MSAA 与 glyphon T3 路线。未新增一套调度系统，未实现 T4 持久文字实例。

## 动画宿主中已经保留的修改

用户先要求聚焦内核，随后明确要求无需撤回已写改动；以下宿主调整保留，后续归实验执行者负责：

- Layout Dirty 与动画数据更新分离。动画不再使轴线和文字请求每帧重建。
- 采样结果直接移入 `LineUpdate`，去掉临时 Line2D 再 `to_vec()` 的点数组复制。
- 每帧恒定的驱动力余弦移出逐点循环；保持原积分步骤。
- `GX_CURVES` / `GX_POINTS` 固定工作量；默认仍为当前 24×1200，96×1536 可以显式复现。没有把减少工作量记作优化收益。
- `GX_FRAME_PROFILE` 可选输出分段 CPU JSONL；默认不开启文件记录。标题展示实际工作量与阶段均值。

宿主当前仍逐帧 Clone 文字请求并调用 glyphon Prepare，当前协议尚未提供可安全跳过 Prepare 的 Resident GPU Text Batch；实验作者不得私自绕过其生命周期。

## 静态验证

以下 `cargo check --locked` 通过：

- Core 默认、`text`、`gpu-text`、`gpu-text experimental-depth`。
- Core `gpu-text gpu-fill gpu-image`。
- Chart 实验全部 Binary 编译。

Core 组合 Feature 的 `cargo clippy --lib --features "gpu-text gpu-fill gpu-image" -- -D warnings` 通过；`git diff --check` 通过，仅有仓库现存换行转换提示。

对本轮修改文件做限定文件 rustfmt。`gpu-text` 单独组合仍有既有 `max_staging_slot_bytes` dead_code 警告，未删除其他轮次代码来隐藏警告。

未执行任何测试、图像/性能实验；这些修改需要实验执行者用新证据验证，旧日志不覆盖本轮源码。

## 对最新“全部关闭”交付的补充限定

最新交付确实补了 Adapter、Rotation、混合帧、Acquire 和窗口 Trace 等工作，先前退回项有实际推进。以下记录仍不能直接用于完整验收：

- `perf.rs` 只输出 p50/p95 汇总，没有逐帧 Raw Samples；`cold` 由循环位置判定，实际样本全部来自预热之后。不能称为冷热两态的完整原始测量。
- Matrix 的 restore 三次调用分别新建 Renderer、Solver、Adapter；PNG 一致支持重建确定性，不能证明同一驻留 Renderer 缩小后恢复正确。
- Matrix 的 alpha/clip 条件针对 Image，不覆盖半透明 Text/每标签 Clip 的全部要求。
- 2.0 px ink 界线仍是未审核实验假设；不能作为所有字号/字体下的普适物理上界。当前 REVIEW_REQUIRED 保留。
- OR01 不必强制新增产品 Outline API；可以选择在 Oracle 侧提供匹配的 Raster Bounds。应先冻结要比较的量，避免为了比较器要求扩展内核。
- 原 handoff 顶部/末尾与 not_run、next_action 中仍有旧状态混杂。实验执行者应根据新证据统一交接，不修改旧失败日志。

## 下一步与责任边界

内核作者负责资源所有权、失效协议、错误恢复和诊断接口。实验作者只按 [固定工作量实验指令](../docx/30-kernel-performance-experiment-handoff.md)运行与回传；不能改内核、Shader、阈值或曲线工作量来换取帧率。

68.77 ms 目前仍是未分解的整帧观察值。静态 12×1024 对比动态 96×1536 无法证明超线性增长。Immediate 的 Submit FPS 包含 CPU、驱动与队列背压，不能证明 GPU 无瓶颈。
