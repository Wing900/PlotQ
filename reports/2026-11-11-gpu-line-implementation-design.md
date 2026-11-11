# GPU 折线首版实现设计

日期：2026-11-11  
状态：**设计已定；首版实现已落地；验证未运行。**  
范围：2D 线性/反向轴、单色 opaque、Butt cap、Miter/Bevel join、明确 miter limit、MSAA 4x。  
不包含：dash、Round、半透明覆盖、曲线、逐点样式、clip。  
参考：`../pygfx/` commit `ef3907c3c7e8767b9028318b0be8cde63358ea9e`，BSD-2-Clause。GX 独立重写静态 2D 子集，不使用 pygfx Python 模板/运行时。

## 1. 顶点编号与三角形连接

每帧每条线对每个 finite run 发两次非索引 draw，拓扑均为 triangle strip；每次 draw 对每个 node 发出 6 个虚拟顶点。两条 strip 合计 **12N 顶点、每 run 2 draw**；6N 是单条 strip 的数量，不能作为总量或性能依据。

### 1.1 Segment pass（只画段矩形）

对 node `k`，令：

```text
P_k     = 当前 node 屏幕坐标
n_prev  = 前一有效段方向的左法线（无前段时为零）
n_next  = 后一有效段方向的左法线（无后段时为零）
h       = width_px / 2
V0 = P_k + n_prev * h   (end_left)
V1 = P_k - n_prev * h   (end_right)
V2 = V1
V3 = P_k + n_next * h   (start_left)
V4 = V3
V5 = P_k - n_next * h   (start_right)
```

triangle strip 在同一 node 内的 4 个三角形：

```text
T0 = (V0, V1, V2) = (end_left, end_right, end_right)   退化
T1 = (V1, V2, V3) = (end_right, end_right, start_left) 退化
T2 = (V2, V3, V4) = (end_right, start_left, start_left) 退化
T3 = (V3, V4, V5) = (start_left, start_left, start_right) 退化
```

跨 node 的两个三角形：

```text
T4 = (V4_k, V5_k, V0_{k+1}) = (start_left_k, start_right_k, end_left_{k+1})
T5 = (V5_k, V0_{k+1}, V1_{k+1}) = (start_right_k, end_left_{k+1}, end_right_{k+1})
```

T4/T5 正好组成 `k → k+1` 的段矩形。每个 run 独立 draw `6 * run_len` 个顶点，run 边界不会产生跨 run 三角形。

### 1.2 Join pass（只画 join）

对 node `k`：

```text
A = P + n_prev_outer * h     (前段外侧偏移点)
C = P + n_next_outer * h     (后段外侧偏移点)
M = A 与 C 两条外侧偏移线的交点  (miter point)
```

顶点编号：

```text
V0 = V1 = A
V2 = join 第一点
V3 = join 第二点
V4 = V5 = C
```

triangle strip：

```text
T0 = (A, A, V2)       退化
T1 = (A, V2, V3)      join 三角形 1
T2 = (V2, V3, C)      join 三角形 2
T3 = (V3, C, C)       退化
T4 = (C, C, A_next)   退化
T5 = (C, A_next, A_next) 退化
```

Miter join 取：

```text
V2 = M
V3 = P
```

得到 `T1=(A,M,P)`、`T2=(M,P,C)`，并集为四边形 `A-M-C-P`，即 miter join。

Bevel join 取：

```text
V2 = P
V3 = C
```

得到 `T1=(A,P,C)`，即 bevel 三角形；`T2` 退化。

首/末 node（run 边界、NaN 边界）取所有 join 顶点为 `P`，join pass 全部退化；segment pass 的 butt 端就是 cap。首版没有额外 cap 几何。

## 2. Cap/Join 规则

### 2.1 Butt cap

- 仅支持 Butt：段矩形在首/末 node 以 `P` 为端面中心，顶点为 `P ± n*h`，端面垂直于段方向。
- `LineAppearance::validate` 拒绝 Square/Round cap。
- 不生成额外 cap 三角形。

### 2.2 Miter join

设屏幕空间单位方向：

```text
u = normalize(P - P_prev)
v = normalize(P_next - P)
turn = cross2(u, v)
```

`turn > 0` 为左转，外侧为右法线；`turn < 0` 为右转，外侧为左法线：

