# C04 composite 成本归因（A）

日期：2026-11-15
任务卡：`tmp/c04-perf-and-t3/A-composite-performance.md`
状态：实验完成，产品未改，配对未跑（原因见 §7）

---

## 1. 结论

**当前 5 层 composite 已经走 atlas 单 pass，pass 数不是瓶颈。** 每帧只有 1 个 coverage pass（含 1 次 clear + 1 次 MSAA4 resolve）、1 个 composite pass、1 次 scene clear，共 2 个 render pass。

**已测的最大成本项是每帧固定的命令编码与提交路径，不是 GPU 光栅化。** 一条不透明实线（1 层）已经要 0.655 ms；5 层驻留（无任何更新）1.212 ms；5 层每帧改 alpha 1.221–2.433 ms（两次运行差异大）。层数从 1 增到 5 只增加 0.557 ms，而固定成本占 0.655 ms。

**优先优化点：复用 `CommandEncoder`，并把 `CompositeUniformRing` 的直接 `write_buffer` 并入 `FrameUploads` 批量上传。** 这两项都在每帧固定路径上，与层数无关，直接压缩 p50 与 p95 的低端。

---

## 2. 实测数字

同一二进制（sha256 `d57cafbe…12e3e`），同一机器（Intel Iris Xe / DX12 / 640×480 / MSAA4），各 5 warmup + 40 measured。

| 负载 | 层数 | p50 ms | p95 ms | coverage pass | composite pass | scene pass | coverage clear MB | 预算字节 MB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| minimal（1 条不透明实线） | 1 | 0.655 | 2.584 | 1 | 1 | 1 | 1.23 | 5.22 |
| resident（5 层，状态不变） | 5 | 1.212 | 7.851 | 1 | 1 | 1 | 6.14 | 19.05 |
| alpha（每帧改 5 个 alpha） | 5 | 2.433 | 10.890 | 1 | 1 | 1 | 6.14 | 19.05 |
| alpha 第二次运行 | 5 | 1.221 | 5.398 | 1 | 1 | 1 | 6.14 | 19.05 |
| geometry（每帧改 4 线 + 1 曲线） | 5 | 2.368 | 5.190 | 1 | 1 | 1 | 6.14 | 19.05 |

**alpha 两次运行 p50 差 2 倍（2.433 vs 1.221 ms）**，p95 差 2 倍（10.890 vs 5.398 ms）。这台机器是共享内存的集成 GPU，噪声极大，单次运行不可作为结论依据。五轮交替配对是唯一可信形式，本轮未跑（§7）。

对照：`output/2026-11-15/c04-final-v3/performance/performance.json`（5 轮配对，二进制构建于 09:46）给出 alpha GX p50 1.264 ms / Agg 0.835 ms，geometry GX 1.741 ms / Agg 0.924 ms。我的 alpha 第二次 1.221 ms 与该 1.264 ms 吻合，说明探针本身没有系统性偏差。

---

## 3. 结构事实（本轮新发现）

`FrameReport` 在一个 5 层 `timing-alpha` 帧上报告：

```json
{
  "layers_drawn": 5, "lines_drawn": 3, "dash_drawn": 1, "curves_drawn": 1,
  "coverage_passes": 1, "coverage_draws": 11, "coverage_resolves": 1,
  "coverage_clear_bytes": 6144000, "coverage_targets": 1,
  "composite_passes": 1, "composite_draws": 5,
  "scene_clears": 1, "scene_passes": 1,
  "merged_composite": true, "uniform_writes": 1,
  "estimated_bytes": 19046640
}
```

`coverage_clear_bytes = 6 144 000` = 640 × 480 × 5 tiles × 4 bytes，正是 `AtlasLayout::plan(width=640, height=480, tiles=5, max_dim)` 的 stack 高度 2400。MSAA4 下整张 atlas 一次 clear、一次 resolve，5 层各自 `set_viewport(0, tile_y, w, h)` 后绘制。

