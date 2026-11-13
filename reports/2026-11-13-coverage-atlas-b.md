# 双 Render Pass Coverage Atlas 隔离原型（task B）

日期：2026-11-13
任务：`tmp/performance-investigation-tasks/task-b-coverage-atlas.md`
范围：90 分钟隔离原型 + 第二轮补证 + 容差决策；产品源码零改动。

## 结论

**值得产品化（按 ≤1 个 MSAA sample 容差，已获接受）。**

2026-11-13 决策：产品侧接受每帧最多 1 个像素、最大通道差 ≤64 的抗锯齿边缘差异；不接受为此改动全局抗锯齿。据此选择纵向全幅 atlas：alpha p50 1.360 → 1.088 ms（−20.0%，三轮同向），geometry p50 1.950 → 1.816 ms（−6.8%），p95 4.920 → 4.145 / 5.180 → 5.593 ms；render pass 6 → 2，coverage 纹理 5 对 → 1 对，coverage 字节与逐 Artist 方案相等（7,680,000 B）。

集成时必须带容差断言：同一输入的差异像素 ≤1、最大通道差 ≤64，并保留跨 1024 行号的最小回归场景（tile2/tile3 诊断）。

偏差根因：tile 的整数原点把顶点坐标推进另一个 f32 指数区间（≥1024），栅格化在亚像素格点上翻转 1 个 sample。纵向 tile 0/1 精确、tile 2 起翻转；把平移放进顶点阶段同样翻转；网格布局只是换一批顶点踩线。证据链见“第二轮”。

位精确路线（全局亚像素偏置）已实测可行，每帧会改掉产品 9–13 个像素，按本次决策不采用。补证后的依据见“第二轮”与“最短后续实验”。

本轮没有修改产品源码、正式测试、依赖、标准或公共文档；没有 commit/push；没有启动助手；没有清理他人文件。

## 实验环境与身份

| 项 | 值 |
|---|---|
| 仓库 | `D:\project_2\matplotlib-GX-dev\matplotlib-GX` |
| GPU / 后端 | Intel Iris Xe / DX12 |
| 工具链 | rustc 1.99.1，edition 2024，release（`lto="thin"`，`codegen-units=1`） |
| 目标 | 640×480，dpi 100，MSAA4，白底；另有一组 320×240 正确性场景 |
| 计时端点 | `update → 本次 render-target submission completion`；计时内无读回、PNG、磁盘写入 |
| 采样 | 5 帧预热 + 40 帧测量；保留全部 40 个帧时长 |

产品身份（两臂都来自交付快照，隔离副本）：

| 臂 | `src` 树（110 文件） | `src-core` 树（含 Cargo.toml，111 文件） | 驱动 exe | 驱动 program | lock |
|---|---|---|---|---|---|
| baseline | `ae5d4179b5e43253cd85089be7a6c07733f5745613b7649862de5ee1dc9e056d` | `6e633cd49952a2eeff9ae263d7c23809de0e36dcae2343f7eff499c9d011b66d` | `bdf684df87afc343d679a8fac64d1d8afe8443bbb13a31bf462d16928c6b09ad` | `f6c8baea9953ab79475dac2f523d2b61936509aacb60ea565793e62390af62c8` | `ca2d4785dd86365f64f93279f2497a2c1bb4f96a969ff7e410699dddbef3ed1c` |
| atlas | `00b6d70441d4b1f8966e7e5ecd4d9d69c65d2c569960702267ff882d86caa7c7` | `2b75210a19849dba23212e27db868cdba009c4c7b7342994dcd31bd7df9e653d` | `85de3ba17af1dd425aac7d34c7ba32120ed7ece39d0bc690f8165b5110b3dc8f` | `65dadc451a943141cbe55f6210dfa57b2fae7ec0e54603be5cbeedf848c30c91` | 同上 |

输入（与交付任务一致，未改动）：

- `timing-alpha.json`：`fa12b995682c4656dceba8efc28466466badea36258d6df95d829547902332cf`
- `timing-geometry.json`：`e107c5d34b0215e74c11a1375ad46af71d1540947801e2159c7d3ce831690b50`

