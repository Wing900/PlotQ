# Round 整合版验证、瓶颈定位与扇区优化复验

日期：2026-11-11。工作区：`D:/project_2/matplotlib-GX-dev/matplotlib-GX`。起始合并提交：`79d41a8`。当前工作树有未提交修改，源码身份 `570be9e7…`。未 push、未提交 Git、未恢复 CPU/lyon fallback。

## 0. 结论摘要

- 当前合并版在固定输入与现有硬不变量范围内通过工程/语义闸门，23 帧基础图像与 24 帧 Round 图像均无硬失败；图像仍为 `REVIEW_REQUIRED`，因为 Baseline、阈值、SSIM 与负例校准未冻结。
- Round 发现并修复了两个问题：内部 Round join 缺少 Agg 会绘制的内侧 join 三角；short-butt 反例 ROI 原先落在 Agg 的内侧 join 区域内，导致“必空”不变量与官方参考矛盾。修复后两帧反例 ROI 均为 0 前景，bbox 边差不超过 1 px。
- 性能仍为 `REVIEW_REQUIRED`：small 组没有稳定优于 Agg，p95 与 3–14 ms 慢帧仍存在；资源 runner 未实现，资源闸门为 `NOT_RUN`。没有宣布完整性能 PASS。
- 本轮优化：cap 保留完整圆盘，join 改为半圆扇区加内侧三角，保持相同角步长与弦高目标。dense 2 pt Round/Round 顶点从 540,672 降到 344,082（−36.4%）；重复 20 次同一 Render Pass 的 GPU/pass 从 0.2866 ms 降到 0.1841 ms。
- 10 轮 GX-vs-GX 交替 A/B：dense-pan 配对中位 p50 约 1.17×，dense-update 约 1.11×，两者 95% CI 排除 1×；dense-static 约 1.11× 但 CI 跨 1×；small 组无稳定收益。p95 慢帧问题未解决。
- 保留该优化为 experimental Round 几何；没有把它写成所有工作量的稳定加速，也没有据此关闭性能或图像审核。

## 1. 工作区、身份与规则

- Git 根为 `matplotlib-GX/`，HEAD `79d41a891754230950b49b749ae087b3e980f8b8`，分支 `main`。Round 独立 worktree `matplotlib-GX-round` 保留在 `ca7eb8b`，未改动。
- 起始状态工作树干净；本轮修改未提交。其他 worktree 与历史 output 未改写。
- 适用规则：`README.md`、`docx/03-development-workflow.md`、`docx/04-performance-code-standard.md`、`docx/10-unified-acceptance.md`、`docx/12-gpu-line-primary-route.md`、`reports/2026-11-11-round-integration.md`、`reports/2026-11-11-round-audit-ds1017.md`。
- GPU：Intel Iris Xe / DX12 / driver 31.0.101.4502 / `Rgba8UnormSrgb` / MSAA4。测速与 GPU 图像串行执行。
- 最终源码哈希：`570be9e72110d301007842127fed03d62dbdc2ec7b20b5a69e3e9ad1ef0a1c8d`。最终标准哈希：`gpu-line-v2` 为 `452093a5…`，`gpu-line-round-v2` 为 `7d4b11c5…`（验收工具规范化后的身份）。

## 2. 当前版本基准

### 2.1 端点与固定输入

主端点：`update_and_draw_to_render_target_completion`。官方 Agg 从更新前计到 `canvas.draw()` 返回；GX 从更新前计到本次 `Queue::submit` 的 `Device::poll(Wait)` 完成，双方均无 CPU 像素读回、无窗口 present/vsync。旧 v1 读回数据未与 v2 样本混合。

