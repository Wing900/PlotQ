> 审查补注（2026-11-14）：本文保留为调研输入，数字与支持范围不能直接视作当前产品事实。真实 trace 的保守合并仍为 15001 → 15001 copy；15001 → 5003 依赖已知 padding 内容的模型。clip 变化形成 batch barrier，不等于该线必须退出 instancing。小场景性能需要配对实测。以 [检查点审查](2026-11-14-c04-update-checkpoint-review.md) 为准。

# GX 内核设计、实测瓶颈与论文检索线索

日期：2026-11-14
范围：`render/line`、`render/depth`、`render/composite`、`render/upload`、`render/buffer_arena` 与最近 2026-11-11 至 2026-11-14 的报告。
证据等级：只读分析。未运行构建、测试、GPU、窗口或 benchmark；所有数字均来自既有报告与源码常量。产品代码未改。

## 0. 结论先行

1. **当前内核的核心矛盾已经从“描边数学”转到“提交、上传与合成调度”。** 5000 条两点短线，产品逐 Artist 路径 10000 draw、约 18.9 ms；实验 instancing 路径 1 draw、约 3.4 ms。`submit` 从 8.88 ms 降到 0.15 ms，`wait` 从 3.40 ms 降到 2.62 ms。剩下的下限由 GPU 光栅/带宽与每帧固定成本决定。
2. **产品侧最大的未兑现收益在 update 帧。** 同一 5000 短线 update 场景，产品透明路径约 118.9 ms；实验 e2 约 6.5 ms。产品 upload batching 只把 5000 dense update 的 copy 数从 15001 降到 5003，整帧 110.36 ms 对 125.45 ms，收益约 12%。瓶颈指向 80 B uniform 的 256 B 槽布局、每 Artist 小上传、CPU pack 容器重建与命令编码，尚未用设备分段计时归因。
3. **透明路线已经分成两代。** 旧 composite 每 Artist 一次 coverage + resolve + composite，N=2000 时约 2066 ms、2001 个 scene pass；新 depth 路线在 5000 透明短线上约 19.0 ms（arena），长线约 47.0 ms。深度路线用逐 sample 深度去重，换来数量级收益，也引入与旧 resolve-before-blend 的语义差；该差异集中在 AA 边缘，随重叠 Artist 数增大。
4. **Instancing 的支持面很窄。** 当前只接受“2 点、单 run、有限、非零长、Butt cap、无 dash、alpha∈[0,1]、width>0”的实线。多点折线、曲线、Dash、Round/Square、clip 变化都回退 legacy。5000 条两点短线是压力测试，不代表真实图表的典型负载；小场景约 100 Artist 以下 instancing 反而更慢。
5. **下一阶段最值得引入的新方法按优先级排列：** GPU-driven/indirect 批次与统一管线；持久化 staging 与 descriptor 布局；可扩展的透明/覆盖策略（OIT、tile/sparse coverage）；解析抗锯齿与曲线描边展开；精度与增量 plan。论文检索应围绕这五条，不要重新搜“GPU 画线”基础方案。

## 1. 内核设计总览

### 1.1 目标与边界

GX 的目标是保留常用 Matplotlib 2D API、科研图表语义与 mplot3d 子集，同时把完整更新/完整重绘的路径迁到 Rust + GPU。当前已落地的是二维折线/路径描边与实验性透明合成的切片；轴刻度只有线性子集，文字、布局、Python 绑定与三维尚未闭环。README 的统一验收状态仍是 `REVIEW_REQUIRED`，图像阈值与性能预算未冻结。

设计不变量：

- CPU 持有 f64 权威数据、Revision、事件、刻度、布局与资源调度。
- GPU 持有驻留点与展开所需参数；数据 revision 不变时不做全点扫描、不重传点。
- 普通显示路径不读回像素；截图、PNG、图像对照按需显式读回。
- 不建设自动 CPU 几何 fallback；不支持的能力显式拒绝或整帧回退。
- 描边数学、颜色域、裁剪、顺序与资源生命周期分别有证据验收。

### 1.2 模块与数据流

```text
model::Line2D / Path2D（f64 权威，Revision）
        ↓
geometry::finite_runs（NaN/Inf 断段）
        ↓
LinePreparer / CurvePreparer（anchor/local f32，精度 guard，缓存）
        ↓
LineRenderer::prepare_frame（容量、驻留、FrameUploads、FramePlan）
        ↓
draw::order / draw::clip / draw::frame（画家顺序、slot、scissor）
        ↓
render::line / render::depth / render::composite
        ↓
Surface / Offscreen（同帧 encode，一次 submit，可选显式 wait）
```

职责边界：

