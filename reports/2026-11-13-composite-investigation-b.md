# 任务 B：Composite Uniform、Coverage 与 Pass 调度调查

执行日期 2026-11-13。调查阶段只读产品源码；在独立副本与独立 driver 上取得证据后，按任务文末授权把方案落入 `render/composite/` 与 `render/coverage/`，并用最终产品实现重跑同口径 A/B、逐帧图像与定向回归。本报告中的百分比是实测性能差；统一验收 PASS 另行判定。

## 结论

**建议实施，已落地。** 第二个方向选 pass 调度：每层一个 coverage target + 一次合并 composite pass（scene clear 折入该 pass）+ 一次批量 uniform 上传。产品 alpha 帧 p50 从 **1.974 ms 降到 1.435 ms（中位数比 1.38×，−27.3%）**，5 轮中 4 轮改善；geometry 从 **2.468 ms 降到 2.155 ms（1.15×，−12.7%）**，3 轮全部改善。CPU `draw` 中位数 alpha 0.750 → 0.430 ms，geometry 1.030 → 0.684 ms。两个负载各 45 帧的逐帧 RGBA 与 PNG 与 before 完全一致。

单独做 uniform ring 的收益有限：原型里 alpha 只有 1.11×，geometry 无可测收益；**主要收益来自 pass 调度**。代价是峰值 RSS **+9.3 MiB**。alpha p95 中位数 2.899 → 2.961 ms，没有改善，本报告不做 p95 改善声明。正式验收状态未改动。

## 实验环境与身份

| 项 | 值 |
|---|---|
| 设备 | Intel(R) Iris(R) Xe Graphics，IntegratedGpu |
| 后端 / 驱动 | Dx12 / 31.0.101.4502 |
| 框架 | wgpu 30.0.1 |
| 工具链 | rustc 1.99.1，edition 2024，release，`lto="thin"`，`codegen-units=1` |
| 目标 | 640×480，MSAA4，`Rgba8UnormSrgb`，dpi 100 |
| 端点 | `update → render-target completion`，等待本次 submission；计时内无像素读回、PNG、磁盘写入 |
| 样本 | 5 warmup + 40 measured，全部样本保留 |
| 输入（冻结） | `timing-alpha.json` `fa12b995…32cf`；`timing-geometry.json` `e107c5d3…0b50` |
| 产品前源码树（`gx-engine/src`，110 文件） | `8a6f5561…9378`（pristine + 2 个文件中的仅测量字段） |
| 原型源码树（110 文件） | `e22f1579…0f7c`（`product-final`，env-switch 原型） |
| 产品后源码树（110 文件） | `ae5d4179…056d`（含复制后的 2 处 doc-only 编辑） |
| 产品前可执行文件 | `composite-b-before.exe` `071596e8…18ca` |
| 原型 5-arm 可执行文件 | `composite-b-after.exe` `b71fdfe3…6d45`，source identity `e6704c81…f14c` |
| 原型 final 可执行文件 | `composite-b-final.exe` `cd34563a…6450`，source identity `e6704c81…f14c` |
| 产品 A/B 可执行文件 | `composite-b-product.exe` `f46c3379…cfc2`，source identity `01d96a29…f386` |
| 最终产品重建可执行文件 | `composite-b-product.exe` `1e0ff54b…9e20`，source identity `ca24450b…4e19` |

`product-before` 快照在 pristine 产品上只加了 2 个文件中的仅测量字段（`uniform_writes`、`coverage_targets`、`merged_composite` 的默认值），让 before 臂输出与新链路同 schema 的计数；绘制、提交和资源路径未改。差异说明在 `tmp/composite-investigation-b/diff_measurement_files.py`。

产品 A/B 使用同一 driver 模板：before 臂按原链断言，product 臂额外断言 `merged_composite`、`uniform_writes=1`、`coverage_targets=5`、`scene_passes=1`。两臂只在路径依赖和这些计数断言上不同，绘制数学、MSAA4、颜色与合成契约相同。全部 107 份带 `source_identity` 的结果均为 `verified="unchanged"`。

采样期间持有 `tmp/performance-investigation-tasks/gpu-benchmark.lock`（任务 `composite-b`，原子新建，结束删除）。

## 1. 实际执行链

5 层冻结负载（4 条 line + 1 条 path；其中 1 条 dash、1 个 clip）的实测计数：

| 项 | 基线 before | 新链路 merged | 预算回退 fallback |
|---|---:|---:|---:|
| scene clear pass | 1 | 0（折入 composite 的 `LoadOp::Clear`） | 1 |
| coverage pass | 5 | 5 | 5 |
| composite pass | 5 | 1 | 5 |
| render pass 总数 | **11** | **6** | 11 |
| coverage target | 1 对（跨层复用） | 5 对（每层一对） | 1 对 |
| coverage draw | 11 | 11 | 11 |
| composite draw | 5 | 5（同一 pass 内） | 5 |
| composite uniform 写入 | 5 次 × 32 B | 1 次 × 1280 B | 1 次 × 1280 B |
| uniform slot / buffer 容量 | 5 / 8 | 5 / 8 | 5 / 8 |
| `FrameReport.scene_passes` | 6 | 1 | 6 |
| `FrameReport.uniform_writes` | 5 | 1 | 1 |
| `FrameReport.coverage_targets` | 1 | 5 | 1 |
| `FrameReport.merged_composite` | false | true | false |

