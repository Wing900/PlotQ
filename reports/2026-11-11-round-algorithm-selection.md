# GPU Round cap / Round join 算法选型

日期：2026-11-11
范围：只读源码、论文/作者文章、公开仓库与 GX 当前工作树；未修改产品代码、标准或依赖；未运行 GX 测试、GPU 渲染、图像对照或测速；未创建 worktree；未 commit/push；未启动其他助手。

证据标签：

- `[F]` 源码或官方文档可直接确认。
- `[A]` 作者/项目宣称，未独立验证。
- `[I]` 本报告推断，必须用实际渲染或对照验证。
- `[U]` 当前证据不足，必须实测才能确定。

当前 `matplotlib-GX` 工作树含其他助手的未提交改动（含 Round v2 fixture 与验证草稿）。本报告读取当前源码，但不把未提交测试/验证结果当作证据。`matplotlib-GX-round/` 旧 worktree 未用于开发、修改或删除。

---

## 0. 结论摘要

**本轮没有找到同时满足 GX 全部硬条件、且具备生产使用或独立语义对照证据的成熟 Round cap/join 实现。**

最近的可移植候选是 `webgpu-instanced-lines`，其算法直接来自 `regl-gpu-lines`：

- 真正支持独立 Round cap 与 Round join；
- 每个 segment 一个实例，GPU 顶点着色器生成 cap/join 几何；
- 默认 38 顶点/segment，不生成每节点完整圆盘；
- 输出 opaque 几何，可用 MSAA4，不依赖 fragment alpha/discard；
- 有 44 个图像回归 fixture，其中 18 个 Round；MIT 许可。

但它不能直接宣称满足 GX：

- 项目 2026-01 才发布 v1.0，npm 月下载 77，当前 v1.1.0；没有生产使用证据；`[F]`/`[A]`
- 测试期望图由实现自身生成，没有 Matplotlib/Agg 对照；`[F]`
- 没有 `Butt cap + Round join + 短端段` 的 fixture；没有 MSAA4 图像测试；没有性能数据；`[F]`
- 每 segment 的 cap/join 几何没有按 run 端面裁剪；短端段遇到大于 90° 的尖角时，外弧仍可能越出 Butt 端面，`[I]`/`[U]`
- 4 顶点/segment 的 point fetch 在 16K 点规模下的带宽成本未知。`[U]`

`pygfx` 不提供 Round join。`LineMaterial` 没有 cap/join 参数；shader 的 join 分支只有 miter 与 broken join；Round cap 依赖 fragment 距离、alpha AA/discard。`[F]` 不能作为 Round join 的来源。

`regl-line2d`（Plotly.js 生产使用）有 GPU join 与 Round join，但 Round 形状在 fragment 用 SDF + alpha blending + discard 实现，cap 与 join 共用同一 `join` 模式，不能表达 Butt cap + Round join。`[F]` 其成熟度最高，契约匹配最差。

`Vello` 的 GPU compute stroke expansion 是更完整的“描边轮廓”路线，支持 caps/joins，但属于 `research/` 实验 compute renderer；生产 `vello_gpu` 仍在 CPU 做 stroke 展开。`[F]` 移植需要更换覆盖率光栅架构，工程量远超 line shader。

**建议：不立即替换当前 fan。先把候选 B 做成验证 spike；只有通过短端段、MSAA4、Agg 对照与同条件 A/B 后才进入产品。若本轮必须“零新增算法且立即采用成熟实现”，结论是“尚无满足条件的实现”：Round 保持 experimental，并对 `Butt + Round` 短端段加 typed rejection，直到有验证。**

---

## 1. 现状核对

### 1.1 当前 GX Round 管线

文件：

- `src-core/gx-engine/src/render/line/line.wgsl`
- `src-core/gx-engine/src/render/line/resources.rs`
- `src-core/gx-engine/src/render/line/mod.rs`
- `src-core/gx-engine/src/render/line/prepare.rs`
- `src-core/gx-engine/src/render/line/pipeline.rs`
- `reports/2026-11-11-round-integration.md`
- `reports/2026-11-11-round-audit-ds1017.md`

当前实现 `[F]`：

- 基础线：每个 finite run 两条非索引 triangle strip，segment 与 join 各 6 顶点/node。
- Round cap：端点完整圆盘，triangle-list fan，`3*N` 顶点/圆盘。
- Round join：当前树改为“外侧圆弧扇区 + 内侧三角形”，`join_arc_segments = ceil(N/2)`；每个内部 node 的 `join` 顶点数为 `3*ceil(N/2)+3`。
- `N = clamp(ceil(pi / acos(1 - 0.2 / half_width_px)), 8, 32)`；完整圆盘弦高 `h*(1-cos(pi/N))`。
- Round/Round 跳过 join strip；Round join 只画内部 node；Round cap 只画 run 两端。
- 静态 WGSL、64 B uniform、points/run-id 常驻；view/style/target 变化只写 uniform。
- fragment 只返回 opaque 颜色；MSAA4 由外层 target 提供。

当前树源码推导的 Round/Round 单 run 顶点数：

```text
V_current = 6P + 6N + (P - 2) * (3*ceil(N/2) + 3)
```

大 P 时每点约：

| 线宽 @100 DPI | 半宽 h (px) | N | 当前 Round/Round 顶点/点 | 备注 |
|---:|---:|---:|---:|---|
| 2 pt | 1.389 | 8 | 21 | 外弧修正后；旧完整圆盘为 30 |
| 6 pt | 4.167 | 11 | 27 | |
| 10 pt | 6.944 | 14 | 30 | |
| 24 pt | 16.667 | 21 | 42 | |
| h=41.5 px | 41.5 | 32 | 57 | 0.2 px 目标边界 |

这些是 `[F]` 源码公式，并非实测。旧审查 `2026-11-11-round-audit-ds1017.md` 的 491,520 / 1,130,496 / 1,671,168 顶点是修正前完整圆盘提交的实测统计，不能当作当前树结论。`[F]`

注：`src-core/gx-engine/src/render/line/README.md` 与整合交接仍写“顶点容量按完整 fan 预算”；上表只按 `LineResourcePlan` 的提交顶点公式计算。容量/限制与提交计数需在实现前核对，不能用表中数字证明容量已降低。`[F]`/`[U]`

### 1.2 当前方案的已知问题

审查报告 `2026-11-11-round-audit-ds1017.md` 已给出：

1. **P0**：`cap=Butt, join=Round` 时完整圆盘在内部 node 越过短首/末段的 Butt 端面；3 点共线例子 bbox 差约 10 px。当前树改成外弧后，共线弧角为 0，理论上不产生可见覆盖；实际光栅未运行。`[F]`/`[U]`
2. **P1**：N=32 的 0.2 px 弦高上限是半宽约 41.53 px（全宽约 83.07 px），旧文档的 51.8/103.6 有误；测试没有断言 sagitta。`[F]`
3. **P2**：fan 最后一个扇区的 `2*pi` 点与 `arc_0` 在 f32 下不严格同点；“watertight”应写“近似 watertight”。`[F]`
4. **成本**：Round 仍按 node 画弧/圆盘，顶点随 `N` 增长；Round cap 每 run 两个完整圆盘；短 run 多时 cap 成本占比高。`[F]`