| 模块 | 职责 | 关键事实 |
|---|---|---|
| `model` | 稳定 ID、Revision、数据/样式分离 | `LineId` 绑定 preparer 缓存；数据 revision 变化才重扫描 |
| `geometry` | finite-run 分段 | 非有限值断段，不跨断点连接 |
| `prepare` | f64 anchor + f32 local、重复点折叠、精度预算 | 单 anchor；0.01 px 预算；超限 typed error |
| `render/line` | 实线/曲线/Dash 资源、pipeline、draw range | 实线 12N 顶点、2 draw/run；Round 另加 fan |
| `render/depth` | 有序 MSAA 透明路线 | `z = 1-(rank+1)/65536`；Less；MSAA4 |
| `render/composite` | 旧透明路线：逐 Artist coverage + Source-over | 每层 coverage/resolve/composite；atlas 或逐层回退 |
| `render/upload` | 帧级 staging 事务 | 64 KiB 下限、8 MiB 单槽、16 MiB 池、4 B 对齐 |
| `render/buffer_arena` | 共享点/run/uniform 存储与租约 | 5000 Artist 时 6 buffer、3 bind group；独立资源为 15000/5000 |

### 1.3 帧生命周期

```text
begin frame
  → prepare（必要时 O(N) 扫描/编码/上传点）
  → plan（容量、descriptor、批次、clip、rank）
  → encode compute（曲线/Dash 展开）
  → encode render（深度或 composite 路线）
  → queue.submit
  → commit_submission（确认 compute/upload，通知 arena 回收）
  → （显示路径）present；不 wait、不读回
```

`FrameToken` 绑定 plan 的 generation；`begin/flush/commit/abort` 只作用于当前事务。旧 plan 的 `commit_compute` 不会误改当前帧的 arena 或 staging 槽。`commit_submission` 把 compute/upload 确认与 arena 完成通知合成一个边界。

## 2. 公式与算法

### 2.1 坐标、线宽与精度

```text
width_px   = width_points / 72 * dpi
half_width = width_px / 2
scale      = viewport / data_span
anchor     = first point of the first finite run
local_i    = f64(p_i - anchor)          // CPU
screen_i   = (f32(local_i) + f32(anchor - data_origin)) * f32(scale)
ndc_i      = (2*screen_i.x/viewport.x - 1,
              2*screen_i.y/viewport.y - 1, z, 1)
```

精度估计：

```text
local_span_px[a]     = |max_abs_local[a] * scale[a]|
anchor_offset_px[a]  = |(anchor - data_origin)[a] * scale[a]|
estimated_error_px   = (Σ local_span_px + Σ anchor_offset_px) * f32::EPSILON
```

`estimated_error_px <= 0.01` 才通过；每个点的 `f32` 编码误差也单独检查。单 anchor 对“大偏移、小跨度”与深度缩放有硬边界；没有分块 anchor、RTE 或 double-float。

### 2.2 实线展开（segment strip）

对节点 `p_i`，取相邻屏幕点：

```text
dir_in   = normalize(p_i - p_{i-1})
dir_out  = normalize(p_{i+1} - p_i)
n        = perp(dir) = (-dir.y, dir.x)
end_L    = p_i + n * half_width
end_R    = p_i - n * half_width
start_L  = p_i + n * half_width
start_R  = p_i - n * half_width
```

每个节点提交 6 个虚拟顶点：

```text
(end_L, end_R, end_R, start_L, start_L, start_R)
```

三角形带中只有跨节点四边形存活。每个 run 两条 strip：segment + join，合计 `12N` 顶点、`2 draw/run`。Square cap 复用同一 strip：末端截面沿前进方向外移 `half_width`，起始截面沿反方向外移 `half_width`，不增加顶点或 draw。

### 2.3 Join 与 Cap

```text
u = normalize(p - prev)
v = normalize(next - p)
turn = cross(u, v)
dotv = dot(u, v)
sign = turn > 0 ? +1 : -1
n_prev = normalize((u.y, -u.x) * sign)
n_next = normalize((v.y, -v.x) * sign)
a = p + n_prev * half_width
c = p + n_next * half_width
t = cross(c - a, v) / turn
m = a + t * u
miter_ratio = length(m - p) / half_width
```

- Miter：`join_mode=0`、`dotv > -0.999999`、`miter_ratio <= miter_limit`；两个三角形 `(a,p,m)`、`(p,c,m)`。
- Bevel：三角形 `(a,p,c)`。
- Round：`sweep = atan2(turn, dotv)`，起始角 `atan2(n_prev.y, n_prev.x)`；外侧扇区 `ceil(arc_segments/2)` 个；内侧三角形 `(p, p-n_prev*h, p-n_next*h)`。精确反向时 `sweep = π`。
- 端帽 Round：完整圆盘 `arc_segments` 个扇区；Square 见 2.2；Butt 无额外几何。

Round 扇区数：

```text
sagitta(N) = h * (1 - cos(pi/N)) <= 0.2 px
N = clamp(ceil(pi / acos(1 - 0.2/h)), 8, 32)
```

因此 Round/Round 每个 run 最多 4 个 draw（segment、join、cap×2），密集折线的顶点数远高于 `12N`。

### 2.4 曲线展开（Agg `curve4_div` 判据）