新链路的编码顺序：

1. `FrameSchedule::plan` 在第一次 uniform 写入前完成顺序、clip、容量校验。
2. `coverage.ensure(device, spec, required)` 确保 5 对同 key 的 R8 MSAA4 + resolve target；预算按 `spec.total_bytes() × 5` 在分配前检查。
3. `bindings.write_all(queue, &uniforms)` 把 5 个 slot 按 256 B stride 打包，一次 `Queue::write_buffer`。
4. 按帧顺序逐层开 coverage pass，把该层现有几何编码进自己的 target，MSAA4 attachment + resolve，`StoreOp::Discard`。
5. 开一次 composite pass，`LoadOp::Clear(background)` 同时完成 scene clear；随后每层设置 scissor、动态 offset，画 fullscreen triangle，按帧顺序 Source-over。
6. 编码内没有 readback、present 或 wait。

预算回退路径在 `required > 0 && !coverage.fits(spec, required)` 时启用：只保留 1 对 target，恢复“独立 scene clear + 每层 coverage + 每层 composite”的旧 pass 布局，但 uniform 仍然一次上传。`merged_composite=false` 可直接观测到该路径。

语义保持：每层的 coverage union 仍由同一个 coverage pipeline 在该层自己的 target 内计算，自交、连接、cap/join 的并集规则不变；alpha 在 composite shader 里只应用一次；帧顺序、clip、scissor、Source-over、MSAA4 和编码字节契约均未改。基线复用 1 对 target 逐层 resolve 后立即合成，新链路把 5 个 resolved view 同时保留到一次 composite pass，二者的逐层语义等价。

## 2. 必须回答的问题

### 2.1 composite uniform ring 能否按正确动态对齐一次上传？整帧收益是多少？

可以。`CompositeUniformRing` 按设备 `min_uniform_buffer_offset_alignment` 校验过的 256 B stride 打包，`CompositeBindings` 为每个 coverage view 建一个 bind group，绘制时用动态 offset 选 slot。5 层时 ring 容量 8，写入 5 个 slot，共 1280 B，一次 `write_buffer`。

隔离收益（原型 3 轮中位数）：

| 对照 | alpha p50 | geometry p50 | 说明 |
|---|---:|---:|---|
| m0 → m1（只加 batch uniform） | 1.902 → 1.710（1.11×） | 2.527 → 2.619（0.96×） | alpha draw 0.841 → 0.663；geometry 无可测收益 |
| m1 → m2（加 per-layer target + 合并 composite） | 1.710 → 1.387（1.23×） | 2.619 → 2.073（1.26×） | 主要收益 |
| m2 → m3（再把 clear 折入） | 1.387 → 1.342（1.03×） | 2.073 → 2.202（0.94×） | alpha 稳定小胜；geometry 在噪声内 |
| m0 → m3（合计） | 1.902 → 1.342（1.42×） | 2.527 → 2.202（1.15×） | 对 before：alpha 1.45×，geometry 1.09× |

m0 是重构对照：它使用新的 executor/bindings，但保留 5 次 uniform 写入和旧 pass 布局；alpha 1.02×、geometry 0.95×，差异落在本轮观测到的轮间波动内。m3 相对 m2 的 geometry 中位数差 6%，逐轮为 m2 2.179 / 1.979 / 2.073，m3 2.202 / 2.214 / 1.884，方向不一致，落在本轮观测到的轮间波动内。保留 clear 折入的理由是它少一个 pass、少一次 scene load，且不增加任何工作；它不为 geometry 承诺稳定增益。

### 2.2 coverage/resolve、composite、encoder.finish、submit 和 wait 分别花多少时间？

本轮直接测量的是 CPU 分段与整帧端点（p50，ms）：

| 分段 | alpha before | alpha product | geometry before | geometry product | 来源 |
|---|---:|---:|---:|---:|---|
| `update`（resident apply） | 0.0002 | 0.0002 | 0.0008 | 0.0006 | 直接测量 |
| `draw`（update 开始 → submit 返回，含 `encoder.finish` 与 submit） | 0.750 | 0.430 | 1.030 | 0.684 | 直接测量 |
| `wait`（submit → completion） | 1.176 | 1.007 | 1.399 | 1.516 | 直接测量 |
| total | 1.974 | 1.435 | 2.468 | 2.155 | 直接测量 |

`draw` 包含 `update`；total 约等于 `draw + wait`，表中是各自分布的中位数，不能逐项相加当精确分解。`encoder.finish` 本轮没有单独插桩，上一轮在 Task A 落地前的链路上直接测得 0.47–0.66 ms；Task A 的 staging pool 落地后该值可能变化，本轮不把它当作新结论。

GPU 分段来自上一轮（Task A 落地前）同一场景、同一 MSAA4 的 timestamp 直接测量（本轮未重跑 timestamps）：