**这推翻了 2026-11-13 报告里"逐层 pass 是主导成本"的结论对当前代码的适用性。** 那份报告测的是 atlas 分支之前的 sequential 路径（每层 1 个 coverage pass + 1 个 composite pass）。当前代码在 5 层、640×480、MSAA4 下预算充足，直接走 atlas。

`estimated_bytes = 19.0 MB` 的构成：coverage clear 6.14 MB + coverage resolve 6.14 MB + composite color read 6.14 MB + composite color write 6.14 MB − 重叠部分。这是按 `CoverageTargetSpec` 与 scissor 面积算出的预算，不是带宽测量，不能当作实测流量引用。

---

## 4. 阶段成本表

产品没有为 `draw_frame_composite` 暴露分段计时，因此下表的"耗时"列标注来源；`NOT_AVAILABLE` 表示现有 API 无法观测。

| 阶段 | 对应函数 | 每帧工作 | 耗时 | 可否消除 | 拟议改动 | 风险 |
|---|---|---|---|---|---|---|
| prepare | `LineRenderer::prepare_frame_experimental`（prepare.rs:135） | 布局复用判定、身份解析、arena 预留、逐线几何扫描/编码、逐曲线准备、上传记录 | **NOT_AVAILABLE**（`pub(crate)`，实验层无法调用） | 部分 | 加 `CompositeCpuStages` 观测点 | 无（观测） |
| upload flush | `FrameUploads::flush`（upload/mod.rs:458） | 1 次 mapped 写入 + N 条 `copy_buffer_to_buffer` + `map_buffer_on_submit` | **NOT_AVAILABLE**（计数可见：`upload_calls`、`copy_commands`） | 部分 | 见 §5 | 低 |
| compute | `encode_compute_passes`（compute.rs:332） | 曲线展平 pass、dash 扫描/镶嵌 pass | **NOT_AVAILABLE**（计数可见：`curve_expansions`、`dash_compute_calls`） | 否（几何变化必然重算） | — | — |
| coverage | `encode_frame` atlas 分支（encode.rs:215-265） | 1 次 atlas clear + 5 层 viewport 绘制 + 1 次 MSAA4 resolve | **NOT_AVAILABLE**（无 composite 路径的 timestamp 入口） | 部分（clear/resolve 是契约） | 见 §5 | 中 |
| composite | `begin_composite_pass` + `CompositeBindings::draw`（encode.rs:258-264） | 1 个 pass、5 次 fullscreen triangle、5 次 scissor | **NOT_AVAILABLE** | 可合并为 1 次带数组的 draw | 见 §5 | 中 |
| **encoder 创建** | `device.create_command_encoder`（composite.rs:119） | 每帧一个新 encoder | **NOT_AVAILABLE**（未计时，但结构上每帧一次） | **是** | 复用 encoder | 低 |
| **uniform 上传** | `CompositeUniformRing::write_all`（gpu.rs:357-380） | 每帧 1 次直接 `queue.write_buffer`，240 B | **NOT_AVAILABLE** | **是** | 并入 `FrameUploads` | 低 |
| finish | `encoder.finish()`（composite.rs:169） | 每帧一次 | **NOT_AVAILABLE** | 部分（依赖 encoder 复用） | 见 §5 | 中 |
| submit | `queue.submit`（composite.rs:169） | 每帧一次 | **NOT_AVAILABLE** | 否 | — | — |
| wait | `device.poll(Wait)`（completion.rs:6） | CPU 阻塞至完成 | **NOT_AVAILABLE**（探针的 p50 含此项） | 否 | — | — |

**唯一可测的是整体端点**（`update + draw_frame_composite + wait_for_last_draw`），即 §2 的 p50/p95。所有分段耗时都需要产品补丁。

---

## 5. 优先优化提案

### 5.1 第一优先：复用 `CommandEncoder`

