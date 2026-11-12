# GPU 折线 Square cap 实现、图像对照与配对测速

日期：2026-11-11。产品目录：`D:/project_2/matplotlib-GX-dev/matplotlib-GX`。起始 HEAD：`8f7bb1e`。未 commit、未 push、未恢复 CPU/lyon fallback。工作区其他助手修改未触碰。

> 文档修订：澄清 Agg per-call `d_in` 与 GX 前向 `d_fwd` 的符号差异。实现、源码身份与既有证据未变；210 个源码文件哈希仍为 `22b6df16…`。

## 0. 结论

- **实现完成。** `LineCap::Square` 已进入产品能力矩阵；GPU 在现有 segment strip 的 run 首/末截面沿屏幕方向外移半宽，复用 6N 顶点和 2 draw/run，没有新增顶点、draw、pipeline 或上传路径。
- **验证已执行。** 固定 22 场景/26 帧真实 Intel Iris Xe / DX12 / MSAA4 离屏对照 Matplotlib 3.11.2/Agg `projecting`，硬失败 0；端点 bbox 与官方一致，Square 两端均延伸半宽。新增 `gpu-line-square-v1` 统一 profile：工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN，整体 REVIEW_REQUIRED（exit 2）。
- **原有 cap/join 未发现退化。** 基础 23 帧与 Round v2 24 帧回归均硬失败 0；workspace 全 feature 89 个测试通过，fmt 与严格 all-targets Clippy 通过。
- **性能仍待审核。** Square 对 Agg projecting 的六组五轮配对已执行，最终轮 p50 中位比值在 small-static/small-pan/dense 三组均大于 1，small-update 为 0.991 但最差单轮 0.7325x；small-update 的 p95 最差 +359.64%，预算未冻结。Square 对 GX Butt 仅作端点样式成本比较，未发现稳定零成本或稳定提速，不能写成同画质加速。
- **完整 C03 未结束。** dash、Bezier、闭合路径仍未实现；本轮未顺便加入这些能力。

## 1. 算法来源、公式与许可证

### 1.1 主参考：Matplotlib / Agg

- 官方源码：`../matplotlib/`，Matplotlib 3.11.2，记录提交 `d3ca9172e392048ec242b90e8423e88d1a3000b2`。
- 样式映射：`matplotlib/src/_backend_agg_basic_types.h` 将 `solid_capstyle="projecting"` 映射为 `agg::square_cap`。
- 几何实现：`matplotlib/extern/agg24-svn/include/agg_math_stroke.h`，`math_stroke::calc_cap`，`square_cap` 分支。
- 端点调用方向：`matplotlib/extern/agg24-svn/src/agg_vcgen_stroke.cpp`，起点调用 `calc_cap(first, second, ...)`，终点调用 `calc_cap(last, previous, ...)`。
- 半宽语义：`math_stroke::width(double w)` 保存 `m_width = w * 0.5`，所以端点外移量为半线宽。

Agg `calc_cap` 的 per-call 公式（`v0` 为当前端点，`v1` 为路径内部的相邻点）：

```text
d_in = normalize(v1 - v0)     // 从端点指向路径内部
w    = width / 2
n_in = (-d_in.y, d_in.x)

dx1 = d_in.y * w
dy1 = d_in.x * w
dx2 = dy1 * width_sign
dy2 = dx1 * width_sign

section = v0 - w*d_in ± w*n_in
        = (v0.x - dx1 - dx2, v0.y + dy1 - dy2)
          (v0.x + dx1 - dx2, v0.y - dy1 - dy2)
```

Agg 在起点和终点都使用同一个 `v0 - w*d_in ± w*n_in`：

- 起点：`v0 = first`，`v1 = second`，`d_in` 指向前方；`-w*d_in` 向端点后方延伸。
- 终点：`v0 = last`，`v1 = previous`，`d_in` 指向路径内部（后方）；`-w*d_in` 向端点前方延伸。