| 负载 | compute | scene clear | coverage 总和 | composite 总和 | GPU 总区间 |
|---|---:|---:|---:|---:|---:|
| alpha-only | 约 0 | 0.012–0.013 ms | 0.431–0.515 ms | 0.129–0.160 ms | 0.569–0.691 ms |
| geometry | 0.307–0.311 ms | 0.011–0.012 ms | 0.421–0.427 ms | 0.131–0.132 ms | 0.870–0.877 ms |

这些 timestamp 插在同一 encoder 的 compute、clear、每层 coverage 和 composite 前后，query resolve 在测量端点之外；GPU 区间从 compute 开始到最后合成结束，排除了队列前置 staging copy。插桩本身会影响命令/驱动开销，它只用于归因，不替代无插桩样本。`wait` 不能与 GPU 区间相加：它包含队列执行、前置上传、驱动完成通知与线程唤醒。

本轮新链路的 GPU 分解没有直接测量。可以确定的是：coverage 的逐层 raster 与 resolve 数量不变，composite 的 fragment 工作量按 scissor 面积不变，减少的是 4 个 render pass、4 次 scene load 和 1 个独立 clear pass。上一轮的 composite 总和只有 0.13–0.16 ms，scene clear 只有 0.012 ms，因此 GPU 侧的预期节省小于 CPU 侧观测到的 0.3 ms 量级；这与产品 `draw` 的下降一致。该归因由直接测量与 pass 结构推断组成；本轮没有 timestamps 的直接分解。

skip-coverage 诊断探针（m3 + 首帧后跳过 coverage raster，复用 resident resolved view）给出一个端点侧的界：

| 负载 | m3 p50 | probe p50 | 差值 | 图像 |
|---|---:|---:|---:|---|
| alpha | 1.342 | 1.009 | −0.333 ms | 45/45 不变 |
| geometry | 2.202 | 1.908 | −0.294 ms | 22/45 变化 |

这个差值包含 5 个 coverage pass、resolve 和 CPU pass 编码的移除，不能等同于 GPU coverage 时间；它与上一轮 timestamp 的 0.42–0.52 ms 同量级，差额来自重叠和编码侧。alpha 的输出不变只说明 alpha-only 帧的 coverage 在帧间静态；geometry 的 22/45 差异说明它不能作为产品路径，除非建立完整的 coverage 失效规则。

### 2.3 成本如何随层数、视口尺寸、有效覆盖面积、clip 和 MSAA 变化？

本轮冻结负载固定 5 层、640×480、MSAA4、1 个 clip；没有独立扫层数、视口、clip 面积或 MSAA。已有直接证据与可推断部分分开列出：

| 变量 | 本轮直接测量 | 已有证据 / 推断 |
|---|---|---|
| 层数 | 固定 5 层 | 上一轮同场景 1 / 3 / 5 / 10 层整帧 p50 为 0.569 / 1.438 / 1.885 / 3.214 ms，GPU 区间 0.116 / 0.350 / 0.597 / 1.014 ms。新链路 pass 数为 N+1，旧链路为 2N+1；固定 pass 开销的节省随层数增加而增大。 |
| 视口尺寸 | 固定 640×480 | 未扫。scene clear 为 4 B/像素，coverage MSAA4 attachment 为 4 B/像素，resolve 为 1 B/像素；这些项随像素数线性增长。4K 4x 单对约 39 MiB，5 层约 198 MiB，超过 64 MiB 预算，会走 fallback。 |
| 有效覆盖面积 | skip-coverage 探针给出 0.29–0.33 ms 的端点差值 | composite 对有效 scissor 画 fullscreen triangle，fragment 数按 scissor 面积而非实际墨迹面积；coverage raster 按几何与 MSAA 样本覆盖。 |
| clip | 冻结负载含 1 个 clip；空 clip 直接跳过该层 | clip 只影响 coverage/scissor 范围；clip 面积缩小会同时减少 coverage 和 composite 的像素工作。本轮未扫 clip 面积。 |
| MSAA | 产品契约 MSAA4 | 上一轮 MSAA1 诊断：alpha GPU 区间约 0.268 ms，geometry 约 0.571 ms，coverage 约 0.146–0.147 ms。MSAA1 改变画质，只作成本探针，未改产品契约。 |

结论：层数增加会放大新链路的 pass 节省；视口、clip 面积和 MSAA 的结论目前主要来自像素线性关系与上一轮证据，本轮没有独立扫参，属于证据缺口；已证结论仅限本轮直接测量的部分。

### 2.4 缩小合成区域、复用有效 coverage、调整 pass 调度，哪个方向最值得继续？

**调整 pass 调度最值得继续，已落地。** 理由：

1. 它不改变绘制数学、MSAA4、颜色、clip 或 Source-over，只改变 pass 的组织；图像 45 帧 × 2 负载 × 4 个原型模式全部零差异。
2. 它同时减少 CPU 侧的 pass 编码与 submit 路径工作量，并减少 GPU 侧 pass 数；产品 `draw` 下降 0.32–0.35 ms。
3. 回退路径明确：预算装不下每层一个 target 时回到旧布局，正确性不变。