`Path2D` 支持 `MoveTo/LineTo/QuadTo/CubicTo/ClosePath`；Quad 在 CPU 转 Cubic。GPU 做 `count → exclusive scan → emit → args`，所有叶节点按命令顺序写入常驻点/run buffer。

对三次段 `(p0,p1,p2,p3)`，屏幕空间：

```text
a = screen(p0), b = screen(p1), c = screen(p2), d = screen(p3)
dx = d.x - a.x, dy = d.y - a.y
chord2 = dx*dx + dy*dy
d2 = |(b - d) × (a - d)|
d3 = |(c - d) × (a - d)|
tol2 = tolerance_px^2
```

接受条件：

```text
if d2 > 1e-30 && d3 > 1e-30:
    accept B(0.5) if (d2 + d3)^2 <= tol2 * chord2
elif d2 > 1e-30:
    accept B(0.5) if d2^2 <= tol2 * chord2
elif d3 > 1e-30:
    accept B(0.5) if d3^2 <= tol2 * chord2
else:
    // 共线/退化：把控制点投影到弦
    // 两个投影参数都在 (0,1) 内：当前弦即精确
    // 否则比较 e2/e3 平方距离，tol2 内接受 P1 或 P2
```

与 Agg 的差异：接受时发射 `B(0.5)`，Agg 发射中间控制点中点 `x23`；重复叶节点被丢弃。默认容差 0.25 px，`agg_parity()` 为 0.5 px。上限：命令 65535、生成点 1,048,576、单命令叶 4096、深度 16（硬上限 20）。任一状态位置位时四条 indirect draw 记录全部清零，失败闭合。

闭合子路径在生成点层面重复首尾，接缝按普通内部 join 处理，`RUN_CLOSED` 位抑制端帽。

### 2.5 Dash

CPU 把 pattern 转成像素并按 run 校验；GPU：

```text
period = Σ pattern[i]
cumdist[i] = (Σ_{k<i} |screen(p_k) - screen(p_{k-1})|) mod period
effective  = (cumdist[i] + offset_phase) mod period
interval_at(effective) = first i with effective < prefix[i+1]
is_on = interval_at(...) % 2 == 0
```

逐段按 interval 边界切成 on/off 段；on 段发射四边形，边界按 cap 模式发射 Butt/Square/Round；节点两侧 on/off 状态决定 join 或 cap。`eps = min(1e-4, max(period*0.25, 1e-7))` 处理节点相位。全局原子计数器分配顶点，`vertex_capacity` 截断；`MAX_TESS_LOOP = 2,000,000`。

Dash 与曲线组合明确拒绝；Dash 进入深度路线时整帧拒绝。Dash 目前是独立 compute + 独立 pipeline + 每 Artist draw。

### 2.6 顺序、深度与透明

旧 composite 路线：

```text
coverage: 每个 Artist 一个 R8Unorm MSAA target
          几何片元返回 1.0，Blend=REPLACE
          → 同 Artist 的所有 primitive 取并集
resolve:  coverage 平均为 c ∈ [0,1]
composite:
          alpha = a_src * c
          C_out = C_src * alpha + C_dst * (1 - alpha)
          A_out = alpha + A_dst * (1 - alpha)
```

颜色目标存 sRGB 编码的预乘字节，混合在编码域做。每个 Artist 的 alpha 只乘一次，避免 body/join/cap 重叠把 alpha 累加。

新 depth 路线：

```text
z(rank) = 1 - (rank + 1) / 65536
clear depth = 1
compare = Less, depth write = true
```

同一 Artist 的所有 primitive 共享一个 rank；同 sample 的重复覆盖被 Less 拒绝，得到该 Artist 的覆盖并集；后层 rank 更大、z 更小，继续逐 sample Source-over。逐 Artist 路径用 viewport depth range `[z,z]`；instanced 路径用 `[0,1]` viewport，顶点输出：

```text
z_clip = 1 - 2*(rank + 1)/65536
```

两者等价，因为 `z_ndc` 经 viewport 映射为 `(z_clip + 1)/2`。

语义差：旧路线先 resolve coverage 再混合；新路线逐 sample 混合后统一 resolve。两个 Artist、alpha=0.5、覆盖率各 0.5、红/蓝叠白底的手算结果分别为：

```text
逐 sample:          (0.75, 0.50, 0.75)
resolve-before-blend: (0.75, 0.5625, 0.8125)
```

差异约 16/255，集中在多 Artist 重叠的 AA 边缘；C 的探针显示单 Artist ≤1/255，2 Artist 13/255，8 Artist 58/255。

### 2.7 资源与上传

| 资源 | 布局 |
|---|---|
| solid point | 8 B (`vec2<f32>`) |
| run id | 4 B |
| solid uniform | 80 B（64 B 字段 + `point_base` + padding） |
| arena uniform slot | 256 B（80 B 有效 + 176 B 空洞） |
| instance descriptor | 64 B |
| composite uniform | 48 B |
| curve params | 48 B |

