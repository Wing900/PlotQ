# Atlas 接入产品内核与最终产品 A/B（task B）

日期：2026-11-13
任务：`tmp/performance-investigation-tasks/task-b-atlas-integration-and-timing.md`
范围：90 分钟集成与最小正确性闭环；未增加 CPU/GPU 分段探针、timestamp 或等待归因。
结论先行：**Atlas 已接入 `experimental-composite` 入口，非空帧真实执行 1 个 coverage pass + 1 个 composite pass；5 轮交替 A/B 的整帧 p50 全部同向改善；图像差异仍为已知的 1 个抗锯齿 sample（≤1 像素、最大通道差 29），在已接受容差内；维度、预算与空帧退路全部落回产品原路径。**

## 结论

1. **接入完成**：同一 release 二进制内，`GX_COVERAGE_STRATEGY=product` 复现接入前产品路径（5 个 coverage target、5 个 coverage pass、5 次 resolve）；默认 `auto` 走 Atlas（1 个 target、1 个 coverage pass、1 次 resolve、1 个 composite pass）。两臂除该策略外同构，未复制原型整树。
2. **整帧收益**：5 轮交替（每轮 product→atlas 或 atlas→product）两负载。alpha p50 中位数 1.512 → 1.120 ms（中位配对差 −0.354 ms，−23.4%，5/5 轮为负）；alpha p95 中位数 3.433 → 2.510 ms（中位差 −0.764 ms）。geometry p50 2.049 → 1.740 ms（中位差 −0.371 ms，−18.1%，5/5 轮为负）；geometry p95 4.086 → 3.707 ms（中位差 −0.609 ms，4/5 轮为负）。
3. **慢帧**：两臂最慢 3 帧仍由 GPU 等待主导（wait 占比中位数 0.76–0.86）；Atlas 没有把慢帧转移到更新/编码侧。geometry p95 的符号检验 p = 0.375，不能把该负载的 p95 改善写成确定结构收益。
4. **图像**：主负载 alpha 45/45 帧各 1 个像素不同（位置 (206,145)，最大通道差 29）；geometry 23/45 帧各 1 个像素不同（同位置，最大 29）。15 个最小正确性场景各 21 帧逐像素完全一致（含粗细线、自交/多 run、cap/join、clip 边界、顺序、零 alpha、320×240 resize、tile 边缘、单 Artist 诊断）。该 1 像素差异与原型报告定位的 f32 指数区间翻转一致，在“≤1 差异像素、最大通道差 ≤64”的既定容差内。
5. **退路**：空帧只清 scene（0 coverage pass、0 composite draw）；35 个全幅 tile（640×16800）超过设备高度 16384，选路在分配前退回产品 merged 路径（35 个 target、1 个 composite pass），图像逐字节一致；预算压到 6,000,000 B 时两臂都退回顺序路径（6 个 scene pass、5 个 coverage pass），图像逐字节一致。
6. **资源**：稳态 `coverage_rebuilds=0`、`binding_rebuilds=0`、`buffer_creations=0`；`estimated_bytes` 两臂都是 19,046,640 B（Atlas 与逐 Artist 集合字节相等，收益来自 pass 数与纹理对象数）；峰值 RSS alpha 158.1 → 156.6 MiB，geometry 158.7 → 157.2 MiB。
7. **Surface**：窗口演示经 `--composite 60` 实显各 60 帧（两策略各一次），日志均为 `scene_passes=1 coverage_draws=3 layers_drawn=2 readback=no`；显示路径无像素读回。

## 环境与身份

