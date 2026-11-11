# GPU 折线 Round cap + Round join 实现与验证

日期：2026-11-11
状态：**实现完成；验证已执行；图像/性能审核待办。**
分支：`round-cap-join`（独立 worktree `matplotlib-GX-round`）
基础版：`ddf4ddd`（C03 canonical closure；Round 接口交接见该提交的 `reports/2026-11-11-gpu-line-c03-closure.md` 第 9 节）
代码提交：`2e70d2a`
标准：`gpu-line-round-v1`，SHA-256 `a280d2163b6be3f0f3c915fea3cea8e9f9c575eb7f6cb1813f83d12d31dcc08e`
最终证据源码身份：`d49bf4eeb2a9f43f9e7e72a235fa9bb102afa9048a776e243f061357373c447a`

本分支未包含并发中的 `gpu-line-v2` / render-target completion 工作。本文不声称统一验收 PASS。

## 1. 结论分开记录

| 项目 | 状态 | 说明 |
|---|---|---|
| Round cap/join 实现 | **完成** | Round cap、Round join、Butt/Miter/Bevel 保留；静态 WGSL + Rust 资源/调度 |
| 回归与真实 GPU 对照 | **已执行** | 22 帧 Round 对照；23 帧基础版回归；无硬失败 |
| 图像审核 | **未完成** | 无批准 Baseline、冻结阈值、负例校准、SSIM；保持 REVIEW_REQUIRED |
| 性能检查 | **已执行** | 六组五轮配对；Round 对基础版和 Agg 的差异已列；预算未冻结 |
| 资源闸门 | **NOT_RUN** | 资源生命周期 runner 未实现 |
| 统一验收 | **REVIEW_REQUIRED（exit 2）** | 工程/语义 PASS；图像/性能待审；资源 NOT_RUN |

## 2. 研究结论与算法选择

参考仓库：`../pygfx/`，commit `ef3907c3c7e8767b9028318b0be8cde63358ea9e`，BSD-2-Clause。

### 2.1 pygfx 事实

- `line.wgsl:389-390`：双 cap 几何可用于圆 cap。
- `line.wgsl:520-620`：join 使用内外角、`vertex_inset = tan(abs(0.5*angle))` 和 miter 长度 `1/cos(0.5*angle)`；过尖角退化为 broken join。
- `line.wgsl:815-823`：join 的 fan 坐标与 `length(segment_coord_p) - half_thickness` 距离。
- `line.wgsl:930-935`：dash 圆 cap 使用 `length(vec_to_dash_p) - half_thickness`。
- `mesh_slice.wgsl:207-213`：包围矩形 + fragment distance discard 的圆 cap；源码明确注明 “No aa”。
- `materials/_line.py` 没有 Matplotlib 风格的 `capstyle/joinstyle` 参数；pygfx 的 solid line 不直接提供 Round cap/join 选项。

### 2.2 候选比较

**方案 A：包围几何 + fragment distance discard**

- 每个 cap/join 画方形包围盒，fragment `discard` 圆外像素。
- 优点：顶点少；圆边数学精确。
- 缺点：discard 边界不是几何边，MSAA4 不会对它做几何抗锯齿；要得到平滑圆边需 alpha-to-coverage、per-sample mask 或解析 AA，都会引入当前范围外的 coverage/透明语义。

**方案 B：GPU 圆弧三角形（采用）**

- 每个选中的 node 画一个 radius=`half_width` 的完整圆盘，triangle-list fan；圆边是真实几何边，MSAA4 正常抗锯齿。
- fragment 继续只输出 opaque 颜色，不 discard、不输出 alpha AA。
- 成本可计数、可回归；Round 的顶点/draw 统计独立记录。

选择 B。理由：当前验收依赖 MSAA4 几何边缘抗锯齿；方案 A 在 opaque + MSAA4 下没有等价的圆边 AA 路径。

## 3. 几何正确性

设 join 节点 `P`，相邻段方向 `u`、`v`，半宽 `h`。