**复用 coverage 是下一个候选，但本轮不落地。** alpha-only 帧的 coverage 在帧间静态，探针显示 0.33 ms 的潜在收益；geometry 帧每帧改变 coverage，探针造成 22/45 帧差异。产品化需要覆盖 data revision、view、width、cap/join、dash、curve tolerance、target/clip 的完整失效规则，并证明失效时重新 raster 的路径。本轮证据不足以承担该风险。

**缩小合成区域不优先。** 当前 composite 已经按 resolved clip 设置 scissor，fragment 只跑在 scissor 内。进一步收缩到几何紧包围盒需要把线宽、cap/join、AA 边界、dash、curve tolerance 和 DPI 都算进去，过小区域会裁掉墨迹；收益主要是 composite 的 fragment 数，而上一轮 composite 总和只有 0.13–0.16 ms，风险收益比不如 pass 调度。

**MSAA1 不作为方向。** 它改变画质，只能作为诊断探针。

### 2.5 方案需要什么额外资源、缓存失效规则和跨帧回收机制？

- **额外资源**：5 对 R8 MSAA4 + resolve target，640×480 时每对约 1.47 MiB，合计约 7.3 MiB；一个 8×256 B 的 uniform ring（2 KiB）；5 个 bind group。进程峰值 RSS 实测 +9.3 MiB。
- **预算**：`DEFAULT_COVERAGE_BUDGET_BYTES = 64 MiB`。默认预算覆盖 1 个 4K 4x target（约 39 MiB）或 5 个 640×480 4x target（约 7.3 MiB）。预算检查发生在任何纹理创建之前；超预算时 `fits` 返回 false，帧走单 target 的旧布局。
- **失效规则**：coverage target key 包含宽、高、sample count 和格式。key 不变且层数不超过已驻留数量时复用；层数增加时追加；key 变化（resize、sample count 变化）时整组替换一次。`CoveragePool` 的 generation 在 create、recreate、release 时递增。
- **bind group 失效**：executor 比较 `bindings_generation` 与当前 lease generation，并在 bind group 数量不足或 ring 容量不足时重建；`FrameReport.binding_rebuilds` 记录。resize 和 release 都会清空 bindings。
- **跨帧回收**：`CoverageTargets` 跨帧持有整组 target；`acquire_multi` 按 `spec.total_bytes() × layers` 记账，`release` 释放。稳定 key 和层数下没有逐帧分配。
- **wgpu 引用计数**：替换或释放时，旧的 texture/view 可能仍被 bind group 或 in-flight command buffer 引用，wgpu 在最后一个引用消失后才释放；因此 pool 的字节计数只作预算记账，物理 VRAM 峰值以实际测量为准；短时间内可能同时存在两组。代码注释和 `CoveragePool` 文档都明确这一点。
- **提交顺序**：uniform 的 `write_buffer` 在编码 pass 之前调用；wgpu 保证同一队列的写入在 submit 时对后续命令可见。没有新增 submit、readback 或 wait。
- **回退**：回退只改变 coverage 布局和 pass 数，uniform 仍一次上传；`FrameReport` 的 `merged_composite`、`coverage_targets`、`scene_passes` 可直接区分两条路径。

## 3. 假设 → 实验 → 结果

| 假设 | 实验 | 结果 |
|---|---|---|
| uniform ring 单独就能带来主要收益 | m0 vs m1，3 轮 | **部分成立**：alpha 1.11×，geometry 0.96×；geometry 无可测收益 |
| 合并 composite pass 是主要收益 | m1 vs m2，3 轮 | 成立：alpha 1.23×，geometry 1.26× |
| clear 折入 composite 稳定有利 | m2 vs m3，3 轮 | alpha 1.03×；geometry 0.94×，在轮间噪声内；保留因为少一个 pass 且不增加工作 |
| 新布局保持逐帧像素一致 | 45 帧 × 2 负载 × m0/m1/m2/m3 + 原型 final + 产品 | 成立：RGBA 与 PNG 差异均为 0 |
| 跳过 coverage 可作为产品优化 | m3 + skip coverage，2 负载 | **不成立**：alpha 图像不变，geometry 22/45 帧变化；只能作诊断 |
| 回退路径保持正确 | `fits` / `acquire_multi` 单测 + 代码审查 | 单测覆盖预算与层数变化；未在 4K target 上端到端跑过 |
| 产品能复现原型收益 | 产品 5 alpha + 3 geometry 轮 | 成立但不对称：alpha 中位数 1.38×，geometry 1.15×；alpha 有 1 轮 0.920× |
| p95 也同步改善 | 产品 A/B | **不成立（alpha）**：2.899 → 2.961；geometry 3.987 → 2.872 改善 |
| 改动内存中性 | peak RSS | **不成立**：+9.3 MiB |
| 重构本身没有稳定方向 | m0 vs before | alpha 1.02×，geometry 0.95×；差异在轮间波动内 |

## 4. 隔离原型 A/B

### 4.1 5-arm 三轮

同一 `composite-b-after.exe`，只通过 `GX_C04_COMPOSITE_MODE` 切换：

- m0：重构后的 executor，旧布局（5 次 uniform 写入、1 对 target、独立 clear + 5 个 composite pass）。
- m1：m0 + 一次 batch uniform。
- m2：m1 + 每层一个 coverage target + 一次合并 composite（独立 clear，composite `LoadOp::Load`）。
- m3：m2 + clear 折入合并 composite（`LoadOp::Clear`）。

