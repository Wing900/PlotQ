# Round cap stride 修复、正确性复验与局部优化结论

日期：2026-11-11。产品目录：`D:/project_2/matplotlib-GX-dev/matplotlib-GX`。HEAD：`79d41a891754230950b49b749ae087b3e980f8b8`。相邻 Round worktree `matplotlib-GX-round` 停在 `ca7eb8b`，本轮未修改。未 push、未自动提交 Git、未删除其他助手文件。

## 0. 结论

- **有结果。** 已确认并修复 Round cap 的 stride 混用错误；修正版通过了工程、语义、24 帧 Round 图像和 23 帧基础线图像检查。
- **最终几何保留正确性修复。** cap 使用完整圆盘、每个 run 两个 cap draw；内部 join 使用外侧半圆扇区加内侧三角；cap stride `3*N`，join stride `3*ceil(N/2)+3`。
- **两个局部优化经过真实 GPU 图像和配对测速后撤销。** 半圆 cap 没有稳定整帧收益；合并 cap draw 在多 run 时降低 draw 数，却让 small-update、dense-update 出现统计上可辨识的回归，且多 run 墙钟好坏混杂。
- **最终状态仍为** Engineering/Semantics PASS、Image/Performance REVIEW_REQUIRED、Resources NOT_RUN，整体 REVIEW_REQUIRED（exit 2）。没有性能或图像 PASS 声明。
- 最终 Round 运行：`output/2026-11-11/185313-final-round-correctness/`，源码 `db8d5051…`，标准 `7d4b11c5…`。
- 最终基础线运行：`output/2026-11-11/185759-final-base-v2-behavior/`，同一源码，23 帧无硬失败。

## 1. 范围与工作区

保留：

- `Line2D`、Revision、数据准备与缓存协议；
- 坐标变换、GPU 驻留点、segment strip；
- Butt/Miter/Bevel 行为；
- Surface、离屏、读回的职责；
- 现有 MSAA4、opaque、REPLACE 混合契约。

只调整 `src-core/gx-engine/src/render/line/` 中 Round 的几何、索引、覆盖和必要调度。未新增 Cargo 依赖，未移植其他折线引擎，未恢复 CPU/lyon 三角化 fallback。

新增文件：

- `src-core/gx-engine/src/render/line/round_geometry.rs`：cap/join stride、draw range 和 sagitta 的 CPU 单一来源；
- `experiments/2026-11-11-gpu-line/src/bin/round_multi.rs`：多 run／多线 Round 专用探针；
- 本报告。

最终源码身份：`db8d50519e58a7c41fcbecc4d8e08c7670796527f31135b06ccd10127eacbe11`。标准身份：`7d4b11c5098ca5298f3f31be0109c2c9fda9e484cbb358cb5c4021be0ecbee5c`。

## 2. cap/join stride 错误

### 2.1 根因

修正前，`mod.rs` 的 `disc_vertex_range()` 对 cap 和 join 共用同一段逻辑：

```text
stride = 3*N + ROUND_INNER_VERTICES_PER_NODE   // 3N + 3
```

而两端 shader 与资源统计并不一致：

- `line.wgsl::vs_disc_cap`：`node = vertex_index / (3*N)`；
- `resources.rs` 的 cap 统计：`cap_nodes * 3N`；
- `line.wgsl::vs_disc_join`：`stride = 3*ceil(N/2) + 3`。

这会产生三个具体后果：

1. 每个 cap draw 多提交 3 个顶点；cap shader 把这 3 个顶点解码成下一个 node 的一个三角扇区，画出多余小三角。
2. cap 的 draw range 起点是 `node * stride`；前面每多一个 cap，后续 cap 的起点就累计偏移 3 个顶点，shader 解码到的 node 与资源统计不一致。
3. 最后一个 run 的末端 cap 可能解码到 `node == point_count`，读取 `points`/`run_ids` 越界；WebGPU 的 robust access 只会把越界值变成 0，仍可能输出原点附近的垃圾几何。

旧图像没有硬失败，原因是多余三角多数被段矩形/其他几何覆盖，或者落在 ROI 外。旧性能数字也不能证明 draw range 正确；这次先把 stride 修好，再谈性能。

### 2.2 修复

新增 `round_geometry.rs`，把两个 stride 明确分开：