- 段 A 矩形沿 `u` 向后，段 B 矩形沿 `v` 向前。
- 在 `P` 画完整圆盘 `D = {q : |q-P| <= h}`。
- 对任意 `q ∈ D`：若 `dot(q-P,u) <= 0`，`q` 在 A 矩形内；否则若 `dot(q-P,v) >= 0`，`q` 在 B 矩形内；剩余区域正是外侧楔形。
- 因此 `A 矩形 ∪ B 矩形 ∪ D` 在 opaque 下等于 `A 矩形 ∪ B 矩形 ∪ 外侧圆扇区`，即 Round join。
- Round cap 同理：段矩形 ∪ 端点圆盘 = 段矩形 ∪ 端点外侧半圆。
- 这个并集论证覆盖左右转角、锐角、短段、近折返和精确折返；折返时外侧楔形接近半平面，完整圆盘给出端部半圆。
- 内侧重复覆盖在 opaque 下同色，不改变像素；若未来开启透明混合，完整圆盘需要单 coverage 方案，当前明确不做。

## 4. 顶点编号与 draw 范围

常量 `N = arc_segments`，`stride = 3*N`。对绝对 vertex index `i`：

```text
node      = i / stride
local     = i % stride
tri       = local / 3
corner    = local % 3
P         = screen_point(points[node])
arc_index = tri + select(0, 1, corner == 2)
angle     = 2*pi * arc_index / N
arc       = P + vec2(cos(angle), sin(angle)) * half_width
position  = select(arc, P, corner == 0)
```

每个 `tri` 形成三角形 `(P, arc_i, arc_{i+1})`；`tri = N-1` 时 `arc_N = arc_0`。三角形共享中心与径向边，fan watertight。

draw 范围：

| 模式 | 圆盘节点 | 每 run draw |
|---|---|---|
| join=Round, cap=Round | 所有节点 | `[stride*start, stride*end)`，1 draw |
| join=Round, cap!=Round | 内部节点 | `[stride*(start+1), stride*(end-1))`，`L>=3` 时 1 draw |
| join!=Round, cap=Round | 两端节点 | 两个单节点范围，各 1 draw |
| 非 Round | 无 | 不 draw |

`join=Round` 时跳过原 join strip；`cap=Round` 时保留 segment strip 的 butt 端面，圆盘覆盖并补出半圆。非 Round 路径保持原 `12N` 顶点、2 draw/run。

## 5. 圆弧段数与成本

目标弦高 `<=0.2 px`：

```text
N = clamp(ceil(pi / acos(1 - 0.2 / half_width_px)), 8, 32)
```

典型值：

| 线宽 | half_width @100 DPI | N | 圆盘顶点 |
|---:|---:|---:|---:|
| 1 pt | 0.69 px | 8 | 24 |
| 2 pt | 1.39 px | 8 | 24 |
| 6 pt | 4.17 px | 11 | 33 |
| 10 pt | 6.94 px | 14 | 42 |
| 24 pt | 16.67 px | 21 | 63 |

`N=32` 时弦高约 `h*0.0048`；半宽超过约 51.8 px 后弦高超过 0.2 px，属于已记录近似上限。

## 6. 产品改动

- `src-core/gx-engine/src/render/line/mod.rs`
  - `LineAppearance::validate` 接受 Round cap/join，拒绝 Square cap。
  - `LineCapabilities.round_cap/round_join = Implemented`。
  - `encode` 增加 disc pass；Round join 跳过 join strip；caps/joins 按模式发 draw。
  - `disc_vertex_range`/`scaled_vertex_range` 做 u32 溢出检查。
- `resources.rs`
  - `LineResourcePlan::from_prepared_with` 计算 segment/join/disc 顶点与 draw。
  - `arc_segments_for_half_width` 自适应扇区数。
  - 64-byte uniform offset 60 写入 `arc_segments`；`cap_mode` 0/1，`join_mode` 0/1/2。
  - points/run-id 上传条件不变；视图/样式变化只写 uniform。
- `pipeline.rs`
  - 新增 `disc` triangle-list pipeline 与 `vs_disc`。
  - `PipelineSpec` 集中 pipeline 参数，避免参数过多。
- `line.wgsl`
  - 新增 Round disc fan；fragment 不变（opaque）。
- `tests/unit/gpu_line.rs`
  - Round cap/join 接受、Square 拒绝；Round plan 计数；多 run；2 点 run 无 join/disc；uniform 布局与 mode 编码。
- 实验/验收
  - `validation.rs` 统计 disc 字段；`rejections.rs` 改为 Square cap 拒绝；`perf.rs` 可选 cap/join/width；`paired.rs`/`paired_agg.py` 读取 cap/join/width。
  - acceptance 工具集中化 GPU line profile 路由，支持 `gpu-line-v1` 与 `gpu-line-round-v1`；未修改 `gpu-line-v1` 的场景/阈值。
  - 新增 `tests/fixtures/gpu-line-round-v1/`、`tests/fixtures/gpu-line-round-timing-v1/`、`acceptance/standards/gpu-line-round-v1.json`。