三轮顺序分别为 before/m0/m1/m2/m3、m3/m2/m1/m0/before、m1/m3/before/m2/m0。

`timing-alpha.json`（p50 / p95，ms）：

| 轮 | before | m0 | m1 | m2 | m3 |
|---|---:|---:|---:|---:|---:|
| 1 | 1.944 / 5.027 | 2.296 / 5.460 | 1.710 / 5.635 | 1.387 / 4.059 | 1.460 / 5.129 |
| 2 | 2.073 / 4.558 | 1.902 / 5.413 | 1.952 / 5.144 | 3.157 / 12.557 | 1.342 / 3.067 |
| 3 | 1.778 / 5.272 | 1.773 / 5.072 | 1.571 / 5.552 | 1.341 / 4.593 | 1.334 / 4.035 |
| 中位 | **1.944 / 5.027** | 1.902 / 5.413 | 1.710 / 5.552 | 1.387 / 4.593 | **1.342 / 4.035** |

`timing-geometry.json`（p50 / p95，ms）：

| 轮 | before | m0 | m1 | m2 | m3 |
|---|---:|---:|---:|---:|---:|
| 1 | 2.661 / 5.735 | 2.404 / 5.413 | 3.099 / 7.175 | 2.179 / 4.607 | 2.202 / 4.997 |
| 2 | 2.395 / 5.771 | 2.700 / 5.567 | 1.987 / 5.791 | 1.979 / 5.588 | 2.214 / 5.610 |
| 3 | 2.377 / 4.707 | 2.527 / 4.377 | 2.619 / 4.133 | 2.073 / 3.560 | 1.884 / 3.268 |
| 中位 | **2.395 / 5.735** | 2.527 / 5.413 | 2.619 / 5.791 | 2.073 / 4.607 | **2.202 / 4.997** |

m2 第 2 轮 alpha 的 3.157 / 12.557 是明显尖峰，中位数取 r1 的 1.387；尖峰样本保留，代表环境波动。p95 的轮间波动大于 p50；m3 alpha p95 中位数 4.035，好于 before 的 5.027；geometry p95 4.997，略好于 before 的 5.735。

### 4.2 原型 final（去掉 env switch 后）

5 轮 alpha、6 轮 geometry，交替顺序：

| 轮 | alpha before | alpha final | 比值 | geometry before | geometry final | 比值 |
|---|---:|---:|---:|---:|---:|---:|
| 1 | 2.035 / 3.983 | 1.391 / 3.591 | 1.462× | 2.684 / 4.408 | 1.851 / 4.007 | 1.450× |
| 2 | 2.118 / 3.510 | 1.462 / 3.605 | 1.448× | 2.843 / 5.542 | 2.181 / 3.729 | 1.303× |
| 3 | 1.945 / 3.546 | 1.632 / 2.651 | 1.192× | 2.857 / 4.478 | 3.971 / 5.412 | **0.719×** |
| 4 | 2.784 / 4.331 | 1.870 / 3.922 | 1.489× | 2.442 / 5.126 | 2.009 / 3.631 | 1.215× |
| 5 | 1.785 / 3.059 | 1.548 / 2.843 | 1.153× | 2.279 / 4.578 | 1.919 / 3.734 | 1.188× |
| 6 |  |  |  | 2.641 / 4.769 | 2.264 / 3.437 | 1.166× |
| 中位（alpha 5 轮；geometry 前 5 轮） | **2.035 / 3.546** | **1.548 / 3.591** | 1.315× | **2.684 / 4.578** | **2.009 / 3.734** | 1.336× |

alpha 的 5 轮全部改善；geometry 的 6 轮中 5 轮改善，第 3 轮 3.971 ms 是尖峰（同轮 before 2.857，环境噪声），第 6 轮 1.166×。alpha p95 中位数 3.546 → 3.591，略差，与本轮 alpha p95 的结论一致。

## 5. 产品落地

### 5.1 修改文件