```text
cap:  3*N
join: 3*ceil(N/2) + 3
```

- `cap_vertex_stride(N)` 只用于 cap；
- `join_vertex_stride(N)` 只用于 join；
- `cap_vertex_range(node, N)` 返回 `node*3N .. (node+1)*3N`；
- `join_vertex_range(start, end, N)` 返回内部 node 的连续区间；
- `resources.rs` 的 `cap_vertex_count`/`join_disc_vertex_count` 使用同一组函数；
- `mod.rs::round_pass_ranges()` 同时服务实际 `encode` 和回归测试，避免 draw range 与统计再次分叉。

shader 仍使用静态公式，`line.wgsl` 的 cap stride 与 CPU 完全一致。

### 2.3 防复发回归

在 `round_geometry.rs` 和 `mod.rs` 增加：

1. `cap_and_join_strides_are_distinct`：`N=8/11/14/24/32` 下 cap=`3N`，join=`3ceil(N/2)+3`，并明确断言二者不同。
2. `cap_range_decodes_only_the_target_node`：对每个 N 和 node `0/1/2/17/1024`，cap range 长度恰为 `3N`，首、次、末顶点都解码回目标 node；range 之后的第一个顶点必须属于 `node+1`。旧的 `3N+3` 会在这里失败。
3. `join_range_decodes_exactly_internal_nodes`：join range 长度恰为 `(end-start)*join_stride`，起点/末点解码到内部 node。
4. `merged_cap_range...`（仅优化候选，已撤销）记录了 cap draw 覆盖 cap 列表的检查；最终代码没有合并 cap draw。
5. `shader_uses_the_same_stride_formulas`：直接检查 WGSL 中的 cap/join stride 公式，防止只改 CPU 或只改 shader。
6. `two_point_cap_ranges_use_cap_stride_and_do_not_leak`：两点线、不同末端位置、N=8，cap range 精确为 `0..24`、`24..48`，plan `disc_vertex_count=48`、`draw_calls=3`。
7. `two_point_cap_ranges_scale_with_arc_segments`：N=24，cap range 精确为 `0..72`、`72..144`。
8. `multi_run_cap_and_join_ranges_match_resource_stats`：两个 run（`0..2`、`2..5`）时 cap range `[0..24, 24..48, 48..72, 96..120]`，join range `[45..60]`，cap+join 顶点和等于 `disc_vertex_count=111`，draw 数等于统计。
9. `round_cap_with_butt_miter_bevel_and_round_join...`：Round cap 配 Miter/Bevel/Round，cap range 不变，join range 只在 Round join 出现。
10. `butt_round_has_only_join_ranges`：Butt cap + Round join 没有 cap range。
11. `sagitta_boundary_is_documented`：N=32 的 0.2 px 弦高上限为半宽约 41.53 px，见第 9 节。

当前 `cargo test --workspace --all-features --locked` 通过；核心 lib 18 个测试（其中 line 16 个）、GPU 契约 13 个、axis 24 个、Line2D 8 个，共 63 个非零测试。验收工具 19 个测试也通过。

## 3. 正确性图像复验

### 3.1 最终 Round v2

运行：`output/2026-11-11/185313-final-round-correctness/`。

- 24 帧，`images/comparison.json` 的 `hard_failures=[]`；
- 五闸门：Engineering PASS、Semantics PASS、Image REVIEW_REQUIRED、Resources NOT_RUN、Performance REVIEW_REQUIRED；
- 端点：`update_and_draw_to_render_target_completion`；
- 所有 candidate raw 记录 `pixel_readback_bytes=0`、`readback_calls=0`。

关键帧指标：

| case/frame | MAE | RMSE | max | ref FG | cand FG | ROI hard fail |
|---|---:|---:|---:|---:|---:|---|
| round-short-butt-left | 0.0642 | 3.4699 | 255 | 1072 | 1090 | no |
| round-short-butt-right | 0.0634 | 3.4567 | 255 | 1072 | 1090 | no |
| round-join-left | 0.0409 | 0.7508 | 94 | 4792 | 4790 | no |
| round-join-right | 0.0409 | 0.7506 | 94 | 4792 | 4790 | no |
| round-foldback | 0.1435 | 2.8669 | 137 | 3874 | 3870 | no |
| round-cap-thick | 0.1533 | 2.9510 | 147 | 13980 | 13956 | no |
| round-sharp | 0.2169 | 3.7653 | 142 | 7308 | 7298 | no |
| round-multi-line | 0.4433 | 5.1442 | 121 | 17104 | 16343 | no |
| round-cap-diagonal | 0.2144 | 3.8953 | 139 | 6212 | 5948 | no |