固定输入：`gpu-line-v2` 使用 `tests/fixtures/gpu-line-v1/` 的 20 场景/23 帧；`gpu-line-round-v2` 使用 `tests/fixtures/gpu-line-round-v2/` 的 24 帧，包含两帧 short Butt-ended Round join 反例。测速输入仍为 `tests/fixtures/gpu-line-timing-v1/` 与 `tests/fixtures/gpu-line-round-timing-v1/`，128/16,384 点 × static/pan/update。

最终运行：

```text
gpu-line-v2:       output/2026-11-11/165452-final-gpu-line-v2/
gpu-line-round-v2: output/2026-11-11/164521-optimized-round-v2/
只读 evaluate:     output/2026-11-11/165559-evaluate-final-v2/
                   output/2026-11-11/165559-evaluate-final-round-v2/
最终当前源码复核:  output/2026-11-11/170354-evaluate-final-current-v2/
                   output/2026-11-11/170354-evaluate-final-current-round-v2/
```

两次 run 与 evaluate 均为 exit 2 / `REVIEW_REQUIRED`，`same_source_runner_receipt=true`。最终复核前已执行 `cargo fmt --all -- --check` 与严格 workspace clippy，均通过。

### 2.2 gpu-line-v2 最终五闸门

| 闸门 | 状态 | 说明 |
|---|---|---|
| Engineering | PASS | fmt、默认/GPU 构建、严格 lint、日志与源码身份一致 |
| Semantics | PASS | 核心契约 52 个测试、验收工具 19 个测试通过 |
| Image | REVIEW_REQUIRED | 23 帧无硬失败；Baseline/阈值/SSIM 未冻结 |
| Resources | NOT_RUN | 资源生命周期 runner 未实现；这是未运行，不是产品失败 |
| Performance | REVIEW_REQUIRED | 六组五轮配对完成；预算未冻结 |

最终六组数据（每轮 p50/p95 取轮内统计后再汇总；GX p50 为各轮中位数）：

| 场景 | Agg p50 ms | GX p50 ms | 最低 p50 提速 | Agg p95 ms | GX p95 ms | 最差 p95 变化 | 峰值 RSS MB |
|---|---:|---:|---:|---:|---:|---:|---:|
| small-static | 0.684 | 0.367 | 1.362× | 0.808 | 0.560 | +171.2% | 111.6 |
| small-pan | 0.886 | 0.669 | 1.228× | 0.971 | 2.402 | +228.0% | 111.7 |
| small-update | 0.735 | 0.721 | 0.909× | 0.848 | 3.528 | +526.1% | 111.9 |
| dense-static | 2.949 | 0.537 | 4.481× | 3.277 | 2.279 | +22.7% | 115.0 |
| dense-pan | 3.134 | 0.643 | 3.835× | 3.559 | 3.464 | +4.0% | 115.2 |
| dense-update | 3.285 | 1.084 | 2.671× | 3.806 | 4.107 | +41.0% | 115.8 |

基础 Butt/Miter/Bevel 路径没有因本轮 Round 修改出现硬失败；small 组的 p50/p95 仍不稳定，dense 组的 p50 优势与 p95 慢帧同时存在。

### 2.3 gpu-line-round-v2 最终五闸门

| 闸门 | 状态 | 说明 |
|---|---|---|
| Engineering | PASS | 同上 |
| Semantics | PASS | 同上 |
| Image | REVIEW_REQUIRED | 24 帧无硬失败；Baseline/阈值/SSIM 未冻结 |
| Resources | NOT_RUN | 资源 runner 未实现 |
| Performance | REVIEW_REQUIRED | 六组五轮配对完成；预算未冻结 |

最终六组数据：