### 1.3 不能把旧分支数字当当前结论

- 旧 worktree `matplotlib-GX-round/`、提交 `ca7eb8b` 的测试、图像、性能数字只支持其生产提交。`[F]`
- 当前整合树改动后未运行 Round 图像/测速；`gpu-line-round-v2` 的阈值与 Baseline 仍未冻结。`[F]`
- 当前工作树存在未提交的 v2 短 Butt fixture；本报告未执行，也不把其存在当作通过证据。`[F]`/`[U]`

### 1.4 当前 fan 的结构性局限

- 每个 node 的 Round join 需要独立弧扇区；每段/每 node 的顶点预算与 `N` 绑定。
- Round cap 用完整圆盘，虽然只有 run 两端，但短 run/多 run 时成本明显。
- 圆盘/外弧与段矩形的关系依赖 opaque 并集；端点裁剪没有作为一等公民。
- 扩展当前 fan 修复短端段，需要额外的 run 端点信息与裁剪逻辑；这属于新增算法工作，不能称为“继续调 fan”。`[I]`

---

## 2. 候选总表

| 候选 | 真实 Round cap | 真实 Round join | CPU/GPU 分工 | 几何增长 | AA 机制 | cap/join 独立 | 验证/成熟度 | GX 契约匹配 |
|---|---|---|---|---|---|---|---|---|
| pygfx `line.wgsl` | 是，fragment 距离/双 cap | **否**；join 仅 miter/broken | GPU 几何；CPU 仅 dash cumdist | 6 顶点/node；无完整圆盘 | fragment alpha AA；SSAA/PPAA；mesh_slice discard 无 AA | 无 cap/join 选项 | 真实项目；无 Round join 测试 | 低 |
| webgpu-instanced-lines | 是，半圆几何 | 是，外侧弧几何；分段半边 | GPU 每 segment 实例；无 CPU 三角化 | 默认 38 顶点/segment；固定 max | 无内建 AA；MSAA4 可用；可选 SDF/alpha | 是 | 44 fixture/18 Round；自生成期望；2026 新项目 | **最高** |
| regl-gpu-lines | 是，半圆几何 | 是，外侧弧几何；分段半边 | GPU；GLSL/regl | 同上 | 无内建 AA；可 MSAA | 是 | 26 fixture/15 Round；自生成期望；作者称非生产 | 高，但语言/API 旧 |
| regl-line2d | 是（join 模式套到 cap） | 是，fragment SDF Round | GPU join；CPU 归一化/float64 拆分 | 4 顶点/segment；无每节点圆盘 | alpha + discard + smoothstep | **否**；cap 与 join 共用模式 | Plotly 生产；月下载 3.2M；无图像回归 | 低（opaque/MSAA 冲突） |
| Vello compute | 是 | 是 | 生产 GPU：CPU 展开 stroke；compute：GPU 展开 | 轮廓展开；Euler spiral；非每节点圆盘 | 解析覆盖率光栅；非 MSAA | 是 | 大量快照/CPU-GPU 差分；compute 实验 | 低（架构重） |
| lyon（CPU） | 是 | 是 | CPU 轮廓三角化；无 GPU | 单轮廓；变量 | CPU 光栅/AA | 是 | Rust 生产级 tessellator | 仅作正确性参考 |
| three.js Line2 | 是（endcap SDF） | **否**；segment 重叠 | GPU 实例化 segment | 每 segment quad | discard / alphaToCoverage | 不适用 | 广泛使用；无 join | 低 |

补充：MapLibre GL JS 的 `line-join: round` 是 CPU tessellation 的 `fakeround`，每 20° 一个 pie slice，非精确圆弧；`[F]` 不能作为 GPU Round join 方案，只能作为生产近似行为的对照。

---

## 3. 逐项核实

### 3.1 pygfx

身份：`pygfx` commit `ef3907c3c7e8767b9028318b0be8cde63358ea9e`，BSD-2-Clause；文件 `pygfx/renderers/wgpu/wgsl/line.wgsl`、`pygfx/materials/_line.py`。

1. **Round cap / Round join**
   - `[F]` Round cap：`line.wgsl:389-390` 注释“double-cap ... circle for round caps”；cap triage `:423-473`；dash 圆 cap `:930-935`；`mesh_slice.wgsl:207-213` 用 fragment 距离 discard 做圆 cap。
   - `[F]` Round join：**没有**。`line.wgsl:520-620` 只构造 miter；miter 超限走 broken join（两段 cap）。`LineMaterial` 没有 `join`/`cap` 参数；`aa` 是唯一相关开关。
   - `[A]` 作者文章 `almarklein.org/line_rendering.html` 说“round joins and caps 可以对 `segment_coord` 取 `length`”；这是概念说明，当前 shader 没有 Round join 分支。不能把文章当实现证据。
2. **CPU/GPU**
   - `[F]` GPU 做位置、join、cap、AA；CPU 只在 dashing 时计算 cumulative distance。无 CPU 三角化。
3. **几何数量**
   - `[F]` 每 node 6 个虚拟顶点，一条 triangle strip；cap 用包围几何/三角形，不生成每节点完整圆盘；join 用 2 个面 + 2 个退化面。
   - `[I]` 若把 join 改成 Round，现有顶点布局不足以画完整外侧弧；需要新增几何或 fragment 形状。
4. **抗锯齿**
   - `[F]` `aa` 打开时 fragment 计算 `alpha = clamp(0.5 - dist_to_stroke_p, ...)`，依赖 blend；`LineMaterial.aa` 文档说对象会被绘制两次；默认 SSAA/PPAA。`mesh_slice.wgsl:226` 明确写 “No aa”。
   - `[I]` 这并非 GX 的 opaque + MSAA4 几何边 AA；在 GX 契约下需要重写。
5. **短段、尖角、折返、重复点**
   - `[F]` miter 太尖时 broken join；短段/重复点触发 cap（`:410-418`）；`major_dist_threshold` 处理深度方向；NaN/重复点有专门逻辑。
   - `[F]` 这些处理服务于 cap/miter，不能证明 Round join 的短段正确性。
6. **cap/join 组合**
   - `[F]` 没有对外 cap/join 组合；`LineMaterial` 不暴露 join style；cap 行为由线和 dash 状态决定。
7. **自交、重叠、透明**
   - `[F]` 设计上避免 overlap 以支持 dash/透明；broken join 会引入 cap 重叠；alpha AA 与 blend 有交互。
   - `[I]` 对 GX 的 opaque 单色线条，重叠本身无害；但透明不在 GX 范围。
8. **线宽、缩放、平移**
   - `[F]` 位置在 shader 中变换；`thickness`/`thickness_space` 是 uniform；普通 view 变化不需要 CPU 几何重建；dash cumdist 在 CPU。
   - `[F]` 3D camera/perspective 是主线；2D GX 只用到子集。