全图 MAE 约 0.03–0.44，边缘差异仍高于未冻结阈值；没有缺线、NaN 桥接、裁剪边界或 cap 形状硬失败。图像保持 REVIEW_REQUIRED。

### 3.2 short-butt ROI：旧 ROI 的几何错误

本轮没有移动 ROI、没有修改参考图、没有放宽阈值。当前 ROI 是上一轮基于几何依据修正后的值。本轮重新核对旧 ROI：

- left 旧 ROI `[300,218,310,228]`：参考前景 15 px，候选前景 10 px；
- right 旧 ROI `[300,252,310,262]`：参考前景 15 px，候选前景 10 px；
- 旧 ROI 正好压在 Agg 的内侧 join 三角上；把 `empty` 不变量放在这里，参考本身就不可能为空。这是 fixture 定义错误，不是候选缺陷。
- 当前 left ROI `[326,218,336,228]`、right ROI `[306,218,316,228]`：参考 0、候选 0。
- 负对照：以 join 中心 `(321.28, 240.0)`、半径 `27.78 px` 的完整圆盘覆盖当前 ROI，左右两帧都是 100/100 像素；完整圆盘会在这里留下可见外溢。
- 整体前景 bbox：参考 `[293,212,350,268]`，候选 `[293,212,349,268]`，边差 1 px；候选比参考多 18 个前景像素，属于 Agg/MSAA 边缘覆盖差。

证据：`output/2026-11-11/185313-final-round-correctness/diagnostics/short-butt-roi-overlay.png`（红框=旧 ROI，绿框=当前 ROI；左列参考、右列候选）与 `short-butt-roi.json`。旧失败目录 `162712-baseline-gpu-line-round-v2` 保留。

### 3.3 内侧三角、折返、极粗线宽

- 内侧 join 三角在正常长度段下被段矩形覆盖；short-butt 两帧的前景数量、bbox 和 ROI 均未出现缺失或越界。
- 折返帧 `round-foldback` 无硬失败；外弧与内侧三角没有产生 NaN 或翻面。
- `round-cap-thick` 40 pt（半宽 27.78 px）在 N=27 范围内，无硬失败。
- 极粗线宽的数学上限见第 9 节；本轮没有通过降低 N 或牺牲边缘质量换速度。

### 3.4 基础线行为

运行：`output/2026-11-11/185759-final-base-v2-behavior/`。

- `gpu-line-v2`，23 帧，`hard_failures=[]`；
- Engineering/Semantics PASS，Image REVIEW_REQUIRED，Resources NOT_RUN，Performance NOT_RUN；
- Butt/Miter/Bevel 图像与语义检查通过；`miter-limited-bevel` 仍是显式语义审核项（GX `miter_limit=1.2` 退化为 bevel，Agg `Line2D` 不暴露该参数）；
- 基础路径的 draw 数保持 2/run，segment/join strip 未被 Round 修改。

## 4. 参考库判断

### 4.1 pygfx

已读 `../pygfx/pygfx/renderers/wgpu/wgsl/line.wgsl`、`mesh_slice.wgsl` 和 `_line.py`：

- Round cap 的圆边由 fragment 的 `length(segment_coord) - half_thickness`、`discard` 和 alpha AA 决定；
- `LineMaterial` 没有 Round join 选项；join 只有 miter/broken；
- AA 依赖 blended/weighted 路径、双绘或 SSAA/PPAA；`mesh_slice` 明确无 AA。

GX 当前是 opaque `REPLACE` + MSAA4。直接搬 fragment 距离会改变 coverage/blend 契约；`discard` 在 MSAA 下是整像素丢弃，不产生解析覆盖率。要用它，必须新增 alpha-to-coverage 或混合路径，超出“只改 Round 几何”的范围。本轮不采用。

### 4.2 webgpu-instanced-lines / regl-gpu-lines