| 场景 | Agg p50 ms | GX p50 ms | 最低 p50 提速 | Agg p95 ms | GX p95 ms | 最差 p95 变化 | 峰值 RSS MB |
|---|---:|---:|---:|---:|---:|---:|---:|
| small-static | 0.641 | 0.662 | 0.860× | 0.820 | 0.961 | +114.1% | 122.2 |
| small-pan | 0.814 | 0.880 | 0.702× | 1.041 | 1.703 | +123.9% | 112.0 |
| small-update | 0.740 | 1.105 | 0.531× | 0.883 | 1.628 | +105.7% | 112.0 |
| dense-static | 2.778 | 0.797 | 1.538× | 3.238 | 2.471 | +197.3% | 115.0 |
| dense-pan | 3.087 | 0.760 | 3.525× | 3.437 | 3.416 | +16.6% | 115.2 |
| dense-update | 3.016 | 2.346 | 1.223× | 3.311 | 13.591 | +321.3% | 115.8 |

该轮 dense p50 典型值快于 Agg，但最低单轮 p50 与 p95 被慢帧拉低；small 组没有稳定优于 Agg。122.2 MB 是 small-static 的单轮峰值，其余场景约 112–116 MB。

### 2.4 发现并修复的正确性问题

**P0：短 Butt-ended run 缺少内侧 join 三角。** 旧候选只画外侧圆扇区，Agg 在同一位置还绘制内侧 join 三角。两帧 40 pt、90° 短线反例中，参考在 ROI 内有 15 个前景像素，候选为 0；候选整体比参考少 307 个前景像素。修复方式：Round join 在外部弧之外，再提交 3 个内侧三角顶点（`p`、`p - n_prev*h`、`p - n_next*h`）。正常长度线段下该三角被段矩形覆盖，短端段时可见，与 Agg 输出一致。

**Fixture 缺陷：short-butt ROI 选错象限。** 旧 ROI 位于 Agg 的内侧 join 区域，参考本身非空，因此“必空”不变量与官方输出矛盾。修复后 ROI 移到完整圆盘才会误画的对面象限：

- left：`[326,218,336,228]`，参考 0，候选 0。
- right：`[306,218,316,228]`，参考 0，候选 0。

两帧候选与参考的 bbox 边差不超过 1 px；完整圆盘会在这些象限留下大面积外溢，因此该 ROI 仍能检出原始缺陷。输入文件与标准 hash 已更新；旧失败证据 `output/2026-11-11/162712-baseline-gpu-line-round-v2/` 保留。

**图像复核：** 原图、候选图、差异图与 ROI 已逐帧检查。修复前后候选差异集中在 join 弧边（例如 round-both-right 仅 20 个像素，round-join-left/right 各 1 个像素，cap 帧 0 个像素）；未发现缺线、错位、NaN 桥接、裁剪边界或 cap 形状变化。Round 的已知 `miter-limited-bevel` 语义差仍保留在基础 v2 审核项中。

### 2.5 无读回与工作量证据

最终两次 run 的 30 个 candidate raw 记录全部满足：

- `endpoint = update_and_draw_to_render_target_completion`
- `pixel_readback_bytes = 0`
- `readback_calls = 0`
- 真实硬件 adapter `Intel(R) Iris(R) Xe Graphics` / `Dx12` / `Rgba8UnormSrgb` / sample count 4

基础 v2：static/pan 的 `data_point_scans=0`、`point_upload_bytes=0`、`run_id_upload_bytes=0`、`buffer_creations=0`、`draw_calls=2`、`vertices=196608`（dense）；update 为 `scans=16384`、`points=131072 B`、`run_ids=65536 B`，符合设计。

Round v2：static/pan 同样零扫描零上传零 buffer 创建；dense Round/Round 为 `draw_calls=4`、`disc_draw_calls=3`、`vertices=344082`；small 为 `draw_calls=4`、`vertices=2706`；update 为 `scans=16384`、`points=131072 B`、`run_ids=65536 B`。

### 2.6 图像对照结果