```text
outer_sign = select(-1.0, 1.0, turn > 0.0)
n_prev_outer = normalize(vec2(u.y, -u.x) * outer_sign)
n_next_outer = normalize(vec2(v.y, -v.x) * outer_sign)
A = P + n_prev_outer * h
C = P + n_next_outer * h
M = A + cross2(C - A, v) / turn * u
miter_ratio = length(M - P) / h
```

`miter_ratio <= miter_limit` 时使用 Miter。`miter_limit` 必须有限且 `>= 1`。

### 2.3 Bevel join 与 miter limit

- `LineAppearance::join == Bevel` 时直接使用 bevel。
- `join == Miter` 且 `miter_ratio > miter_limit` 时，显式退化为 bevel；不静默画超长尖角。
- Bevel 只画外侧三角形 `A-P-C`；内侧由两段矩形重叠覆盖。
- 首版不实现 pygfx 的 broken join（两段各自 cap）；超限时 bevel 是有界、可解释的行为。

### 2.4 尖角、折返、重复点、NaN

- `abs(turn) <= 1e-6`：
  - `dot(u,v) > 0`：共线同向，join 退化；两段矩形相接。
  - `dot(u,v) < 0`：折返/近似 180°，join 全部退化为 `P`，保留两段 butt 端；避免无限 miter 和错误 bevel 三角形。
- `dot(u,v) <= -0.999999` 同样按折返处理。
- 重复点：CPU `prepare` 在数据 revision 变化时折叠同一 run 内相邻同值点；折叠后不足 2 点的 run 丢弃。GPU 不接收零长度段。
- NaN/Inf：`finite_runs` 在 CPU 切分；非有限值不进入 storage buffer。run 之间无连接。
- 空线、单点线、全重复线：无 draw；外层仍可 clear 并 present 空背景。这是合法空输入，不是“未实现伪成功”。

## 3. anchor/local 到屏幕坐标

### 3.1 数据与单位

- CPU 权威数据：`Line2D` 的 f64 点。
- 每条线一个 f64 anchor：首个 finite run 的首点。
- local：`local = f32(p - anchor)`，单位仍为数据单位。
- 视图：`LinearTransform` 的 f64 `origin`、`span`、`viewport`，以及 DPI。
- 屏幕坐标：底部原点物理像素。

### 3.2 公式

CPU 每帧只计算 O(1) 参数：

```text
anchor_offset = f32(anchor - origin)          [data units]
scale         = f32(viewport / span)          [px / data unit, signed]
viewport_px   = f32([width, height])
half_width_px = 0.5 * f32(width_points / 72 * dpi)
```

GPU：

```text
data_local = local + anchor_offset
screen     = data_local * scale
ndc        = vec2(2 * screen.x / viewport_px.x - 1,
                  2 * screen.y / viewport_px.y - 1)
clip       = vec4(ndc, 0, 1)
```

反向轴由 `scale` 的负号自然支持；不额外分支。

### 3.3 误差预算与拒绝

`prepare` 在数据 revision 变化时记录 `max_abs_local`；视图变化时用缓存的 local 上界和 f64 anchor offset 做 O(1) 复核：

```text
local_span_px      = max_abs_local * |scale|
anchor_offset_px   = (anchor - origin) * |scale|
estimated_error_px = (Σ |local_span_px| + Σ |anchor_offset_px|) * f32::EPSILON
```

默认预算 `max_error_px = 0.01`。`estimated_error_px > budget` 返回 `LineError::PrecisionBudgetExceeded`，不 clamp、不降级、不换 CPU fallback。

宽度转 f32 也检查绝对误差 `<= 0.01 px`。超出返回 `PrecisionBudgetExceeded`。

该预算覆盖 local/anchor offset/scale 的 f32 量化上界；不覆盖顶点展开、光栅化、MSAA resolve 或驱动差异。单 anchor 不保证任意深度缩放；超出声明范围显式失败。

## 4. Buffer / uniform / bindings

### 4.1 CPU -> GPU

```text
points:  array<vec2<f32>>, stride 8 bytes, local = p - anchor
run_ids: array<u32>,       stride 4 bytes, 每个 point 所属 run 序号
uniform: 64 bytes,        view/style
```

points 和 run_ids 只在 data revision 变化或容量增长时上传。视图、样式、目标尺寸变化只写 uniform。稳态不重建 buffer/bind group。

### 4.2 Uniform 布局（64 bytes）