两者提供可借鉴的局部几何：

- Round cap：`pA = pC` 形成 180° 半圆，`capMult = 2`；
- Round join：按 `acos(cosB)` 和 `res` 生成外侧弧，`i == res+1` 生成内侧 miter 点；
- 每 segment 实例、cap/join 独立、无 fragment alpha 依赖。

它们需要更换 segment strip 为 per-segment instance，属于整条管线替换，本轮不采用。可局部借鉴的是**半圆 cap**；已作为 O1 验证，见第 5 节。

### 4.3 regl-line2d / Vello

`regl-line2d` 的 Round join 依赖 fragment SDF + alpha/discard，cap/join 不独立；Vello compute 需要更换覆盖率光栅架构。两者均超出“保留现有 segment strip 和 MSAA4”的范围，不采用。

## 5. 局部优化尝试与结论

优化前基准固定为 stride 修正版：`output/2026-11-11/182643-round-stride-fix-baseline/`，源码 `a2687947…`，二进制 `b8e1be6c…`。旧错误版本的性能不作为正确画质基准。

### 5.1 O1：半圆 cap

**来源**：`webgpu-instanced-lines.ts` 的 `pA = pC` / `capMult = 2`；`regl-gpu-lines/src/draw-segment.js` 同源。

**数学依据**：cap 只画朝外半圆，扫角 π，扇区数 `ceil(N/2)`。相邻段矩形覆盖内侧半圆；极短 run 时另一端 cap 覆盖剩余半圆。弦高仍为 `h*(1-cos(π/(2*ceil(N/2)))) <= h*(1-cos(π/N))`，角步长不降低。cap stride 从 `3N` 降到 `3*ceil(N/2)`。

**改动范围**：只改 cap shader 和 cap range/统计；segment、join、Miter/Bevel 不动。

**图像**：`output/2026-11-11/183155-round-semicircle-cap-image/`，24 帧无硬失败；指标与基准同量级或略好（例如 round-cap-diagonal max 从 139 降到 92，round-cap-thick MAE 0.1533→0.1526）。O1 与基准 candidate 逐像素比对：24 帧共 130 个像素变化，最大差 137，集中在 cap 外缘；无结构变化。

**A/B：O1 对基准，10 轮交替独立进程**：

| 场景 | 基准 p50 | O1 p50 | 配对时间比 [95% CI] | O1 更快 | 基准 p95 | O1 p95 | p95 中位比 / 最差 |
|---|---:|---:|---|---:|---:|---:|---|
| small-static | 0.3931 | 0.3059 | 0.966× [0.715, 1.032] | 7/10 | 2.3069 | 2.1892 | 0.961× / 3.781× |
| small-pan | 0.4012 | 0.4124 | 1.016× [0.956, 1.083] | 3/10 | 2.6484 | 2.6286 | 0.997× / 1.331× |
| small-update | 0.5946 | 0.5899 | 1.023× [0.969, 1.077] | 3/10 | 2.6276 | 2.8482 | 1.128× / 2.571× |
| dense-static | 0.6262 | 0.6117 | 0.957× [0.846, 1.119] | 6/10 | 2.9045 | 2.8010 | 0.946× / 1.565× |
| dense-pan | 0.7156 | 0.7312 | 1.017× [0.956, 1.068] | 4/10 | 3.1638 | 3.5882 | 0.983× / 1.796× |
| dense-update | 1.0628 | 1.0633 | 0.982× [0.936, 1.053] | 7/10 | 3.9531 | 4.0021 | 1.002× / 1.259× |

所有 CI 跨 1×。单 run 只节省 24 个 cap 顶点（small 2706→2682，dense 344082→344058），整帧收益落在轮次/慢帧波动内。**撤销。**

### 5.2 O2：合并 cap draw（叠加在 O1 上）

**来源**：同上的 per-segment cap/join 控制流；本实现只合并 cap 调度，不替换 segment strip。

**数学依据**：所有 run 的 cap 端点写入一个 cap-node storage buffer；一次 draw 覆盖 `cap_count*3*ceil(N/2)` 顶点；cap shader 用 `cap_index` 取 node。几何与 O1 逐像素相同。

**改动范围**：新增 cap-node buffer/binding、cap draw range、统计字段；segment/join 不变。