- `gpu-line-v2`：23 帧，`images/comparison.json` 硬失败 0；图像状态 `REVIEW_REQUIRED`。`miter-limited-bevel` 仍是显式语义审核项（GX `miter_limit=1.2` 退化为 bevel，Agg `Line2D` 不暴露该参数）。
- `gpu-line-round-v2`：24 帧，硬失败 0；short-butt 两帧 ROI 为空；其余 Round join/cap/缩放/折返/大偏移/多线/数据更新帧均无结构硬失败。全图 MAE 约 0.03–0.32，边缘差异仍高于未冻结阈值，不能提升为 PASS。

## 3. 瓶颈定位

### 3.1 诊断方法

新增 `experiments/2026-11-11-gpu-line/src/bin/stages.rs` 与 `OffscreenRenderer::draw_completion_stamped(_repeat)`。诊断入口在 Render Pass 前后写 GPU timestamp，完成等待后再单独解析 timestamp；CPU 侧分别记录 prepare、encode、submit、wait。诊断使用独立 output 目录，不进入正式 paired 样本。重复 20 次同一已准备 plan 的版本只用于 GPU/pass 微基准，单次 run 仍用官方端点。

### 3.2 单次 Render Pass 分阶段（修复后、优化前）

每场景 3 个独立进程 × 40 帧；表中为样本中位数。

| 场景 | prepare ms | encode ms | submit ms | wait ms | GPU pass ms | 总计 ms |
|---|---:|---:|---:|---:|---:|---:|
| small-static | 0.001 | 0.003 | 0.125 | 0.580 | 0.276 | 0.697 |
| small-pan | 0.107 | 0.003 | 0.100 | 0.598 | 0.236 | 0.816 |
| small-update | 0.199 | 0.003 | 0.097 | 0.750 | 0.271 | 1.092 |
| dense-static | 0.002 | 0.003 | 0.110 | 1.129 | 0.639 | 1.310 |
| dense-pan | 0.154 | 0.003 | 0.108 | 1.227 | 0.825 | 1.539 |
| dense-update | 0.419 | 0.003 | 0.109 | 1.445 | 0.910 | 2.000 |

观察：

- CPU prepare 在 static 下约 0.001–0.002 ms；pan 的 0.1 ms 主要来自每帧 64 B uniform 写入；update 的 0.4 ms 来自设计内的全量扫描/上传。
- encode 约 0.003 ms，submit 约 0.10–0.13 ms。
- wait 是最大单项，约 0.58–1.45 ms；GPU pass 中位数约 0.24–0.91 ms。wait 与 GPU pass 的差值包含提交、队列调度、fence 信号与 CPU 唤醒，当前探针不能进一步把这几项完全拆开。
- 没有证据把瓶颈单独归因于几何生成或驱动；几何/提交/完成等待都实际存在，完成等待与慢帧对整帧影响最大。

### 3.3 重复 20 次 Render Pass 的 GPU 微基准

同一已准备 plan 在一个 pass 内重复编码 20 次；表中为 GPU timestamp / 20，每场景 2 个进程 × 40 帧。

| 场景 | Butt/Bevel GPU/pass | Round 优化前 GPU/pass | Round 优化后 GPU/pass |
|---|---:|---:|---:|
| small-static | 0.0203 ms | 0.0254 ms | 0.0189 ms |
| dense-static | 0.1625 ms | 0.2866 ms | 0.1841 ms |
| dense-pan | 0.1627 ms | 0.3191 ms | 0.2665 ms |

该微基准说明 Round fan 的 GPU 成本真实存在，优化把 dense-static 的额外成本从约 +0.124 ms 降到约 +0.022 ms；单帧官方端点仍被 completion wait 稀释。

## 4. 优化与复验

### 4.1 保留的方案

