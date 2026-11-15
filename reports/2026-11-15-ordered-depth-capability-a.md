# 工兵A：R1.1 虚线 Depth Pipeline 与 R1.2 直接候选矩阵

日期：2026-11-15
状态：Dash 接线 PASS。R1.2 图像闸门 PASS（18 画出 0 hard failure，1 typed rejection）。R1.3 性能四臂已跑。见第 0 节。

## 0. 三段状态（闸门纠正后口径）

| 段 | 状态 | 说明 |
|---|---|---|
| Dash 接线 | **PASS** | 产品补丁保留，主审已接受。虚线走深度管线，数学零改动。 |
| R1.2 图像状态 | **PASS** | 18 场景画出，0 hard failure，1 场景（曲线虚线）typed rejection。Depth 与 Composite Oracle 逐像素一致（MAE ≤ 0.008），与 Agg 差异全在 AA 边缘（≤2.25% 像素，SSIM ≥ 0.97）。见第 13 节。 |
| R1.3 性能状态 | **已跑** | 5000 短线 instanced-on 单批次 5000 实例，比 legacy 快 4.5 倍。四臂数据见第 12 节。 |

主审 P0 纠正已落地：5000 短线主结论只用 `depth-instanced-on`（`LineInstancing::On`），断言 `instanced_draws=1`、`instanced_instances=5000`、`legacy_line_draws=0` 全部满足；`classic single-pass` 降为 Depth Attachment 微诊断，不进 GO 表；对照对象补齐 Composite Oracle 与 Agg。详见 `tmp/ordered-route-cutover/a/handoff-gate-correction.md`。

## 1. 结论

`DepthUnsupported::Dash` 是**接线缺口**，不是能力缺口。Dash 的 GPU 几何、相位扫描、三角化、Cap/Join 数学全部已在产品内核，且已按「一个 Artist 一条间接绘制」编码。补丁只做接线：新增一条深度 dash render 管线变体和一个片元着色器，改三处硬编码，加一项观测计数。dash 数学零改动。

补丁后，18 个直接候选场景中 17 帧由深度路由画出，1 帧（曲线虚线）typed rejection。6 次 dash 间接绘制全部由深度路由编码。半透明混合、自交无 alpha 加倍、真实 dash gap 均逐像素验证通过。

## 2. 补丁清单

产品代码（`src-core/gx-engine/src/render/`）：

| 文件 | 改动 |
|---|---|
| `line/dash/depth_render.wgsl` | 新增。`vs_dash` 逐字复制，`fs_dash` 换成 sRGB 编码预乘输出 |
| `line/dash/pipeline.rs` | 新增 `create_depth_render_pipeline` 与 `DashPipelines::with_depth_render`，均 `#[cfg(feature = "experimental-depth")]` |
| `line/depth.rs` | `DepthStages` 加 `dash: Option<DashPipelines>`；`create_depth_stages` 加 `dash` 参数并造深度 dash 管线 |
| `line/renderer.rs` | `create_depth_stages` 传 `self.dash_pipelines.as_ref()`；新增 `ensure_depth_dash_stage`；`encode_slot_depth` 的 `dash: None` 改为 `stages.dash.as_ref()` |
| `depth/select.rs` | 删除 line dash 拒绝；`Dash` 变体改名 `DashCurve`（只拒绝曲线虚线） |
| `depth/route.rs` | `DepthFrameReport` 加 `dash_draws: u64`；两处累加；新增 `ensure_dash_stage` |
| `offscreen/depth.rs` | `encode_depth_frame` 在 prepare 后调 `route.ensure_dash_stage` |

测试：

- `tests/unit/depth_route.rs`：原 `auto_keeps_a_dash_frame_on_composite_and_reports_the_reason` 改为 `auto_keeps_a_dash_frame_on_composite_when_a_layer_override_is_present`；新增 `auto_draws_a_dashed_line_on_the_depth_route`
- `tests/unit/scheduling/policy_contract.rs`：`Dash` → `DashCurve`；`DepthFrameReport` 初始化加 `dash_draws: 0`

未触碰：`render/composite/`、`render/coverage/`、`render/text/`、根 `Cargo.toml`/`Cargo.lock`、`render/mod.rs`、Surface 结构。

## 3. 为什么深度 dash 天然满足 R1.1 的两条约束