**图像**：`output/2026-11-11/184029-round-merged-cap-image/`；与 O1 的 24 帧 candidate 逐像素比对为 0 差异。几何没有变化。

**A/B：O2 对 O1，10 轮交替**：

| 场景 | O1 p50 | O2 p50 | 配对时间比 [95% CI] | O2 更快 | O1 p95 | O2 p95 | p95 中位比 / 最差 |
|---|---:|---:|---|---:|---:|---:|---|
| small-static | 0.3050 | 0.3194 | 1.021× [0.887, 1.192] | 5/10 | 1.0552 | 1.1369 | 1.533× / 6.727× |
| small-pan | 0.4639 | 0.4210 | 0.951× [0.825, 1.024] | 7/10 | 2.3791 | 2.4367 | 1.020× / 4.031× |
| small-update | 0.6267 | 0.7465 | 1.191× [1.094, 1.324] | 1/10 | 2.8266 | 2.7155 | 1.057× / 1.425× |
| dense-static | 0.5701 | 0.5587 | 0.978× [0.933, 1.025] | 6/10 | 2.9170 | 2.9673 | 1.046× / 1.210× |
| dense-pan | 0.7212 | 0.7232 | 0.996× [0.948, 1.099] | 5/10 | 3.5331 | 3.7143 | 1.011× / 1.259× |
| dense-update | 1.0688 | 1.1761 | 1.090× [1.054, 1.129] | 0/10 | 4.0203 | 3.8425 | 0.962× / 1.138× |

small-update 和 dense-update 的 CI 排除 1×，属于回归；其他场景没有稳定收益。update 每帧要重写 cap-node buffer，额外 `queue.write_buffer` 与绑定成本抵消了 draw 合并的收益。

**多 run／多线 A/B：O2 对基准（O1+O2 对 full-disc）**：

| 场景 | 基准 p50 | 合并后 p50 | 中位时间比 | 合并后更快 | 基准 p95 | 合并后 p95 | draw 数 | 顶点数 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| multi-run-static | 0.4040 | 0.4589 | 1.136× | 2/5 | 1.2641 | 2.4547 | 128→65 | 4224→3264 |
| multi-run-pan | 0.6724 | 0.4652 | 0.781× | 4/5 | 3.1920 | 2.6842 | 128→65 | 4224→3264 |
| multi-line-static | 0.4972 | 0.3548 | 0.921× | 4/5 | 2.5712 | 2.3558 | 128→72 | 3264→2496 |
| multi-line-pan | 1.0866 | 1.1164 | 1.027× | 1/5 | 3.7346 | 3.8353 | 128→72 | 3264→2496 |

draw 数确实从 128 降到 65/72，但墙钟在 static/pan 上好坏混杂，没有稳定收益；不能把 draw 数下降直接写成整帧加速。**撤销。**

### 5.3 O3：按实际转角减少 join 活跃扇区

**来源**：`webgpu-instanced-lines.ts` 的 `theta = -0.5*(acos(cosB)*t - pi)*capMult`；`regl-gpu-lines` 的 `res`/`i` 圆弧分支。

**数学依据**：join 扫角为 `|sweep|`，所需活跃扇区为 `ceil(|sweep|*N/π)`，上限 `ceil(N/2)`。每段角步长仍 ≤π/N，弦高不超过完整圆盘目标；未用顶点保持退化。用 `n_prev` 旋转生成弧点，可去掉每顶点的 `atan2(start_angle)`。

**限制**：当前 join 使用固定 stride 和每个 run 一个连续 draw。按转角减少活跃扇区只能减少实际三角形与 sin/cos，**不减少提交顶点数和 draw 数**。要减少提交顶点，需要 per-node 紧凑布局、索引/offset buffer 或 per-node draw，会改变调度并可能增加 draw，超出本轮“只改 Round 几何、保留现有调度”的最小范围。

**状态**：做了 shader 级草案，但未完成与基准的正式图像/配对验收；已回退，最终代码不含该改动。记录为未完成候选，不宣称收益。

## 6. 多 run／多线 Round 工作量

最终正确性基线的 `round_multi` 探针：`experiments/2026-11-11-gpu-line/src/bin/round_multi.rs`，输出 `output/2026-11-11/185100-...`（O2）与 `184910-round-multi-ab`（基准对 Butt/Bevel）。输入为 32 个 run（multi-run）或 8 条线 × 4 个 run（multi-line），static/pan，5 轮交替。