- **cap=Round**：保留完整圆盘，`3*N` 顶点/端点，N 为 `arc_segments`。
- **join=Round**：只画外侧弧扇区加内侧 join 三角。弧扇区使用 `ceil(N/2)` 个扇区；join 的 sweep 最多 π，角步长与完整圆盘相同，弦高目标不降低。
- **编码**：cap 和 join 使用两个 triangle-list pipeline；每个 run 的 draw 数从 2 变为 4（segment 1 + cap 2 + join 1）。没有增加逐点 CPU 扫描、点上传或 buffer 创建。
- **模块边界**：`resources.rs` 只计算容量/统计；`pipeline.rs` 管理三条 line pipeline；`mod.rs` 只负责按 run 编码；`line.wgsl` 保留 cap/join 两个入口。未把所有逻辑塞进一个函数。

### 4.2 顶点与 draw 预算

dense 16,384 点、2 pt、N=8：

| 项目 | 优化前 Round/Round | 优化后 Round/Round |
|---|---:|---:|
| segment 顶点 | 98,304 | 98,304 |
| cap 顶点 | 442,368（全体节点完整圆盘） | 48（2 个 cap × 24） |
| join 顶点 | 0（并入上一行） | 245,730（16,382 × 15） |
| disc 顶点合计 | 442,368 | 245,778 |
| 总顶点 | 540,672 | 344,082 |
| draw/run | 2 | 4 |
| 点上传/run-id 上传 | 0 / 0（static/pan） | 0 / 0（static/pan） |

small 128 点：4,224 → 2,706 顶点；draw 2 → 4。优化没有改变 CPU 扫描、点/run-id 上传和 buffer 创建。

### 4.3 图像复验

优化后的 24 帧图像与官方 Agg 对照硬失败 0；short-butt ROI 仍为空；Round join/cap/缩放/折返/大偏移/多线/数据更新均无结构失败。优化前后候选像素差异仅出现在 join 弧边：round-both-right 20 px、round-join-left/right 各 1 px、round-sharp 4 px、round-foldback 4 px、round-short-butt-left 5 px；cap 帧 0 px。没有用降低细分、缺角、毛边或改官方图换取速度。

### 4.4 优化前后 GX-vs-GX 交替 A/B（10 轮）

同一输入、同一端点、同一画质；优化前二进制 `2a279c83…`，优化后 `7d59ee5e…`；两棵源码的 line 文件哈希记录在 `output/2026-11-11/165220-round-ab-before-after/manifest.json`。每轮独立进程，10 warmup + 40 measured，顺序交替。

| 场景 | 优化前 p50 ms | 优化后 p50 ms | 每轮 p50 提速中位 | 优化后更快轮数 | 配对中位时间比 after/before [95% CI] | p95 中位变化 | p95 最差 |
|---|---:|---:|---:|---:|---|---:|---:|
| small-static | 0.340 | 0.326 | 1.033× | 5/10 | 0.969× [0.872, 1.135] | −0.9% | +288.2% |
| small-pan | 0.624 | 0.628 | 0.993× | 4/10 | 1.007× [0.852, 1.096] | +21.9% | +171.3% |
| small-update | 0.734 | 0.725 | 1.077× | 6/10 | 0.930× [0.814, 1.076] | −2.2% | +83.8% |
| dense-static | 0.759 | 0.746 | 1.110× | 7/10 | 0.902× [0.781, 1.075] | −22.7% | +601.3% |
| dense-pan | 1.466 | 1.281 | 1.166× | 8/10 | 0.858× [0.792, 0.961] | +6.7% | +399.4% |
| dense-update | 2.178 | 1.610 | 1.106× | 9/10 | 0.904× [0.693, 0.973] | −1.7% | +36.1% |

判读：

- 表中“每轮 p50 提速中位”是逐轮比值的 median；“配对中位时间比”是逐轮 log 时间差的 median 指数化。两者对离群轮次的敏感度不同，后者与 95% CI 一起用于稳定性判断。
- dense-pan 与 dense-update 的配对中位时间 CI 排除 1×，有有限的 p50 收益；dense-static 的 CI 跨 1×，不能称稳定。
- small-static、small-pan、small-update 没有稳定收益；优化前后差异落在轮次/慢帧波动内。
- p95 仍被慢帧主导；最差回归达到 +601%，因此优化不能解决尾延迟，也不能据此宣称整体性能 PASS。