上传事务：

```text
COPY_ALIGN = 4 B
MIN_SLOT_BYTES = 64 KiB
MAX_SLOT_BYTES = 8 MiB
MAX_TOTAL_BYTES = 16 MiB
MAX_SLOTS = 8
MAX_FILL_GAP = 16 B
```

一帧一个 mapped staging slot，按 span 编码 `copy_buffer_to_buffer`；超预算或 map 失败回退 `Queue::write_buffer`。合并时按目标 buffer 排序、重叠写按 last-writer-wins 折叠、超过 16 B 的空洞不合并。5000 dense update 的 U2 结果：15001 → 5003 条 copy；staged 840000 B；extra 0 B；其中 5000 条是 80 B uniform，每条带 176 B 空洞。

### 2.8 短线 instancing

支持谓词（实验切片）：

```text
point_count == 2
runs == [(0,2)]
both finite
p0 != p1
cap == Butt
dash == none
alpha in [0,1]
width_px > 0
```

descriptor ABI：

```text
offset 0   anchor_offset: vec2<f32>   // 数据单位
offset 8   scale: vec2<f32>
offset 16  viewport: vec2<f32>
offset 24  half_width: f32
offset 28  point_base: u32
offset 32  color: vec4<f32>
offset 48  painter_rank: u32
offset 52/56/60 padding
```

批次规则：沿最终画家顺序，只合并连续且 scissor 相同的 instanced slot；遇到 legacy slot 先 flush 当前 batch，在原位置编码 legacy，再继续。rank 跨批不重置。每个 batch 一次 instanced draw，每 instance 12 顶点。5000 条两点短线从 10000 draw 降到 1 draw；混合场景 9 Artist 为 4 batch + 3 legacy = 7 draw。

## 3. 实测瓶颈

### 3.1 瓶颈总表

| 优先级 | 瓶颈 | 关键证据 | 机制 | 影响 | 未知 |
|---|---|---|---|---|---|
| P0 | 逐 Artist draw / 命令编码 | 5000 短线 opaque static：c0 18.53 ms、10000 draw；e1 5.78 ms、5000 draw；e2 1.55 ms、1 draw。submit 8.88→0.15 ms | 每个 Artist 2 draw/run；每 draw 独立 uniform/bind/状态 | 非 instanced 几何的整帧下限由 draw 数决定 | 产品修复后未重跑；c0→e1 含 join 省略与数据组织变化，不能把差值全归因于 draw |
| P0 | update 帧上传/CPU pack | 产品 5000 update 110.36 ms（batching On）/125.45 ms（Off）；U0 15001 copy → U2 5003，staged 840 KB；静态帧仍每帧 9 次分配 1.2 MB；update 帧 +5000 次分配 | 80 B uniform 写入 256 B 槽；每 Artist 小上传；pack 容器每帧重建；`prepare_frame_experimental` 每帧重跑 | 产品 update 比实验 e2 慢一个数量级；copy 数下降未带来成比例时间收益 | 110 ms 的 encode/submit/wait 分解尚未运行；空洞所有权未证明 |
| P1 | 旧透明合成逐层 pass | N=50/500/2000：15.57/114.13/2066.24 ms；`scene_passes=N+1`、`coverage_passes=N`；N=5000 被 4096 上限拒绝 | 每 Artist 全幅 coverage clear + resolve + composite；每层约 3.99 MB 流量 | 透明路径在旧 composite 下不可扩展；atlas 被 480N > 16384 限制 | 深度路线已绕开大部分场景，但仅支持恒定颜色/alpha + 二值 MSAA 覆盖 |
| P1 | 深度路线仍有 10000 draw | 产品 5000 透明短线 19.02 ms（arena）；实验 e2 4.14 ms | 深度路线复用逐 Artist encode；instancing 尚未进产品 | 产品透明路线的主要剩余成本在 draw/encode，而非合成 pass | 产品接入后的 A/B 未跑 |
| P1 | instancing 支持面窄 | mixed-barrier 9 Artist：4 batch + 3 legacy = 7 draw；dash 整帧拒绝；多点/曲线/Round/Square 全部 legacy | 首切片只覆盖 2 点 Butt 实线 | 真实图表的折线、曲线、Dash 多数回到旧路径 | 统一 shader / indirect 批次尚未设计 |
| P2 | GPU 光栅/带宽/overdraw | 5000 透明 static e2 wait 2.62 ms；5000 短线 4.14 ms；长线产品 47.01 ms（修复前）；C04 5 层 GPU coverage 0.43–0.52 ms、composite 0.13–0.16 ms | 屏幕覆盖、MSAA4 resolve、全幅颜色读写；长线 AABB 接近全屏 | instancing 之后 wait 成为主项；长线仍由几何/覆盖主导 | 无 GPU timestamp 分段；30–40% 跨会话漂移 |
| P2 | 曲线/Dash 的 compute 结构 | 曲线 count 与 emit 各跑一遍完整递归；scan 单 workgroup；Dash 全局原子计数 + 独立 draw | 双倍 flatten、串行 scan、原子竞争、容量截断 | 多命令路径/多 Dash Artist 的扩展性未测 | 需要专门 profile；当前报告没有曲线规模表 |
| P3 | 精度与容量边界 | 单 anchor + f32 local，0.01 px 预算；rank 上限 65536；旧 composite 上限 4096；>5000 未测 | 大偏移小跨度/深度缩放会拒绝；Artist 上限触发整帧拒绝 | 科学数据范围与超大图表有硬边界 | 分块 anchor/RTE 的成本未评估 |
| P3 | 证据与归因 | 主矩阵无 GPU timestamp；`wait` 含驱动/调度；图像/性能阈值未冻结；产品修复后未重跑 | 计时口径不统一；跨会话漂移 | 无法把 wait 直接当 GPU 时间；不能宣称产品 PASS | 需要 timestamp + 固定源码/二进制身份 |