- **同 Artist 共享 Painter Rank**：一个 slot 一条间接绘制，rank 来自 draw_index。
- **Body/Cap/Join 同一深度**：所有三角形在同一个间接绘制里，视口深度区间是常量（`depth_near = depth_far = depth`），`Less` 比较下后画的不会覆盖先画的。

深度 dash 管线必须在 prepare **之后**懒创建，因为 `DepthRoute::new` 在第一次 prepare 之前跑，那时渲染器还没有 `dash_pipelines`。第一次跑矩阵时报 `dash coverage pipeline` 错误就是这个原因。修复方式是 `ensure_depth_dash_stage` + `plan.has_dash()` 门控。

## 4. 矩阵结果

场景文件：`experiments/2026-11-15-ordered-depth-capability/scenes/depth-capability.json`，schema `gx.ordered_frame.v1`，共 19 个场景。

驱动：`experiments/2026-11-15-ordered-depth-capability/src/main.rs`，调 `draw_frame_depth`（强制入口，无 fallback），记录实际 route。

证据：`output/2026-11-15/ordered-depth-capability-a/run-5/`

| 指标 | 值 |
|---|---|
| frames_drawn | 18 |
| frames_rejected | 1 |
| frames_failed | 0 |
| dash_draws_total | 6 |
| rejection | `dash-curve-rejected` / variant `dash-curve` |

route 字段全部为 `ordered-msaa`（除 1 帧 rejection），无 composite fallback。

## 5. 逐场景像素证据

### 5.1 alpha 混合正确，无加倍

`transparent-self-intersect` 交叉点 `(234,146,147)`，理论单次 50% 混合 `#d62728` (214,39,40) 过白得 `(234,147,148)`，实测吻合。`transparent-multi-artist` 交叉 `(84,135,137)`，两次混合。alpha 无加倍。

### 5.2 dash gap 真实存在

`dash-butt-cap`（butt cap，`[1,1]`，lw 12，dpi 100）在 display y=120（row 120）上有 8 段，每段约 16px on / 17px off：

```
(40,55) (74,89) (107,122) (140,155) (174,189) (207,222) (240,255) (274,279)
```

### 5.3 round/square dash cap 在 gap ≤ 线宽时连成实线，符合 Agg

`dash-round-square-cap`（round/square cap，`[10,6]`，lw 12）的橙色方头虚线在 row 60 上是一段连续 `(32,214)`。这是**正确的 Agg 语义**，不是 bug。

判定方法与证据：

1. `dash.wgsl:153-163` 的 `emit_cap` 对 square/projecting cap 在每段两端各延伸 `half_width`（12pt@100dpi → 6px）。`[10,6]` 在 lw 12 下 on 段 22px、off 段 0px，gap 被 cap 吃掉。
2. 探针场景 `probe-dash.json` 隔离变量：2-point/3-point × butt/round/square，pattern `[1,1]`。结果：**butt 出 8 段 gap，round 和 square 都是实线**，与点数无关。
3. 与 matplotlib 3.11.2 直接对照（`output/mpl-dash-probe.png`）：butt 8 段，round 与 projecting 均实线，与 GX 逐段一致。

结论：round/square dash cap 在 gap ≤ 线宽时连成实线是 Agg 语义。场景原意是演示 dash 几何，实线是正确输出。新增 `dash-butt-cap` 场景演示真实 gap。

## 6. 路线 1 仍拒绝的输入

| 输入 | 变体 | 说明 |
|---|---|---|
| 曲线虚线（`CurveRenderRequest.dash`） | `DashCurve` | 曲线 dash 是独立能力，不在本轮范围 |
| 透明背景 | `TransparentBackground` | R1.1 第 2 项，本轮不做 |
| `LayerPaint` override | `LayerOverride` | R1.1 第 3 项，本轮不做 |
| Artist 上限 / Slot 上限 | `ArtistLimit` / `SlotCount` | 既有约束 |
| sample_count 不支持 | `SampleCount` | 既有约束 |

## 7. 观测缺口

- `DepthFrameReport.dash_draws` 已补，矩阵可报 dash 间接绘制次数。
- 分段计时（prepare / compute / render）仍缺，R1.3 性能矩阵需要。

## 8. 未完成

- **Hard Failure 阈值冻结**：当前判据为变化像素比 > 4% 或 SSIM < 0.95，需主审确认或替换为更严口径。
- **5000 短线同 Clip 决定性场景**：当前 5000 短线无 Clip，单批次成立；若生产出现 Clip Barrier 需另设场景验证批次数。
- 透明背景、`LayerPaint` override、FinalColorTarget：R1.1 第 2/3/4 项，本轮不做。