## 7. 构建、lint、测试

最终代码复验（`2e70d2a` 内容）：

```text
cargo fmt --all -- --check                                      PASS
cargo clippy --workspace --all-targets --locked -- -D warnings  PASS
cargo test --workspace --all-features --locked                  67 passed, 0 failed
```

分布：

```text
gx-acceptance lib             7 passed
acceptance_contract          10 passed
core lib                      5 passed
axis_ticks_contract          24 passed
gpu_line_contract            13 passed
line2d_contract               8 passed
                             ---------
workspace total              67 passed, 0 failed
```

WGSL/Naga：

```text
struct Uniforms span=64
WGSL_OK entry_points=4 globals=3
```

## 8. Round 图像对照

标准：`tests/fixtures/gpu-line-round-v1/`，19 cases / 22 frames。
运行：`output/2026-11-11/154700-accept-gpu-line-round/`
官方：Matplotlib 3.11.2 / Agg，显式 `solid_capstyle`/`solid_joinstyle` 与输入一致。
候选：Intel Iris Xe / DX12 / `Rgba8UnormSrgb` / MSAA4，真实离屏 GPU + 显式读回。

结果：`REVIEW_REQUIRED`，22 帧无硬失败。

代表指标（整图 RGB，FG 为参考/候选前景像素）：

| case/frame | MAE | RMSE | max | FG ref/cand | bbox 差 |
|---|---:|---:|---:|---:|---:|
| round-cap-thin | 0.2002 | 3.4644 | 60 | 1028/1028 | 0 |
| round-cap-thick | 0.1533 | 2.9510 | 147 | 13980/13956 | 0 |
| round-cap-diagonal | 0.2144 | 3.8953 | 139 | 6212/5948 | 1 |
| round-join-left | 0.0414 | 0.7930 | 144 | 4792/4790 | 0 |
| round-join-right | 0.0412 | 0.7686 | 95 | 4792/4790 | 0 |
| round-both-right | 0.2360 | 4.1706 | 100 | 5874/5859 | 0 |
| round-sharp | 0.2171 | 3.7662 | 142 | 7308/7298 | 1 |
| round-short-segment | 0.0281 | 1.4040 | 125 | 1790/1768 | 0 |
| round-foldback | 0.1436 | 2.8761 | 187 | 3874/3870 | 0 |
| round-nan-break | 0.0407 | 1.0517 | 141 | 3976/3960 | 1 |
| round-multi-line | 0.4433 | 5.1442 | 121 | 17104/16343 | 0 |
| round-large-offset | 0.1595 | 2.9614 | 122 | 2874/2638 | 0 |
| round-resize frame-0/1 | 0.1591/0.2583 | 3.3134/4.2330 | 142/142 | 4672/4377, 2944/2757 | 0 |
| round-zoom frame-0/1 | 0.1591/0.2307 | 3.3134/4.0571 | 142/126 | 4672/4377, 7038/6782 | 0 |

ROI：

- 所有 declared ROI hard fail 0。
- `round-nan-break` gap ROI：参考/候选前景 0/0，MAE/RMSE 0。
- `round-inf-break` gap ROI：0/0 前景。
- `round-sharp` 的 sharp-join、两个 cap ROI 前景计数在 334-552 范围，bbox 差 <=1 px。
- `round-foldback` turn-end ROI 参考/候选前景 354/350，bbox 差 0；180° 折返端部为半圆，非两段 butt。
- `round-multi-line` 中心覆盖 ROI 参考/候选前景 2420/2320；结构、交点与颜色顺序一致，差异集中在 MSAA/Agg 边缘覆盖。

完整图像、差异图、ROI 指标：

```text
output/2026-11-11/154700-accept-gpu-line-round/images/summary.md
output/2026-11-11/154700-accept-gpu-line-round/images/cases/<case>/frame-<n>/{reference,candidate,diff}.png
```

失败/早期运行保留：

- `output/2026-11-11/153710-accept-gpu-line-round/`：format 失败，未执行测试/图像/测速。
- `output/2026-11-11/154000-accept-gpu-line-round/`：lint-core 失败，未执行测试/图像/测速。
- `output/2026-11-11/153500-round-prefreeze/`：fixture 字节冻结前的真实 GPU 预运行。