GX 改用统一的前向方向 `d_fwd`，所以公式写作：

```text
n = (-d_fwd.y, d_fwd.x)
start: v0 = first, d_fwd = normalize(second - first)
       section = v0 - w*d_fwd ± w*n
end:   v0 = last,  d_fwd = normalize(last - previous)
       section = v0 + w*d_fwd ± w*n
```

两种写法给出同一几何。Agg 的 `d_in` 在终点反向，所以 Agg 仍用减号；GX 的 `d_fwd` 在终点朝外，所以 GX 用加号。符号差异来自方向定义，cap 规则相同。

```text
Square cap, horizontal run (GX forward-direction notation):

        p - h*d           p                 p + h*d
          |               |                   |
   -------+---------------+-------------------+-------
          |               |                   |
          <---- h ---->   <---- L ---->   <---- h ---->
```

### 1.2 GPU 端点展开交叉参考

- 本地 `tmp/round-algorithm-selection/webgpu-instanced-lines`，commit `460bc447228d994dd7d919014ccade8db4fab3ae`，MIT。其 square cap 用 `capScale = (2, 2/sqrt(3))` 拉伸 round 几何，并把 cap 当作 terminal join 生成；GX 只借鉴“端点由相邻段方向展开”的局部思路。
- 本地 `tmp/round-algorithm-selection/regl-gpu-lines`，commit `ec1cfb11ff3330461e0083215dbb5cb139129b5a`，MIT。其 cap 通过 `pA = pC` 形成 180° turn，square 由 `SQUARE_CAP_SCALE` 调整；GX 未采用 instancing、SDF 或 cap scaling。
- pygfx commit `ef3907c3c7e8767b9028318b0be8cde63358ea9e`，BSD-2-Clause，仅用于屏幕空间线宽、法向和现有 segment strip 的交叉检查。

### 1.3 许可证

Agg 2.4 文件头为 permissive notice，copyright (C) 2002-2005 Maxim Shemanarev；允许使用、修改和分发，要求保留版权声明。GX 只移植几何规则，没有复制 Agg 的 rasterizer、vertex generator 或 CPU tessellation。完整来源与适配说明写入 `src-core/gx-engine/src/render/line/NOTICE.md`。

## 2. 实现范围与修改文件

### 2.1 产品代码

| 文件 | 修改 |
|---|---|
| `src-core/gx-engine/src/render/line/mod.rs` | `LineCap::Square` 接受；能力矩阵新增 `square_cap: Implemented`；模块文档更新。 |
| `src-core/gx-engine/src/render/line/resources.rs` | uniform `cap_mode`：Butt=0、Round=1、Square=2；Square 不进入 disc pass。 |
| `src-core/gx-engine/src/render/line/line.wgsl` | `vs_segment` 在 `cap_mode == 2` 时把 run 首 node 的 start 截面后移半宽、run 末 node 的 end 截面前移半宽；两侧仍为 `±half_width` 法向。 |
| `src-core/gx-engine/src/render/line/README.md` | 当前支持范围、绘制编码与限制。 |
| `src-core/gx-engine/src/render/line/NOTICE.md` | Agg 来源、符号、公式、许可证、GPU 交叉参考。 |

未修改 `Line2D`、Revision、`LinearTransform`、驻留点/缓存协议、Round cap/join 几何、外层 clear/resolve/submit/present。没有新增 Cargo 依赖，没有 CPU 三角化 fallback。

### 2.2 关键几何

```text
run 起点 node:
  d = normalize(screen(next) - screen(p))
  n = (-d.y, d.x)
  start_left  = p - h*d + h*n
  start_right = p - h*d - h*n

run 终点 node:
  d = normalize(screen(p) - screen(prev))
  n = (-d.y, d.x)
  end_left  = p + h*d + h*n
  end_right = p + h*d - h*n
```