最终基准 Round 对 Butt/Bevel：

| 场景 | 线/run | Round p50 | base p50 | Round/base | Round 更慢 | Round p95 | base p95 | draw 数 | 顶点数 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| multi-run-static | 1/32 | 0.3433 | 0.3174 | 1.152× | 4/5 | 1.2886 | 1.1407 | 128 / 64 | 4224 / 1536 |
| multi-run-pan | 1/32 | 0.5568 | 0.4568 | 1.219× | 4/5 | 2.5845 | 2.4059 | 128 / 64 | 4224 / 1536 |
| multi-line-static | 8/32 | 0.3714 | 0.3105 | 1.255× | 3/5 | 2.2842 | 1.2441 | 128 / 64 | 3264 / 1536 |
| multi-line-pan | 8/32 | 1.0876 | 1.0516 | 1.032× | 5/5 | 3.7445 | 3.7288 | 128 / 64 | 3264 / 1536 |

Round/Round 每个 run 4 draw（segment 1 + cap 2 + join 1），Butt/Bevel 每个 run 2 draw。多 run 时额外 draw 的代价真实存在，p50 约 1.03–1.26× 基础线；这是不同样式的成本比较，不作为同画质加速结论。合并 cap draw 能降低 draw 数，但第 5.2 节显示墙钟收益不稳定，因此没有保留。

## 7. 最终性能：GX Round 对官方 Agg Round

运行 `185313`，六组五轮配对，端点“更新开始 → GPU 绘制实际完成”，无读回。每轮先算 p50/p95，再取轮间中位；最低 p50 提速取单轮最小值。

| 场景 | Agg p50 ms | GX p50 ms | 中位 p50 提速 | 最低单轮 p50 提速 | Agg p95 ms | GX p95 ms | 最差 p95 变化 | 峰值 RSS MB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| small-static | 0.724 | 0.321 | 2.252× | 1.494× | 0.861 | 1.023 | +165.6% | 111.8 |
| small-pan | 0.877 | 0.484 | 1.814× | 1.583× | 1.094 | 2.435 | +167.0% | 111.8 |
| small-update | 0.814 | 0.643 | 1.265× | 1.154× | 1.094 | 2.783 | +230.0% | 112.0 |
| dense-static | 2.846 | 0.573 | 4.965× | 4.250× | 3.246 | 3.033 | +22.2% | 115.0 |
| dense-pan | 3.162 | 0.714 | 4.431× | 4.115× | 3.576 | 3.094 | +5.8% | 115.3 |
| dense-update | 3.246 | 1.058 | 3.068× | 2.690× | 3.566 | 4.116 | +21.7% | 115.7 |

工作量：

- small-static/pan 与 dense-static/pan：`data_point_scans=0`、`point_upload_bytes=0`、`run_id_upload_bytes=0`、`buffer_creations=0`；
- small-update：128 点扫描、1024 B point 上传、512 B run-id 上传；
- dense-update：16,384 点扫描、131,072 B point 上传、65,536 B run-id 上传；
- 每次 run 4 draw（segment 1 + cap 2 + join 1）；small 顶点 2,706，dense 2 pt 顶点 344,082（segment 98,304、cap 48、join 245,730），`disc_draw_calls=3`；峰值 RSS 111.8–115.7 MB。

判读：

- dense 的 p50 优势明确；small 的 p50 中位也高于 Agg，但最低单轮和 p95 仍被慢帧拉低。
- p95 回归仍存在，small-update 最差 +230%；不能宣布性能 PASS。
- 资源 runner 未实现，Resources 保持 NOT_RUN；性能预算仍为 null，Performance 保持 REVIEW_REQUIRED。

## 8. Round 相对 Butt/Bevel 的额外成本

同一最终二进制、同一输入 data/views/width，只改 cap/join；10 轮交替独立进程。