### 3.2 关键拆解

**为什么 10000 draw 这么贵。** 5000 条两点线，每条 run 两条 strip：segment + join。每 Artist 独立 uniform、run id、点范围、pipeline 状态；`submit` 阶段记录的是 `Queue::submit` 调用，真正的 draw 编码在 `encode` 里。c0 的 `submit` 8.88 ms 与 e2 的 0.15 ms 的差，主要来自 10000 次命令编码与状态设置，GPU 执行只占其中一部分。e1 省掉退化 join 后降到 5000 draw，整帧 5.78 ms，说明“每 draw 固定成本”是主项。

**为什么 update 帧更贵。** 产品 update 每帧重跑 `prepare_frame_experimental`，每 Artist 写 80 B uniform；arena 槽 256 B，176 B 空洞导致 5000 条 copy 不能合并。U2 把 points/run_ids/descriptors 合并成 3 条，uniform 仍剩 5000 条。整帧 110 ms 中哪一段占主导，现有证据不足以回答；需要 `--device-check` 的 encode/submit/wait 分段。另有一个已记录的失败尝试：instanced 线跳过 80 B uniform 导致图像不一致，因为该 slot 仍可能被 legacy 路径重编码；空洞覆盖的所有权必须先证明。

**为什么旧透明路线不可扩展。** 每个 Artist 一个全幅 coverage target（640×480 MSAA4 R8 = 1,228,800 B），clear + resolve + composite 读写；N=2000 时约 7.99 GB 估算流量，2001 个 pass。atlas 试图把所有 tile 放进一张纹理，但 `480N <= 16384`，N=34 就到顶；全高 tile 对短线也浪费。深度路线把“每 Artist 一个 pass”改成“一帧一个 pass + 一次 resolve”，用 depth 去重同 Artist 覆盖，因此 5000 透明短线从不可渲染变成 19 ms 量级。

**为什么 instancing 不能直接推广到所有线。** 当前 descriptor 只描述一个 2 点线段；多点折线需要每段/每节点几何、join/cap、run 边界；曲线需要展开后的点；Dash 需要相位扫描与独立顶点生成；Round 需要 fan。统一到一个 instanced shader 需要“primitive kind + 参数 + 数据范围”的间接描述，或者先 compute 生成统一顶点/索引，再走一个 draw。后者接近 GPU-driven rendering / work graphs 的思路。

**小场景反转。** e2 在 N≤32 时比 c0 慢（比值 1.0–1.7），约 100 Artist 附近 crossover（pan-scale 128 Artist，比值 0.596）。固定开销（descriptor 上传、batch 规划、pipeline 状态）在小场景压过收益。典型 Matplotlib 图表常见 10–100 个 Artist；把 5000 短线成绩当成通用加速会误判。

## 4. 论文检索地图

### 4.1 先排除已经评估过的方向

- **Vello compute 作为整体后端**：已有报告结论为不适合主路径。原因：`Scene` 每次 render 重新 resolve/pack/upload；公开 API 没有 transform-only；坐标/线宽在 path 空间展开并随缩放变化；f32 精度；输出需要中间纹理 + blit。适合作为静态导出/复杂矢量图形的后期实验后端，不适合替换当前驻留折线管线。
- **pygfx**：已经作为 segment/join 展开与屏幕空间方向的算法参考；不引入 Python 运行时依赖。
- **CPU lyon / mesh 管线**：已删除；不要回头搜“CPU 三角化加速”。
- **已有架构文献**：Reactive Vega、Weld、Piko、Datoviz、Attribute Grammars、Loop–Blinn、GPU-friendly Stroke Expansion 已在 `reports/2026-11-10-architecture-literature-directions.md` 覆盖。除非要深入某篇的具体算法，否则不必重复检索。

### 4.2 按瓶颈映射