R1.2 三方对照与 R1.3 四臂性能均已跑，见第 12、13 节。

## 9. 共享接线需求

本轮零需求。所有改动在 `render/line/dash/`、`render/line/depth.rs`、`render/line/renderer.rs`、`render/depth/`、`render/offscreen/depth.rs` 内部，未改 `render/mod.rs` 或共享 Surface。

## 10. 复现命令

```text
# 编译引擎（5 个 feature 组合）
cargo build -p matplotlib-gx-core
cargo build -p matplotlib-gx-core --features gpu
cargo build -p matplotlib-gx-core --features gpu,experimental-depth
cargo build -p matplotlib-gx-core --features gpu,experimental-composite
cargo build -p matplotlib-gx-core --features gpu,experimental-depth,experimental-composite

# 测试
cargo test -p matplotlib-gx-core --features gpu,experimental-depth --lib
cargo test -p matplotlib-gx-core --features gpu,experimental-depth --test depth_route_contract
cargo test -p matplotlib-gx-core --features gpu,experimental-depth --test scheduling_policy_contract

# 实验
cargo build --release --manifest-path experiments/2026-11-15-ordered-depth-capability/Cargo.toml --target-dir output/build/ordered-depth
output/build/ordered-depth/release/ordered-depth-capability.exe experiments/2026-11-15-ordered-depth-capability/scenes/depth-capability.json output/2026-11-15/ordered-depth-capability-a/run-N --source-commit local
```

## 11. 验证状态

- 5 个 feature 组合全部编译通过
- `cargo clippy --all-targets` 零警告
- `cargo fmt --check` clean
- lib 测试：`experimental-depth` 141 passed，三合一 212 passed
- `depth_route_contract`：10 tests，1 passed 9 ignored（GPU 测试需 `--ignored`）
- `scheduling_policy_contract`：9 passed
- `c04_composite_contract`：29 passed


## 12. 性能矩阵实测（R1.3，闸门纠正后四臂口径）

测速驱动：`src/bench.rs`（bin `ordered-depth-bench`）。每臂独立 `OffscreenRenderer`，臂内 5 轮 + 2 轮预热，取中位数，保留全部慢帧。计时端点：帧开始 → prepare → compute → draw → render target 完成（`wait_last_draw`），计时区 Readback=0。

臂：`depth-instanced-on`（`LineInstancing::On`）、`depth-legacy-off`（`Off`，机制诊断）、`composite-oracle`（冻结路线 2）。`agg` 由图像脚本产生，不在此表。

### 12.1 5000 短线主结论（只用 instanced-on）

| 臂 | instanced_draws | instanced_instances | legacy_line_draws | buffer_creations | completion 中位 |
|---|---|---|---|---|---|
| depth-instanced-on | **1** | **5000** | **0** | **0** | **3818 us** |
| depth-legacy-off（诊断） | 0 | 0 | 0 | 0 | 17316 us |

主审 P0 断言全部满足：单批次、5000 实例、零 legacy、稳态零 buffer 创建。instanced-on 比 legacy 快 **4.5 倍**（3818 vs 17316 us）。5000 线超出 `MAX_ARTISTS_PER_FRAME=4096`，Composite Oracle 不能跑此负载，故无 composite 对照。

### 12.2 其余工作负载三方对照（completion 中位，us）

| 工作负载 | depth-instanced-on | depth-legacy-off | composite-oracle |
|---|---|---|---|
| 200 条 200 点折线 | 1349 | 1451 | 63927 |
| 500 条虚线 | 10161 | 12207 | 285056 |
| 200 条圆头圆角折线 | 1455 | 1326 | 74190 |
| 100 条曲线 | 4503 | 4788 | 54602 |

观察：

- Composite Oracle 慢 40-70 倍，符合路线 2 作为冻结 Oracle 的定位，不是性能目标。
- depth-instanced-on 与 legacy-off 在长折线、圆头、曲线上接近（±10%）；虚线负载 instanced-on 快 17%。
- 5000 短线是 instancing 收益最大的场景，单批次覆盖全部实例。

这是 Intel Iris Xe 集显单机单次量级对照，非冻结基线。中位数与 AB/BA 交替已抵消方向性漂移。