| 项 | 值 |
|---|---|
| 仓库 | `D:\project_2\matplotlib-GX-dev\matplotlib-GX` |
| HEAD | `d6632875f603fb08002d4449da7655cc1d91ed57` |
| 集成前产品 `src` 快照 | `b5af8e3c…`，116 文件（`tmp/atlas-integration-b/product-snapshot/src`） |
| 集成后 `src-core` 内容树 | `6c9e3d6f5940617fb64a9b70ac8009a895b834811bf2830bb5e08c746610a408`，119 文件 |
| 驱动程序树 | `a324b8fafaf0e05f6ccb3db28be3fc2ce0c9aead3c24514836aa574203a843ad`，10 文件 |
| 驱动 exe sha256 | `60ebefc6e3fea247716289ecc68d5657cfb769f7ef6ad196d4071bc0919c17f1` |
| `Cargo.lock` | `ca2d4785dd86365f64f93279f2497a2c1bb4f96a969ff7e410699dddbef3ed1c` |
| 输入 alpha | `fa12b995682c4656dceba8efc28466466badea36258d6df95d829547902332cf` |
| 输入 geometry | `e107c5d34b0215e74c11a1375ad46af71d1540947801e2159c7d3ce831690b50` |
| GPU / 后端 | Intel Iris Xe / DX12，驱动 31.0.101.4502 |
| 工具链 | rustc 1.99.1，edition 2024，release（`lto="thin"`，`codegen-units=1`） |
| 计时端点 | `update → 本次 render-target submission completion`；计时内无读回、PNG、磁盘写入 |
| 采样 | 5 帧预热 + 40 帧测量，保留全部 40 个样本 |

全部 20 个 A/B 样本的 `source_identity.before/after` 都显示 `unchanged`，且 `source_sha256` 为同一个 `6c9e3d6f…`。证据目录：`output/2026-11-13/1430-atlas-integration-b/`。

## 一、产品集成

### 1.1 改动文件清单

`src-core/gx-engine/src` 相对集成前快照：11 个修改 + 1 个新增。

| 文件 | 改动 | 职责 |
|---|---|---|
| `render/coverage/atlas.rs` | 新增 | 设备无关的纵向 tile 布局规划：整数原点、溢出/维度检查、`CoverageTargetSpec` 生成、层数变化换 key 的单元测试 |
| `render/coverage/gpu.rs` | +48 行 | `begin_coverage_atlas_pass`：整张 atlas 一次 clear、一次 resolve |
| `render/coverage/mod.rs` | +3 行 | 导出 `AtlasLayout` 与 `begin_coverage_atlas_pass`，更新模块说明 |
| `render/composite/composite.wgsl` | +5 行 | uniform 增加 `tile: vec2<u32>`，采样改为 `pixel + tile`；clip 仍在 scene 空间 |
| `render/composite/gpu.rs` | +23 行 | uniform 32 → 48 B；`new_with_tile`；48 B 打包与偏移测试 |
| `render/composite/frame/encode.rs` | +121 行 | Atlas 选路、单 coverage pass、单 composite pass、分项计数、预算/维度退路 |
| `render/composite/frame/schedule.rs` | +22 行 | `CoverageGeometry::encode_coverage_at` 默认方法 |
| `render/composite/frame/executor.rs` | +14 行 | 诊断字段 `force_product_path`（`GX_COVERAGE_STRATEGY=product`） |
| `render/composite/frame/wiring.rs` | +14 行 | `GX_COVERAGE_BUDGET_BYTES` 诊断预算入口（仅在 executor 创建时读取） |
| `render/composite/stats.rs` | +4 行 | uniform 字节计数改用 `COMPOSITE_UNIFORM_BYTES`（32 → 48） |
| `render/line/renderer.rs` | +43 行 | `encode_slot_covered_at`：tile viewport 原点、scissor 整数平移；`encode_slot_covered` 保持原入口 |
| `render/line/coverage.rs` | +26 行 | `LineCoverageSource` 的 tile-aware coverage 适配 |

定向回归：`tests/unit/c04_composite.rs` 的 uniform 成本断言改为 `2 * COMPOSITE_UNIFORM_BYTES`。未改 `render/upload/`、上传事务调用、产品依赖、正式验收标准或 Baseline。未新增 staging pool，未绕过 `commit_compute`/`abort_compute`。

### 1.2 布局、资源与退路契约