| 瓶颈 | 检索方向 | 代表论文/资料 | 可提取机制 | 适配风险 |
|---|---|---|---|---|
| draw/提交 | GPU-driven rendering、multi-draw indirect、work graphs、bindless/descriptor indexing | Harada, *GPU-Driven Rendering Pipelines*, SIGGRAPH 2015 course；Microsoft, *GPU Work Graphs* (2024)；NVIDIA, *Batch, Batch, Batch* (2003)；WebGPU/wgpu 的 indirect/MDI 能力说明 | 由 GPU 生成/压缩 draw 参数；一次提交覆盖多个批次；descriptor 数组按 primitive 索引 | WebGPU 对 MDI/work graphs/bindless 的支持因后端而异；需要先核对 wgpu 30 的 feature 与 D3D12 实际能力 |
| draw/提交 | 统一 primitive shader / indirect batch | “uber shader”、material ID、indirect draw compaction；工业界 render graph 资料 | 同一 pipeline 解码 segment/join/curve/dash 描述；减少 pipeline/状态切换 | shader 分支与寄存器压力；不同几何的顶点数差异大；图像契约需逐类验证 |
| 上传/pack | 持久映射 staging、bindless descriptor、GPU 常驻参数 | OpenGL `ARB_buffer_storage` / Vulkan persistent mapping 规范；wgpu staging belt 文档；已有 `FrameUploads` | 一帧一次 map、一次 copy；descriptor 表替代逐 Artist uniform | 产品已有事务/租约协议，改造要保留 token/失败恢复；WebGPU 的 map 语义与原生不同 |
| 上传/pack | 增量 plan、脏区间、容器复用 | Attribute Grammars for Incremental Scene Graph Rendering (GRAPP 2019)；Reactive Vega (TVCG 2016)；Weld (CIDR 2017)；Piko (TOG 2015) | 依赖图/脏标记；只重算受影响 plan；复用容器与命令 | Matplotlib 任意 Python 扩展使依赖追踪不完整；需要显式边界与全量对照 |
| 透明 | 精确 OIT：A-buffer、per-pixel linked lists、depth peeling | Carpenter, *The A-buffer* (SIGGRAPH 1984)；Everitt, *Interactive Order-Independent Transparency* (2001)；Bavoil & Myers, *Dual Depth Peeling* (2008)；Yang et al., *Real-Time Concurrent Linked List Construction on the GPU* (EGSR 2010) | 逐像素/逐 sample 保存多层颜色与深度，最后按画家顺序合成 | 显存与带宽高；linked-list 需要原子/头指针；与 MSAA4 结合复杂；WebGPU 对原子/存储限制需核对 |
| 透明 | 近似 OIT：multi-layer alpha、weighted blended、stochastic | Salvi & Vaidyanathan, *Multi-Layer Alpha Blending* (I3D 2010)；McGuire & Bavoil, *Weighted Blended OIT* (JCGT 2013)；Enderton et al., *Stochastic Transparency* (I3D 2010) | 固定层数/权重/随机采样，控制内存与带宽 | 多数方法不保证精确画家顺序；与 Matplotlib/Agg 的像素契约冲突；只能作为受限透明模式 |
| 透明/覆盖 | tile-based / sparse coverage | Akenine-Möller & Ström, *Graphics for the Masses* (SIGGRAPH 2003)；Vello sparse strips（工程资料）；virtual texturing / sparse texture 资料 | 按 tile 分配 coverage，只处理实际覆盖区域；减少全幅读写 | tile binning、跨 tile 顺序、边缘接缝、atlas 分页；与现有 clip/scissor 语义要对齐 |
| AA/覆盖 | 解析/预过滤线 AA | McNamara, McCormack & Jouppi, *Prefiltered Antialiased Lines Using Half-Plane Distance Functions* (HWWS 2000)；Chan, *Fast Prefiltered Lines* (GPU Gems 3)；Wu, *An Efficient Antialiasing Technique* (SIGGRAPH 1991)；Gupta & Sproull, *Filtering Edges for Gray-Scale Displays* (SIGGRAPH 1981) | 用距离函数/预过滤核直接算覆盖率，减少 MSAA4 的内存与 resolve | 与 Agg 的覆盖率/颜色域差异；cap/join/dash 需要各自的距离函数；阈值需重定 |
| AA/覆盖 | 解析曲线/路径 | Loop & Blinn, *Resolution Independent Curve Rendering* (SIGGRAPH 2005)；Kilgard & Bolz, *GPU-Accelerated Path Rendering* (SIGGRAPH Asia 2012)；Green, *Improved Alpha-Tested Magnification for Vector Textures* (SIGGRAPH 2007 course) | 隐式曲线内外测试；stencil-then-cover；SDF 放大 | 曲线/描边语义与 Agg 的差异；填充与描边是两套问题；需要处理 join/cap |
| 曲线/描边展开 | GPU stroke expansion | Levien, *GPU-friendly Stroke Expansion* (arXiv:2405.00127, 2024)；Levien, *Polar Stroking* (2023)；Loop & Blinn (2005) | 并行展开描边轮廓、弧长/极坐标参数化、误差控制 | 论文的长 dash 仍可能走 CPU 分段；与现有 Agg 容差/闭合/接缝语义对齐成本高 |
| Dash | 并行前缀和、屏幕空间图案 | Harris, Sengupta & Owens, *Parallel Prefix Sum (Scan) with CUDA* (GPU Gems 3)；Blelloch, *Prefix Sums and Their Applications* (1990)；vector texture / procedural pattern 资料 | workgroup scan 替代单线程 chunk；用弧长参数化在 fragment/vertex 中查 pattern | 现有 dash 语义（cap/join、offset、period）必须保持；浮点相位误差与长路径 |
| 精度 | double-float / 鲁棒谓词 / RTE | Dekker, *A Floating-Point Technique for Extending the Available Precision* (1971)；Shewchuk, *Adaptive Precision Floating-Point Arithmetic and Fast Robust Geometric Predicates* (1997)；camera-relative / large-world rendering 工程资料 | 双 f32 表示高精度局部坐标；分块 anchor；相对视点坐标 | 性能与寄存器成本；WGSL 对 double-float 的实现复杂度；需要新的误差预算 |
| 性能归因 | Roofline、GPU timestamp | Williams, Waterman & Patterson, *Roofline* (CACM 2009)；GPU vendor profiler 文档（PIX/RGP/CUPTI） | 判断带宽/计算/提交哪一侧是上限；用 timestamp 替代 wait 推断 | 时间戳插桩会扰动；跨会话漂移；需要固定源码/二进制身份 |