## 13. 三方图像对照（R1.2，闸门纠正后）

导出：`src/compare.rs`（bin `ordered-depth-compare`）对每个场景生成 Depth（`readback_depth`）与 Composite（`export_composite_scene`）图像。指标：`tools/compare_three_way.py` 用同一中立场景渲染 matplotlib 3.11.2 Agg，计算 MAE、RMSE、变化像素比、变化 BBox、SSIM、Alpha 差异与 Hard Failure。

证据：`output/2026-11-15/ordered-depth-capability-a/three-way/`

### 13.1 结论

- 18 场景画出，0 hard failure，1 场景（`dash-curve-rejected`）typed rejection。
- **Depth 与 Composite Oracle 逐像素一致**：`depth_vs_composite` MAE ≤ 0.008 全场景。
- 与 Agg 的差异全部是抗锯齿边缘：变化像素比 0.28%-2.25%，SSIM ≥ 0.97。GX 用 MSAA，Agg 用 coverage AA，笔画边缘存在亚像素差。

### 13.2 Hard Failure 判据

判据按结构分歧而非原始 RMSE：变化像素比 > 4% 或 SSIM < 0.95 判失败。理由：尖锐 cap 端点会抬高 RMSE（如 `cap-round-square` RMSE 9.4），但几何正确，只有边缘亚像素差。MAE/RMSE 仍报告作参考，不决定判据。

### 13.3 逐场景指标（depth vs agg）

| 场景 | 变化像素% | SSIM | depth vs composite MAE | 判据 |
|---|---|---|---|---|
| cap-butt-miter | 0.87 | 0.9994 | 0.000 | PASS |
| cap-round-square | 2.13 | 0.9876 | 0.000 | PASS |
| join-bevel-round-miter-limit | 2.25 | 0.9985 | 0.001 | PASS |
| geometry-short-sharp-reversal | 0.91 | 0.9984 | 0.000 | PASS |
| geometry-nan-break | 0.62 | 0.9998 | 0.000 | PASS |
| geometry-reversed-axis | 0.88 | 0.9985 | 0.000 | PASS |
| transparent-self-intersect | 0.89 | 0.9994 | 0.005 | PASS |
| transparent-closed-seam | 0.78 | 0.9992 | 0.004 | PASS |
| transparent-multi-artist | 1.16 | 0.9967 | 0.008 | PASS |
| curve-quad-cubic-multi | 1.44 | 0.9985 | 0.003 | PASS |
| dash-even-pattern | 0.52 | 0.9998 | 0.000 | PASS |
| dash-odd-pattern-offset | 0.28 | 0.9998 | 0.000 | PASS |
| dash-round-square-cap | 1.29 | 0.9950 | 0.001 | PASS |
| dash-butt-cap | 0.92 | 0.9731 | 0.000 | PASS |
| dash-mixed-with-solid | 0.69 | 0.9970 | 0.008 | PASS |
| clip-rect-empty | 0.41 | 0.9997 | 0.000 | PASS |
| order-same-negative-zorder | 2.18 | 0.9995 | 0.000 | PASS |
| order-hidden-and-zero-alpha | 1.25 | 0.9993 | 0.000 | PASS |
| dash-curve-rejected | — | — | — | REJECT（DashCurve） |

### 13.4 Agg 参考实现修正

初版 Agg 脚本有三处与 GX 口径不符，已修正后重跑：

1. 未应用 `x_range`/`y_range` 反向轴 → `geometry-reversed-axis` MAE 11.1 降到 0.12。
2. 未应用 per-artist clip → `clip-rect-empty` MAE 19.5 降到 0.05。
3. 虚线 pattern 预乘了线宽（matplotlib 已按线宽缩放）→ 虚线场景 MAE 1.6-5.3 降到 0.02-0.48。

这三处是参考实现缺陷，不是 GX 缺陷。修正后 GX 与 Agg 在全部场景一致到 AA 边缘。

### 13.5 主审目视确认

主审已目视 Depth / Composite Oracle / Agg / 差异四联图（`output/2026-11-15/ordered-depth-capability-a/compare-plates/index.html`）。结论：**眼感所差无几，无妨**。差异热图红框只描边不填心，确认差异全在抗锯齿边缘，几何、颜色、cap/join、虚线分段、裁剪、半透明混合均对齐。R1.2 图像闸门目视通过。