复制时产品源码树是冻结的 110 文件快照；实验过程中 live 产品树被任务 A 持续修改，报告落笔时为 116 文件（`6c33b75339bfa41b0dad4c5efb3502920bccf9e5bffc166a6f4599af90704c01`）。两臂使用各自隔离副本，实验结论不受 A 的编辑影响。

## 布局与坐标映射

- Atlas：一个 `R8Unorm` 纹理，尺寸 `W × (H × N)`；tile `i` 的原点是 `(0, i·H)`，大小 `W × H`。5 Artist、640×480 时为 640×2400。MSAA4 时另有一个同尺寸单采样 resolve 纹理。
- Pass 1（coverage atlas）：整个 atlas 清一次零；按帧顺序对每个 Artist：
  - `set_viewport(0, i·H, W, H, 0, 1)`；
  - `set_scissor_rect(x, y + i·H, w, h)`，其中 `(x,y,w,h)` 是该 slot 已解析的 scene scissor；
  - 复用该 Artist 的现有折线/曲线顶点阶段与常量 coverage 片元阶段绘制；
  - pass 结束时对整张 atlas 做一次 MSAA4 resolve。
- Pass 2（composite）：清 scene 一次；按原 Artist 顺序，用原 scene scissor，逐层 `textureLoad(coverage, pixel + tile, 0)`，执行一次 Source-over。`clip` 判断继续使用 scene framebuffer 坐标。
- 单位：`points` 是显示像素，y 从底边量；clip 模块解析出的 scissor 是 framebuffer 顶边向下的整数矩形；atlas 行号同为顶边向下。scene 的 framebuffer 行 `r` 对应 tile `i` 的 atlas 行 `r + i·H`，整数平移。
- NDC 不变：Artists 的 uniform `viewport` 仍是 scene 尺寸，顶点阶段算出的 clip-space 几何与产品路径相同。viewport 只平移原点，宽高保持 `W×H`。
- 像素中心：`@builtin(position).xy` 截断为整数 scene 像素，atlas 采样点加整数 `tile`。全程 `textureLoad`，无 sampler、无过滤、无半像素插值。
- 顶点阶段的折线、Round、Dash、Curve 数学原样保留。

composite uniform 由 32 B 扩到 48 B：

```wgsl
struct CompositeUniform {
    color: vec4<f32>,
    clip: vec4<u32>,
    tile: vec2<u32>,   // 本 Artist 的 tile 左上角
    _pad: vec2<u32>,
};
```

动态偏移 stride 保持 256 B；每帧仍是一次 `write_buffer`、5 个 slot。

## 真实 pass 与工作计数

5 Artist 帧的实测计数（两负载一致）：

| 计数 | baseline（产品快照） | atlas 原型 |
|---|---|---|
| render pass 总数 | 6 | 2 |
| coverage render pass | 5 | 1 |
| composite render pass | 1 | 1 |
| 独立 scene clear pass | 0（清并入 composite） | 0（清并入 composite） |
| coverage draw | 11 | 11 |
| composite draw | 5 | 5 |
| draw 总数 | 16 | 16 |
| MSAA resolve | 5 | 1 |
| coverage target 数 | 5 | 1 |
| uniform 写入调用 | 1 | 1 |
| uniform slot | 5 | 5 |
| 读回 / PNG（计时内） | 0 / 0 | 0 / 0 |

“2 pass”只统计 render pass。Dash 与 Curve 的 compute pass 两臂相同，未计入 render pass；geometry 负载首帧 `curve_expansions=1`、`point_upload_bytes=64`，两臂一致。本实验的驱动没有单独导出 dispatch 数量；compute 编码路径与上传字节一致。draw 数没有下降。

## 资源代价