## 9. Butt/Miter/Bevel 回归

标准：`gpu-line-v1`，运行 `output/2026-11-11/155000-accept-gpu-line-v1-regression/`。

结果：`REVIEW_REQUIRED`，23 帧无硬失败；图像指标与 C03 canonical 结果一致（例如 horizontal MAE `0.0433`、right-angle-miter MAE `0.2312`、sharp-miter MAE `0.2117`、miter-limited-bevel MAE `0.2372`）。Butt、Miter、Bevel、NaN/Inf 断线、重复点、反向轴、多线、Resize 未出现回归。

## 10. 性能

### 10.1 Round 标准对 Agg（验收 summary）

| workload | 最低 p50 提速 | 最差 p95 变化 | 峰值 RSS |
|---|---:|---:|---:|
| small-static | 1.0556x | +209.82% | 124,375,040 B |
| small-pan | 0.9243x | +289.04% | 115,421,184 B |
| small-update | 0.7481x | +216.52% | 115,449,856 B |
| dense-static | 1.3519x | +54.58% | 118,476,800 B |
| dense-pan | 1.0775x | +54.74% | 118,816,768 B |
| dense-update | 1.0426x | +57.85% | 119,259,136 B |

状态：`REVIEW_REQUIRED`，预算未冻结。Round dense 仍低于 Agg 的 p50，但小图 p50 与 p95 波动明显，不能宣称性能通过。

### 10.2 Round 对基础版 Butt/Bevel（同二进制、同数据/视图）

来源：

- 基础：`output/2026-11-11/155000-accept-gpu-line-v1-regression/`
- Round：`output/2026-11-11/154700-accept-gpu-line-round/`
- 分析表：`output/2026-11-11/154700-accept-gpu-line-round/round-vs-base.md`

| workload | base p50 ms | Round p50 ms | Round/base | base p95 ms | Round p95 ms | Round/base |
|---|---:|---:|---:|---:|---:|---:|
| small-static | 0.789 | 0.859 | 1.088 | 1.900 | 3.740 | 1.968 |
| small-pan | 1.109 | 1.137 | 1.026 | 4.252 | 4.263 | 1.002 |
| small-update | 1.390 | 1.366 | 0.982 | 4.273 | 4.447 | 1.041 |
| dense-static | 1.036 | 2.447 | 2.361 | 3.901 | 5.715 | 1.465 |
| dense-pan | 1.213 | 3.006 | 2.479 | 4.324 | 6.037 | 1.396 |
| dense-update | 1.638 | 3.511 | 2.144 | 4.462 | 6.583 | 1.475 |

解释：Round 在 16,384 点折线上为每个 node 增加完整圆盘 fan。2 pt 时 `N=8`，每 node 增加 24 个 disc 顶点，叠加 6 个 segment 顶点；dense static/pan/update 的 p50 成本为基础版的 2.14-2.48 倍。小图 p50 在 1.09 倍内，但 p95 受固定成本与轮次波动影响明显。该成本是本次实现的真实结果，不作为性能 PASS。

后续可选优化（未实现）：按相邻段角度/段长剔除被段矩形完全覆盖的圆盘、把 fan 改为索引/instancing、按可见 join 建紧凑列表。任何优化都需要重新做图像与同条件测速。

## 11. typed rejection / 边界

运行：`output/2026-11-11/155500-round-rejections/`

```text
transparency            → UnsupportedTransparency
square_cap              → Unsupported
duplicate_line_id       → DuplicateLineId
target_sample_mismatch  → TargetMismatch
precision_boundary      → PrecisionBudgetExceeded
stale_after_prepare     → StaleFramePlan
stale_after_remove_line → StaleFramePlan
stale_after_clear       → StaleFramePlan
```

Round cap/join 不再被拒绝；Square cap 保持显式拒绝。`LineFramePlan` 代号、LineId 缓存、重复 ID 拒绝、精度预算和 opaque 限制保持不变。

## 12. 支持范围与已知差异

支持：

- 2D 线性/反向轴；opaque 单色；Butt/Round cap；Miter/Bevel/Round join；MSAA4。
- NaN/Inf 断线；空/单点/重复点；多 run、多线同帧；数据/视图更新。
- Round fan 的自适应 `N_arc` 与显式顶点/draw/统计。

明确不支持：