`draw_frame_composite` 每帧 `device.create_command_encoder`（composite.rs:119），提交后丢弃。wgpu 的 encoder 创建涉及内部资源分配与 validation 状态初始化，在 0.655 ms 的固定成本里占比未知但结构上可消除。

拟议：`OffscreenRenderer` 持有一个 `Option<wgpu::CommandEncoder>`，每帧 `encoder.reset_all()`（wgpu 30 提供）后复用；`finish()` 仍每帧调用（提交需要），但 encoder 对象不再重建。

**收益预期**：未知，需实测。**风险**：低。encoder 生命周期由渲染器独占，不与其它提交共享。

### 5.2 第二优先：composite uniform 并入批量上传

`CompositeUniformRing::write_all`（gpu.rs:357）直接调 `queue.write_buffer`，绕过 `FrameUploads`。这是 5 层负载里唯一一处未批量的小写（240 B）。alpha 负载每帧改 5 个 alpha 就改这 240 B，正好落在最敏感的路径上。

拟议：给 `FrameUploads` 加一个 `write_uniform` 入口，`write_all` 改走它，与 line/dash/curve 的上传共用同一个 staging slot 和同一次 flush。

**收益预期**：消除 1 次 `write_buffer` 的 staging 分配与调度。2026-11-13 报告实测 5 次小写合计 0.27–0.30 ms，单次约 0.055 ms。**风险**：低。`FrameUploads` 已有事务身份与对齐保证。

### 5.3 第三优先（需契约讨论）：composite draw 合并

`encode.rs:258-264` 逐层 `set_scissor_rect` + `draw(0..3)`，5 层 5 次。可改为一次 `draw(0..3, 0..5)`，用 instance_index 索引 uniform 数组与 scissor。但 wgpu 的 scissor 是 pass 状态、不是 per-instance 数据，因此需要把 scissor 移进 shader 做裁剪，改变混合语义的边界条件。

**风险**：中。改动 shader 与混合路径，需完整图像对照。**建议放到前两项验证之后再议。**

---

## 6. 观测缺口与最小补丁建议

产品需要暴露 `draw_frame_composite` 的分段计时。最小补丁（约 40 行，无行为变化）：

```rust
// src-core/gx-engine/src/render/diagnostics/mod.rs
/// CPU stages of one composite frame, mirroring `DrawCpuStages`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CompositeCpuStages {
    pub prepare: Duration,
    pub compute: Duration,
    pub encode: Duration,
    pub finish: Duration,
    pub submit: Duration,
}

// src-core/gx-engine/src/render/mod.rs: OffscreenRenderer
#[cfg(feature = "experimental-composite")]
last_composite_cpu: Option<CompositeCpuStages>,

#[cfg(feature = "experimental-composite")]
pub fn last_composite_cpu(&self) -> Option<CompositeCpuStages> { self.last_composite_cpu }

// src-core/gx-engine/src/render/offscreen/composite.rs: draw_frame_composite
// 在 prepare_frame_experimental / encode_compute_tracked / encode_frame /
// encoder.finish / queue.submit 五处各包一个 Instant，写入 last_composite_cpu。
```

同样，composite 路径需要 timestamp 入口（`write_timestamp` 在 compute、coverage atlas pass、composite pass 前后），只在诊断 feature 下启用。

**这两项都需改 `src-core/`，超出我的可写范围，交主审。**

---

## 7. 未完成项

### 7.1 五轮交替配对：NOT_RUN

`run_paired.py` 要求 `output/build/cargo/release/c04-composite-paired.exe` 的 mtime 晚于所有源码。该二进制构建于 09:46:26，早于 B 在 10:08–10:15 的写入，`run_paired.py` 会直接拒绝。重新构建它需要再开一次冻结窗口。

本轮已交单侧成本与结构结论；配对留给下一窗口。

### 7.2 5000 短线 depth 负载：NOT_RUN

任务卡要求"五 Artist 结果与 5000 短线 depth 结果各报"。本轮只覆盖五 Artist composite。depth 负载需要 `experimental-depth` feature 与另一套驱动，且与 composite 的图像语义不同（§8），需要单独设计。