9. **f32、大偏移、深度**
   - `[F]` f32 storage；屏幕空间计算；3D 透视除法、depth。`[I]` 大偏移精度需要 GX 自己的 anchor/local guard。
10. **测试、已知问题**
    - `[F]` pygfx 是真实渲染项目；line shader 有测试/示例；没有 Round join 选项与对应测试。
    - `[F]` `LineMaterial` 没有 Matplotlib 风格 `solid_capstyle`/`solid_joinstyle`。
11. **许可证**
    - `[F]` BSD-2-Clause，保留 copyright notice。

**结论**：pygfx 只能作为 Round cap 的 fragment 距离语义、AA 取舍、dash 设计的参考；不能作为 Round join 实现，不能直接移植到 GX 的 opaque/MSAA4 管线。

---

### 3.2 webgpu-instanced-lines

身份：`rreusser/webgpu-instanced-lines` commit `460bc447228d994dd7d919014ccade8db4fab3ae`，npm `1.1.0`，MIT；文件 `webgpu-instanced-lines.ts`、`test/*`、`examples/msaa.ts`。

1. **Round cap / Round join**
   - `[F]` 选项 `join: 'bevel' | 'miter' | 'round'`，`cap: 'round' | 'square' | 'butt'`；`isRound = join === 'round'`，`insertCaps = cap !== 'butt'`（`:246-250`）。
   - `[F]` Round join：`roundOrCap` 为真时，偶数顶点走圆弧分支；`theta` 由 `acos(cosB)` 与 `res` 控制，sweep 为转角；`isCap` 时 `capMult=2`，扫 180° 形成半圆 cap（`:883-910`）。
   - `[F]` 每个 segment 实例画“B 侧半边 join + segment + C 侧半边 join”；相邻 segment 的两个半边在 miter 方向拼接。没有完整圆盘，也没有 Round join 的 broken 退化。
2. **CPU/GPU**
   - `[F]` CPU 只创建 pipeline、uniform、draw；`getVertex` 用户可以读 storage buffer；每个 segment 一个 instance；顶点着色器读 A/B/C/D 四点并展开。没有 CPU 三角化或每点几何缓存。
3. **几何数量**
   - `[F]` `maxJoinRes2 = isRound ? maxJoinResolution*2 : 2`；`maxCapRes2 = effectiveMaxCapResolution*2`；`maxRes=max(...)`；`vertCnt=maxRes+3`；`vertexCountPerInstance=vertCnt*2`（`:262-269`）。默认 `maxJoinResolution=8`、`maxCapResolution=8` -> 38 顶点/segment。
   - `[F]` 每个实例的三角形 strip 两半；未使用的顶点退化为重复点；join/cap 顶点数固定，不随转角变小。
   - `[F]` 不生成每节点完整圆盘；Round cap 是半圆几何，Round join 是外侧弧的一半。
4. **抗锯齿**
   - `[F]` 库本身不输出 alpha AA；`fragmentMain` 直接调用用户 `getColor(lineCoord)`，默认可以返回 opaque 颜色。`lineCoord` 可用于 SDF/AA，但非必需。
   - `[F]` pipeline 接受 `multisample`；`examples/msaa.ts` 用 4x MSAA、`join: 'miter'`、`cap: 'butt'`。`[F]` 测试 harness 不启用 MSAA，测试图并非 MSAA4 证据。
   - `[F]` 不依赖 discard、alpha blending、sample mask、stencil；fragment 可以只返回颜色。
5. **短段、尖角、折返、重复点**
   - `[F]` miter 内部点用 `min(abs(m), min(lBC,lAB)/width)` 限制，避免超出相邻段；hairpin 用 `-tBC` 作为 miter（`:848-858`、`:794-795`）。
   - `[F]` endpoint `insertCaps=false` 时 `pA = 2B-C`，产生平直 Butt 端；`insertCaps=true` 时 `pA=pC`，产生 180° 半圆 cap（`:700-726`）。
   - `[U]` 短首/末段 + Round join 的尖角：源码没有把 join 弧按 run 端面裁剪；大于 90° 的尖角外弧可能越出 Butt 端面。90° 时外弧法线仍位于前向半平面；接近折返时才会出现后向分量，方向取决于转向。90° 是否安全、尖角是否越界，必须用 Agg 对照验证。
   - `[F]` 重复点没有专门的零长度保护；`lBC=0` 时 `tBC` 不归一化，`useC` 中 `width/lBC` 可能产生 inf/NaN；`round-degenerate` fixture 只是图像回归，没有数值断言。GX 已在 prepare 阶段折叠相邻重复点，能消除大部分风险，近似重复点仍需 guard。
   - `[F]` 测试包含 `degenerate-zero-length`、`round-degenerate`、`miter-degenerate`，证明作者关注退化；不能证明短 Butt+Round 端段。
6. **cap/join 组合**
   - `[F]` cap 和 join 独立：`round-manual-caps-butt` 用 `join: 'round'`、`cap: 'butt'`；`round-insert-caps-*` 覆盖 round/butt/square cap。
   - `[F]` 测试集覆盖 Round join + Butt/Round/Square cap 的图像组合；`[U]` 没有短端段 + 转角组合。
7. **自交、重叠、透明**
   - `[A]` README：不支持自交的特殊处理；不实现 dash、stroke border；快速变化线宽表现不正确。
   - `[F]` 相邻 segment 的半边 join 在 miter 方向拼接，opaque 同色时重叠不可见；没有 cull。
   - `[I]` GX opaque、单帧多线有序绘制下，重叠与顺序可控；透明不在范围。
8. **线宽、缩放、平移**
   - `[F]` 位置可在用户 `getVertex` 中按 view 变换；`width` 是每顶点的 f32，join/cap 使用 B/C 的宽度；README 限制“varying width 在 join 处不完整”。
   - `[F]` GX 线宽恒定，正好避开该限制。
   - `[F]` view 变化不需要遍历点或重传；`maxJoinResolution`/`maxCapResolution` 是 pipeline 创建期参数，若按宽度切换分辨率，需要 pipeline 变体，仍不需要重传点。
9. **f32、大偏移、深度**
   - `[F]` 屏幕像素坐标 f32；2D 可令 `w=1`，删除 perspective 分支；GX 的 anchor/local f32 + f64 guard 可继续使用。
   - `[F]` 3D 路径有 depth culling 与 `pw` 恢复；GX 2D 不需要。
   - `[I]` 大偏移下 `anchor_offset + local` 的 f32 加法仍是主要风险；沿用 GX `precision_for` 预算，不新增算法。
10. **测试、已知问题**
    - `[F]` 44 个 fixture，18 个文件名含 `round`，4 个 degenerate；测试是 headless WebGPU + pixelmatch；期望图由实现自身 `--update` 生成。多个 fixture 用 alpha 0.5/blend，未覆盖 GX 的 opaque/MSAA4 契约。
    - `[F]` 没有 Agg 参考；没有 MSAA4 测试；没有性能测试；没有短 Butt+Round 端段 fixture。
    - `[F]` 项目 2026-01-18 创建，npm 月下载 77，30 stars；属于新实验/工具库，并非生产验证实现。