- Atlas 字节：`640 × 2400 × 4 sample × 1 B + 640 × 2400 × 1 B = 7,680,000 B`（7.32 MiB）。有效 tile 恰好 5 个，未用格子为零。
- 产品逐 Artist 集合：`5 × (640 × 480 × 4 + 640 × 480) = 7,680,000 B`。全幅 tile 布局下两者相等；clear 字节 `6,144,000` 与 resolve 字节 `1,536,000` 也相等。带宽与逻辑驻留没有下降，收益来自 pass 数和纹理对象数（1 对纹理对 5 对）。
- 实测 `estimated_bytes` 两臂都是 `19,046,560`；两臂 RSS 中位数：alpha 158.1 → 156.4 MiB，geometry 158.6 → 157.2 MiB（同一进程噪声范围内，逻辑 coverage 字节相同）。
- 分配/复用：atlas 在预热帧创建一次，测量帧 `coverage_rebuilds=0`、`binding_rebuilds=0`，`coverage_targets=1`。Artist 数变化会改变 atlas 高度进而重建（本轮计时负载固定 5 Artist，未触发）。
- uniform 体从 32 B 增到 48 B，staging 上传仍按 256 B stride 打包 5 个 slot，单次 `write_buffer` 1280 B。
- 设备高度限制：`H × N ≤ max_texture_dimension_2d` 在选路前检查；640×480 时 2400 ≤ 16384，本轮未触发。

## A/B 结果

三轮交替顺序（baseline→atlas、atlas→baseline、baseline→atlas），两负载各 3 轮，release，5 预热 + 40 测量。数值为整帧 p50 / p95（ms）。

| 轮 | alpha baseline | alpha atlas | Δp50 | Δp95 |
|---|---|---|---|---|
| 1 | 1.270 / 4.260 | 1.072 / 4.096 | −0.198 | −0.165 |
| 2 | 1.514 / 5.145 | 1.088 / 4.145 | −0.426 | −1.000 |
| 3 | 1.360 / 4.920 | 1.155 / 4.546 | −0.205 | −0.374 |
| 中位数 | 1.360 / 4.920 | 1.088 / 4.145 | −0.273（−20.0%） | −0.775（−15.8%） |

| 轮 | geometry baseline | geometry atlas | Δp50 | Δp95 |
|---|---|---|---|---|
| 1 | 1.884 / 5.180 | 1.796 / 5.593 | −0.089 | +0.413 |
| 2 | 1.950 / 5.709 | 1.846 / 5.467 | −0.104 | −0.242 |
| 3 | 2.044 / 5.153 | 1.816 / 5.812 | −0.227 | +0.659 |
| 中位数 | 1.950 / 5.180 | 1.816 / 5.593 | −0.133（−6.8%） | +0.413（+8.0%） |

alpha 负载三轮的 p50 与 p95 都下降；geometry 负载三轮 p50 都小幅下降，p95 在两轮变差。整帧收益来自 6→2 个 render pass；draw、uniform 上传、coverage 字节都没有减少。一次更早的探索轮次（同一源码，驱动只差导出字段）给出 alpha p50 −31.6%，说明 −20% 的量级会随进程状态波动。

## 图像结果

主负载（640×480，5 Artist，各 45 帧，含预热）：

- alpha：45/45 帧与 baseline 的 `rgba_sha256` 不同；逐像素比对显示每帧恰好 1 个像素不同，位置 (206,145)，最大通道差 29（奇数帧 6）。其余 `13,823,955` 个像素逐字节一致。
- geometry：23/45 帧有 1 个像素不同，位置 (206,145)，最大差 29；其余 22 帧完全一致。
- 差异像素位于 Green 曲线的抗锯齿边缘；该像素的最终颜色由 Purple 半透明层覆盖，差异来自 Green 的 1 个 MSAA sample。

最小正确性场景（各 21 帧，baseline 与 atlas 逐像素比对，全部 15 组）：