- **布局规划**：`AtlasLayout::plan(width, tile_height, tiles, max_dimension)` 是纯整数、设备无关的规划。返回 `None` 当 `tiles == 0`、任一维为 0、宽/高超过 `max_texture_dimension_2d`，或 `tile_height * tiles` 溢出 `u32`。tile `i` 的原点是 `(0, i * tile_height)`，atlas 高为 `tile_height * tiles`。
- **资源持有**：布局只生成 `CoverageTargetSpec`；纹理仍由既有 `CoverageTargets` 分配/复用。MSAA4 时实际分配为 `W × (H·N)` 的 4-sample attachment 加同尺寸单采样 resolve，未用容量为 0。`fits(spec, 1)` 在分配前检查预算。
- **坐标映射**：scene 行 `r` 对应 tile `i` 的 atlas 行 `r + i·H`，全程整数平移；`textureLoad` 无 sampler/过滤；NDC 与 uniform viewport 仍是 scene 尺寸，折线/Round/Dash/Curve 数学原样复用。
- **ABI**：`CompositeUniform` 48 B（color 16 + clip 16 + tile 8 + pad 8），动态 offset stride 保持 256 B；每帧一次 `write_buffer`、5 个 slot、1,280 B。
- **选路**：`atlas 可装下且预算满足` → Atlas；否则 `逐 Artist 集合满足预算` → 产品 merged；否则 → 产品顺序路径。空帧 `required == 0` 时三者都不选，只清 scene。
- **失效与增长**：target spec 的 key 含 `width/height/sample_count/format`，其中 height 由层数导出；层数、尺寸或 DPI 变化都会改变 key，`CoverageTargets::ensure` 返回新 generation，binding 因 generation/容量变化重建一次。稳态同 key 直接复用。`atlas.rs` 的 `a_layer_count_change_changes_the_target_key` 固定了该不变量。
- **诊断开关**：`GX_COVERAGE_STRATEGY=product` 只关闭 Atlas，保留 merged/顺序路径，用于最终产品同构 A/B；`GX_COVERAGE_BUDGET_BYTES` 只缩小预算。两者都不改变正常画质，也不读场景名、输入哈希或实验路径。

### 1.3 真实工作计数

5 Artist、640×480、MSAA4 的单帧实测（两负载一致，40 个测量帧中 `work` 只有一个不同元组）：

| 计数 | product 路径 | Atlas 路径 |
|---|---|---|
| coverage render pass | 5 | 1 |
| composite render pass | 1 | 1 |
| 独立 scene clear pass | 0（清并入 composite） | 0（清并入 composite） |
| coverage draw | 11 | 11 |
| composite draw | 5 | 5 |
| coverage resolve | 5 | 1 |
| coverage target | 5 | 1 |
| uniform 写入调用 / slot | 1 / 5 | 1 / 5 |
| submit | 每帧 1 次 | 每帧 1 次 |
| 计时内读回 / PNG | 0 / 0 | 0 / 0 |

compute 不计入上述 render pass；本驱动不单独导出 compute pass 数，但 compute 编码路径与上传字节两臂一致（geometry 首帧 `curve_expansions=1`、`point_upload_bytes=64`）。

## 二、验证结果

### 2.1 静态与定向回归（Debug）

| 检查 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 通过 |
| `cargo check -p matplotlib-gx-core --features experimental-composite` | 通过 |
| `cargo clippy -p matplotlib-gx-core --features experimental-composite -- -D warnings` | 通过 |
| `cargo clippy --all-targets … -D warnings` | 在 `render/upload/budget/tests.rs` 的 3 个既有 `assertions_on_constants` 处停止；该文件属于任务 A，超出本任务允许写入范围，未修改 |
| lib 单元测试 | 162 通过，0 失败，12 ignored（ignored 为需要 DX12 硬件授权的上传测试） |
| C04 协议回归 | `c04_composite` 30、`c04_frame` 29、`c04_order` 13、`c04_clip` 13、`c04_order_clip` 14，全部通过 |
| 旧帧迟到确认 | `old_frame_commit_keeps_current_arena_and_token`、`old_frame_abort_keeps_current_arena`、`owned_older_generation_commit_leaves_the_newer_record`、`stale_frame_plan_is_rejected` 均通过 |