11. **许可证**
    - `[F]` MIT；保留 copyright notice。算法源 `regl-gpu-lines` 同为 MIT。

**结论**：候选 B，当前最接近 GX 契约。可直接复用的部分是“每 segment 实例 + 半边外侧弧 + 独立 cap/join”的几何控制流；必须新增/验证的是 run 边界裁剪、短尖角正确性、MSAA4 图像、分辨率变体与性能。

---

### 3.3 regl-gpu-lines

身份：`rreusser/regl-gpu-lines` commit `ec1cfb11ff3330461e0083215dbb5cb139129b5a`，npm `2.4.1`，MIT；文件 `src/draw-segment.js`、`src/index.js`、`test/fixtures/*`。

1. **Round cap / Round join**
   - `[F]` `cap: 'round' | 'square' | 'none'`；`join: 'round' | 'bevel' | 'miter'`；`insertCaps` 在 `aInvalid` 时用 `pA=pC` 形成 180° cap，`insertCaps=false` 时 `pA=2B-C` 形成 Butt（`draw-segment.js:136-141`）。
   - `[F]` Round join 与 WebGPU 移植同源：`roundOrCap` 为真时用 `theta` 圆弧；`i == res+1` 是内侧 miter 点；`res` 来自 `_capJoinRes2`。
   - `[F]` 并非 full disc；每个 segment 画半边 join；相邻段拼接。
2. **CPU/GPU**
   - `[F]` GPU 顶点着色器读 4 点并展开；CPU 负责 regl 属性/实例配置；无 CPU 三角化。
3. **几何数量**
   - `[F]` `MAX_ROUND_JOIN_RESOLUTION=32`；`joinRes2` 默认 8；`capRes2` 默认 12；每实例顶点数 `6 + count[0] + count[1]`（`draw-segment.js:297-303`）。WebGPU 移植把默认改成 8/8、固定到 38。
   - `[F]` 未使用顶点退化为重复点；不生成每节点完整圆盘。
4. **抗锯齿**
   - `[F]` 库本身只生成几何与 `lineCoord`；没有内建 alpha AA；用户在 fragment 决定。`[A]` 可配合 MSAA 或自定义 SDF。
5. **短段、尖角、折返、重复点**
   - `[F]` 与 WebGPU 同源：miter clamp 到相邻段长度；hairpin 特判；`invalid` 处理 NaN/w=0；`dInvalid` 时 `pD=pB`/`2C-B`。
   - `[F]` 仍没有 run 端面裁剪；尖角短端段需要额外验证。
6. **cap/join 组合**
   - `[F]` 独立 cap/join；测试含 Round join + Butt/Round/Square cap、manual caps、insert caps、degenerate、dash、depth、closed loop。
   - `[F]` 没有短 Butt+Round 端段 fixture。
7. **自交、重叠、透明**
   - `[A]` README 没有声称完整自交处理；`overlap`/透明需要用户 care；`insertCaps` 对透明线会出现 caps 叠加。
   - `[F]` 设计目标包含 dash 与透明，但 join 几何没有完整 outline 裁剪。
8. **线宽、缩放、平移**
   - `[F]` 位置/宽度由用户 shader 计算；view 变换可放 shader；无 CPU 每点几何。
   - `[A]` README 限制：线宽快速变化时 join 不准确；GX 恒定宽度可避开。
9. **f32、大偏移、深度**
   - `[F]` GLSL f32；屏幕空间；3D 透视。GX 需 anchor/local guard。
10. **测试、已知问题**
    - `[F]` 26 个 fixture，15 个 Round；headless-gl 图像回归；期望图自生成；无 Agg；作者明确说“production quality lines 去 regl-line2d”。
    - `[F]` npm 月下载 310；190 stars；2021-2023；属于细分工具，并非生产级验证。
11. **许可证**
    - `[F]` MIT。

**结论**：WebGPU 移植的算法源与成熟度参照；真正要移植时优先读它的 GLSL 控制流，再对照 WebGPU 版。不能把它的回归图当作 GX 语义通过证据。

---

### 3.4 regl-line2d（Plotly.js）

身份：`gl-vis/regl-line2d` commit `90d30fa180f6548482b938ef8952da168a90a138`，npm `3.1.2`，MIT；文件 `index.js`、`readme.md`。

1. **Round cap / Round join**
   - `[F]` `join: 'rect' | 'round' | 'bevel'`；`miterMode = join === 'round' ? 2 : 1`。Round join 在 fragment 用 `length(gl_FragCoord.xy - startCoord/endCoord)` 与 `cutoff` 比较，`smoothstep` 做边缘 alpha（`index.js:365-393`）。
   - `[F]` `join` 同时作用于 caps；readme 明确 “Applied to caps too”。没有独立 `cap` 选项。不能表达 `Butt cap + Round join`。
2. **CPU/GPU**
   - `[F]` GPU 顶点着色器计算 join shifts、miter 裁剪、cutoff；CPU 做位置归一化、float64/float32 拆分、range/scale 更新。无 CPU 三角化。
3. **几何数量**
   - `[F]` 每 segment 4 顶点 instanced triangle strip；没有每节点完整圆盘；join/cap 由 fragment cutoff 决定。
4. **抗锯齿**
   - `[F]` alpha blending + `discard` + `smoothstep`；Round 边缘并非几何边，MSAA 不能替代。`[I]` 与 GX opaque/MSAA4 契约冲突。
5. **短段、尖角、折返、重复点**
   - `[F]` 有 `baClipping`/`abClipping`、`prevReverse`/`nextReverse`，专门处理 miter 裁剪、短段、近反向；`overlay`/cull 处理自重叠。生产 Plotly 使用，成熟度高。
   - `[F]` 这些裁剪是 miter/round miter 的裁剪，并非 Round join 的独立几何轮廓；Round 的最终形状仍由 fragment 决定。
6. **cap/join 组合**
   - `[F]` 无独立 cap；`Butt + Round join` 不可表达；`Round cap + Round join` 可用同一个 round 模式。
7. **自交、重叠、透明**
   - `[F]` readme 声称支持 self-overlapping/sharp angles；`overlay` 控制重叠；alpha/opacity 是一等公民。
   - `[I]` 这正是 GX 不需要的透明复杂度；但它的短段裁剪经验有价值。
8. **线宽、缩放、平移**
   - `[F]` `scale`/`translate` uniform；`positionBuffer` 归一化；`positionFractBuffer` 做 float64 拆分；view/range 变化更新 uniform，不重传点几何。
   - `[F]` 线宽 `thickness` uniform；join 在 shader 内计算。
9. **f32、大偏移、深度**
   - `[F]` 显式 float64 拆分（`aCoordFract`/`bCoordFract`、`scaleFract`/`translateFract`），为大偏移设计；深度用 `id` 分层。
   - `[I]` 这套精度方案比 GX 当前 f32 anchor/local 更成熟，但 GX 已有自己的 guard。