| 场景 | 覆盖点 | 结果 |
|---|---|---|
| `min-overlap-alpha` | 两条半透明粗线交叠 | 21/21 帧逐字节一致 |
| `min-self-multi-alpha` | 单路径两条自交子路径 | 21/21 一致 |
| `min-cap-join-alpha` | Round cap/join 与本体并集 | 21/21 一致 |
| `min-thick-halfpixel-alpha` | 60 pt 线压半像素行 | 21/21 一致 |
| `min-clip-boundary-alpha` | clip 边界切粗线 + 另一层贴边 | 21/21 一致 |
| `min-zero-alpha` | alpha=0 与空 clip 跳过 | 21/21 一致 |
| `min-order-a-alpha` / `min-order-b-alpha` | 同几何、相反 Source-over 顺序 | 两组各 21/21 一致 |
| `min-tile-edge-alpha` | 上下边缘、全高线、路径贴边 | 21/21 一致 |
| `min-resize-320-alpha` | 320×240，atlas 高 240×3 | 21/21 一致 |
| 5 个单 Artist 诊断 | 每个 Artist 单独渲染 | 各 21/21 一致 |
| `tile3-green-alpha` | Green 曲线位于 tile 3，其余 tile 放分离短线 | 21/21 帧 1 像素差，最大 53 |

定位结论（第一轮）：tile 0 的单 Artist 与两两组合全部精确；把同一 Green 曲线放到 tile 3（viewport 原点 y=1440）后，固定的 1 个 sample 发生翻转。差异随 tile 原点平移出现，坐标映射本身正确。低预算 fallback 使用 viewport 原点 0，45/45 帧逐字节一致。第二轮把“随原点平移”进一步定位到 framebuffer 行号的 f32 指数区间，并验证了顶点阶段偏移与网格布局，见下节。

## 第二轮：偏差来源、布局与亚像素偏置

第一轮留下的最短实验是“把 tile 平移放进顶点阶段”。第二轮把这个问题拆成四组独立实验，全部在隔离副本里完成。

### 1. tile 序号扫描（纵向 atlas）

同一 Green 曲线放在不同 tile，其余 tile 放分离短线，640×480，各 21 帧：

| tile 序号 | viewport 原点 y | 结果 |
|---|---|---|
| 0 | 0 | 21/21 帧逐字节一致 |
| 1 | 480 | 21/21 帧逐字节一致 |
| 2 | 960 | 21/21 帧 1 个像素，最大差 53 |
| 3 | 1440 | 21/21 帧 1 个像素，最大差 53 |
| 4 | 1920 | 21/21 帧 1 个像素，最大差 53 |

翻转从原点 960 起出现；此时几何所在行是 1105–1360，跨过 1024，f32 在该区间的 ulp 从 6.1e-5 翻倍到 1.22e-4。

### 2. 平移来源隔离（无 atlas）

同一组 Artist 放进 640×1440 帧、数据坐标不动：Artist view 在顶点阶段把几何放到 framebuffer 行 1105，viewport 原点保持 0，没有 atlas、没有 tile 平移。裁切 960–1440 行与 480 高参考帧逐像素比对：21/21 帧 1 个像素，位置 (206,145)，最大差 53。

这一步同时回答了第一轮的最短实验：**顶点阶段平移（Artist view 的 anchor/scale）复现同一翻转**。顶点最终落在同一个 framebuffer 坐标上，把平移从 viewport 挪进顶点阶段改变不了这个坐标。

### 3. 网格布局（≤2 行）

5 个 tile 排成 3 列 × 2 行（1920×960），原点 (0,0)/(640,0)/(1280,0)/(0,480)/(640,480)，所有 tile 的行号 < 1024：

| 对比 | 结果 |
|---|---|
| alpha 负载 45 帧 | 45/45 帧逐字节一致 |
| geometry 负载 45 帧 | 45/45 帧逐字节一致 |
| tile2 诊断 21 帧 | 21/21 帧逐字节一致 |
| tile3 诊断 21 帧 | 21/21 帧 1 个像素，位置 (459,217)，最大差 53 |
| alpha 重跑 | 45/45 帧与首次逐字节一致 |

tile3 的 Green 落在 x 原点 640 的格子里，顶点 x 越过 1024，同一类翻转在 x 方向复现。网格布局把主负载的偏差降到 0，同时证明它依赖具体几何是否踩在格点上，构不成保证。代价：`1920 × 960 × 5 = 9,216,000 B`，比纵向的 7,680,000 B 多 20%，`estimated_bytes` 20,582,560 对 19,046,560。