`--all-targets` 的 clippy 结果没有写成通过：它被任务 A 的测试文件挡住，属于既有问题，不在本任务写入范围。

### 2.2 图像：主负载 45 帧逐像素

| 负载 | 不同帧 | 差异像素 / 总像素 | 最大通道差 | 位置 |
|---|---|---|---|---|
| alpha | 45 / 45 | 45 / 13,824,000 | 29 | (206,145) |
| geometry | 23 / 45 | 23 / 13,824,000 | 29 | (206,145) |

差异全部位于 Green 曲线与 Purple 半透明层的抗锯齿边缘，逐帧恰好 1 个像素；其余像素逐字节一致。该结果与原型报告中的 1-sample 翻转位置一致，未出现结构、裁剪、连接、顺序或空白区错误。

### 2.3 最小正确性场景（各 21 帧，product vs Atlas）

| 场景 | 结果 |
|---|---|
| `min-overlap-alpha`（半透明粗线交叠） | 21/21 逐字节一致 |
| `min-self-multi-alpha`（自交多 run） | 21/21 一致 |
| `min-cap-join-alpha`（Round cap/join） | 21/21 一致 |
| `min-thick-halfpixel-alpha`（60 pt 半像素） | 21/21 一致 |
| `min-clip-boundary-alpha`（clip 边界） | 21/21 一致 |
| `min-zero-alpha`（零 alpha / 空 clip） | 21/21 一致 |
| `min-order-a-alpha` / `min-order-b-alpha`（相反 Source-over 顺序） | 各 21/21 一致 |
| `min-tile-edge-alpha`（上下边缘、全高线） | 21/21 一致 |
| `min-resize-320-alpha`（320×240） | 21/21 一致 |
| 5 个单 Artist 诊断 | 各 21/21 一致 |

多 Artist 场景的计数从 product 的 2/3/5 个 coverage pass 降为 1 个；单 Artist 场景两臂同为 1 个。

### 2.4 退路与边界

| 场景 | product 路径 | Atlas 路径 | 图像 |
|---|---|---|---|
| 空帧（0 Artist） | `coverage_targets=0`、`coverage_passes=0`、`scene_passes=1`、`uniform_writes=0` | 同左 | 45/45 逐字节一致 |
| 35 Artist（640×16800 > 16384） | merged：35 target、35 coverage pass、1 composite pass | 选路在分配前退回 merged，计数同左 | 45/45 逐字节一致 |
| 预算 6,000,000 B | 顺序：1 target、5 coverage pass、6 scene pass | 同左 | 45/45 逐字节一致 |

### 2.5 Surface 显示 smoke

`gx-window-demo --composite 60`，两策略各 60 帧，均完成并打印 `scene_passes=1 … readback=no`；窗口创建与 `WindowEvent::Resized` 走既有 `resize` 路径。显示路径没有像素读回。

### 2.6 最终产品整帧 A/B（5 轮交替）

单位 ms；每轮先 product 后 atlas，或先 atlas 后 product，交替进行。

**alpha**

| 轮 | product p50 / p95 | atlas p50 / p95 | Δp50 | Δp95 |
|---|---|---|---|---|
| 1 | 1.512 / 3.433 | 1.162 / 2.510 | −0.351 | −0.923 |
| 2 | 1.896 / 3.903 | 1.078 / 2.439 | −0.818 | −1.465 |
| 3 | 1.515 / 3.942 | 1.162 / 4.419 | −0.354 | +0.477 |
| 4 | 1.489 / 3.049 | 1.090 / 2.284 | −0.399 | −0.764 |
| 5 | 1.338 / 3.078 | 1.120 / 2.535 | −0.218 | −0.543 |
| 中位数 | 1.512 / 3.433 | 1.120 / 2.510 | **−0.354（−23.4%）** | **−0.764** |