### 4.3 最值得先读的五篇（按当前瓶颈）

1. **Harada, GPU-Driven Rendering Pipelines (2015)**：把 draw 参数生成、culling、indirect 批次放到 GPU；对应“10000 draw → 少量 indirect”的下一阶段。读的时候重点看 command buffer 生成、descriptor 索引、批次合并的边界条件。
2. **Yang et al., Real-Time Concurrent Linked List Construction on the GPU (2010)** + **Salvi & Vaidyanathan, Multi-Layer Alpha Blending (2010)**：透明路线的两种极端。前者精确但重，后者固定层数。用来判断“depth 路线之外，是否值得为非常数颜色/非二值覆盖做逐 sample OIT”。
3. **McNamara et al., Prefiltered Antialiased Lines (2000)** 与 **Chan, Fast Prefiltered Lines (GPU Gems 3)**：如果要把 MSAA4 换成解析 AA，这是最直接的线覆盖公式来源。它能同时降低显存/带宽与 resolve 成本，风险是 Agg 像素契约。
4. **Levien, GPU-friendly Stroke Expansion (2024)** 与 **Polar Stroking (2023)**：曲线/描边展开的现代 GPU 方法。对应曲线 count/emit 双遍历、Dash 与 join/cap 的统一展开。
5. **Williams et al., Roofline (2009)**：在引入更复杂算法前，先判断当前 5000 短线 e2 的 2.62 ms wait 是带宽、光栅还是固定提交成本。没有这个判断，容易把“draw 少了”误当成“GPU 工作量少了”。

### 4.4 检索关键词

英文：

```text
GPU-driven rendering, multi-draw indirect, GPU work graphs,
bindless graphics, descriptor indexing, persistent mapped buffer,
order-independent transparency, per-pixel linked list, A-buffer,
multi-layer alpha blending, weighted blended OIT, stochastic transparency,
prefiltered antialiased lines, analytic line coverage, signed distance field,
sparse strips, tile-based vector rendering, virtual texture atlas,
GPU stroke expansion, polar stroking, curve flattening GPU,
parallel prefix sum, screen-space dashing, arc-length parameterization,
double-float arithmetic, robust geometric predicates, camera-relative rendering,
roofline model, GPU timestamp query.
```

中文：

```text
GPU 驱动渲染、间接绘制、工作图、无绑定描述符、持久映射上传、
顺序无关透明、逐像素链表、A-buffer、多层透明、
预过滤抗锯齿线、解析覆盖率、稀疏条带、分块矢量渲染、
GPU 描边展开、极坐标描边、曲线细分、并行前缀和、屏幕空间虚线、
双浮点精度、鲁棒几何谓词、相对视点坐标、Roofline。
```

## 5. 建议的验证顺序

论文引入前，先把“产品侧缺口”与“算法侧缺口”分开。当前最确定的结论是：instancing 算法已经在隔离实验中成立，产品接入尚未完成。此时直接换新算法，会把集成成本与算法收益混在一起。

推荐顺序：