### 4.5 Round 相对基础 Butt/Bevel 的额外成本（同二进制、同输入、仅样式变化）

使用优化后同一个 `paired` 二进制，base 输入为 `cap=butt, join=bevel`，Round 输入为 `cap=round, join=round`；data/views/width 逐文件相同。5 轮交替独立进程。

| 场景 | base p50 ms | Round p50 ms | Round/base 时间中位 | Round 更慢轮数 | p95 中位比 | p95 最差 |
|---|---:|---:|---:|---:|---:|---:|
| small-static | 0.304 | 0.314 | 0.991× | 2/5 | 0.97× | 2.76× |
| small-pan | 0.454 | 0.484 | 0.932× | 2/5 | 0.85× | 1.95× |
| small-update | 0.635 | 0.646 | 1.016× | 3/5 | 1.03× | 1.60× |
| dense-static | 0.427 | 0.576 | 1.307× | 5/5 | 1.10× | 4.30× |
| dense-pan | 0.651 | 0.789 | 1.213× | 4/5 | 1.32× | 1.96× |
| dense-update | 1.094 | 1.115 | 0.995× | 2/5 | 0.96× | 1.03× |

dense-static 的 Round 典型成本约为基础线的 1.31×，dense-pan 约 1.21×；dense-update 被 CPU 扫描/上传主导，Round 额外成本不显著。small 组波动大，不能给出稳定倍数。该表是不同样式的工作量成本比较，不能当作同画质加速比较。

## 5. 三个比较对象的直接回答

### A. GX Round 对官方 Agg Round，有没有加速？

以最终 `164521` 六组五轮为准：dense-static/dense-pan/dense-update 的典型 p50 分别约为 Agg 的 3.5×/4.1×/1.3×（按中位 p50），但最低单轮 p50 只有 1.538×/3.525×/1.223×；small-static/small-pan/small-update 的典型 p50 略慢于 Agg（0.97×/0.92×/0.67×）。p95 在 small 和 dense-static/dense-update 仍退化。结论：dense 目标场景存在 p50 加速，small 与尾延迟没有稳定加速；整体性能仍 `REVIEW_REQUIRED`。

### B. GX Round 相比 GX Butt/Bevel，额外成本多少？

同上表：dense-static 约 1.31×，dense-pan 约 1.21×，dense-update 约 1.00×；small 组没有稳定倍数。该成本包含 Round 的额外 GPU 扇形/内侧三角和额外 draw，不包含不同画质的加速声明。

### C. 优化后的 GX Round 相比优化前 GX Round，是否更快？

dense-pan 约 1.17×、dense-update 约 1.11× 的配对中位 p50 收益，95% CI 排除 1×；dense-static 约 1.11× 但 CI 跨 1×；small 组无稳定收益。GPU 微基准明确显示 dense GPU/pass 从 0.2866 ms 降到 0.1841 ms。结论：优化对 GPU 扇区成本有明确收益，对 dense pan/update 有有限整帧收益；没有获得所有工作量的稳定加速，p95 慢帧未解决。

## 6. 保留的方案与理由

保留“cap 完整圆盘 + join 外侧半圆扇区 + 内侧 join 三角”的实现。理由：

1. 图像与 Agg 的 join 形状一致，补上了旧外侧弧遗漏的内侧三角；short-butt 反例 ROI 为空，bbox 边差不超过 1 px。
2. 保持零逐点 CPU 扫描/上传；优化只改 GPU 顶点预算和编码顺序，不把几何构建搬回 CPU。
3. dense 顶点减少 36.4%，GPU/pass 微基准明确下降，dense-pan/dense-update 的配对 p50 有统计上可辨识的有限收益。
4. small 组没有稳定收益，p95 慢帧仍存在；因此保留 experimental 状态，不用它关闭性能审核。