| 场景 | Round p50 | base p50 | Round/base | Round 更慢 | Round p95 | base p95 | Round draw/顶点 | base draw/顶点 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| small-static | 0.4347 | 0.3159 | 1.279× | 8/10 | 2.4072 | 1.1093 | 4 / 2706 | 2 / 1536 |
| small-pan | 0.5129 | 0.5067 | 1.013× | 7/10 | 2.6430 | 2.6821 | 4 / 2706 | 2 / 1536 |
| small-update | 0.6186 | 0.6165 | 1.044× | 6/10 | 2.9374 | 2.7161 | 4 / 2706 | 2 / 1536 |
| dense-static | 0.5827 | 0.4524 | 1.302× | 10/10 | 2.7375 | 2.5314 | 4 / 344082 | 2 / 196608 |
| dense-pan | 0.7409 | 0.6804 | 1.154× | 10/10 | 3.5808 | 3.2530 | 4 / 344082 | 2 / 196608 |
| dense-update | 1.0680 | 0.9735 | 1.122× | 8/10 | 3.8303 | 3.7184 | 4 / 344082 | 2 / 196608 |

dense-static/dense-pan/dense-update 的 Round 额外成本约 1.12–1.30×；small 约 1.01–1.28×。这是不同样式的成本比较，不是同画质加速比较。多 run 时该差距扩大到约 1.03–1.26×（见第 6 节）。

## 9. 极粗线宽限制

`N = clamp(ceil(π / acos(1 - 0.2 / half_width_px)), 8, 32)`。完整圆盘的弦高为：

```text
sagitta = half_width_px * (1 - cos(π / N))
```

`sagitta_boundary_is_documented` 断言：

- 半宽约 `41.53 px`（@100 DPI 全宽约 `83.07 px`）时，N=32 仍满足 0.2 px；
- 半宽再增加 0.1 px，N 被钳在 32，弦高超过 0.2 px。

这是已记录的几何上限。当前 `round-cap-thick` 40 pt（半宽 27.78 px）在范围内。超过约 83 px 全宽需要提高 `MAX_ARC_SEGMENTS` 或显式拒绝；本轮没有改，因为这会改变 Round 顶点预算，需要单独的 quality/cost 决定。没有用降低 N、降低分辨率或放宽阈值来换速度。

## 10. 最终保留与撤销

**保留**：

- `round_geometry.rs` 的 cap/join stride 分离、draw range 和 sagitta 检查；
- `cap stride = 3N`、`join stride = 3ceil(N/2)+3`；
- 完整圆盘 cap、每个 run 两个 cap draw；
- 外侧半圆 join + 内侧三角；
- 16 个 line 测试和完整 workspace 回归；
- `round_multi.rs` 探针（实验入口，不进入产品运行时）；
- 本报告和上一轮报告的修正说明。

**撤销**：

- O1 半圆 cap：无稳定整帧收益；cap 顶点减半只对 cap 占比高的多 run 有意义，但没有独立多 run O1 数据证明整帧收益。
- O2 合并 cap draw：draw 数下降，但 small-update/dense-update 回归，多 run 墙钟好坏混杂。
- O3 按转角减少活跃扇区：固定 stride 下不减少提交顶点/draw，未完成正式验收，最终代码不含。

优化候选的快照、二进制和原始数据保留在 `tmp/2026-11-11-round-cap-stride/`，不删除；没有进入最终默认路径。

## 11. 未执行与限制

- 图像 Baseline、阈值、SSIM、负例校准未冻结；Image 仍 REVIEW_REQUIRED。
- 资源生命周期 runner 未实现；Resources 仍 NOT_RUN。这是未运行，不是产品失败。
- 性能 `min_speedup`、small p95 回归上限、内存预算、`baseline_sha256` 仍为 null；Performance 仍 REVIEW_REQUIRED。
- p95 与 3–14 ms 慢帧未解决；completion wait 仍是主要单项，见上一轮报告。
- `round_multi` 只覆盖 static/pan，不含多线 update；8 条线/32 run 不是极限规模。
- 极粗线宽超过全宽约 83.07 px 时 0.2 px 弦高目标不成立，见第 9 节。
- O3 实际转角优化未完成正式图像/配对验收；最终代码不含。
- 未执行窗口 present/vsync、透明、dash、曲线、极大多线规模。
- 未 push、未自动提交 Git；工作树保留其他助手的未提交修改。

## 12. 复现命令