| 文件 | 改动 |
|---|---|
| `src-core/gx-engine/src/render/coverage/pool.rs` | `CoverageLease.layers`、`CoveragePool.resident_layers`、`acquire_multi(spec, layers)`；预算按 `spec.total_bytes() × layers` 在分配前检查；`acquire()` 委托 `acquire_multi(…, 1)`。新增 2 个单测。 |
| `src-core/gx-engine/src/render/coverage/gpu.rs` | `CoverageTargets` 从单对 target 变为 `Vec<CoverageAllocation>`；`ensure(device, spec, layers)` 复用/追加/整组替换；`fits`、`views_at(index)`、`layers`；`views()` 仍是 index 0。分配在 validation + OOM error scope 下事务化，失败保留旧组。 |
| `src-core/gx-engine/src/render/coverage/mod.rs` | allocation 文档更新；删除“GPU execution remains unvalidated”，改为逐帧比对过的状态说明。 |
| `src-core/gx-engine/src/render/composite/gpu.rs` | 新增 `CompositeUniformRing`（`write_all` 一次打包、`draw` 动态 offset）和 `CompositeBindings`（ring + 每层一个 bind group）；抽出 `check_uniform_alignment`、`create_composite_bind_group`；`CompositeBinding` 保留并复用这些 helper。 |
| `src-core/gx-engine/src/render/composite/mod.rs` | re-export `CompositeUniformRing`、`CompositeBindings`；模块文档更新执行路线与 GPU 验证状态。 |
| `src-core/gx-engine/src/render/composite/frame/executor.rs` | `TransparentFrameExecutor.binding` 改为 `bindings: Option<CompositeBindings>` + `bindings_generation`；`new` 初始化，`resize`/`release` 清空。 |
| `src-core/gx-engine/src/render/composite/frame/mod.rs` | `FrameReport` 新增 `uniform_writes`、`coverage_targets`、`merged_composite`；模块文档改写执行顺序。 |
| `src-core/gx-engine/src/render/composite/frame/encode.rs` | 重写：`merged = required > 0 && coverage.fits(spec, required)`；merged 路径每层自己的 coverage target + 一次 composite pass（`LoadOp::Clear(background)`、每层 scissor、动态 offset）；fallback 路径恢复旧布局；两条路径都一次 batch uniform。新增 `create_bindings`、`begin_composite_pass`、`encode_scene_clear`。 |

产品源码树与 `product-before` 快照逐文件比较，只有上述 8 个文件不同，文件数同为 110，无新增/删除文件。`render/upload/`、`render/mod.rs`、`render/line/`、`render/offscreen/`、`render/surface/`、`present.rs`、`blend.rs`、`stats.rs`、`composite.wgsl`、`coverage.wgsl` 均未改。

接口边界：本方案没有请求任务 A 的 `UploadBatch` 接口。composite uniform 的批量上传由 `render/composite/gpu.rs` 内的 `CompositeUniformRing` 完成，属于任务 B 的所有权范围；Task A 的 staging pool 继续负责 line/dash/curve。两者都通过 `Queue::write_buffer` 在 submit 前写入，按调用顺序可见。

### 5.2 产品 A/B

产品臂为最终实现，hardcoded 断言 `merged_composite=true`、`uniform_writes=1`、`coverage_targets=5`、`scene_passes=1`；before 臂为 `product-before` 快照。5 轮 alpha、3 轮 geometry，交替顺序。

`timing-alpha.json`（p50 / p95，ms）：

| 轮 | before | product | 比值 | draw before → product | wait before → product |
|---|---:|---:|---:|---:|---:|
| 1 | 1.968 / 2.899 | 2.139 / 3.038 | **0.920×** | 0.745 → 0.885 | 1.157 → 1.198 |
| 2 | 1.979 / 2.747 | 1.416 / 2.010 | 1.397× | 0.750 → 0.410 | 1.286 → 1.007 |
| 3 | 1.974 / 2.700 | 1.435 / 3.016 | 1.376× | 0.762 → 0.416 | 1.165 → 1.024 |
| 4 | 1.956 / 3.429 | 1.379 / 2.867 | 1.419× | 0.736 → 0.442 | 1.176 → 0.924 |
| 5 | 2.024 / 3.124 | 1.514 / 2.961 | 1.336× | 0.756 → 0.430 | 1.184 → 1.007 |
| 中位 | **1.974 / 2.899** | **1.435 / 2.961** | 1.376× | 0.750 → 0.430 | 1.176 → 1.007 |

`timing-geometry.json`（p50 / p95，ms）：

| 轮 | before | product | 比值 | draw before → product | wait before → product |
|---|---:|---:|---:|---:|---:|
| 1 | 2.684 / 5.479 | 2.611 / 4.023 | 1.028× | 1.036 → 0.836 | 1.413 → 1.516 |
| 2 | 2.375 / 3.477 | 2.155 / 2.872 | 1.102× | 0.972 → 0.684 | 1.384 → 1.544 |
| 3 | 2.468 / 3.987 | 1.908 / 2.862 | 1.294× | 1.030 → 0.618 | 1.399 → 1.267 |
| 中位 | **2.468 / 3.987** | **2.155 / 2.872** | 1.145× | 1.030 → 0.684 | 1.399 → 1.516 |

- alpha 第 1 轮是 fresh build 后的首轮，product 2.139 ms、draw 0.885 ms，随后 4 轮全部改善；同轮 before 没有异常。该轮保留在表中，不剔除。
- alpha p95 中位数 2.899 → 2.961（+2.1%），逐轮 3/5 改善但中位数略差；不做 p95 改善声明。
- geometry p95 3.987 → 2.872（1.39×），3 轮全部改善；但 geometry 只有 3 轮，样本量小于 alpha。
- `wait` 在 geometry 上升 1.399 → 1.516，与总 p50 改善同时出现；wait 受队列、前置上传和唤醒影响，不能单独当作退化或收益。

### 5.3 资源代价与峰值 RSS

| 负载 | before peak RSS | product peak RSS | 差值 |
|---|---:|---:|---:|
| alpha | 148.7 MiB | 158.0 MiB | **+9.3 MiB** |
| geometry | 149.3 MiB | 158.5 MiB | **+9.2 MiB** |