## 7. 已知限制与待审核项

- 资源闸门 `NOT_RUN`：资源生命周期 runner 尚未实现。它是未运行，不是产品失败；不能用历史自述或单次 RSS 代替。
- 图像 `REVIEW_REQUIRED`：Baseline、阈值、SSIM、负例校准未冻结；Round 仍 experimental。
- 性能 `REVIEW_REQUIRED`：`min_speedup`、small p95 回归上限、内存预算与 `baseline_sha256` 仍为 null。
- p95 与 3–14 ms 慢帧未解决；completion wait 与 CPU 唤醒的进一步拆分尚未形成可执行优化。
- small 组没有稳定优于 Agg；Round 相对 base 的额外成本在 dense-static/pan 仍约 1.2–1.3×。
- 本轮 Round/Round 每 run 4 draw（base 2 draw）；多 run/多线场景的 draw 固定成本尚未专项测量。
- `N=32` 的 0.2 px 弦高上限为半宽 `0.2/(1-cos(pi/32)) ≈ 41.53 px`，全宽约 83.07 px；旧报告中的 51.8/103.6 px 数值错误，以本报告和专项审查为准。
- 未实现窗口 present/vsync、SSIM、fragment coverage 替代方案、虚线/曲线/透明；未扩展到无关能力。
- A/B 优化前二进制来自 `tmp/2026-11-11-round-verification/ab-before/` 的临时源码副本；源码与二进制哈希已记录，但该副本未提交。
- 本工作树有未提交修改；未 push、未自动提交 Git。

## 8. 实际执行与未执行

实际执行：

- `cargo accept run` 两次：`gpu-line-v2` 与 `gpu-line-round-v2`，均带 `--execute-tests --execute-images --execute-benchmarks`，使用全新 output 目录。
- 修复后 Round 图像复验、24 帧原图/候选/差异/ROI 人工检查、short-butt 反例 ROI 检查。
- 只读 `cargo accept evaluate` 复验两次最终证据。
- 分阶段诊断：单次 Render Pass 与重复 20 次 GPU/pass，覆盖 small/dense × static/pan/update 的代表场景。
- GX-vs-GX 优化前后 10 轮交替 A/B；同二进制 Round-vs-base 5 轮交替 A/B。
- `cargo fmt --check`、严格 workspace clippy、核心 gpu 契约测试与验收工具测试。

未执行/未完成：

- 资源生命周期 runner、SSIM、Baseline 审批、阈值冻结、负例校准。
- 窗口 present/vsync 与上屏延迟。
- fragment coverage/alpha-to-coverage 替代方案；本轮没有采用该方案。
- 极粗线宽超过全宽约 83.07 px 的 0.2 px 弦高保证。
- 多 run/多线 Round 的专项性能；本轮只验证了固定单 run 工作量与多线图像。

## 9. 准确复现命令

从 `matplotlib-GX/` 根目录执行：

```bash
# 只读配置/输入检查
cargo accept plan --standard acceptance/standards/gpu-line-v2.json
cargo accept plan --standard acceptance/standards/gpu-line-round-v2.json

# 最终基础 v2（新目录）
cargo accept run --standard acceptance/standards/gpu-line-v2.json \
  --output output/2026-11-11/165452-final-gpu-line-v2 \
  --execute-tests --execute-images --execute-benchmarks

# 最终 Round v2（新目录；本轮使用已完成的 164521）
cargo accept run --standard acceptance/standards/gpu-line-round-v2.json \
  --output output/2026-11-11/164521-optimized-round-v2 \
  --execute-tests --execute-images --execute-benchmarks

# 只读 evaluate（新目录）
cargo accept evaluate --standard acceptance/standards/gpu-line-v2.json \
  --evidence output/2026-11-11/165452-final-gpu-line-v2 \
  --output output/2026-11-11/165559-evaluate-final-v2
cargo accept evaluate --standard acceptance/standards/gpu-line-round-v2.json \
  --evidence output/2026-11-11/164521-optimized-round-v2 \
  --output output/2026-11-11/165559-evaluate-final-round-v2
```