10. **测试、已知问题**
    - `[F]` 生产使用：Plotly.js 线渲染；npm 月下载 3,241,654；2017 起持续维护。
    - `[F]` 测试 `test.js` 是交互/手工场景，并非图像回归；仓库 17 open issues。成熟度来自生产使用，并非测试覆盖。
11. **许可证**
    - `[F]` MIT。

**结论**：成熟度最高的 GPU join 实现，适合作为短段裁剪、float64 精度、生产行为的参考；不能直接移植，因为 Round join 依赖 fragment alpha/discard，cap/join 不独立。

---

### 3.5 Vello

身份：`linebender/vello` commit `6293f3b74498582752c3734888608030dfd8cc0e`，Apache-2.0 OR MIT；`research/vello_shaders/shader/*` 另可 Unlicense。

1. **Round cap / Round join**
   - `[F]` `vello_encoding` 的 `Style` 支持 `Join`/`Cap`；`research/vello_shaders/shader/flatten.wgsl` 有 stroke cap marker、`do_join`、Euler spiral 展开；`research/vello_shaders/src/cpu/flatten.rs` 是 CPU 参考实现。
   - `[F]` 生产 `vello_gpu` 的 `vello_common/src/flatten.rs:221-251` 调 `kurbo::stroke_with` 在 CPU 展开 stroke；GPU 只做后续光栅。
   - `[F]` 因此“GPU Round cap/join”存在于 compute renderer 的 `research/` 路径，不属于当前生产 GPU 路径。
   - `[U]` 本次未运行 Vello 测试；实际 GPU Round join 输出必须由其快照/CPU-GPU 差分验证，不能把代码路径当作 GX 通过证据。
2. **CPU/GPU**
   - `[F]` 生产：CPU 场景编码 + CPU stroke 展开；compute：CPU 编码 + GPU flatten/stroke 展开 + GPU 覆盖率光栅。
   - `[F]` GPU compute 路径仍是实验实现。
3. **几何数量**
   - `[F]` 输出的是描边轮廓的 line soup，并非每节点圆盘；Euler spiral/弧线细分，数量取决于曲线与容差。
   - `[I]` 不能直接换算成 GX 的“顶点/点”预算；它是另一套光栅架构。
4. **抗锯齿**
   - `[F]` 解析覆盖率光栅（compute/coverage），并非 MSAA4 几何边；与 GX 现有 MSAA4 目标不同。
5. **短段、尖角、折返、重复点**
   - `[F]` `stroke_styles`、`tricky_strokes` 快照覆盖 caps/joins、退化与尖锐情况；CPU/GPU 差分 fuzz。
   - `[I]` 轮廓算法天然处理 cap 端面裁剪与 nonzero fill；比每段独立 join 更接近 Agg。
6. **cap/join 组合**
   - `[F]` 通过 `Stroke` 的 `start_cap`/`end_cap`/`join` 支持独立组合。
7. **自交、重叠、透明**
   - `[F]` nonzero fill 处理自交；透明/混合是渲染器能力；比 GX 当前范围更完整。
8. **线宽、缩放、平移**
   - `[I]` compute 路径可在 GPU 变换；生产 `vello_gpu` 的 CPU stroke 展开意味着 view/几何变化需要 CPU 重做 stroke，不能满足 GX 的“view 变化不遍历点”。
   - `[U]` compute 路径的具体 view 失效边界需读完整 pipeline 才能确定。
9. **f32、大偏移、深度**
   - `[F]` f32 compute；有 robust Euler/ESPC 处理；大偏移 1e12 未在本次核实。
   - `[F]` 2D，无 GX 的 depth 问题。
10. **测试、已知问题**
    - `[F]` 大量快照与 CPU/GPU 差分；但 compute renderer 标注 experimental；生产 GPU 仍是 CPU 预处理。
11. **许可证**
    - `[F]` Apache-2.0 OR MIT；shader 目录另可 Unlicense。移植需保留相应声明。

**结论**：算法上最完整、最接近“正确描边轮廓”的来源；工程上不适合作为 GX 当前 line shader 的局部替换。只有在 GX 愿意把 MSAA triangle 管线换成 compute/coverage 管线时，才值得单独立项。

---

### 3.6 CPU 轮廓参考与负例

**lyon**：commit `c3e869fa385876552972bf88402c815718e6e2cd`，Apache-2.0 OR MIT。`crates/algorithms/src/stroke.rs` 的 `StrokeToFill` 输出沿路径两侧、绕过 caps 的单一轮廓，要求 nonzero fill；支持 `Butt`/`Round`/`Square` cap、`Miter`/`Round`/`Bevel` join。`[F]` 它是当前最可靠的“正确轮廓”参考，能解释为什么端点裁剪与 cap 语义必须由轮廓/填充规则处理。`[F]` 纯 CPU，不能直接作为 GX 无 CPU fallback 的实现。

**MapLibre GL JS**：commit `ce83be622e7a1cdbf35901da9d63895335b70320`，BSD-3-Clause。`src/data/bucket/line_bucket.ts` 的 `line-join: round` 在 CPU 用 `fakeround`，`DEG_PER_TRIANGLE=20` 的 pie slices 近似；`[F]` 生产使用、有 render test，但并非精确圆弧，也未做 GPU 展开。适合作为“生产近似”对照，不适合作为 GX 的可移植算法。

**three.js Line2**：commit `b5a9e5730f6122498e187da8f7cdedd4358f5aa0`，MIT。`LineMaterial` 每个 segment 一个实例 quad；endcap 用 `discard`/`alphaToCoverage`；没有 join 几何，转角靠 segment 重叠。`[F]` 这是负例：广泛使用不能证明它支持 Round join。

---

## 4. 推荐方案

### 4.1 推荐结论

**推荐候选 B：每 segment 实例化 + 外侧半边 Round join + 独立 cap/join 的几何算法，来源 `regl-gpu-lines` / `webgpu-instanced-lines`。**

这里推荐的是**验证对象与移植边界**，并非“候选 B 已成熟可上线”。推荐动作是先用 R0 证明它在 GX 的短端段、MSAA4、Agg 语义下成立；R0 不通过就停止移植，不在产品里自行拼接一套 Round 方案。

```text
R0: Agg + MSAA4 + 短端段 fixture
   ├─ 通过 -> R1 移植候选 B，补 run 边界与资源接入
   └─ 失败 -> 停止拼接；选择 typed rejection
              或改用 Vello/lyon 单一描边轮廓路线
```

推荐方式是“先验证、后移植”，不直接替换当前 fan：

1. 用上游算法做一个最小 2D WGSL spike，只覆盖 GX 的 opaque、恒定线宽、2D、Run/Run 与 Butt/Round。
2. 用 Agg 对照短端段、90°/135°/170° 转角、折返、重复点、多 run、多线、MSAA4。
3. 通过后再接 `LinePreparer`/`LineResources`/`LineFramePlan`，替换三条 strip/disc pipeline 为一条实例化 pipeline。
4. 性能用同源码/同二进制、appearance 唯一变量、交替配对测量；不以顶点数替代墙钟。