coverage target 的理论占用是 5 × 1.47 MiB ≈ 7.3 MiB；余下约 2 MiB 来自 bind group、texture view、uniform ring 和分配器。这里是进程 peak RSS；VRAM 占用以实际测量为准；`CoveragePool` 的字节计数是预算记账，wgpu 引用计数允许旧组在 in-flight 工作完成前短暂共存。

### 5.4 定向回归

| 命令 | 结果 |
|---|---|
| `cargo check -p matplotlib-gx-core --features gpu,experimental-composite --release --offline --target-dir output/build/composite-investigation-b/check-product` | 通过 |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy -p matplotlib-gx-core --features gpu,experimental-composite --lib --bins --offline --target-dir output/build/composite-investigation-b/clippy-product -- -D warnings` | 0 warning |
| `cargo test … --test c04_composite_contract -- --test-threads=1` | 29 passed |
| `cargo test … --test c04_frame_contract -- --test-threads=1` | 13 passed |
| `cargo test … --lib coverage::pool -- --test-threads=1` | 6 passed |

新增单测：`multi_layer_lease_charges_the_whole_set`、`changing_layer_count_recreates_and_reports_new_bytes`。未运行无关全量测试。

最终产品在 2 处 doc-only 编辑后重新构建（`1e0ff54b…9e20`），做了一次 smoke：alpha p50 1.281 ms、geometry p50 1.958 ms，两负载均为 `merged_composite=true`、`uniform_writes=1`、`coverage_targets=5`、`scene_passes=1`。完整产品 A/B（alpha 5 轮、geometry 3 轮）在 doc-only 编辑前的构建（`f46c3379…cfc2`）上完成；编辑不改变代码路径，但最终二进制没有重跑完整 A/B。

### 5.5 证据修正

第一版 `run_ab.ps1` 在 PowerShell 循环里泄漏了 `GX_C04_COMPOSITE_MODE`：round 1 的 geometry before 臂继承了上一轮的 mode，driver-before 期望 1 次 uniform 写入而基线写 5 次，进程退出 1。修正为每次 before 运行前显式设置 `GX_C04_COMPOSITE_MODE=0` 并清除 `GX_C04_SKIP_COVERAGE`，同时删除旧输出；随后 30 份原型结果全部干净生成。失败轮不计入分析。

## 6. 图像证据

每个模式、每个负载导出 45 帧（5 warmup + 40 measured），逐帧读回 RGBA、计算 SHA-256，同时保存 PNG。

| 对比 | 负载 | 帧数 | RGBA 差异 | PNG 差异 | 首个差异帧 |
|---|---|---:|---:|---:|---|
| m0 vs before | alpha | 45 | 0 | 0 | 无 |
| m1 vs before | alpha | 45 | 0 | 0 | 无 |
| m2 vs before | alpha | 45 | 0 | 0 | 无 |
| m3 vs before | alpha | 45 | 0 | 0 | 无 |
| m0 vs before | geometry | 45 | 0 | 0 | 无 |
| m1 vs before | geometry | 45 | 0 | 0 | 无 |
| m2 vs before | geometry | 45 | 0 | 0 | 无 |
| m3 vs before | geometry | 45 | 0 | 0 | 无 |
| 原型 final vs before | alpha | 45 | 0 | 0 | 无 |
| 原型 final vs before | geometry | 45 | 0 | 0 | 无 |
| 产品 vs before | alpha | 45 | 0 | 0 | 无 |
| 产品 vs before | geometry | 45 | 0 | 0 | 无 |
| skip-coverage probe vs before | alpha | 45 | 0 | 未比较 | 无 |
| skip-coverage probe vs before | geometry | 45 | **22** | 未比较 | 1 |

冻结负载的 5 层包含交叠、z-order 交错、1 个 clip、5 个不同 alpha、1 条 dash 和 1 条 path；逐帧检查覆盖 warmup 和全部中间帧。同一 Artist 的自交、连接、cap/join 并集由 `c04_composite_contract` 的 `self_overlap_and_multiple_runs_reduce_to_one_union`、`body_join_and_cap_overlap_apply_alpha_once` 等用例覆盖。geometry 的 22/45 探针差异是 skip-coverage 改变输出的直接证据，该路径只用于诊断；产品路径不包含 skip-coverage。

## 7. 影响范围与剩余风险

1. **alpha p95 没有改善。** 2.899 → 2.961 ms（+2.1%）；p50 的改善明确，p95 不能承诺。两个 arm 都出现过 15–35 ms 的环境尖峰。
2. **峰值 RSS +9.3 MiB。** 5 对 coverage target 是主要来源。64 MiB 预算下，640×480 5 层余量充足；4K 5 层会超过预算并回退。
3. **回退路径没有端到端跑过。** `fits`、`acquire_multi` 和 `ensure` 有单测，但 4K target 上的实际 fallback 帧、图像和性能未验证。正式扩大范围前应补一个 4K 或 10 层 smoke。
4. **`CompositeUniformRing::write_all` 每帧分配一个 `Vec<u8>`。** 5 层是 1280 B；4096 层上限时约 1 MiB/帧。当前场景可忽略，dense/many-layer 场景应考虑复用 staging 或接入任务 A 的上传池。
5. **composite ring 仍走 native `Queue::write_buffer`。** 它把 5 次调用降为 1 次，但没有复用 Task A 的 staging pool；如果未来 uniform payload 或层数增大，这里是下一个上传优化点。
6. **没有构造 dense / small / 多图元动态场景。** 本轮只有两份冻结的 5 层负载；contract 测试覆盖并集、顺序、clip，但没有 dense 场景的逐帧图像检查。
7. **视口、clip 面积、覆盖面积、层数没有本轮独立扫参。** 相关结论来自上一轮 timestamp/层数扫参、像素线性关系和本轮 probe，已在 §2.3 标明证据等级。
8. **wgpu 引用计数使预算记账覆盖逻辑驻留。** 替换或 resize 时旧组可能短暂共存；`CoveragePool` 文档已说明 resident_bytes 只作预算记账，物理 VRAM 峰值可能更高。
9. **正式验收状态未变。** 本报告不把实验速度比标为统一验收 PASS；未 commit、未 push、未改依赖、未改验收标准或 Baseline。

## 8. 复现

```text
# 产品 check / fmt / clippy（仓库根目录）
cargo check -p matplotlib-gx-core --features gpu,experimental-composite --release --offline --target-dir output/build/composite-investigation-b/check-product
cargo fmt --all -- --check
cargo clippy -p matplotlib-gx-core --features gpu,experimental-composite --lib --bins --offline --target-dir output/build/composite-investigation-b/clippy-product -- -D warnings