- Square cap；dash；半透明混合；曲线；C04 矩形 clip；逐点样式；3D；log scale；CPU 三角化 fallback。
- Round 完整圆盘依赖 opaque 同色覆盖；若未来开启透明，必须另做单 coverage，不能直接把 alpha 打开。
- 极粗线宽超过约 103 px 时 `N=32` 的弦高超过 0.2 px，需按支持范围审核。
- Matplotlib `Line2D` 默认 `solid_capstyle='projecting'`、`solid_joinstyle='round'`；验收用例显式设置 cap/join，不能把默认 projecting cap 当作 Butt 对照。
- Agg AA 与 MSAA4 边缘覆盖不同；Round 图像的 ROI 前景计数、bbox 和结构已核对，阈值/Baseline 仍未批准。

## 13. 证据与命令

主要运行：

```text
Round full:
  cargo accept run --standard acceptance/standards/gpu-line-round-v1.json \
    --output output/2026-11-11/154700-accept-gpu-line-round \
    --execute-tests --execute-images --execute-benchmarks
  exit 2, REVIEW_REQUIRED

Base regression:
  cargo accept run --standard acceptance/standards/gpu-line-v1.json \
    --output output/2026-11-11/155000-accept-gpu-line-v1-regression \
    --execute-tests --execute-images --execute-benchmarks
  exit 2, REVIEW_REQUIRED
```

证据索引：

- Round：`output/2026-11-11/154700-accept-gpu-line-round/acceptance.json`、`summary.md`、`images/summary.md`、`performance.json`、`paired/`、`round-vs-base.md`
- Base：`output/2026-11-11/155000-accept-gpu-line-v1-regression/acceptance.json`、`summary.md`、`images/summary.md`、`performance.json`
- Rejections：`output/2026-11-11/155500-round-rejections/rejections.json`
- Fixture freeze：`output/2026-11-11/153500-round-prefreeze/`
- Failed early runs：`153710`（format）、`154000`（lint）

## 14. 未完成与交接

- 图像 Baseline、阈值、负例校准、SSIM 未完成；Round 图像保持 `REVIEW_REQUIRED`。
- 性能预算、目标和小图 p95 上限未冻结；性能保持 `REVIEW_REQUIRED`。
- 资源 runner 未实现；资源闸门 `NOT_RUN`。
- Round dense 的 2.14-2.48x 基础版成本未优化；是否接受由用户/审核决定。
- 本分支未合并、未 push；并发 `gpu-line-v2`/render-target completion 工作不在本提交内。
- 下一步最小动作：审核 Round 22 帧与 ROI；决定是否接受当前 Round 成本；若需要，独立开展可见 join 剔除/索引 fan 优化并重新测量。

## 15. 许可证

pygfx 参考与许可证保留：

- `src-core/gx-engine/src/render/line/LICENSE-pygfx.txt`（BSD-2-Clause）
- `src-core/gx-engine/src/render/line/NOTICE.md`
- 参考 commit `ef3907c3c7e8767b9028318b0be8cde63358ea9e`
- Round 实现为 GX 独立静态 WGSL；未复制 pygfx Python 模板、运行时或 broken-join 代码。

---

## 2026-11-11 复验补正

本节保留原报告的历史事实，并记录后续复验对结论的修正：

- 弦高上限数值修正：`N=32` 的 0.2 px 上限为半宽 `0.2/(1-cos(pi/32)) ≈ 41.53 px`，全宽约 83.07 px；原报告中的 51.8/103.6 px 数值错误，以专项审查和复验报告为准。
- 外侧圆扇区不足以覆盖短 Butt-ended run 的全部 Agg join 形状。Agg 还会绘制内侧 join 三角；只画外侧弧会让候选在 short-butt 反例中比参考少 307 个前景像素。复验实现为“外侧弧扇区 + 内侧三角”。
- 原 short-butt ROI 位于 Agg 内侧 join 区域，参考本身非空，“必空”不变量与官方输出矛盾。ROI 已移到完整圆盘才会误画的对面象限；修复后左右转两帧 ROI 均为 0 前景。
- 复验优化：join 使用 `ceil(N/2)` 个扇区加内侧三角，cap 保留完整圆盘；dense 2 pt 顶点 540,672 → 344,082，GPU/pass 微基准 0.2866 → 0.1841 ms。整帧收益仅限 dense-pan/update，small 与 p95 慢帧无稳定改善。
- Round 图像/性能仍为 REVIEW_REQUIRED，资源 NOT_RUN。详见 [复验与优化报告](2026-11-11-round-verification-optimization.md)。