p50 配对差 5/5 为负（符号检验 p = 0.062）；p95 4/5 为负（p = 0.375）。

**geometry**

| 轮 | product p50 / p95 | atlas p50 / p95 | Δp50 | Δp95 |
|---|---|---|---|---|
| 1 | 1.983 / 4.086 | 1.661 / 3.707 | −0.323 | −0.379 |
| 2 | 2.005 / 3.434 | 1.635 / 3.854 | −0.371 | +0.420 |
| 3 | 2.049 / 3.846 | 1.879 / 2.921 | −0.170 | −0.925 |
| 4 | 3.731 / 5.167 | 1.740 / 4.558 | −1.992 | −0.609 |
| 5 | 2.215 / 4.763 | 1.745 / 3.459 | −0.470 | −1.303 |
| 中位数 | 2.049 / 4.086 | 1.740 / 3.707 | **−0.371（−18.1%）** | **−0.609** |

p50 配对差 5/5 为负（p = 0.062）；p95 4/5 为负（p = 0.375）。

慢帧组成（每次运行最慢 3 个测量帧的 wait 占比）：

| 负载 / 路径 | 最小值 | 中位数 | 最大值 |
|---|---|---|---|
| alpha product | 0.701 | 0.813 | 0.865 |
| alpha atlas | 0.813 | 0.861 | 0.924 |
| geometry product | 0.303 | 0.757 | 0.854 |
| geometry atlas | 0.736 | 0.837 | 0.931 |

慢帧仍是 GPU 等待主导；Atlas 没有新增可见的编码/更新侧慢帧。geometry product 的 0.303 来自第 4 轮一个 draw 主导的离群帧，未删除。

### 2.7 资源与稳态

| 项 | product | Atlas |
|---|---|---|
| coverage target | 5 | 1 |
| coverage 纹理对象（MSAA4） | 5 对 | 1 对 |
| `estimated_bytes` | 19,046,640 B | 19,046,640 B |
| 峰值 RSS alpha | 158.1 MiB | 156.6 MiB |
| 峰值 RSS geometry | 158.7 MiB | 157.2 MiB |
| `coverage_rebuilds` / `binding_rebuilds` | 0 / 0 | 0 / 0 |
| `buffer_creations` | 0 | 0 |

`estimated_bytes` 比原型报告的 19,046,560 多 80 B，来自 uniform 从 32 B 增到 48 B 后的 5 个 slot（+80 B），不是 coverage 分配变化。

## 三、已知限制与交接

- **1 像素差异**：由 framebuffer 行号跨 f32 指数区间（≥1024）的栅格化翻转造成；本 fixture 在行 145 出现，位置 (206,145)，最大通道差 29。它属于已接受的“≤1 差异像素、最大通道差 ≤64”，不能推广为任意图形的上界。
- **geometry p95**：中位改善 −0.609 ms，但 5 轮中 1 轮为正，符号检验 p = 0.375；该负载的 p95 结论按噪声处理，慢帧仍由 GPU wait 主导。
- **收益来源**：Atlas 的 coverage 字节与逐 Artist 集合相等（全幅 tile、无未用格），收益来自 render pass 数（6 → 2）和纹理对象数（5 对 → 1 对）；紧包围盒 tile 与跨 Artist draw 合并未做。
- **分页与 4K**：未实现多图集分页。超设备高度在分配前退回产品路径，已用 35 Artist（16800 行）实测；4K 的行号结论不能从本轮外推。
- **层数变化**：布局高度随 `required` 变化，target key 随之变化，`ensure` 会重建一次；该不变量有单元测试，但本驱动固定交替同数量状态，未做同进程 5 → 6 Artist 的实测。
- **Debug GPU 上传测试**：12 个需要 DX12 硬件授权的测试保持 ignored；设备无关的迟到确认与协议测试全部通过。
- **clippy `--all-targets`**：被 `render/upload/budget/tests.rs` 的 3 个既有 `assertions_on_constants` 挡住；该文件属于任务 A，未修改。lib 目标的严格 clippy 通过。
- 未 commit/push；未改正式 Baseline/验收标准；未清理他人文件。