# 产品 driver（tmp/composite-investigation-b/driver-product）
cargo build --release --offline --target-dir D:/project_2/matplotlib-GX-dev/matplotlib-GX/output/build/composite-investigation-b/driver-product

# 产品 A/B 与逐帧图像
powershell -NoProfile -ExecutionPolicy Bypass -File tmp/composite-investigation-b/run_product_ab.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File tmp/composite-investigation-b/run_product_images.ps1
python tmp/composite-investigation-b/analyze_product.py output/2026-11-13/0912-composite-b/product-ab
python tmp/composite-investigation-b/compare_product_images.py output/2026-11-13/0912-composite-b

# 原型 5-arm、final、probe
powershell -NoProfile -ExecutionPolicy Bypass -File tmp/composite-investigation-b/run_ab.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File tmp/composite-investigation-b/run_final_ab.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File tmp/composite-investigation-b/run_final_ab_extra.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File tmp/composite-investigation-b/run_final_geometry6.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File tmp/composite-investigation-b/run_images.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File tmp/composite-investigation-b/run_probes.ps1
python tmp/composite-investigation-b/analyze_rounds.py output/2026-11-13/0912-composite-b/ab
python tmp/composite-investigation-b/analyze_final.py output/2026-11-13/0912-composite-b/final-ab
python tmp/composite-investigation-b/compare_images.py output/2026-11-13/0912-composite-b/images
python tmp/composite-investigation-b/compare_final_images.py output/2026-11-13/0912-composite-b
python tmp/composite-investigation-b/compare_probe.py output/2026-11-13/0912-composite-b

# 身份
python tmp/composite-investigation-b/hashes.py output/2026-11-13/0912-composite-b

# 定向回归
cargo test -p matplotlib-gx-core --features gpu,experimental-composite --offline --target-dir output/build/composite-investigation-b/test-product --test c04_composite_contract -- --test-threads=1
cargo test -p matplotlib-gx-core --features gpu,experimental-composite --offline --target-dir output/build/composite-investigation-b/test-product --test c04_frame_contract -- --test-threads=1
cargo test -p matplotlib-gx-core --features gpu,experimental-composite --offline --target-dir output/build/composite-investigation-b/test-product --lib coverage::pool -- --test-threads=1
```

证据目录：`output/2026-11-13/0912-composite-b/`

- `ab/`：30 份原型 5-arm 结果。
- `images/`：5 个 arm × 2 负载 × 45 PNG + `result.json`。
- `probes/`：skip-coverage 两负载的 45 帧与结果。
- `final-ab/`、`final-images/`、`final-smoke/`、`final-rebuild/`：原型 final 与最终产品重建。
- `product-ab/`：16 份产品结果（alpha 5 轮、geometry 3 轮）。
- `product-images/`：产品 2 负载 × 45 PNG + `result.json`。

## 9. 交付清单对照

| 要求 | 位置 |
|---|---|
| 实际执行链与 CPU/GPU 分段成本，注明计时包含/排除项 | §1、§2.2 |
| 假设 → 控制实验 → 结果，包含失败和无收益实验 | §3 |
| 至少一个候选方向的完整 A/B、逐帧图像与资源代价 | §4、§6、§5.3 |
| 原始样本、全部轮次、复现命令、设备/构建/源码/输入身份 | §4、§5.2、§8，`output/…` 目录 |
| 推荐方案排序、影响模块、依赖 A 的接口、未验证条件 | §2.4、§5.1、§7 |
| 明确结论：建议实施 / 证据不足 / 不建议 | §结论：建议实施，已落地；正式验收状态未变 |

本报告不把实验速度比标为统一验收 PASS；冻结标准、预算与 Baseline 未改动。