| offset | WGSL | Rust | 内容 |
|---:|---|---|---|
| 0 | `vec2<f32>` | `[f32;2]` | anchor_offset |
| 8 | `vec2<f32>` | `[f32;2]` | scale |
| 16 | `vec2<f32>` | `[f32;2]` | viewport_px |
| 24 | `f32` | `f32` | half_width_px |
| 28 | `f32` | `f32` | miter_limit |
| 32 | `vec4<f32>` | `[f32;4]` | linear RGBA |
| 48 | `u32` | `u32` | point_count |
| 52 | `u32` | `u32` | join_mode (0 miter, 1 bevel) |
| 56 | `u32` | `u32` | cap_mode (0 butt) |
| 60 | `u32` | `u32` | padding |

### 4.3 Bind group

```text
group 0, binding 0: uniform buffer, visibility VERTEX | FRAGMENT
group 0, binding 1: read-only storage points, visibility VERTEX
group 0, binding 2: read-only storage run_ids, visibility VERTEX
```

每个 `LineId` 一个 bind group；buffer 容量增长时重建。pipeline layout 显式创建，不使用 `layout: auto`。

### 4.4 Pipeline

```text
segment pipeline: topology triangle_strip, vs_segment + fs_main
join pipeline:    topology triangle_strip, vs_join + fs_main
primitive:        cull_mode None, front_face Ccw
multisample:      count = target sample count (1 或 4)
fragment target:  outer format (Rgba8UnormSrgb / Bgra8UnormSrgb)
blend:            REPLACE (opaque)
depth/stencil:    none
vertex buffers:   none; @builtin(vertex_index) 索引 storage
```

每次 run 发两次 draw（合计 12N 顶点；性能收益需重新测量）：

```text
segment: draw(6*run.start .. 6*run.end)
join:    draw(6*run.start .. 6*run.end)
```

多 run 顺序发 draw；同一 render pass 保持已有像素。

## 4.5 缓存与帧计划不变量

- `LinePreparer` 绑定一个 `LineId`。身份变化时清空 data/view/prepared/precision 缓存并重建；不能只比较 data Revision。
- `LineFramePlan` 携带准备时的单调 `frame_id`。`LineRenderer::encode` 只接受当前代号的计划；准备 B 帧后编码 A 帧返回 `StaleFramePlan`。`remove_line`/`clear` 推进代号，使旧计划失效。
- 每条 run 两条 strip，合计 12N 顶点、2 draw/run；性能收益按 12N 重新测量。

## 5. 外层职责与 MSAA

- 外层 `SurfaceRenderer`/`OffscreenRenderer` 创建 encoder、render pass 和 color attachment。
- 外层每帧只做一次 `LoadOp::Clear`；line 模块不 clear、不 begin/end pass、不 present。
- MSAA：外层创建 multisampled color attachment，设置 `resolve_target` 为单采样 target；line pipeline 的 sample count 必须与 target 一致。
- MSAA4 负责首版边缘抗锯齿。fragment shader 只输出 opaque 颜色，不做 alpha AA、不 discard 形状、不混合 coverage。
- 多线/多 run：同一 pass 内顺序编码，不清除，不覆盖前面已画内容。
- 读回、PNG、展示仍由外层独立入口负责。

## 6. 来源与限制

- 算法参考 pygfx `line.wgsl` 的 6 顶点/node、join/cap triage 与屏幕空间展开思想；GX 使用独立的静态 WGSL、两段 strip（合计 12N 顶点、2 draw/run）、显式 outer normal、miter 交点与 bevel 三角形。
- pygfx commit `ef3907c3c7e8767b9028318b0be8cde63358ea9e`，BSD-2-Clause；许可证副本随模块保存。
- 首版不支持：dash、半透明、Round cap/join、曲线、clip、逐点颜色/宽度、3D、log scale。
- 未验证：shader 运行时创建、GPU 光栅化、图像正确性、性能。构建/Clippy 通过不等于图像通过。

## 7. 验证计划（本轮不执行）

- 边界回归源码：finite run、重复点、空/单点、data/view 失效分离、精度拒绝、cap/join 校验。
- 实验入口：离屏绘制固定折线并读回，供后续官方 Agg 对照；本轮只编译，不运行。
- 后续图像验证：Butt/Miter/Bevel、反向轴、大偏移、NaN 断线、多 run、多线同帧。
- 后续性能验证：数据不变时点上传 0、CPU 全点遍历 0；视图变化只写 uniform。