### 4. 亚像素偏置（唯一已知的位精确解）

在 `line.wgsl` 与 `dash/dash_render.wgsl` 的 screen→NDC 之前，把坐标量化到 1/256 像素的 1/4 步长：`(floor(s * 256) + 0.25) / 256`。每个顶点因此离栅格化格点至少 0.00098 px，远大于行号 2048 以内的 f32 误差。两臂应用同一偏置后：

| 对比 | 结果 |
|---|---|
| atlas vs baseline（tile2、tile3） | 21/21 + 21/21 帧逐字节一致 |
| alpha 负载 45 帧 | 45/45 帧逐字节一致 |
| geometry 负载 45 帧 | 45/45 帧逐字节一致 |
| baseline（带偏置）vs 产品现状 | 每帧 9 个像素（alpha）/ 13 个像素（geometry），最大差 53 |

最后一行是代价：位精确要求产品每个顶点换一个采样落点，整帧偏差从 atlas 的 1 个像素变成产品全局的 9–13 个像素。

### 第二轮副本与身份

三个隔离副本都是 110 文件 `src` 树、111 文件 `src-core` 树：

| 臂 | 改动 | 驱动 exe sha256 |
|---|---|---|
| `product-atlas-grid` | 2 行网格，tile 原点二维化 | `264e808b5a514c94e852c79c56ba9dcdc3b27820b0f25027685d05b147508949` |
| `product-atlas-quant` | 纵向 atlas + 亚像素偏置 | `df775dee3577330e84be8abae7ed9bdcf8a3bcbec5b325dd48f215588de920aa` |
| `product-baseline-quant` | 产品快照 + 亚像素偏置 | `ae4adbb8beb9b6e9964cc1a13acb8081da99f19850affa61ad86410aa2dcd5d5` |

证据：`tiles/`、`tall/`、`grid/`、`quant/`。第二轮没有重跑 A/B：偏置只改顶点阶段的少量算术，网格布局的 pass/draw 计数与纵向布局相同，字节数已记录（网格 `estimated_bytes` 20,582,560）。

## 退路行为

用副本内的 `GX_COVERAGE_BUDGET_BYTES=6000000` 把预算压到低于 5 个全幅 tile（7,680,000 B）：

- 选路：atlas 与 merged 都超预算，进入产品原有的顺序 fallback。
- 计数：`scene_passes=6`（1 次独立 scene clear + 5 个 composite pass），`coverage_passes=5`，`coverage_targets=1`，`composite_draws=5`，`merged_composite=false`。
- 图像：与 baseline 45/45 帧逐字节一致。
- 计时：p50 2.535 ms，p95 4.683 ms；RSS 152.2 MiB。
- 设备维度退路有显式检查；本轮 5 层未触发。多图集分页没有实现，超出本轮的 2-pass 范围。

## 假设 → 实验 → 结果

| 假设 | 实验 | 结果 |
|---|---|---|
| 同尺寸 viewport 加整数原点平移能保持几何与采样关系 | 15 组最小场景、5 个单 Artist、tile3 诊断 | 最小场景与单 Artist 全精确；tile3 复现 1 sample 翻转 |
| 一次 clear + 一次 resolve 覆盖所有 tile | 主负载 45 帧、fallback、tile 边缘场景 | 通过；图像与计数一致 |
| `textureLoad(pixel + tile)` 不引入跨 tile 污染 | `min-tile-edge-alpha`、全高线与上下边缘 | 21/21 精确 |
| 2 个 pass 能缩短整帧 | 3 轮交替 A/B，两负载 | alpha 明确收益；geometry p50 小幅收益、p95 两轮退化 |
| 全幅 tile 能减少 coverage 显存 | 字节核算与 RSS | 字节相等；RSS 无有意义变化 |
| 预算不足时能退回产品顺序路径 | 6,000,000 B 低预算运行 | 6 pass fallback，图像逐字节一致 |
| 顶点阶段的平移能避开 1 sample 翻转 | tall frame：Artist view 平移 960 行，viewport 原点 0 | 同一位置复现同一翻转（21/21 帧） |
| ≤2 行网格布局能保证位精确 | 网格原型：主负载、tile2、tile3 | 主负载 45/45 与 tile2 精确；tile3 在 x 方向原点 640 复现翻转 |
| 全局亚像素偏置能消除翻转 | 偏置原型：两负载、tile2、tile3 | 全部逐字节一致；产品全局偏差 9–13 像素/帧 |