**如果 GX 要求“本轮直接采用一个已成熟、无需新增算法的实现”，结论为：没有满足条件的实现。** 此时的保守动作是：

- Round 保持 experimental；
- 对 `Butt + Round` 的短端段返回 typed error，避免继续输出错误像素；
- 修正 N=32 弦高上限为半宽 41.53 px，并补 sagitta 断言；
- 不改标准、不宣称通过。

### 4.2 为什么优于继续扩展当前 fan

当前 fan 的结构性问题是每 node 生成弧/盘，且没有 run 端面语义；增加圆盘数量无法解决这个问题：

| 维度 | 当前 fan（外弧修正后） | 候选 B（每 segment 实例） |
|---|---|---|
| Round join 几何 | 每内部 node 一个外弧 + 内三角 | 每 segment 两端各半边外弧，相邻段拼接 |
| 每节点完整圆盘 | Round cap 仍是完整圆盘；join 外弧 | 无完整圆盘；cap 是半圆 |
| 顶点预算 | `9 + 3*ceil(N/2)` / 点（大 P） | 固定 `2*(2*maxJoin+3)` / segment |
| draw | 2–4 / run | 1 / run |
| cap/join 独立 | 是，但三条 pipeline/多 pass | 是，一个实例 shader |
| 端点裁剪 | 未作为一等公民 | 上游也没有；需 GX 新增/验证 |
| 短端段证明 | P0 修正未实测 | 90° 几何可能安全；尖角仍未知 |
| 上游验证 | 自研 | 44 fixture / 18 Round；但无 Agg/MSAA4/短端段 |

候选 B 的顶点成本并非无条件更低。按源码公式，单 run Round/Round：

| 线宽 @100 DPI | h (px) | 当前 fan N | 当前顶点/点 | 候选 B 变体 | 候选顶点/segment | 候选 sagitta |
|---:|---:|---:|---:|---|---:|---:|
| 2 pt | 1.389 | 8 | 21 | `maxJoin=2` | 14 | 0.106 px |
| 6 pt | 4.167 | 11 | 27 | `maxJoin=4` | 22 | 0.080 px |
| 10 pt | 6.944 | 14 | 30 | `maxJoin=4` | 22 | 0.133 px |
| 24 pt | 16.667 | 21 | 42 | `maxJoin=8` | 38 | 0.080 px |
| h=41.5 | 41.5 | 32 | 57 | `maxJoin=8` | 38 | 0.199 px |
| h>41.5 | 50 | 32 | 57（超过 0.2 px） | `maxJoin=16` | 70 | 0.060 px |

说明：

- 当前 fan 的顶点/点是源码公式，未实测；候选 B 的变体是建议的 pipeline 变体，并非上游默认。上游默认 8/8 是 38/segment。大 P 时候选每 segment 约等于每点；短 run 需按 `P-1` 个实例计算。
- 候选 B 的 `maxJoinResolution` 是 pipeline 创建期参数；按宽度选 2/4/8/16 需要多个 pipeline，但不重传 points、不遍历点。表中按 `maxCapResolution` 与 `maxJoinResolution` 同值估算；实际可分别设置。
- 候选 B 的 `sagitta = h*(1-cos(pi/(4*maxJoinResolution)))`；当前 fan 的 `sagitta = h*(1-cos(pi/N))`。两者都是几何弦高，不等于 MSAA4 的亚像素覆盖质量。
- 实际墙钟受 point fetch、顶点/光栅、draw 数、MSAA、驱动影响；上表只能证明“有降低顶点的设计空间”，不能证明加速。

当前 fan 的 `N<=32` 在 `h>41.5 px` 时无法继续满足 0.2 px 目标；候选 B 可以通过 `maxJoin=16/32` 变体扩大可满足的线宽范围，代价是 70/134 顶点/segment。这个质量扩展能力来自固定 stride 的实例布局，当前 fan 需要另加细分或拒绝策略。`[I]`

**真正的优势**：候选 B 把 Round cap/join 的状态机收敛到每 segment 的固定预算，cap 与 join 独立，不依赖每节点圆盘并集；这比继续在当前 fan 上叠加“外弧 + 内三角 + 端点裁剪”更接近上游已验证的代码结构。`[I]` 但端点裁剪仍需 GX 自己补，这是候选 B 的缺口，不能隐藏。

### 4.3 可复用、适配、需新增

#### 算法谱系与证据边界

- `[F]` pygfx shader 头部引用 Rougier, *Shader-Based Antialiased, Dashed, Stroked Polylines*, JCGT 2013；该文支撑 SDF/AA/dash 语义，不提供 Round join 几何。
- `[A]` `regl-gpu-lines` / `webgpu-instanced-lines` README 引用 Rye Terrell, *Instanced Line Rendering* Part I/II，以及 Matt DesLauriers, *Drawing Lines is Hard*；这些是工程文章，不构成 Round join 的独立正确性证明。
- `[F]` 实际的 Round cap/join 状态机来自 `rreusser` 的 `draw-segment.js`/`webgpu-instanced-lines.ts` 与它的图像回归；没有专门论文对这套 Round 圆弧实现做形式化证明。
- `[I]` Vello 的 Euler spiral stroke expansion 有源码注释“a paper is in the works”；本次未找到可引用的正式论文版本，不能把它当作已发表且已验证的 Round join 规范。

#### 可直接复用的代码/算法

`[F]` GX 没有可直接加入 Cargo 的 Rust/WGSL 成品：上游是 TypeScript + WGSL 生成器或 GLSL/regl。可复用的是源码级算法控制流与 WGSL 结构，移植并非依赖引入；MIT 允许改写，需保留 copyright/NOTICE。

- `[F]` `regl-gpu-lines/src/draw-segment.js` 的 cap/join 控制流：
  - `pA=pC` -> 180° Round cap 半圆；
  - `pA=2B-C` -> Butt 平端；
  - `_isRound` -> 外弧 `theta`；
  - `i == res+1` -> 内侧 miter 点；
  - miter clamp 到 `min(lBC,lAB)`；
  - hairpin 用 `-tBC`。
- `[F]` `webgpu-instanced-lines.ts` 的 WGSL 版：
  - 每 segment 实例的 `vB/vC` 半边布局；
  - `mirror` 交换 B/C、A/D；
  - `i` 索引移位让未用顶点退化；
  - `lineCoord` 输出（GX 可忽略）；
  - `multisample` pipeline 选项。
- `[F]` `regl-line2d` 的短段裁剪启发式：`baClipping`/`abClipping`、`prevReverse`/`nextReverse`；作为测试/对照参考，不作为直接代码。

#### 仅需语言/API 适配