1. **产品 instancing 接入的定向验证**（已有设计，不需要新论文）：产品自身开关 A/B，500/2000/5000，static/update，opaque/transparent，混合 barrier，真实 Surface。先确认 19 ms 能降到什么水平，再讨论下一层。
2. **设备分段计时**：`--device-check` 拿 encode/submit/wait；GPU timestamp 拿 color pass/resolve/coverage/composite。目标是回答“update 110 ms 里 encode、submit、wait、pack 各占多少”。没有这个，upload/descriptor 论文无法选型。
3. **upload/descriptor 布局实验**：80 B uniform × 256 B 槽 → 紧凑 storage/descriptor；证明空洞所有权；比较 `FrameUploads` 批量 copy 与持久映射。目标是 update 帧，不是静态帧。
4. **统一批次/indirect 实验**：多点实线、Round/Square、曲线展开后点、Dash 生成顶点，是否能用同一 pipeline + indirect batch 覆盖；如果只能覆盖实线，就明确保留 legacy 边界，不强行统一。
5. **透明/覆盖策略实验**：对 >5000 Artist、长线、非常数颜色/alpha、非二值覆盖，比较 depth 路线、tile/sparse coverage、OIT。先做语义 oracle，再谈性能。
6. **解析 AA 实验**：MSAA4 vs 1x + 解析覆盖率，先在单 Artist/2 Artist/8 Artist 探针上量化边缘差与性能；图像阈值未冻结前不推广。
7. **曲线/Dash 展开实验**：先 profile 现有 count/scan/emit 与 Dash 原子计数，再决定是否引入 Levien 的 stroke expansion 或并行 scan 改造。

## 6. 证据索引

设计：

- `docx/02-architecture-and-modules.md`
- `docx/12-gpu-line-primary-route.md`
- `docx/14-render-scheduling-experiment-plan.md`
- `docx/15-short-line-instancing-experiment.md`
- `README.md`（当前状态、REVIEW_REQUIRED、C09 计划）

代码：

- `src-core/gx-engine/src/render/line/prepare.rs`
- `src-core/gx-engine/src/render/line/line.wgsl`
- `src-core/gx-engine/src/render/line/round_geometry.rs`
- `src-core/gx-engine/src/render/line/curve/flatten.wgsl`
- `src-core/gx-engine/src/render/line/dash/dash.wgsl`
- `src-core/gx-engine/src/render/line/depth_fs.wgsl`
- `src-core/gx-engine/src/render/depth/route.rs`
- `src-core/gx-engine/src/render/composite/frame/encode.rs`
- `src-core/gx-engine/src/render/composite/composite.wgsl`
- `src-core/gx-engine/src/render/coverage/coverage.wgsl`
- `src-core/gx-engine/src/render/upload/mod.rs`
- `src-core/gx-engine/src/render/line/instanced/descriptor.rs`
- `src-core/gx-engine/src/render/line/instanced/classify.rs`
- `src-core/gx-engine/src/render/buffer_arena/mod.rs`
- `src-core/gx-engine/src/render/line/resources/mod.rs`

报告：

- `reports/2026-11-13-artist-scaling-a.md`：透明 sequential fallback、N=2000 2066 ms、pass/字节归因。
- `reports/2026-11-13-scheduling-product-c.md`：深度路线 19.02/47.01 ms、图像差、arena 资源。
- `reports/2026-11-13-c04-performance-diagnosis.md`：5/25 次小上传、batch spike、层数/MSAA 对照。
- `reports/2026-11-14-c04-upload-batching.md`：15001→5003 copy、uniform 空洞、产品 A/B。
- `reports/2026-11-13-short-line-instancing.md`：5000 矩阵、10000→1 draw、0.217、CPU 分配。
- `reports/2026-11-14-short-line-instancing-root-review.md`：实验边界与不能外推的部分。
- `reports/2026-11-14-short-line-instancing-followup-review.md`：ABI/深度公式/legacy 校正。
- `reports/2026-11-14-short-line-instancing-integration-design.md`：产品接入边界、PackScratch、FrameUploads。
- `reports/2026-11-13-scheduling-product-closure.md`：产品收尾、10000 draw 仍存、4–8 ms 目标。
- `reports/2026-11-11-gpu-line-research.md`：pygfx/webgpu-instanced-lines 源码依据。
- `reports/2026-11-11-vello-backend-research.md`：Vello 排除理由。
- `reports/2026-11-10-architecture-literature-directions.md`：已有架构文献。

## 7. 需要博士确认的问题

1. **目标负载**：下一阶段以 5000 条两点短线为北极星，还是以真实 Matplotlib 图表（少量 Artist、长折线、轴/文字、Dash）为主？两者的最优论文方向不同。
2. **图像契约**：深度路线的逐 sample 语义差是否接受为正式语义？如果必须与 Agg 的 resolve-before-blend 对齐，OIT/analytic coverage 的选型会变窄。
3. **产品边界**：instancing 产品接入是否先只覆盖 depth 路线与 2 点 Butt 实线，把 legacy 保留为长期路径？还是首轮就追求多点/曲线/Dash 的统一批次？
4. **测量授权**：是否允许下一轮运行产品 A/B、GPU timestamp、D3D12 validation layer 与真实 Surface？没有这些，论文选型只能停留在机制层。
5. **精度目标**：是否需要支持大偏移小跨度（如 `1e12 + 1e-3`）与深度缩放？如果需要，单 anchor 方案要升级为分块 anchor/RTE，这会改变准备与上传协议。