阶段诊断与 A/B 的二进制入口：

```bash
# 单次 / 重复 20 次 Render Pass 诊断
cargo build --release --locked -p gx-gpu-line --bin stages
output/build/cargo/release/stages.exe <benchmark-input.json> <new-output.json> [repeat]

# 优化前后 A/B：两个独立二进制
output/build/ab-binaries/paired_round_before.exe <input.json> <new-output.json> \
  update_and_draw_to_render_target_completion
output/build/ab-binaries/paired_round_after.exe <input.json> <new-output.json> \
  update_and_draw_to_render_target_completion
```

## 10. 证据索引

- 最终基础 v2：`output/2026-11-11/165452-final-gpu-line-v2/`（`acceptance.json`、`summary.md`、`images/summary.md`、`performance.json`、`paired/`）
- 最终 Round v2：`output/2026-11-11/164521-optimized-round-v2/`
- 只读 evaluate：`output/2026-11-11/165559-evaluate-final-v2/`、`output/2026-11-11/165559-evaluate-final-round-v2/`、`output/2026-11-11/165949-evaluate-current-round-v2/`、`output/2026-11-11/170354-evaluate-final-current-v2/`、`output/2026-11-11/170354-evaluate-final-current-round-v2/`
- 修复前失败：`output/2026-11-11/162712-baseline-gpu-line-round-v2/`
- 修复后、优化前 Round 基准：`output/2026-11-11/163414-baseline-round-v2-fixed/`
- 优化后图像检查：`output/2026-11-11/164337-round-v2-opt-image-check/`
- 阶段诊断：`output/2026-11-11/163944-round-stages-baseline/`、`output/2026-11-11/164018-base-stages-baseline/`
- GPU 重复微基准：`output/2026-11-11/164143-stage-repeat20/`、`output/2026-11-11/164723-stage-repeat20-opt/`
- 优化前后 A/B：`output/2026-11-11/165220-round-ab-before-after/`（含 `manifest.json`）
- Round vs base A/B：`output/2026-11-11/165613-round-vs-base-ab/`（含 `manifest.json`）
- 临时源码副本：`tmp/2026-11-11-round-verification/ab-before/`
- 优化前后二进制：`output/build/ab-binaries/paired_round_before.exe`、`paired_round_after.exe`

本报告只代表上述固定输入、离屏端点与真实 Intel Iris Xe/DX12/MSAA4 环境；不外推到窗口显示、其他 GPU、其他线宽或其他图元。


---

## 2026-11-11 stride 修正补充

后续复验发现本报告所依据的 `164521-optimized-round-v2` 仍含一个 cap stride 缺陷：`mod.rs` 的 cap draw range 使用 `3N+3`，而 `line.wgsl::vs_disc_cap` 和资源统计使用 `3N`。这会让每个 cap 多提交 3 个顶点，并让后续 cap 的 node 解码累计偏移，最后一个端点还可能越界读取 `point_count`。本报告中的 24 帧没有硬失败，原因是多余三角被其他几何覆盖或落在 ROI 外；不能据此认为 draw range 正确。

修正版将 cap stride 固定为 `3N`，join stride 固定为 `3ceil(N/2)+3`，并把 draw range、统计和测试集中到 `round_geometry.rs`。最终正确性运行是 `output/2026-11-11/185313-final-round-correctness/`（源码 `db8d5051…`）：工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN，24 帧无硬失败。`164521` 的性能与图像只保留为历史证据，不再作为最终 Round 结果。半圆 cap 与合并 cap draw 的后续 A/B 均无稳定收益，已撤销；详见 [stride 修复与优化结论](2026-11-11-round-cap-stride-verification.md)。