- WGSL 静态化：上游 WebGPU 是 TypeScript 生成 WGSL；GX 用静态 `line.wgsl`，需要把模板拼接改成固定结构，保留 `join`/`cap` 分支。
- 2D 线性 view：删除 3D camera/perspective；`screen_point = (local + anchor_offset) * scale`；`w=1`。
- 点/run 数据：继续用 GX 的 `points` + `run_ids` storage buffer；`getVertex` 的 A/B/C/D 四点加 run id 合法性判断。
- Multi-run：每个 run 一次 instanced draw；`instanceCount = L-1`；B/C 永远有效，A/D 在 run 边界视为 invalid；cap 自动在边界出现。
- Uniform：沿用 64 B（anchor/scale/viewport/half_width/color/miter_limit/modes）；分辨率变体放 pipeline。
- Pipeline：一条 instanced pipeline（或按 cap/join/resolution 的少量变体）；MSAA4 sample count 由外层 target 传入。
- Stats/plan：`LineResourcePlan` 改为 `vertices_per_instance`、`instance_count`、`draw_calls = run_count`；保留 u64/u32 溢出检查。
- Fragment：`fs_main` 直接返回 `u.color`；不使用 `lineCoord`、不 discard、不输出 alpha AA。
- 精度：保留 `LinePreparer` 的 f64 anchor + f32 local 与 `precision_for` guard；shader 不新增 f64。
- 依赖：不新增 Cargo 依赖；使用现有 wgpu 与静态 WGSL。上游 TypeScript/GLSL 只作源码参考。
- 外层：render pass、clear/resolve/present 仍由外层拥有；本模块只按 run 顺序编码一次实例化 draw。

#### 算法本身缺少、需要 GX 新增

1. **Run 端面裁剪**：上游每 segment 的半边 join 没有按 run 首/末段的 Butt 端面裁剪。短端段 + 大于 90° 的尖角仍可能越界。`[I]`/`[U]`
   - 方案 1：保守 typed rejection（首/末段屏幕长度 < h 且 join=Round、cap=Butt 时拒绝）。需要缓存 run 端点最短段长度，避免 view 变化时遍历点。
   - 方案 2：在顶点着色器按 run 端面 half-plane 裁剪 join 弧顶点。需要新增 uniform/数据与裁剪逻辑，属于新算法工作，必须先验证。
   - 方案 3：改用单一描边轮廓（Vello compute/lyon CPU）。正确性最好；架构代价最大。
2. **短段/近似重复点的屏幕空间 guard**：`lBC` 很小时 `useC = ... + dx*(width/lBC)` 可能不稳定；GX 已折叠精确重复点，仍需处理近重复点。`[U]`
3. **Pipeline 分辨率变体选择**：按半宽与 DPI 选 `maxJoinResolution`/`maxCapResolution`；不同变体必须保持同一视觉目标（0.2 px 或显式阈值）。
4. **MSAA4 接缝验证**：相邻 segment 的半边 join 在 miter 方向拼接；要验证无裂缝/无双覆盖可见差异。`[U]`
5. **多 run/多线顺序与统计**：把 `run_ids`、`first_instance`/per-run draw、`LineFramePlan` 对齐；保持单帧有序绘制与一次 clear/resolve/present。
6. **Agg 语义测试**：上游测试是自生成回归，不能替代 Matplotlib/Agg；必须新增 GX fixture 与 ROI/bbox/SSIM 判据。

### 4.4 不建议的方案

- **直接移植 pygfx 的 line shader 并“加一个 Round join 分支”**：上游没有 Round join 几何；需要自己设计弧/裁剪，属于新算法拼接，且 fragment AA/discard 与 GX 契约冲突。`[F]`
- **直接移植 regl-line2d**：Round join 是 fragment SDF + alpha/discard，cap 与 join 不独立；在 opaque + MSAA4 下会失去圆边 AA，且无法表达 Butt+Round。`[F]`
- **直接采用 current fan + 完整圆盘并集**：P0 已证明短 Butt 端段会越界；旧并集证明忽略了段长。`[F]`
- **直接采用 current fan + 外弧，不再验证**：外弧只解决一部分；尖角短端段仍无裁剪证据。`[I]`
- **用 CPU lyon 三角化**：违反 GX 无 CPU fallback 与 view 变化不遍历点的要求。`[F]`
- **用 Vello compute 作为 line 模块局部替换**：需要更换覆盖率光栅架构；并非 line shader 级改动。`[F]`

### 4.5 工程风险

| 风险 | 说明 | 缓解 |
|---|---|---|
| 短端段正确性 | 上游无裁剪；尖角可能越界 | 先做 90/135/170° fixture；失败则 typed reject 或新增裁剪 |
| 顶点成本 | 默认 38/segment，薄线可能高于当前 fan | 2/4/8/16 pipeline 变体；同条件 A/B |
| Point fetch 带宽 | 每顶点读 4 点；38 顶点/segment | 统计 storage 读取；必要时缓存/合并；实测 |
| Draw 数 | 每 run 一次 draw；多 run 可能多 | 与当前 2–4/run 比较；可打包 run 边界 |
| MSAA 接缝 | 相邻半边 join 拼接 | 专用 90°、锐角、短段 ROI；MSAA4 图像 |
| 精度 | f32 屏幕坐标；大偏移 | 保留 anchor/local + `precision_for`；1e12 fixture |
| 上游不成熟 | 新项目、自生成测试 | 只借算法；GX 自己做 Agg/性能验收 |
| 许可证 | MIT/BSD | 保留 NOTICE/版权；不复制无许可代码 |

---

## 5. 最小实现任务（未来执行，不在本轮）

| 任务 | 目标 | 文件/范围 | 退出条件 |
|---|---|---|---|
| R0 验证 spike | 用上游算法做独立 2D WGSL 原型，不接产品 | `experiments/` 或 `tmp/`；最小 `line_round_spike.wgsl` | 覆盖下节类别的 Agg fixture 通过：Round/Round 长段、2pt、24pt；Butt/Round 短首、短尾、90°、135°、170°；MSAA4 图无裂缝 |
| R1 run-aware 移植 | 每 segment 实例、A/B/C/D、run_ids 边界、独立 cap/join | `render/line/line.wgsl`、`pipeline.rs`、`resources.rs` | 单 run/多 run/多线正确；`draw_calls=run_count`；无 CPU 每点几何 |
| R2 端点正确性 | 处理短 Butt+Round 尖角 | 候选：typed reject / 端面裁剪 / 轮廓算法 | 所有短端段 ROI 为空或与 Agg 一致；不得有 10 px 级 bbox 差 |
| R3 资源/失效 | view/style 只写 uniform；data 才重扫/上传 | `prepare.rs`、`resources.rs`、`mod.rs` | pan/zoom/DPI/resize：`data_point_scans=0`、`point_upload_bytes=0`；data update 计数与输入一致 |
| R4 图像/性能验收 | 新 profile + Agg 对照 + 无读回 A/B | `acceptance/`、`tests/fixtures/`、`tools/` | 图像无硬失败；Round 专项 p50 不退化；顶点/draw/带宽统计可解释；阈值显式冻结 |

### R0 必须覆盖的 fixture