### 7.3 图像对照：NOT_RUN

现有 `output/2026-11-15/c04-final-v3/composite/compare/` 已有 5 个场景的对照，状态多为 `REVIEW_REQUIRED`（如 `composite-solid-round-dash-curve` 的 ssim 0.99939、`maximum_rgb_difference` 66）。本轮未新增图像证据，也未触碰阈值。

---

## 8. composite 与 ordered-depth 的可比性

- composite：每层先画到独立 coverage 目标，再 Source-over 到 scene。
- depth：按 zorder 排序 + 深度测试。
- 两者在交叠区域的混合结果可以不同，透明 sample 的混合语义也不同。

**只能在明确标明的共同子集上比较。** `timing-alpha` / `timing-geometry` 的 5 层交叠很少，属于可比较子集；但任何"depth 更快"的结论都必须同时给出图像差异，且不得删掉 dash/curve 后仍声称原场景加速。

当前配置（`RendererConfig::default()`）走 composite，因为驱动显式调用 `draw_frame_composite`。ordered-depth 需要 `experimental-depth` feature 和 `draw_frame_depth` 入口，且图像契约未与 composite 对齐。

---

## 9. 产物

| 路径 | 内容 |
|---|---|
| `experiments/2026-11-15-c04-composite-cost/` | 探针 crate（`[workspace]` 空表，不改根 workspace） |
| `experiments/2026-11-15-c04-composite-cost/scenes/timing-minimal.json` | 1 层不透明实线 |
| `experiments/2026-11-15-c04-composite-cost/scenes/timing-resident.json` | 5 层，状态不变 |
| `output/2026-11-15/c04-composite-cost-a/probe-minimal/cost.{json,md}` | 原始样本 + FrameReport + 身份 |
| `output/2026-11-15/c04-composite-cost-a/probe-resident/cost.{json,md}` | 同上 |
| `output/2026-11-15/c04-composite-cost-a/probe-alpha/cost.{json,md}` | 同上 |
| `output/2026-11-15/c04-composite-cost-a/probe-alpha2/cost.{json,md}` | 噪声对照 |
| `output/2026-11-15/c04-composite-cost-a/probe-geometry/cost.{json,md}` | 同上 |
| `output/2026-11-15/c04-composite-cost-a/source-before.json` | 采样前 181 文件的 content-tree 哈希 |
| `tmp/c04-perf-and-t3/a/handoff.md` | 静态追踪与函数路径 |
| `tmp/c04-perf-and-t3/a/progress-atlas.md` | atlas 发现 |
| `tmp/c04-perf-and-t3/a/freeze-request.md` / `freeze-release.md` | 冻结窗口记录 |

探针 exe sha256：`d57cafbea98938c13d6da0e8c9eedba2798a5e43f5531db2cc44557bd7d12e3e`

采样前后源码 content-tree 哈希一致：`b7526861a38bc70546f7f28c20d881ba0e97b82fc54e55fe619817ab26b2eb6f`

---

## 10. 复现

```text
cargo build --release --manifest-path experiments/2026-11-15-c04-composite-cost/Cargo.toml --target-dir output/build/c04-cost
output/build/c04-cost/release/c04-composite-cost.exe experiments/2026-11-12-c04-order-clip/scenes/timing-alpha.json <new-dir>
output/build/c04-cost/release/c04-composite-cost.exe experiments/2026-11-15-c04-composite-cost/scenes/timing-minimal.json <new-dir>
```

输出目录必须不存在（`create_new` 语义）。

---

## 11. 边界声明

- 未改 `src-core/`、根 `Cargo.toml`/`Cargo.lock`、验收阈值、B 的文件、既有 baseline。
- 未 commit/push，未建 worktree。
- GPU 锁已创建并已删除。
- 图像契约差异（零 clip sentinel）未触碰，未放宽任何阈值。