## 原型落地（copy-only）

`tmp/coverage-atlas-b/product-atlas/src-core/gx-engine/src/` 内改动：

- `render/composite/composite.wgsl`：uniform 增加 `tile`，采样改为 `pixel + tile`。
- `render/composite/gpu.rs`：uniform 32→48 B，新增 `new_with_tile` 与 tile 打包。
- `render/composite/frame/encode.rs`：atlas 选路、单 coverage pass、单 composite pass、计数修正、设备高度与预算检查、`GX_COVERAGE_BUDGET_BYTES` 预算入口。
- `render/composite/frame/schedule.rs`：`CoverageGeometry::encode_coverage_at` 默认方法。
- `render/coverage/gpu.rs`、`render/coverage/mod.rs`：`begin_coverage_atlas_pass`。
- `render/line/renderer.rs`、`render/line/coverage.rs`：tile viewport 设置、scissor 平移、`encode_slot_covered_at`。

驱动（两份相同副本）：`GX_EXPECTED_LAYERS`、`GX_ALLOW_SKIPS`、`GX_ALLOW_FALLBACK`、`GX_PRODUCT_ROOT`、coverage 重建计数导出。产品源码、正式测试、Baseline、README、公共文档未改。

## 影响范围与剩余风险

- 1 个 sample 的翻转由 framebuffer 坐标跨过 f32 指数区间（≥1024）触发；同一几何在 tile 0/1 精确，tile 2 起翻转；把平移放进顶点阶段后同样翻转。差异稳定、可复现、范围 1 像素/帧。
- 位精确只有亚像素偏置一条已知路径；它把产品每帧 9–13 个像素的取值改掉（最大差 53），影响所有图，不只是 atlas 路径。
- 网格布局（≤2 行）在主负载与 tile2 上做到 45/45、21/21 精确，但 tile3 在 x 方向原点 640 处复现翻转；它依赖几何是否踩在格点上，不能作为保证，且多 20% 显存（9,216,000 B 对 7,680,000 B）。
- 全幅 tile 的 coverage 字节与产品集合相等；Atlas 的收益是 pass 数与纹理对象数。紧包围盒或更小 tile 才可能降低显存，本轮未做。
- Artist 数变化会改变 atlas 尺寸并触发一次重建；网格布局还会因列数变化改变 tile 原点。产品路径按层数增长复用。两种策略的长期驻留行为需要单独评估。
- uniform 体增大到 48 B；动态 offset、绑定布局与 5 slot 上传已验证，容量上限路径未单独压测。
- 设备高度上限 16384；纵向 640×480 时最多 34 个全幅 tile，网格受宽度上限约束。更大的帧或更多 Artist 需要分页，本轮明确未实现。
- geometry 负载的 p95 在两轮退化；三轮样本不足以把该负载的收益与噪声分开。
- 单 GPU、单适配器、单驱动版本；dispatch 计数未单独导出；没有 4K、没有完整 GPU timestamp 分解、没有全面扫参。
- 本轮只验证 5 Artist 与其他最小场景；空帧只清 scene 的路径未改变，未单独出图。

## 复现