## 四、复现

```powershell
# 1. 构建最终产品驱动（release）
cargo build --release --offline `
  --manifest-path D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-integration-b/driver/Cargo.toml `
  --target-dir D:/project_2/matplotlib-GX-dev/matplotlib-GX/output/build/atlas-integration-b/driver

# 2. GPU 锁
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-integration-b/lock-acquire.ps1

# 3. 5 轮交替 A/B、逐帧图像、15 个最小场景、退路与边界
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-integration-b/run_ab_final.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-integration-b/run_frames.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-integration-b/run_scenes.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-integration-b/run_edge.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-integration-b/run_surface.ps1

# 4. 分析
python D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-integration-b/analyze_ab.py
python D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-integration-b/compare_frames.py
python D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-integration-b/compare_scenes.py

# 5. 释放锁
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-integration-b/lock-release.ps1
```

A/B 两臂是同一 exe：默认 `auto` 走 Atlas；`GX_COVERAGE_STRATEGY=product` 走接入前产品路径。证据：`output/2026-11-13/1430-atlas-integration-b/{ab-final,frames,scenes,edge,surface,identity-check}/`。

## 五、交付清单对照

| 任务要求 | 本轮状态 |
|---|---|
| 在 `experimental-composite` 接入 Atlas，不满足时保留产品退路 | 已接入；空帧/维度/预算三类退路实测 |
| 非空帧 1 coverage pass + 1 composite pass，MSAA4、逐 Artist union、顺序、clip、背景/颜色契约 | 已实测；计数 1/1，图像场景逐字节一致 |
| 布局、资源、坐标、编码职责清晰 | `AtlasLayout`（规划）/ `CoverageTargets`（资源）/ `encode_coverage_at`（坐标）/ `encode.rs`（顺序） |
| 整数 origin、viewport/scissor、scene→atlas 采样、48 B uniform 与动态 offset | 已实现；48 B / stride 256 有测试 |
| 折线/Round/Dash/Curve 数学不变，不全局量化/不改 AA | 原样复用；未做亚像素偏置 |
| 溢出、纹理维度、真实字节（MSAA、resolve、未用容量）、预算、稳态复用、失效增长 | `AtlasLayout` 检查；字节 19,046,640 两臂相等；层数 key 变化有测试 |
| 不新增 staging pool，不撤销 A 的修复，按 commit/abort 协议 | `render/upload/` 零改动；A 的测试全部通过 |
| 清晰策略类型与能力/预算判定，无场景名/哈希选路，可强制旧路径 | `AtlasLayout` + `fits`；`GX_COVERAGE_STRATEGY=product` |
| 集成前快照与身份；逐文件迁移；两臂同构 | 快照 `b5af8e3c…`；12 个文件；同一 exe + 环境开关 |
| 主负载逐帧图像 + 扩展场景 | 主负载 45 帧；15 个场景各 21 帧 |
| Debug 协议回归、迟到确认、fmt/check/严格 clippy | 162 lib + 99 C04 测试通过；fmt/check/lib clippy 通过；all-targets 被 A 的既有测试挡住 |
| ≥5 轮交替 A/B、原始样本与慢帧 | 5 轮 × 2 负载 × 2 臂，原始 JSON 保留 |
| 典型帧改善与慢帧退化分别判断 | p50 5/5 同向；p95 4/5；慢帧 wait 占比列出 |
| 不把原型成绩继承为最终产品成绩 | 本报告全部为接入后同一 exe 的实测 |
| Surface 显示/resize smoke，无读回 | 两策略各 60 帧，日志 `readback=no` |
| 90 分钟 timebox | 集成、最小正确性闭环、A/B 与报告在时限内完成；未扩展为新调查 |