- `round-cap-thin` / `round-cap-thick`：2 点、1/6/24/40 pt、Butt/Round 两种 cap。
- `round-join-90-left/right`：3 点、6/24 pt、Butt+Round、左右转。
- `round-join-135-left/right`、`round-join-170-left/right`：尖角、短首/末段（长度 0.25h、0.5h、0.99h、1.01h）。
- `round-join-collinear-short-head/tail`：3 点共线、短首/末段；期望纯矩形。
- `round-short-butt-left/right`：当前 v2 已有未提交用例；需在验证时明确是否通过，不能预设。
- `round-foldback`：A->B->A，段长 >h 与 <h 两组。
- `round-duplicate-points`、`round-near-duplicate`：精确重复与屏幕近重复。
- `round-multi-run`：NaN/inf break、多个短 run、cap 在边界。
- `round-multi-line`：三线交叠，opaque 顺序。
- `round-zoom`/`round-resize`：view 变化不重传点。
- `round-large-offset`：1e12 偏移；typed precision guard。
- MSAA4：上述 90°、短端段、尖角各选一帧，1x 与 4x 都记录。

### 图像验收

- 官方 Matplotlib/Agg 显式 `solid_capstyle='butt'|'round'`、`solid_joinstyle='round'`。
- 全图 RGB MAE/RMSE、SSIM；前景 bbox 边差 ≤1 px；关键 ROI：
  - 端面外侧必须为空；
  - Round cap/join 外侧必须覆盖；
  - 共线短端段 ROI 必须为空；
  - 折返端部半圆。
- 不使用候选自身生成的期望图作为语义基准；上游回归图只作实现回归参考。

### 性能验收

- 端点：`update_and_draw_to_render_target_completion`，无像素读回、无 present/vsync。
- 同源码/同二进制、同机器、同输入 data/views/width；唯一变量 `cap/join`。
- 四个格子：Butt/Bevel（base）、Butt/Round（join-only）、Round/Bevel（cap-only）、Round/Round。
- 至少 5 轮，交替顺序；报告 p50/p95、顶点数、draw 数、point fetch/上传字节、CPU scans、buffer creations、RSS。
- 有 GPU timestamp 则分 vertex/raster；没有则至少分 submit 与 completion，不能把整帧墙钟叫“纯 GPU”。
- 优化前后都重跑图像；不得用旧分支或跨 run 数字冒充配对。

### 资源验收

- static/pan/zoom/style/resize：`data_point_scans=0`、`point_upload_bytes=0`、`run_id_upload_bytes=0`、`buffer_creations=0`（容量足够时）。
- data update：scans/uploads 与输入规模一致；run 边界 cap 数正确。
- 多帧后无 buffer 增长/泄漏；clear/resolve/present 仍由外层负责。

---

## 6. 参考仓库与身份

完整记录见 `tmp/round-algorithm-selection/SOURCES.md`（含文章/论文 URL）。摘要：

| 名称 | URL | commit | 版本 | 许可证 | 关键文件/符号 |
|---|---|---|---|---|---|
| pygfx | https://github.com/pygfx/pygfx | `ef3907c3c7e8767b9028318b0be8cde63358ea9e` | 2026-11-06 | BSD-2-Clause | `line.wgsl` cap/join/AA；`_line.py` 无 join/cap |
| webgpu-instanced-lines | https://github.com/rreusser/webgpu-instanced-lines | `460bc447228d994dd7d919014ccade8db4fab3ae` | npm 1.1.0 | MIT | `createGPULines`、`vertexMain`、round arc、cap 180°、44 fixture |
| regl-gpu-lines | https://github.com/rreusser/regl-gpu-lines | `ec1cfb11ff3330461e0083215dbb5cb139129b5a` | npm 2.4.1 | MIT | `draw-segment.js` cap/join、`_isRound`、`i == res+1` |
| regl-line2d | https://github.com/gl-vis/regl-line2d | `90d30fa180f6548482b938ef8952da168a90a138` | npm 3.1.2 | MIT | `milterVert`/`milterFrag`、`miterMode=2`、`baClipping`/`abClipping` |
| Vello | https://github.com/linebender/vello | `6293f3b74498582752c3734888608030dfd8cc0e` | 2026-11-10 | Apache-2.0 OR MIT；shader 另可 Unlicense | `flatten.wgsl`、`flatten.rs`、`expand_stroke` |
| lyon | https://github.com/nical/lyon | `c3e869fa385876552972bf88402c815718e6e2cd` | 2026-11-05 | Apache-2.0 OR MIT | `StrokeToFill`、`LineCap`、`LineJoin` |
| MapLibre GL JS | https://github.com/maplibre/maplibre-gl-js | `ce83be622e7a1cdbf35901da9d63895335b70320` | 2026-11-11 | BSD-3-Clause | `line_bucket.ts` `fakeround`、`DEG_PER_TRIANGLE=20` |
| three.js | https://github.com/mrdoob/three.js | `b5a9e5730f6122498e187da8f7cdedd4358f5aa0` | dev HEAD | MIT | `LineMaterial.js`、`LineSegmentsGeometry.js` |

成熟度旁证（2026-11-11 核对）：

- `webgpu-instanced-lines`：npm 月下载 77；30 stars；2026-01 创建。
- `regl-gpu-lines`：npm 月下载 310；190 stars；2021-2023。
- `regl-line2d`：npm 月下载 3,241,654；Plotly.js 使用；2017 起。
- 下载量只作旁证，不单独证明算法正确性。

---

## 7. 未决问题

1. **短 Butt+Round 尖角的正确性**：候选 B 与当前外弧 fan 都没有 run 端面裁剪；90° 可能是安全类，135°/170° 与折返必须实测。`[U]`
2. **外弧 fan 的当前树实际图像**：修正后未运行；不能引用旧完整圆盘数字。`[U]`
3. **候选 B 的 4 点/顶点 fetch 带宽**：16K 点、38 顶点/segment 的 storage 读取成本未知。`[U]`
4. **MSAA4 接缝**：相邻半边 join 在 miter 方向的拼接是否产生裂缝/双覆盖可见差异。`[U]`
5. **分辨率变体**：2/4/8/16 的 pipeline 数量、切换成本、细线质量与宽线 sagitta 的平衡。`[U]`
6. **精度**：f32 屏幕坐标 + anchor/local 在 1e12 偏移下的实际误差；是否沿用现有 typed guard。`[U]`
7. **Vello compute 路线**：是否值得为长期正确性更换光栅架构；本轮不评估。`[U]`
8. **生产成熟度**：上游没有 Agg/MSAA4/短端段证据；GX 必须自己建立。`[F]`

---

## 8. 本次未做

- 未修改 `matplotlib-GX/` 产品代码、标准、依赖或 fixture。
- 未修改/删除 `matplotlib-GX-round/` 旧 worktree。
- 未运行 `cargo test`、GPU 渲染、图像对照、测速或资源 runner。
- 未创建 worktree，未 commit/push，未启动其他助手。
- 未清理任何历史文件；只在 `tmp/round-algorithm-selection/` 放置只读参考仓库与 `SOURCES.md`，新增本报告。