```powershell
# 1. 隔离副本与驱动
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/setup.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/fix_paths.ps1

# 2. release 构建
cargo build --release --offline --manifest-path D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/driver-baseline/Cargo.toml --target-dir D:/project_2/matplotlib-GX-dev/matplotlib-GX/output/build/coverage-atlas-b/driver-baseline
cargo build --release --offline --manifest-path D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/driver-atlas/Cargo.toml --target-dir D:/project_2/matplotlib-GX-dev/matplotlib-GX/output/build/coverage-atlas-b/driver-atlas

# 3. GPU 锁
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/lock-acquire.ps1

# 4. A/B、逐帧图像、fallback、最小场景
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/run_ab.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/run_frames.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/run_fallback.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/run_scenes.ps1

# 5. 分析
python D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/summarize_ab.py
python D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/compare_scenes.py

# 6. 第二轮：tile 扫描、tall frame、网格布局、亚像素偏置
python D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/make_tiles.py
python D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/make_tall.py
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/run_tiles.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/run_tall.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/run_grid.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/run_quant.ps1

# 7. 释放锁
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/coverage-atlas-b/lock-release.ps1
```

第二轮的副本由脚本生成：`make_quant.py` 复制两臂并写入亚像素偏置、重建驱动清单；网格副本由 `product-atlas` 复制后把 tile 原点改成二维（`encode.rs` 的 `atlas_grid`/`tile_origin`、`renderer.rs` 的 viewport/scissor、`schedule.rs` 与 `coverage.rs` 的 `[u32; 2]` 签名）。

证据目录：`output/2026-11-13/1036-coverage-atlas-b/`（`ab/`、`frames/`、`fallback/`、`scenes/`、`tile3/`、`determinism/`、`tiles/`、`tall/`、`grid/`、`quant/`）。

## 交付清单对照

| 任务要求 | 本轮状态 |
|---|---|
| 保留逐 Artist union、MSAA4、有序 Source-over | 已保留；最小场景与 fallback 逐字节一致 |
| 能装入同一图集时压到 2 个 render pass | 已实现并实测：2 pass |
| 优先全幅 tile、整数原点、同尺寸 viewport、平移 scissor | 已实现；坐标映射与边缘场景验证 |
| `textureLoad` 精确 texel、无插值 | 已实现；tile 边缘、半像素、粗线场景精确 |
| 维度、溢出、设备限制、实际字节与预算 | 已检查并记录；atlas 7,680,000 B，零未用格 |
| 保持折线/Round/Dash/Curve 数学 | 原样复用 |
| 如实统计 pass、draw、fallback | 已记录；draw 未下降，fallback 6 pass |
| 基线身份冻结 | 两臂均为 110 文件交付快照 |
| 5 Artist 两负载逐帧 RGBA + PNG | 已导出并比对；1 像素差异已定位，按 ≤1 sample 容差接受（2026-11-13） |
| 最小正确性场景 | 15 组，除 tile3 诊断外全部精确 |
| 至少一次图集装不下/预算不足退路 | 低预算触发；图像逐字节一致 |
| ≥3 轮交替 A/B、release、固定预热/样本 | 3 轮，两负载 |
| 计时内无读回/PNG/磁盘 | 是；导出在计时外 |
| 记录 pass/draw/dispatch/上传/分配/驻留/RSS | render pass、draw、上传、分配、RSS 已记录；dispatch 数未单独导出 |
| 90 分钟 timebox | 到点停止扩展；未做分页、4K、完整 timestamp 分解 |
| 容差决策 | 2026-11-13 接受 ≤1 sample（差异像素 ≤1、最大通道差 ≤64）；不采用全局亚像素偏置 |

## 最短后续实验

1. **容差策略已定**（2026-11-13）：接受 ≤1 sample，不采用全局亚像素偏置。集成时落地第 2 条的容差断言，不再等待产品侧决策。
2. 用纵向全幅 atlas（显存与产品相等），把 tile 原点的行号上限设为 ≤960 或对几何行号做区间检查，超限退回 fallback；补一个跨 1024 行号的最小回归场景。
3. geometry 负载再跑 5 轮以上 A/B，先确认 p95 退化是噪声还是结构性的；该负载的 p50 收益目前只有 −6.8%，低于 alpha 负载。
4. 4K 与多图集分页仍未验证；4K 时 tile 行号本身超过 1024，本轮的行号结论不能直接外推。
5. 若后续要扩大收益，优先做紧包围盒 tile（砍 clear/resolve 字节与栅格化面积）与跨 Artist 的 draw 合并（11 draw → 更少）；两项都超出本轮“先隔离 pass 结构”的范围。