- 首 node 的 start 边是第一个 live segment-strip quad 使用的边；后移它即生成起点外伸矩形。
- 末 node 的 end 边是最后一个 live quad 使用的边；前移它即生成终点外伸矩形。
- 中间 node 不应用 cap 外移；Miter/Bevel/Round join 行为保持不变。
- 屏幕方向长度 `<= 1e-6` 时 `safe_normalize` 返回零向量，截面不外移，保持现有退化语义。
- 精确重复点由 prepare 在 f32 local 编码后折叠；少于 2 点的 run 不产生 draw，空/单点保持无描边。

### 2.3 实验与验收同步

| 文件 | 修改 |
|---|---|
| `experiments/2026-11-11-gpu-line/src/bin/validation.rs` | 已接受 `cap: "square"`，无需改渲染路径。 |
| `experiments/2026-11-11-gpu-line/src/bin/perf.rs` | `parse_cap("square")` 返回 `LineCap::Square`；工作量和 draw 预期按 Butt 路径校验。 |
| `experiments/2026-11-11-gpu-line/src/bin/paired.rs` | 支持 square 输入。 |
| `experiments/2026-11-11-gpu-line/src/bin/stages.rs` | 支持 square 诊断。 |
| `experiments/2026-11-11-gpu-line/src/bin/round_multi.rs` | 支持 square 多 run/多线探针。 |
| `experiments/2026-11-11-gpu-line/src/bin/rejections.rs` | 移除 Square cap 的拒绝用例；类型化拒绝边界不再包含 Square。 |
| `experiments/2026-11-11-gpu-line/validation/official_agg_validation.py` | GX `square` 映射为官方 `solid_capstyle="projecting"`。 |
| `experiments/2026-11-11-gpu-line/validation/paired_agg.py` | 同一映射，用于配对 Agg。 |
| `tools/gx-acceptance/src/gpu_line/benchmark.rs` | 允许 `square` timing 输入。 |
| `tools/gx-acceptance/src/gpu_line/mod.rs` | 支持 `gpu-line-square-v1` profile。 |
| `tools/gx-acceptance/src/standard.rs` | Square profile 要求 render-target completion 端点。 |
| `tests/unit/gpu_line.rs` | Square 能力、uniform、端点几何、反向轴、零方向、NaN 多 run、资源计划回归。 |

### 2.4 新增版本化场景

```text
tests/fixtures/gpu-line-square-v1/
  cases.json                    22 场景 / 26 帧
  <case>-frame-N/input.json     与 producer frame.json 字节一致
tests/fixtures/gpu-line-square-timing-v1/
  small-static.json             128 点
  small-pan.json
  small-update.json
  dense-static.json             16,384 点
  dense-pan.json
  dense-update.json
acceptance/standards/gpu-line-square-v1.json
```

旧 `gpu-line-v1`、`gpu-line-v2`、`gpu-line-round-v1/v2` 的 cases、标准和官方图未改写。新 fixture 使用固定输入和 SHA-256，未写入官方参考图或候选图。

## 3. 正确性验证

### 3.1 工程与语义