```bash
cd D:/project_2/matplotlib-GX-dev/matplotlib-GX

# 格式、lint、全部测试
cargo fmt --all -- --check
cargo clippy --workspace --lib --bins --locked -- -D warnings
cargo test --workspace --all-features --locked

# 最终 Round 五闸门（测试、图像、六组五轮性能）
cargo accept run --standard acceptance/standards/gpu-line-round-v2.json \
  --output output/2026-11-11/185313-final-round-correctness \
  --execute-tests --execute-images --execute-benchmarks

# 最终基础线行为（23 帧）
cargo accept run --standard acceptance/standards/gpu-line-v2.json \
  --output output/2026-11-11/185759-final-base-v2-behavior \
  --execute-tests --execute-images

# 只读 evaluate
cargo accept evaluate --standard acceptance/standards/gpu-line-round-v2.json \
  --evidence output/2026-11-11/185313-final-round-correctness \
  --output output/2026-11-11/185742-evaluate-final-round-correctness

# 优化前后 A/B（使用保存的旧/候选二进制）
python tmp/2026-11-11-round-cap-stride/ab_pair.py \
  tmp/2026-11-11-round-cap-stride/before-opt/paired-before-opt.exe \
  tmp/2026-11-11-round-cap-stride/o1-semicircle-cap/paired-o1.exe \
  10 output/2026-11-11/183316-round-semicircle-cap-ab baseline-vs-o1

python tmp/2026-11-11-round-cap-stride/ab_pair.py \
  tmp/2026-11-11-round-cap-stride/o1-semicircle-cap/paired-o1.exe \
  tmp/2026-11-11-round-cap-stride/o2-merged-cap/paired-o2.exe \
  10 output/2026-11-11/185924-round-o1-vs-o1o2-ab o1-vs-o1o2

# 多 run / 多线
python tmp/2026-11-11-round-cap-stride/multi_ab.py
python tmp/2026-11-11-round-cap-stride/multi_before_after.py

# Round 对 Butt/Bevel
python tmp/2026-11-11-round-cap-stride/appearance_ab10.py
```

## 13. 证据索引

- 最终 Round：`output/2026-11-11/185313-final-round-correctness/`（`acceptance.json`、`summary.md`、`images/summary.md`、`performance.json`、`paired/`）
- 最终基础线：`output/2026-11-11/185759-final-base-v2-behavior/`
- 最终只读 evaluate：`output/2026-11-11/185742-evaluate-final-round-correctness/`
- 正确性基准：`output/2026-11-11/182643-round-stride-fix-baseline/`（源码 `a2687947…`）
- 旧失败证据：`output/2026-11-11/162712-baseline-gpu-line-round-v2/`
- short-butt ROI 诊断：`output/2026-11-11/185313-final-round-correctness/diagnostics/`
- O1 图像：`output/2026-11-11/183155-round-semicircle-cap-image/`
- O1 A/B：`output/2026-11-11/183316-round-semicircle-cap-ab/`
- O2 图像：`output/2026-11-11/184029-round-merged-cap-image/`
- O2 对 O1 A/B：`output/2026-11-11/185924-round-o1-vs-o1o2-ab/`
- O2 多 run：`output/2026-11-11/185100-round-multi-merged-cap-ab/`
- 最终多 run/多线：`output/2026-11-11/184910-round-multi-ab/`
- 最终 Round 对 Butt/Bevel：`output/2026-11-11/185519-round-vs-base-final/`
- 基准/候选二进制：`tmp/2026-11-11-round-cap-stride/before-opt/paired-before-opt.exe`、`o1-semicircle-cap/paired-o1.exe`、`o2-merged-cap/paired-o2.exe`、`final/paired-final.exe`
- 多 run 二进制：`tmp/2026-11-11-round-cap-stride/baseline-final-line/round_multi-baseline.exe`、`o2-merged-cap/round_multi-o2.exe`
- 源码快照/补丁：`tmp/2026-11-11-round-cap-stride/before-opt/`、`o1-o2-rejected/`、`baseline-final-line/`
- 原始 A/B 数据：各 A/B 目录下的 `raw/` 与 `summary.json`；输入哈希和二进制哈希在 `manifest.json`。

本报告只代表上述固定输入、离屏端点、640×480、MSAA4、Intel Iris Xe/DX12 环境；不外推到窗口显示、其他 GPU、其他线宽或透明/虚线/曲线。