实际执行：

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
```

结果：

- fmt 通过。
- 严格 all-targets Clippy 通过，`-D warnings` 无告警。
- workspace 全 feature 测试 89 个通过：核心 70（lib 20、axis 24、gpu_line 18、line2d 8），验收工具 19。
- 统一 profile 的 engineering/semantics 闸门 PASS。
- typed rejection 套件 `output/2026-11-11/195648-rejections-square-final/` 通过：transparency、duplicate LineId、target mismatch、precision budget、stale after prepare/remove/clear 均返回对应类型；Square 不再出现在拒绝清单。

Square 相关新增回归：

- `appearance_scope_and_width_quantization_are_explicit`：Square 校验通过，`square_cap` 为 `Implemented`。
- `uniform_square_cap_encodes_mode_two_without_disc_pass`：cap_mode=2，disc 统计为 0。
- `square_cap_keeps_segment_geometry_and_draw_count`：与 Butt 相同的 segment/join 顶点与 draw 数。
- `square_cap_extends_both_ends_half_width_in_screen_space`：水平、垂直、45° 斜线的两端截面。
- `square_cap_uses_transformed_direction_for_reversed_axis`：反向 x 轴下的屏幕方向。
- `square_cap_does_not_extend_a_zero_screen_direction`：零屏幕方向不外移。
- `square_cap_keeps_nan_runs_separate`：NaN 断线后两个 run 各自有 cap，不跨断线连接。

### 3.2 真实 GPU 图像对照

运行：

```text
output/2026-11-11/194829-accept-square-v1-final/
```

- 参考：Matplotlib 3.11.2 / Agg，`solid_capstyle="projecting"`。
- 候选：Intel Iris Xe / DX12 / `Rgba8UnormSrgb` / MSAA4。
- 26 帧，`comparison.json` 硬失败 0，图像状态 REVIEW_REQUIRED。
- 所有帧 `alpha_equal=true`，尺寸一致，参考/候选输入身份一致。
- `empty` 与 `single`：参考和候选前景均为 0，空帧语义保持。
- `square-nan-multi-run`、`square-inf-break`：断线空隙 ROI 参考/候选均为 0。
- 全图 MAE 约 0.0000–0.2427，RMSE 约 0–4.2254；差异集中在 MSAA 与 Agg 的边缘覆盖，没有缺线、错位或 cap 形状缺失。

关键端点与 bbox：

| case | 参考 bbox | 候选 bbox | 端点 ROI 前景（参考/候选） |
|---|---|---|---|
| `square-horizontal` | `[59,235,581,245]` | `[59,235,581,245]` | 左 290/288，右 290/288 |
| `square-vertical` | `[315,43,325,437]` | `[315,43,325,437]` | 上 290/288，下 290/288 |
| `square-diagonal` | `[58,42,582,438]` | `[58,42,582,438]` | 两端 349/334 |
| `square-reverse-x` | `[123,235,517,245]` | `[123,235,517,245]` | 两端 290/288 |
| `square-reverse-y` | `[315,91,325,389]` | `[315,91,325,389]` | 两端 290/288 |
| `square-two-point-short` | `[299,226,341,254]` | `[299,226,341,254]` | 1176/1176 |
| `square-join-miter` | `[122,90,326,390]` | `[122,90,326,390]` | 端点 264/264，join 624/624 |
| `square-join-bevel` | `[122,90,326,390]` | `[122,90,326,390]` | 端点 264/264，join 609/609 |
| `square-join-round` | `[122,90,326,390]` | `[122,90,326,390]` | 端点 264/264，join 618/616 |
| `square-dpi-200` | `[119,231,521,249]` | `[119,231,521,249]` | 两端 450/448 |
| `square-large-offset` | `[77,45,563,183]` | `[77,45,563,183]` | 起点 110/101，终点 101/92 |
| `square-view-update` frame 1 | `[100,74,540,406]` | `[101,74,539,406]` | 两端 298/285 |

水平线 bbox 从 Butt 的 `[64,235,576,245]` 扩展到 `[59,235,581,245]`；两端各外移约 4.17 px，等于 6 pt @100 DPI 的半宽。这直接证明 Square 两端均延伸半宽且方向正确。

人工检查产物：

```text
output/2026-11-11/193543-square-cap-v1/diagnostics/square-contact-sheet.png
output/2026-11-11/193543-square-cap-v1/diagnostics/square-endpoint-rois.png
```

前者包含原图/候选/差异；后者是水平、垂直、斜线、反向轴的 6× 端点 ROI。差异图仅显示 MSAA/Agg 边缘覆盖差，没有端点缺失或方向翻转。

### 3.3 数据、cap 切换、视图与 Resize

`output/2026-11-11/194829-accept-square-v1-final/images/cases/` 中的 `gx-render.json`：

- `square-cap-switch` frame 1：`data_point_scans=0`、`point_upload_bytes=0`、`run_id_upload_bytes=0`、`buffer_creations=0`、`uniform_upload_bytes=64`、`draw_calls=2`。cap 切换只写 uniform。
- `square-view-update` frame 1：零扫描、零点/run-id 上传、零 buffer 创建，只写 64 B uniform。
- `square-data-update` frame 1：扫描 2 点、上传 16 B points + 8 B run ids；数据更新走既有全量替换路径。
- Resize 帧从 640×480 到 400×300，参考/候选 bbox 一致，cap 外移随物理宽度保持。
- pipeline 只在 `LineRenderer::new` 创建；每帧 `buffer_creations=0`，稳态没有 pipeline/buffer 重建。

### 3.4 原有 cap/join 回归

| 运行 | 帧数 | 硬失败 | 状态 |
|---|---:|---:|---|
| `output/2026-11-11/193646-base-cap-regression/` | 23 | 0 | REVIEW_REQUIRED |
| `output/2026-11-11/193654-round-cap-regression/` | 24 | 0 | REVIEW_REQUIRED |

Butt、Miter、Bevel、Round cap/join 的图像身份与 bbox 未出现退化；Square 的 `cap_mode` 分支只在 `cap_mode == 2` 时触发，Butt/Round 的 segment strip 截面保持原值。

## 4. 性能验证

### 4.1 端点与协议

- 端点：`update_and_draw_to_render_target_completion`。
- GX：从更新前计时，到本次绘制 submission 的 `Device::poll(Wait)` 完成；不读回像素，不包含窗口 present/vsync。
- Agg：从更新前计时，到 `canvas.draw()` 返回；不读回像素。
- 双方相同 640×480、DPI 100、opaque 黑色、width 2 pt、join bevel、cap 分别为 GX Square / Agg projecting。
- 每场景 5 轮独立进程，交替 baseline/candidate 顺序，串行运行。
- 画质：GX MSAA4；Agg 自身 AA。双方端点样式均为 Square/projecting。

### 4.2 Square 对 Agg projecting

数据来自 `output/2026-11-11/194829-accept-square-v1-final/performance.json`。p50/p95 为轮内统计后再取轮间中位数；p50 比值为逐轮 `Agg/GX` 的对数中位数与 95% CI。

| 场景 | Agg p50 ms | GX p50 ms | p50 比值 [95% CI] | 最差单轮 p50 比值 | GX 更快轮数 | Agg p95 ms | GX p95 ms | 最差 p95 变化 |
|---|---:|---:|---|---:|---:|---:|---:|---:|
| small-static | 0.664 | 0.280 | 2.331 [1.823, 2.980] | 1.5447 | 5/5 | 0.822 | 0.343 | -16.65% |
| small-pan | 0.871 | 0.603 | 1.444 [1.145, 1.821] | 1.1520 | 5/5 | 1.208 | 1.141 | +107.98% |
| small-update | 0.798 | 0.805 | 0.991 [0.727, 1.350] | 0.7325 | 2/5 | 0.924 | 1.232 | +359.64% |
| dense-static | 2.806 | 0.503 | 5.435 [3.802, 7.769] | 3.6357 | 5/5 | 3.438 | 0.640 | -67.13% |
| dense-pan | 2.972 | 0.629 | 4.635 [3.819, 5.626] | 3.5493 | 5/5 | 3.416 | 0.787 | -69.76% |
| dense-update | 2.935 | 0.994 | 2.903 [1.965, 4.290] | 1.6274 | 5/5 | 3.317 | 1.154 | -41.36% |

判读：

- small-static、small-pan 与 dense 三组的 p50 中位比值大于 1；small-static、small-pan、dense 三组的 CI 下界均大于 1。
- small-update 的 p50 中位比值 0.991，CI 跨 1；最差单轮 p50 为 0.7325x，且 p95 最差 +359.64%，不能称稳定或持平。
- p95 仍被慢帧主导：small-update +359.64%，small-pan +107.98%。因此性能闸门保持 REVIEW_REQUIRED，预算未冻结，不能写成 PASS。
- 本轮 dense 的 p50 数值明显好于前一次运行，说明机器状态/慢帧对绝对值影响很大；报告只引用本轮原始样本，不把跨运行差异拼成加速结论。

### 4.3 Square 对 GX Butt

运行：

```text
output/2026-11-11/195021-square-vs-butt-final/
```

同一 release `paired` 二进制、同一 data/views/join/width，只把 `cap` 从 Butt 改为 Square。5 轮独立进程，交替顺序。

| 场景 | Butt p50 ms | Square p50 ms | Butt/Square 比值 [95% CI] | Butt 更快轮数 | Butt p95 ms | Square p95 ms | 最差 p95 变化 |
|---|---:|---:|---|---:|---:|---:|---:|
| small-static | 0.319 | 0.340 | 1.071 [0.716, 1.602] | 4/5 | 0.489 | 2.275 | +525.7% |
| small-pan | 0.600 | 0.498 | 1.171 [0.941, 1.459] | 4/5 | 1.071 | 0.953 | +45.6% |
| small-update | 1.070 | 1.011 | 1.022 [0.900, 1.160] | 3/5 | 1.276 | 1.302 | +61.5% |
| dense-static | 1.012 | 0.662 | 1.314 [0.883, 1.955] | 4/5 | 1.441 | 0.795 | +392.4% |
| dense-pan | 0.614 | 0.613 | 1.002 [0.831, 1.207] | 3/5 | 0.921 | 0.999 | +430.6% |
| dense-update | 1.095 | 1.228 | 0.878 [0.567, 1.360] | 2/5 | 1.525 | 1.482 | +48.0% |

判读：

- Square 复用 segment strip：`draw_calls=2`、`segment_vertex_count=6N`、`join_vertex_count=6N`、`disc_vertex_count=0`，与 Butt 的顶点/draw 预算相同。
- static/pan 的 `data_point_scans=0`、`point_upload_bytes=0`、`run_id_upload_bytes=0`、`buffer_creations=0`。
- dense 16,384 点：196,608 顶点（98,304 segment + 98,304 join），2 draw；small 128 点：1,536 顶点，2 draw。
- update：dense 扫描 16,384 点，上传 131,072 B points + 65,536 B run ids；small 扫描 128 点，上传 1,024 B + 512 B。零 buffer 创建。
- 峰值 RSS 约 111.6–115.6 MB。
- p50 差异没有稳定方向：dense-static 的中位比值偏向 Square 更快，dense-pan 接近 1，small 组混合；所有 CI 均跨 1。p95 慢帧在所有场景都存在，small-static 最差 +525.7%，dense-pan +430.6%。不能声称 Square 零成本或稳定提速。

## 5. 已知限制与审核待办

1. **图像阈值未冻结。** SSIM 未实现，Baseline 未批准；26 帧保持 REVIEW_REQUIRED。Agg AA 与 GX MSAA4 的边缘覆盖差是预期差异，不能当作像素级相等。
2. **性能预算未批准。** 六组五轮配对已执行，但 p95 慢帧与 small 组波动明显；没有 min_speedup 或 p95 预算，性能保持 REVIEW_REQUIRED。
3. **资源 runner 未实现。** 资源闸门保持 NOT_RUN；峰值 RSS 与工作计数器不能替代资源生命周期证据。
4. **Square 的实现是端点截面扩展。** 极短线与折返时，两个 cap 和相邻段会重叠；opaque 颜色下等价于填充并集。透明混合未支持，因此不能把该重叠语义外推到透明场景。
5. **零屏幕方向不外移。** 变换后重合的点不扩展；精确重复点已由 prepare 折叠，少于 2 点的 run 不绘制。空/单点与官方 Agg 在本次 26 帧中均为 0 前景。
6. **精度仍为单 anchor/local。** 大偏移在预算内通过；超出预算返回 `PrecisionBudgetExceeded`。未实现 chunk/LOD，也没有缩放时隐式重编码。
7. **名称映射需保持。** GX `square` 对应官方 `solid_capstyle="projecting"`；旧实验脚本若直接传 `"square"` 会被 Matplotlib 拒绝。官方对照脚本已集中映射。
8. **C03 未完成。** dash、Bezier、closed path、透明度与裁剪仍未实现；本轮未顺便加入。

## 6. 证据路径与准确复现命令

### 6.1 证据

```text
output/2026-11-11/194829-accept-square-v1-final/
  acceptance.json
  summary.md
  performance.json
  images/comparison.json
  images/summary.md
  images/gpu-line-evidence.json
  paired/*-candidate.json
  paired/*-baseline.json
output/2026-11-11/195515-evaluate-square-v1-final3/
  acceptance.json
output/2026-11-11/193543-square-cap-v1/
  diagnostics/square-contact-sheet.png
  diagnostics/square-endpoint-rois.png
output/2026-11-11/193646-base-cap-regression/
output/2026-11-11/193654-round-cap-regression/
output/2026-11-11/195021-square-vs-butt-final/
  comparison.json
  summary.md
output/2026-11-11/195648-rejections-square-final/
  rejections.json
tmp/gpu-line-square/
  generate_fixtures.py
  generate_standard.py
  run_square_vs_butt.py
```

统一 profile 身份：

```text
standard=gpu-line-square-v1
standard_sha256=54c4bc02e562e28cb5e65c841e91fe5dbeff37d4c9a4d44157608bd7407892cd
source_sha256=22b6df16d12ae0dff7fd5cc68011c4df034845578e5e10d333e67b3bb67ee33f
整体状态=REVIEW_REQUIRED (exit 2)
engineering/semantics=PASS
image=REVIEW_REQUIRED
performance=REVIEW_REQUIRED
resources=NOT_RUN
```

只读 evaluate 使用同一证据得到 `REVIEW_REQUIRED`，`evidence_source.image_source_relation=same_source_content`。

### 6.2 复现命令

```powershell
# 工程、语义、严格 lint
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked

# 配置校验
cargo accept plan --standard acceptance/standards/gpu-line-square-v1.json

# 完整五闸门；必须使用全新 output 目录
cargo accept run `
  --standard acceptance/standards/gpu-line-square-v1.json `
  --output <new-run-dir> `
  --execute-tests --execute-images --execute-benchmarks

# 只读复核
cargo accept evaluate `
  --standard acceptance/standards/gpu-line-square-v1.json `
  --evidence <run-dir> `
  --output <new-evaluate-dir>

# 手工图像链路
cargo run -p gx-gpu-line --bin validation --locked -- `
  tests/fixtures/gpu-line-square-v1/cases.json <new-image-dir>
$env:MPLCONFIGDIR = "<new-image-dir>/.mplconfig"
.venv-baseline\Scripts\python.exe `
  experiments\2026-11-11-gpu-line\validation\official_agg_validation.py <new-image-dir>
.venv-baseline\Scripts\python.exe `
  experiments\2026-11-11-gpu-line\validation\compare_validation.py <new-image-dir>

# Square 对 GX Butt；输入目录来自一次 Square paired 运行的 benchmark-inputs
.venv-baseline\Scripts\python.exe `
  tmp\gpu-line-square\run_square_vs_butt.py `
  output\2026-11-11\194829-accept-square-v1-final\benchmark-inputs `
  <new-square-vs-butt-dir>
```

创建型路径均要求目标目录不存在；不要覆盖历史运行。当前没有 commit/push。
