# GX GPU 折线计算路线研究：pygfx 主参考，webgpu-instanced-lines 交叉参考

状态：**只读研究，未修改产品代码，未运行测试或性能实验**。  
日期：2026-11-11（Asia/Shanghai）  
工作区：`D:/project_2/matplotlib-GX-dev/matplotlib-GX`

## 0. 结论先行

**推荐以 pygfx 的“每节点 6 个虚拟顶点 + fragment SDF”作为主参考，移植一个 2D、opaque、无 dash 的最小子集；webgpu-instanced-lines 作为逐段 instancing 与 join/cap 几何的交叉校验，不作为首版主路径。**

具体借鉴：

- **pygfx**：6 顶点/节点的 triangle-strip 展开；`segment_coord` / `join_coord` / fan 坐标；cap/join/broken-join 的 triage；fragment 中按 SDF 丢弃；AA 的顶点加宽与 alpha 曲线；dash 的坐标插值思路（但**不采用它的 CPU 累计距离实现**）。
- **webgpu-instanced-lines**：一段一 instance、每端半个 join 的布局；显式 miter/bevel/round fan；`lineCoord` 的 SDF 约定；它比 pygfx 更容易抽出静态 WGSL 和 Rust 管线，可作为第二实现的对照。
- **不借鉴**：pygfx 的 Python shader 模板/自动生成 Varying/Binding 机制；pygfx 的 3D 相机/透视路径；pygfx 在 screen/world 空间的 CPU dash bake；webgpu 的“用户自己给 clip-space 坐标”作为 GX 的最终边界；两家都没有的 f64/RTE 精度方案。

首版 GX 建议只做：

- 2D 开放折线，线性轴，opaque；
- 每线一个以屏幕像素为单位的宽度值（后续再考虑逐点宽度）；
- Butt cap + Miter/Bevel join；Round 留到第二阶段；
- MSAA 4x，不用 shader AA；
- 无 dash、无半透明、无自交 coverage、无 marker/曲线；
- CPU 只在数据 revision 变化时扫描/分段/上传；视图变化只写 uniform，上传点字节数为 0；
- f64 数据用“每线/每块 f64 anchor + f32 local”上传；深度缩放超出精度预算时显式失败或走 CPU fallback，不静默降质。

这三个限制是路线能否真正落地的门槛：

1. **不能藏 CPU 全量处理**：普通 pygfx 路径没有 CPU 逐点三角化，但 dash 在 screen/world 空间会在每次 bake 做 O(N) NumPy 变换和累计距离；GX 首版必须把 view 变化限制为 O(chunk) uniform 更新。
2. **精度必须自己解决**：两个参考实现都是 f32；都没有自动 RTE/f64。GX 的 f64 输入不能在 shader 里直接变成 f32 绝对坐标。
3. **不能“直接搬 WGSL”**：pygfx 的 `line.wgsl` 依赖 Python 模板、自动生成的 `Varyings`/`FragmentOutput`、生成的 binding accessor、3D uniform 和 renderer 约定；webgpu 的 WGSL 是 TypeScript 拼出来的，且要求用户提供 clip-space 顶点。移植是重写子集，不是复制文件。

---

## 1. 研究材料与身份

### 1.1 项目文档

在仓库内**没有找到 `AGENTS.md`**。已阅读：

- `README.md`
- `docx/02-architecture-and-modules.md`
- `docx/07-line2d-first-module.md`
- `docx/09-stroke-generator.md`
- `docx/05-validation-and-baselines.md`
- `docx/10-unified-acceptance.md`

与本题最相关的既有事实：

- GX 的 `LineData` 是 f64，NaN/Inf 原样保留，不在模型边界转 f32。[源码] `src-core/gx-engine/src/model/line/mod.rs:35-39`
- `LinearTransform` 在 f64 中先减数据原点，再缩放；明确不承诺消除输入本身已丢失的 f64 精度。[源码] `src-core/gx-engine/src/solve/transform/mod.rs:34-39,66-79`
- 当前几何由 CPU 的 `StrokeGenerator` 逐点 `map` 到显示空间、再转 f32、再交给 lyon 三角化。[源码] `src-core/gx-engine/src/geometry/stroke/mod.rs:232-266,272-283`
- 当前 `StrokeMesh` 明确说：自交处三角形可能重叠；renderer 在获得正确 single-stroke coverage 前不能声称支持一般半透明描边。[源码] `src-core/gx-engine/src/geometry/stroke/mod.rs:86-90`
- 当前 renderer 只支持 opaque；非 255 alpha 返回 `UnsupportedTransparency`。[源码] `src-core/gx-engine/src/render/mod.rs:54-66,81-90`

### 1.2 参考仓库与许可证

浅克隆位于 `tmp/gpu-line-research/`，均为 `git clone --depth 1`；访问日期 2026-11-11。已有目录未被覆盖；未加入 Cargo 依赖；未复制源码进产品模块。

| 目录 | URL | 完整 commit SHA | 版本 | 许可证 |
|---|---|---|---|---|
| `tmp/gpu-line-research/pygfx` | https://github.com/pygfx/pygfx | `ef3907c3c7e8767b9028318b0be8cde63358ea9e` | 0.17.0（工作版本） | BSD-2-Clause |
| `tmp/gpu-line-research/webgpu-instanced-lines` | https://github.com/rreusser/webgpu-instanced-lines | `460bc447228d994dd7d919014ccade8db4fab3ae` | 1.1.0 | MIT |

另抓取了作者说明页：

- https://almarklein.org/line_rendering.html
- 页面页脚标注 **CC BY 4.0**；本地缓存 `tmp/gpu-line-research/almarklein-line_rendering.html`。
- 该页是作者对 pygfx shader 的高层解释，**不是**独立验证结果。

### 1.3 证据标记

本文使用：

- **[源码]**：直接读到的代码/文档事实，附文件与行号。
- **[推断]**：从代码结构推出、但没有运行验证的行为。
- **[待验证]**：尚未执行，或源码没有明确保证。

**没有运行任何测试、渲染、benchmark 或 shader 编译。** 下文的“支持/不支持”只表示源码中存在/缺少对应路径，不等于已在 GX 环境证明。

---

## 2. 两个实现的总览

### 2.1 pygfx：每节点 6 顶点，storage buffer 读取

[源码] `pygfx/renderers/wgpu/wgsl/line.wgsl:9-15` 明确写出：

- vertex shader 使用 `VertexId` 和 storage buffer，不用 vertex buffer；
- 每个 node 生成 6 个虚拟顶点；
- topology 是 triangle strip；
- 6 个面中 4 个用于 join/cap，2 个用于段矩形。

[源码] `line.wgsl:163-165`：

```wgsl
var node_index = index / 6;
let vertex_index = index % 6;
```

[源码] `lineshader.py:375-389` 把 draw 的顶点数设为 `(offset * 6, size * 6)`，没有 index buffer。

[源码] `lineshader.py:320-351` 的绑定：

- `u_stdinfo`、`u_wobject`、`u_material`、`u_renderer` 为 uniform；
- `s_positions` 为 read-only storage；
- 可选 `s_colors` / `s_texcoords` / `s_loop` / `s_cumdist`；
- `InstancedLine` 另有 group 1 的 `s_instance_infos`。

[源码] `pygfx/objects/_instanced.py:9-26,105-109` 表明 `InstancedLine` 是“同一条线复制多份，每份一个矩阵”，**不是**“每段一个 instance”。这和 webgpu-instanced-lines 的逐段 instancing 不是同一件事。

### 2.2 webgpu-instanced-lines：每段一个 instance，用户给 clip-space

[源码] `webgpu-instanced-lines.ts:1-10,436-447`：

- 每个 instance 画一个线段 B→C；
- 需要 A（前一点）、B、C、D（后一点）四点窗口；
- `instanceCount = pointCount - 1`；
- 每个 instance 的顶点数是 `2 * (max(capRes2, joinRes2) + 3)`。

[源码] `docs/API.md:229-250`：

- 用户提供 `getVertex(index)`；
- `position` 必须是 **clip space** 的 `vec4f`；`x/y` 在 [-1,1]，`z` 是深度，`w != 0`；
- `width` 是像素；
- 库不提供世界/相机变换，变换由用户 shader 自己做。

[源码] `webgpu-instanced-lines.ts:554-593` 每个顶点都会调用 4 次 `getVertex`（A/B/C/D），不是每段只取一次。

---

## 3. 逐项回答

### 3.1 原始点怎样存储、上传和更新？

#### pygfx

[源码] 点必须是 Nx3：

- `pygfx/renderers/wgpu/shaders/lineshader.py:313-318`：`positions1.data.shape[1] != 3` 直接报错；粗线要求 Nx3。
- `pygfx/geometries/_base.py:128-130`：`Geometry` 对 `positions` 要求 `format.startswith("3x")`。
- `pygfx/renderers/wgpu/shader/bindings.py:127-159`：storage buffer 以 `array<f32>` 绑定；对 3 通道专门用 `i*3` 读三个标量再拼 `vec3`，以避开 WGSL `vec3` 的 16 字节对齐问题。

[源码] 上传：

- `pygfx/resources/_buffer.py:337-391`：`update_full()` / `update_range(offset, size)` 标记脏块；`draw_range` 控制绘制子区间。
- `pygfx/renderers/wgpu/engine/update.py:58-80`：只对脏 chunk 调 `device.queue.write_buffer`。
- `lineshader.py:320-351`：`s_positions` 作为 read-only storage 绑定到 vertex stage。

[源码] 更新协议：

- 修改 `buffer.data` 后必须显式调用 `update_range`/`update_full`；`Buffer` 不会自动扫描内容。
- 全量替换可用 `set_data`（要求同 shape/dtype）后 `update_full`。
- `draw_range` 可在同一 allocation 中只画一段。

**关键点**：pygfx 的普通粗线不把点复制成三角形；CPU 侧保存 Nx3 f32，GPU 侧保存同样的 storage buffer。**没有 CPU 逐点 join/cap 三角化。**

#### webgpu-instanced-lines

[源码] 库本身不拥有点 buffer。用户的 `vertexShaderBody` 自己声明 `@group(1) @binding(0) var<storage, read> positions: array<vec4f>`；示例用 `Float32Array` 和 `queue.writeBuffer`：

- `examples/basic.ts:14-29`：Nx4 f32，前两维是 NDC。
- `examples/dash.ts:40-60`：position buffer + distance buffer 分开。
- `webgpu-instanced-lines.ts:372-426`：库只维护 40 字节 uniform；`draw` 只设置 pipeline/bind group 并 `pass.draw(vertexCountPerInstance, instanceCount)`。

**关键点**：库不扫描点、不生成几何、不自动上传；点的更新完全由调用者负责。对 GX 这既减少了隐藏 CPU 工作，也意味着 GX 必须自己建立稳定的 buffer/revision 协议。

---

### 3.2 坐标变换、线宽展开、Join、Cap 分别在哪里计算？

#### pygfx

[源码] 变换链在 vertex shader：

- `line.wgsl:145-149`：从 `u_stdinfo.logical_size` 得到 screen factor 和 logical→physical 比例 `l2p`。
- `line.wgsl:221-241`：
  - `load_s_positions` 取 model 坐标；
  - `nonlinear_transform`；
  - `world_transform`；
  - `cam_transform`；
  - `projection_transform`；
  - 透视除法得到 NDC；
  - 再映射到 logical screen 坐标。

[源码] 线宽：

- `line.wgsl:288-325`：
  - `thickness_space == 'screen'` 时 `thickness_ratio = 1`；
  - world/model 空间时，把节点在屏幕上移动 1000 px，再反变换，估算“1 个屏幕像素对应多少模型/世界单位”；
  - `min_size_for_pixel = 1.415 / l2p`；
  - AA 时顶点向外扩 `1/l2p`，给 fragment AA 留 0.5 物理像素。

[源码] Cap：

- `line.wgsl:389-419`：判断 left/right 是否需要 cap：
  - 邻居非有限；
  - 邻居距离小于阈值；
  - 深度方向有显著分量且重叠；
  - segment 类型强制两端 cap。
- `line.wgsl:423-487`：根据 left/right cap 组合选择 6 个顶点坐标。
- `line.wgsl:775-823`：fragment 把 `segment_coord` 变成到描边边缘的距离，做 SDF discard。

[源码] Join：

- `line.wgsl:518-623`：
  - 计算两段夹角 `atan2`；
  - 计算 miter 方向与长度；
  - 限制 miter 长度，避免与相邻段重叠；
  - 若限制后仍不连续，转成 **broken join**：两段各自用 cap；
  - 否则把 3/4 号顶点放在外角，形成 join。
- `line.wgsl:626-662`：用 `offset_ratio` 和 `half_thickness` 做透视校正插值，计算最终 6 个顶点位置。

**结论**：pygfx 的 join/cap 不是 CPU 生成的三角形；CPU 只给点，GPU 的 vertex shader 生成 6 个虚拟顶点，fragment 再做形状裁剪。**没有 CPU tessellation。**

#### webgpu-instanced-lines

[源码] 用户 `getVertex` 负责：

- 从自定义 buffer/texture/程序计算位置；
- 返回 clip-space `position`；
- 返回像素 `width`；
- 返回自定义 varyings。

[源码] 库的 vertex shader：

- `webgpu-instanced-lines.ts:660-673`：把 clip-space 的 x/y 乘 resolution，除以 w，转到像素坐标；保留 z。
- `:728-757`：计算 `tAB/tBC/tCD`、`nAB/nBC`，并归一化。
- `:760-795`：计算转向方向、是否 collinear/hairpin、miter 方向。
- `:837-935`：按 triangle-strip 顶点索引生成：
  - 外侧弧点；
  - join 中心点；
  - 内 miter 点；
  - cap 的 180° 扫掠；
  - bevel/round/miter 分支。
- `:937-957`：用 `xBasis/yBasis` 把局部坐标变成像素偏移，再转回 NDC。
- `:997-1061`：fragment 只调用用户的 `getColor(lineCoord, ...)`；库不实现颜色/AA/dash。

**结论**：库也不做 CPU tessellation；它做的是 **逐段 instancing + 每段 4 点窗口的 GPU 展开**。与 pygfx 的“逐节点 6 顶点”不同。

---

### 3.3 CPU 还做哪些逐点工作？哪些操作仍是 O(N)？

#### pygfx 普通实线（无 dash、无 loop）

[源码] 普通 `Line` + `LineMaterial` 的渲染路径：

- `LineShader.get_bindings` 只绑定 buffer，不逐点计算。[`lineshader.py:296-366`]
- shader 在 GPU 逐点变换/展开。[`line.wgsl:221-662`]
- CPU 只在 buffer dirty 时上传；上传本身是 O(N) 字节复制。[`update.py:58-80`]

**所以普通路径没有 CPU 逐点 join/cap/三角化；数据上传是 O(N) 的一次性/脏区间成本。**

#### pygfx 的 dash：明确是 CPU O(N)

[源码] 先限定对象：`lineshader.py:112-130` 只有在“dash 且不是 `LineSegmentMaterial`”时才创建 `line_distance_buffer` 和 `needs_bake_function`；`LineSegmentMaterial` 的段长在 shader 内算（`:118-120,367-377`）。下面的 CPU O(N) 结论针对普通 `Line` + `LineMaterial` 的 dash。

[源码] `lineshader.py:201-294` 的 `_bake_line_distance`：

- `positions_array = positions_buffer.data[r_offset:r_offset+r_size]`；
- 对 world/screen 空间，用 `la.vec_transform` 逐点变换（`:227-247`）；
- `np.linalg.norm` 逐段求长度（`:249-251`）；
- `np.cumsum` 求累计距离（`:253-255`）；
- NaN 分段后重新从 0 开始（`:257-273`）；
- loop 的闭合段特殊处理（`:275-294`）；
- `line_distance_buffer.update_range(...)` 上传 N 个 f32（`:294`）。

[源码] `renderer.py:175-181,752`：`call_bake_functions` 在每次 render 前调用；`lineshader.py:214-220` 只对 **model space** 用 positions revision 做早退；**screen/world space 没有按 camera/view 的缓存早退**，每次 bake 都重算。

[作者文档] https://almarklein.org/line_rendering.html 的 “Cumulative distance” 一节明确说：累计距离不容易并行，pygfx 选择在 **just before each draw** 在 CPU 计算。这不是我推断的，是作者说明。

**这是 pygfx 最需要警惕的隐藏 CPU 全量处理。**

#### pygfx 的 loop / NaN 扫描

[源码] `lineshader.py:138-171`：`_get_loop_ranges` 用 `np.isnan(...).any(axis=1)` 扫描当前 draw range，找出每个 loop 的起止/连接节点；`loop_hash` 只按 positions buffer id/rev 缓存。
[源码] `:173-199`：`_bake_line_loops` 写 loop buffer 并 `update_range`。

这同样是 O(N)，但只在 positions revision 变化时发生（loop ranges 有 hash 早退），不是每帧。

#### webgpu-instanced-lines

[源码] 库本身没有逐点 CPU 工作：

- `createGPULines` 只在创建时解析一次用户 shader、建 pipeline/bind group/uniform；
- `updateUniforms` 只比较/写 40 字节；
- `draw` 只 set pipeline/bind group 和 `pass.draw`。[`webgpu-instanced-lines.ts:184-455`]

[源码] 用户示例中的 dash 是 CPU 逐点：

- `examples/dash.ts:25-36`：`computeCumulativeDistance` 循环 N 个点；
- `:50-60`：`updateBuffers` 重新填 `Float32Array` 并 `queue.writeBuffer`；
- `:178-182`：resize 时重新 `computeCumulativeDistance`。

**所以 webgpu 库没有隐藏 CPU 全量处理，但它也没有替 GX 解决 dash。**

#### GX 的判断

普通实线可以做到：

- 数据 revision：O(N) 一次扫描/上传（允许，因为数据真的变了）；
- 视图 revision：只写 O(chunk) uniform，**点上传 0 字节**；
- 样式 revision：只写 uniform；
- 每帧 CPU 不遍历点、不调用 `StrokeGenerator`、不生成索引/三角形。

如果 GX 在 view 变化时仍逐点做 f64→f32 变换或重新上传，那就没有达到“避免全量几何”的目标。**这一点必须在验收里用计数器证明。**

---

### 3.4 静态重绘、缩放平移、全量更新分别需要上传什么？

#### pygfx

| 场景 | 上传点数据 | 上传其它 | CPU 逐点工作 |
|---|---:|---|---|
| 静态重绘，普通线 | 0 | stdinfo/wobject/material uniform（小） | 无 |
| 缩放/平移，普通线 | 0 | 相机/世界矩阵 uniform（小） | 无 |
| 全量替换点 | N×3×4 = 12N 字节 | 可选 loop 4N / 4(N+1) 字节 | 数据复制/上传 O(N)，无三角化 |
| dash + model space，静态/视图变化 | 0（positions 不变） | cumdist 4N 字节，仅 positions 变化时 | O(N) 一次 |
| dash + screen/world space，视图变化 | 0（positions 不变） | cumdist 4N 字节，每次 bake | **O(N) 每次视图变化** |
| loop，positions 变化 | 0（positions 不变） | loop buffer 4N 字节 | O(N) 扫描/标记 |

[源码依据] 点数/字节来自：
- positions Nx3 f32：`lineshader.py:313-318`、`geometries/_base.py:128-130`；
- cumdist 每点 f32：`lineshader.py:126-130,294`；
- loop buffer 每点 u32：`lineshader.py:107-110,199`；
- 上传：`update.py:58-80`。

**注意**：pygfx 的 `InstancedLine` 每个 instance 的矩阵 buffer 是 80 字节/instance（4×4 f32 + u32 + 12 字节 padding），但那不是逐段 instancing；见 `_instanced.py:33-47`。

#### webgpu-instanced-lines

| 场景 | 上传点数据 | 上传其它 | CPU 逐点工作 |
|---|---:|---|---|
| 静态重绘 | 0 | 40 字节 uniform（仅在 resolution/pointCount 等变化时） | 无 |
| 缩放/平移 | 0（前提：`getVertex` 用 uniform 做变换） | 用户自定义 view uniform | 无 |
| 全量替换点 | 用户 buffer，示例 N×4×4 = 16N 字节 | 可选 dist 4N 字节 | 数据复制/上传 O(N) |
| dash + resize | 0（positions 不变） | dist 4N 字节 | 示例 CPU O(N) 重算 |
| dash + 缩放（若 dash 是屏幕空间） | 0 | dist 4N 字节 | 需要重新算，库不提供 |

[源码依据] `webgpu-instanced-lines.ts:428-447`、`examples/dash.ts:25-60,178-182`、`docs/API.md:231-250`。

#### GX 目标

| 场景 | 目标点上传 | 目标 CPU |
|---|---:|---|
| 静态重绘 | 0 | 只更新 uniform（如有） |
| 缩放/平移 | 0 | O(chunk) anchor offset/scale uniform |
| 全量数据替换 | 8N 字节（2D f32 local）或脏区间 | O(N) 一次扫描/上传 |
| 样式变化 | 0 | 小 uniform |
| Resize/DPI | 0 | 小 uniform |
| dash（后续） | 0 或 4N，取决于方案 | 首版拒绝；后续 GPU compute 或数据变更时 CPU |

---

### 3.5 NaN/Inf、重复点、零长度线段、尖角如何处理？

#### pygfx

[源码] 非有限检测：

- `line.wgsl:70-88`：自定义 `is_nan`、`is_inf`、`is_finite`；因为 Naga 可能移除 `isNan`，作者用 min/max 和 `v*2==v` 近似判断。
- `line.wgsl:413-414`：`left_is_cap`/`right_is_cap` 检查的是 **prev/next** 的有限性；没有看到对当前 `pos_m_node` 的有限性检查。
- `line.wgsl:389-419`：非有限邻居 → cap；两端 cap 用 423-435 的坐标；单侧 cap 用 437-481。

因此源码层面可以解释“NaN/Inf 断线”：相邻节点出现非有限值时，该侧变成 cap。**但当前节点自身为非有限值时，源码没有显式早退；其自身 6 个顶点可能产生 NaN/退化三角形。** 仓库的 `examples/validation/validate_line_2d.py:30-41` 声称 NaN/Inf 产生 gap，`examples/feature_demo/line_basic.py:26-28` 也使用 NaN 分段；这些是示例/文档声明，**我没有运行验证**。所以：

- “相邻非有限值会触发 cap” = **[源码]**；
- “当前节点非有限值也稳定地只产生 gap、不产生跨段连接” = **[待验证]**。

[源码] 重复点/零长度：

- `line.wgsl:411-414`：`length(vec_s_prev/next) <= threshold` 时视为 cap；阈值是 0 或 `0.125 * half_thickness`（有深度分量时）。
- 连续重复点会产生零长度段；源码没有 CPU 去重，靠 cap/退化三角形处理。
- `examples/validation/validate_line_2d.py:42-52` 放了 duplicate/triplicate 点；同样未运行。

[源码] 尖角：

- `line.wgsl:526-532`：`atan_arg2 == 0` 时加 1e-9，避免正交方向的除零/不稳定。
- `line.wgsl:545-566`：计算 join 的 `max_vec_mag`，对 dashing 限制 1.5（约 90°），否则 100；再按两段长度限制 0.49×段长/半宽。
- `line.wgsl:561-566`：如果 clamp 后不能连续，转 **broken join**：两段各自 cap。
- 这会改变“尖角处是一个连续 join 还是两个 cap”的视觉结果；是否与 Matplotlib 的 miter/round 行为一致，**未验证**。

[源码] loop：

- `lineshader.py:138-199` 在 CPU 找 loop ranges 并标记；`line.wgsl:182-219` 在 shader 里处理首/尾/连接节点。
- 闭合 loop 不是通过“复制首点”实现，而是用额外 loop buffer；`loop` 文档说这样没有 overlap。[`materials/_line.py:249-256`]

#### webgpu-instanced-lines

[源码] 无效点：

- `webgpu-instanced-lines.ts:549-552`：
  ```wgsl
  fn invalid(p: vec4f) -> bool {
    return p.w == 0.0 || p.x != p.x;
  }
  ```
  只检查 `w==0` 或 `x` 是 NaN；**没有检查 Inf，也没有检查 y/z/w 的 NaN**。
- `:607-615`：A/D 越界或 invalid；B/C invalid 直接跳过该 instance（`:621-625`）。
- `:681-726`：A 端 invalid 时，若 insertCaps 则 `pA = pC` 形成 180° cap；否则 `pA = 2B - C` 形成 butt；D invalid 时外推。
- `:713-726`：cap/无 cap 分支。

[源码] 重复/零长度：

- `:740-748`：`lBC > 0` 才归一化；零长度时切线保持零。
- `test/fixtures/degenerate-zero-length.json`、`degenerate-miter.json` 等存在，但**没有运行**。
- 源码只保证不除零；零长度段是否产生完全不可见、还是退化三角形，属于 **[待验证]**。

[源码] 尖角：

- `:775-778`：`bCollinear` 和 `bIsHairpin`；hairpin 用 `-tBC` 作为 miter。
- `:875-877`：`isBevel = 1.0 > uniforms.miterLimit * m2`；超过 miter limit 用 bevel。
- `:895`：round join/cap 用 `acos(cosB)` 扫角。
- `:898-910`：square cap 通过 `capScale` 拉伸 round 几何。
- 这些是源码实现；与 Matplotlib 的 join 语义是否一致，**未验证**。

#### GX 建议

- **不要把 NaN 作为正式协议**。在数据 revision 时用 f64 扫描 `finite`，把路径切成 run 表（`Vec<Range<u32>>`）；GPU 只画有效 run。
- 重复点/零长度在数据 revision 时折叠或跳过；如果保留，必须明确“不产生 join/cap”规则。
- 尖角在 CPU 不做几何，但在数据 revision 时可以计算 miter limit 所需的段长/角度吗？不必要；交给 shader。首版用固定 miter limit；测试 180° hairpin、近 0°、近 180°、重复点。
- **不要把 pygfx “当前节点 NaN 未显式检查”直接搬进产品**；这是源码层面的风险点，必须在 GX 验收里单独覆盖。

---

### 3.6 抗锯齿、透明度、连接处重复覆盖、自交如何处理？

#### pygfx

[源码] AA：

- `line.wgsl:318-325`：AA 时 `half_thickness = 0.5 * max(min_size_for_pixel, thickness + 1/l2p)`，即几何向外扩约 0.5 物理像素。
- `line.wgsl:960-981`：
  - 若 `half_thickness_p > 0.5`，`alpha = clamp(0.5 - dist_to_stroke_p, 0, 1)`；
  - 细线分支按宽度缩放 alpha；
  - `alpha = sqrt(alpha)`，防止 AA 线看起来更细；
  - `alpha <= 0` discard。
- `materials/_line.py:92-116`：`material.aa` 只对 `blended` / `weighted` alpha method 生效；默认 `aa=False`。
- `docs/aa.rst:88-92`：pygfx 明确说 **MSAA 不支持**；它用 SSAA/PPAA 和 shader AA。

[源码] 透明度：

- `line.wgsl:1011-1015`：`opacity = min(1, color.a) * alpha * u_material.opacity`；输出 RGBA。
- `renderers/wgpu/engine/blender.py:447-453`：`blended` 模式的 `FragmentOutput` 就是普通 RGBA；具体 blend state 由渲染管线/alpha method 决定。
- 因此 line shader 只负责 coverage/alpha；混合顺序由 renderer 的 alpha method 和排序负责。

[源码] 连接处重复覆盖：

- `line.wgsl:9-15` 的设计目标是“6 个面中只使用 4 个”，正常 join 用两个独立三角形，避免重叠；作者说明页也强调设计时避免 overlap。
- `line.wgsl:563-566`：不能连续时用 broken join，两段各自 cap，可能有重叠；`:910-935` 对 broken join 的 dash 重复覆盖有专门处理（避免 dash 起止重复绘制），但注释说“not 100% prevents”。
- `line.wgsl:664-681`：loop 的连接节点用 degenerate triangle/`valid_array` 丢弃，避免跨 loop 的错误连接。
- `materials/_line.py:249-256`：loop 的文档明确说“以不会有 overlap 的方式连接”。

[源码/矛盾] `lineshader.py:368-373` 的注释写“Cull backfaces so that overlapping faces are not drawn”，但实际返回 `cull_mode: wgpu.CullMode.none`。这是**源码注释与代码不一致**；实际不背面剔除。不要根据注释推断它会消除 overlap。

[推断] 一般自交（非 join/cap 设计内的自交）没有专门的 coverage/union 路径；如果使用普通 alpha blending，重叠区域会被重复混合，半透明线会变深。这个结论来自“没有找到自交处理代码 + cull none + 普通 blend”，**未运行验证**。

#### webgpu-instanced-lines

[源码] 没有内置 AA：

- 库只输出 `lineCoord`；SDF/AA 由用户 `getColor` 写。
- `docs/API.md:306-323` 给出 SDF+AA 的示例；`examples/msaa.ts` 展示 4x MSAA；库的 `multisample` 选项只是传给 pipeline。[`webgpu-instanced-lines.ts:49-53`]

[源码] 透明度/覆盖：

- 用户的 `colorTargets` 决定 blend state；示例 `examples/multiple.ts:49-56` 用标准 `src-alpha` / `one-minus-src-alpha`。
- README 明确：**不对自交做特殊处理**；几何是为高性能优化，不是完整 stroke expansion 的严格实现。[`README.md:68-70,81-88`]
- 没有 coverage buffer、stencil union、order-independent 的额外路径；这些需要调用者自己做。
- 逐段 instancing 的相邻半 join 在正常情况下应在中点接上；但 rapidly varying width 会渲染错误（README 明确限制），hairpin/尖角也可能产生 fan 重叠。[源码 + README]

#### GX 建议

- 首版用 **opaque + MSAA 4x**，与当前 GX renderer 的 `Antialiasing::Msaa4` 对齐；不要同时开 shader AA，避免双重 AA。
- 首版**拒绝半透明**，沿用当前 `UnsupportedTransparency` 的显式错误。
- 自交/连接重复覆盖在 opaque 下不会产生颜色错误（同一颜色重复写），但会增加 overdraw；如果要支持半透明，必须先设计 coverage/single-composite，不能只把 alpha 打开。
- 如果以后要 shader AA，选择一种：
  - MSAA + 不透明填充（首版）；
  - shader coverage + 正确的 blended/weighted；
  - 不建议 MSAA + shader AA 叠加。

---

### 3.7 虚线是否依赖 CPU 累计距离？缩放后是否需要重新计算？

#### pygfx

**普通 `Line` + `LineMaterial` 的 dash：是，依赖 CPU 累计距离；`LineSegmentMaterial` 是例外，段长在 shader 内算。**

[源码] `LineMaterial` 的 `thickness_space` 默认是 `"screen"`（`materials/_line.py:15,46`）。因此典型的屏幕空间 dash 正好走“每次 bake 在 CPU 重算 cumdist”的路径，而不是 model-space 的可缓存路径。

[源码]：

- `lineshader.py:112-130`：只有 dash 且非 `LineSegmentMaterial` 才创建 `line_distance_buffer` 并设 `needs_bake_function`；`LineSegmentMaterial` 在 shader 里按段计算（`:118-120,367-377`）。
- `lineshader.py:201-294` 的 `_bake_line_distance` 在 CPU 逐点变换、求段长、`cumsum`，写入 `line_distance_buffer`。
- `line.wgsl:825-938` 的 fragment 用 `cumdist` 做 dash 相位/距离；顶点 shader 在 `:363-379` 读取 `s_cumdist`，并在 join 里插值。
- `lineshader.py:214-220`：**model space** 用 `(id(positions_buffer), rev)` 早退；**world/screen space** 每次 bake 重算。
- `renderer.py:175-181,752`：每次 render 前调用 bake。

缩放后的行为：

- `thickness_space == 'screen'` 或 `'world'`：屏幕/世界长度变化，必须重新计算 cumdist；源码在每次 bake 都会算（没有 camera hash 早退）。
- `thickness_space == 'model'`：cumdist 在 model 空间不变；缩放/平移不重算，但 dash 的视觉长度按 model 单位而不是屏幕像素，这是语义选择。
- `dash_pattern` 在 shader 里按 thickness 缩放；[`line.wgsl:849-870`]。

**代价**：screen/world dash 在每次视图变化时 O(N) CPU + 4N 字节上传，正是 GX 需要避免的隐藏全量处理。

#### webgpu-instanced-lines

**没有内置 dash。** [源码/README]：

- README 明确“Does not implement dashed lines”。[`README.md:81-88`]
- `examples/dash.ts:25-36,50-60` 是调用者自己在 CPU 算累计距离，放进单独 buffer；resize 时重新算（`:178-182`）。
- API 文档建议把 cumulative distance 作为额外 varying 传入 `getColor`。[`docs/API.md:282`]
- 没有自动 zoom 重算；如果 dash 是屏幕空间，调用者必须自己在视图变化时重算；库不提供。

#### GX 建议

- 首版**明确拒绝 dash**。
- 第二阶段如果做 dash：
  - **model-space dash**：数据 revision 时 CPU O(N) 算一次 cumdist，上传 4N；视图变化不重算；语义要明确“dash 长度按数据单位”。
  - **screen-space dash**：视图变化必须重算；最好用 compute shader 对点 buffer 算 cumdist（一次 dispatch，O(N) GPU），不要让 CPU 每帧扫；或者显式接受 CPU O(N) fallback 并记录。
  - 不要为了 dash 先引入 compute；只有 dash 需求确认后才加。
- 这与 pygfx 的 CPU cumdist 不同：借鉴它的插值数学，不借鉴它的执行位置。

---

### 3.8 大偏移、小跨度数据如何保持精度？

#### pygfx

[源码] 没有 f64/RTE：

- `pygfx/renderers/wgpu/engine/shared.py:20-29`：`cam_transform`、`projection_transform`、`logical_size`、`physical_size` 都是 f32 uniform。
- `pygfx/objects/_base.py:131-133`：`world_transform` / `world_transform_inv` 是 `4x4xf4`。
- `line.wgsl:129-143` 的 `InstanceInfo` 也是 `mat4x4<f32>`；位置是 `vec3<f32>`。
- `bindings.py:127-159`：positions storage 是 f32；没有 double 支持。

**所以 pygfx 不自动解决大偏移/小跨度。** 用户可以把 object 的 local origin 设在数据附近，让 model 坐标变小；这是手工 workaround，不是库内 RTE。世界/相机矩阵仍是 f32；大绝对坐标最终仍会在某个矩阵乘法里损失精度。**没有找到 origin rebasing、double-single、分段 anchor 的实现。**

#### webgpu-instanced-lines

[源码] `position` 是 `vec4f` clip-space，f32；示例用 `Float32Array`。库不提供坐标变换/精度策略；精度完全由用户的 `getVertex` 决定。[`docs/API.md:229-250`、`examples/basic.ts:14-29`]

- 如果用户在 CPU 用 f64 做变换、再写 f32 clip-space，可能比“把大 model 坐标直接塞 shader”更稳；但库不保证，也没有测试。
- 如果用户把大 model 坐标放进 f32 buffer，f32 量化在绝对坐标上发生，之后再怎么变换都救不回来。
- 没有 f64、没有 RTE、没有 anchor/chunk API。

#### GX 的精度方案（必须自行解决）

现状：[源码] `LinearTransform` 已经用 f64 先减原点再缩放；[`transform/mod.rs:66-79`] 但 `StrokeGenerator` 随后逐点转 f32，并检查绝对量化误差 ≤ 0.01 px。[`geometry/stroke/mod.rs:272-283`]

GPU 路径建议：

1. **数据 revision 时**选每线/每块的 f64 `anchor`（例如首个有限点或包围盒中心），把点写成 `local = f32(p - anchor)`。`p - anchor` 在 f64 中完成；大偏移本身被去掉。
2. **顶点 shader** 用 `local` 和 uniform：
   ```text
   screen ≈ (local + (anchor - view_origin)) * scale + viewport_origin
   ```
   `anchor - view_origin` 在 CPU f64 计算，再转 f32。只要线在视口附近，这个差值就在视口尺度内，f32 可以承受。
3. **误差预算**：f32 相对误差约 `1.19e-7`。若 local 在屏幕上的跨度是 `L_px`，最坏量化约 `1.2e-7 * L_px` px：
   - `L_px = 1e5` → 约 0.012 px；
   - `L_px = 1e6` → 约 0.12 px。
   所以“大偏移 + 屏幕跨度 ≤ 约 1e5 px”可以用单一 anchor 支持；要更严格就把线切块，每块一个 anchor，使每块屏幕跨度受限。
4. **深度缩放**：如果用户 zoom 到一条很长线的极小片段，单 anchor 的 local 跨度仍可能很大；需要 chunk/LOD 或重新选 anchor/可见点。首版应设置精度 guard：
   - 在 view 变化时用 f64 估算每块 `L_px` 和 f32 误差；
   - 超出预算就显式失败或走 CPU f64 fallback；
   - **不能静默 clamp 或假装通过。**
5. **不要承诺**“任意 1e12 偏移 + 任意深度缩放都无损”。正确表述是：anchor 解决大偏移；chunk/可见点选择解决深度缩放；首版只支持到声明的跨度/缩放范围。

这也是审核重点：如果报告里只说“用 f64 算完再传 f32”，那大偏移小跨度在 line 很长/深度缩放时会失败。必须把 anchor、chunk、guard 和 fallback 写清楚。

---

### 3.9 WGSL 依赖哪些模板、公共函数、绑定和渲染阶段？

#### pygfx 的 `line.wgsl`

[源码] 它不是独立可编译的 WGSL，而是 pygfx 的模板：

- `line.wgsl:59-63`：`{$ include 'pygfx.std.wgsl' $}`，可选 `pygfx.colormap.wgsl`。
- `line.wgsl:129-143`：`$$ if instanced` 条件编译；`InstanceInfo`、`s_instance_infos`。
- `line.wgsl:176-219`：`$$ if dashing and line_type == 'line'` 等条件。
- `line.wgsl:292-317`：`$$ if thickness_space == 'screen'` / `'model'` / `'world'`。
- `line.wgsl:319-325`：`$$ if aa`。
- `line.wgsl:363-379`、`:769-772`、`:825-938`：dash 条件。
- `line.wgsl:381-387`、`:640-644`、`:719-760`：color/texcoord/colormap 条件。
- `line.wgsl:664-681`：loop 条件。
- `line.wgsl:700-703`、`:940-946`：debug 条件。
- `line.wgsl:1020-1035`：picking 条件。

[源码] 依赖的生成代码：

- `pygfx/renderers/wgpu/shader/base.py:199-224`：`generate_wgsl` 把 `bindings_code`、模板变量、`Varyings`、`FragmentOutput` 解析进最终 WGSL。
- `pygfx/renderers/wgpu/shader/bindings.py:106-160`：为 storage buffer 生成 `var<storage, read>` 和 `load_s_positions` 等 accessor；3 通道用 `array<f32>` + `i*3`。
- `pygfx/renderers/wgpu/shader/resolve.py:220-252`：自动生成 `Varyings` struct，按实际使用的 varying 分配 `@location`；整数 varying 自动 `@interpolate(flat)`。
- `pygfx/renderers/wgpu/engine/blender.py:423-453`：根据 alpha method 生成 `FragmentOutput`。
- `pygfx/renderers/wgpu/wgsl/std.wgsl:56-57`：`nonlinear_transform` 默认恒等，可被替换。
- `std.wgsl:77-84`：`bindings_code`、`fragment_output_code` 注入。
- `std.wgsl:46-50`：`ndc_to_world_pos`。
- `std.wgsl:95-103`：`srgb2physical`。
- `std.wgsl:106-114`：`do_alpha_test`。
- `std.wgsl:116-142`：`pick_pack`。
- fragment 还可 include `clipping_planes.wgsl`（`line.wgsl:778-779`）。

[源码] 绑定（顺序由 `lineshader.py:326-354` 的 `enumerate` 决定）：

- group 0：
  - `u_stdinfo` uniform；
  - `u_wobject` uniform；
  - `u_material` uniform；
  - `u_renderer` uniform（`last_i`）；
  - `s_positions` read-only storage；
  - 可选 `s_colors` / `s_texcoords` / `s_loop` / `s_cumdist`。
- group 1（仅 `InstancedLine`）：
  - `s_instance_infos` read-only storage。

[源码] 渲染阶段：

- `@vertex fn vs_main`：`line.wgsl:145-763`；
- `@fragment fn fs_main`：`line.wgsl:775-1042`；
- `get_pipeline_info`：`triangle_strip`，`cull_mode: none`。[`lineshader.py:368-373`]
- depth/pick 由 renderer 的 pass 决定；line shader 本身有 picking 输出分支。
- `InstancedLine` 只是多份整条线；不是逐段 instance。

#### webgpu-instanced-lines

[源码] 生成的 WGSL：

- `Uniforms`（resolution、vertCnt2、miterLimit、isRound、pointCount、insertCaps、capScale）：`webgpu-instanced-lines.ts:508-527`。
- `VertexOutput`：`:529-544`。
- 用户 `vertexShaderBody` 原样插入：`:546-547`。
- `@vertex fn vertexMain`：`:554-990`。
- `FragmentInput` / `@fragment fn fragmentMain`：`:1046-1061`。
- 库没有 include/std 库；只依赖 WGSL 内建数学（`acos`、`sqrt`、`select`、`clamp`、`mix`、`mat2x2f`）。
- group 0：`uniforms`；group 1+：用户自定义 storage/texture/uniform。
- 渲染阶段：vertex + fragment；`triangle-strip`；`cullMode` 默认 `none`；`multisample`/`depthStencil`/`colorTargets` 由调用者传。[`:298-329`]

#### GX 的子集

首版只需要：

- 一个 uniform（view/anchor/width/style/miter limit）；
- 一个 read-only storage（points）；
- vertex + fragment；
- triangle strip；
- 可选 `@builtin(vertex_index)`，不需要 `instance_index`；
- 不需要 template、Varyings 自动生成、picking、clip planes、colormap、texture、instance buffer、3D 相机。

---

### 3.10 移植到 Rust/wgpu 30.0.1 需要哪些适配？

#### 从 pygfx 移植

1. **去掉模板系统**：把 `$$ if` 条件固定成 GX 的一个 2D 子集；不要携带 pygfx 的 shader 生成器。`Varyings`/`FragmentOutput` 手写。
2. **去掉 3D transform**：GX 只需要 2D 轴对齐线性变换；不要把 `u_wobject`/`cam_transform`/`projection_transform`/perspective 全搬。
3. **重写绑定**：
   - group 0：`ViewUniform` + `LineStyleUniform`；
   - group 1：`array<vec2<f32>>` 或 `array<f32>` 的 points storage；
   - 如果用 `array<vec3<f32>>`，注意 16 字节对齐；2D 用 `vec2` 更自然，stride 8。
   - `BufferBindingType::Storage { read_only: true }`，visibility `VERTEX`；uniform visibility `VERTEX | FRAGMENT`。
4. **重写 uniform 布局**：f32/vec2 的 WGSL 对齐；Rust `#[repr(C)]` + `bytemuck`，或用 `encase`（若项目愿意新增依赖；本次研究不安装）。当前 GX 用 wgpu 30.0.1，`RenderPipelineDescriptor` 还有 `immediate_size`、`multiview_mask`、`cache` 字段，按现有 pipeline 写法填。
5. **pipeline state**：
   - `PrimitiveState { topology: TriangleStrip, cull_mode: None, .. }`；
   - 无 index buffer，`draw(0..6*N, 0..1)`；
   - MSAA：`MultisampleState { count: 4, alpha_to_coverage_enabled: false }`；
   - opaque：`BlendState::REPLACE`；如果后续 alpha，使用 premultiplied/normal blend 并单独验证。
6. **坐标约定**：
   - GX 当前显示坐标原点在左下，NDC y 向上；`ndc = 2 * px / size - 1`；
   - 物理像素 vs logical pixel：GX 已有 DPI/物理像素路径；line width 从 point 转 px 仍用 `width_points / 72 * dpi`；
   - 目标格式 `Rgba8UnormSrgb` 时，shader 输出线性色，硬件做 sRGB 编码；沿用当前 `pipeline.rs` 的 `linear_array`/`srgb8_to_linear` 约定。
7. **Naga/WGSL 限制**：
   - 不要依赖 `isNan`；pygfx 用 `min/max` 近似是因为 Naga/后端可能 fast-math。GX 首版干脆在 CPU 分段，不让 NaN 进入 shader。
   - 不支持 f64；不要写 `f64` 类型。
   - 避免 `vec3` storage 的对齐坑；用 `vec2`/`f32`。
8. **资源/上传**：
   - points buffer `STORAGE | COPY_DST`；uniform `UNIFORM | COPY_DST`；
   - 数据 revision 时 `write_buffer`；视图变化只写 uniform；
   - 不要每帧创建 pipeline/bind group/texture；MSAA view 复用。
9. **验证**：
   - 先在独立实验 crate 用静态 2D 数据编译/出图；再接入产品；本次未执行。
   - 需要 naga/wgpu 的 shader 编译检查；但用户未授权测试，不能把编译当运行验证。

#### 从 webgpu-instanced-lines 移植

1. **去掉 TypeScript 代码生成**：把 `createVertexShader`/`createFragmentShader` 的输出固定成 GX 的静态 WGSL；不需要解析用户 `Vertex` struct。
2. **去掉“用户给 clip-space”边界**：GX 的 shader 自己从 anchored local points + view uniform 算 clip-space；否则 CPU 每帧变换会破坏目标。
3. **去掉 40 字节自动 uniform 的 `layout: 'auto'`**：在 wgpu 30 用显式 `BindGroupLayout`；uniform buffer 至少 40 字节，按 16 字节对齐检查。
4. **保留逐段 instance 的数据布局**（如果选它）：
   - `draw(vertexCountPerInstance, instanceCount=N-1)`；
   - `vertexCountPerInstance = 2 * (max(capRes2, joinRes2) + 3)`；
   - 每个顶点仍会调 4 次 `getVertex`；如果 GX 的 `getVertex` 做复杂变换，这个重复成本要先测。
5. **保留 `lineCoord` SDF 约定**：`lineCoord.y` 横向 ±1，segment 的 `x=0`，cap 的 `x` 表示进入 cap 的距离；fragment 自己写 coverage/AA。
6. **处理 NaN/Inf 差异**：webgpu 只查 `w==0`/`x NaN`；GX 在 CPU 分段，避免在 shader 里依赖这些哨兵。
7. **wgpu 30 API**：`ColorTargetState`、`MultisampleState`、`RenderPass`/`resolve_target` 按当前 GX pipeline 写法；`GPUBufferUsage` 用 `wgpu::BufferUsages`；`GPUBindGroupLayoutEntry` 显式声明。
8. **实例数量/空线**：`pointCount < 2` 不 draw；`pointCount=2` 只有 1 instance；断线用 run 表或 sentinel；不要假设 `instanceCount` 永远等于 N-1。

---

### 3.11 许可证要求及已知限制

#### 许可证

- pygfx：**BSD-2-Clause**。源码再分发需保留版权声明、条件与免责声明；二进制再分发需在文档/材料中复制版权、条件和免责声明；不得用作者名背书。见 `tmp/gpu-line-research/pygfx/LICENSE:1-22`。
- webgpu-instanced-lines：**MIT**。再分发/派生需保留版权与许可声明；软件按“AS IS”提供。见 `tmp/gpu-line-research/webgpu-instanced-lines/LICENSE:1-21`。
- 作者说明页：页面标注 **CC BY 4.0**；如果复制文字/图，需署名。代码本身仍按仓库 BSD 许可。
- 本次只在 `tmp/` 做参考，没有把代码复制进产品；如果后续复制/改写受版权保护的实质代码，必须在 `NOTICE`/源文件头保留许可。建议 GX 独立重写算法，不直接贴大段 pygfx WGSL。

#### pygfx 已知限制（源码/作者文档）

- f32 only；没有 f64/RTE；大偏移需用户手工 local origin。
- dash 的累计距离在 CPU；screen/world 每次 bake O(N)；这是最大隐藏成本。
- `line.wgsl` 是模板，依赖 Python 生成 bindings/Varyings/FragmentOutput；不能独立编译。
- 3D/perspective 路径复杂；GX 2D 不需要全搬。
- `material.aa` 默认 false；只对 blended/weighted 生效；pygfx 文档说 MSAA 不支持。
- 自交无专门 coverage；普通 alpha blending 下重叠可能重复混合 [推断]。
- 当前节点 NaN 没有显式 finite 检查 [源码]；断线行为 [待验证]。
- `InstancedLine` 不是逐段 instancing；不能把它和 webgpu 的 per-segment instancing 混为一谈。
- join 的 broken-join 回退、AA、dash 语义与 Matplotlib 不完全一致；未做 GX 对照。

#### webgpu-instanced-lines 已知限制（README/源码）

- 无内置 dash；无内置 AA；无世界/相机变换；用户必须给 clip-space。
- 无自交特殊处理；几何为高性能优化，非完整 stroke expansion。
- 无 stroke border；无 arcs cap；rapidly varying width 渲染错误。
- 每顶点 4 次 `getVertex`；instance 顶点数随 round resolution 增长（默认 round 38 顶点/instance）。
- `invalid` 只查 `w==0`/`x NaN`，不查 Inf [源码]；NaN/Inf 的完整鲁棒性 [待验证]。
- 只支持 f32；无 RTE。
- tests/fixtures 存在，但**本次没有执行**；不能把仓库自带测试当作通过。

#### GX 仍需自行解决

- f64→GPU 的 anchor/chunk/精度 guard。
- view 变化不逐点、不上传点。
- dash 的 GPU 累计距离（或明确的 model-space/CPU 取舍）。
- 半透明 + 自交/连接处的 single coverage。
- Matplotlib 的 join/cap/AA/dash 语义对齐。
- Clip、log scale、marker、曲线、文本、图例等。
- 设备限制、缓冲上限、错误/回退策略。
- 多线 arena、资源生命周期、设备丢失恢复。

---

## 4. GX 最小 GPU 折线方案

### 4.1 CPU/GPU 职责边界

**CPU：**

- 持有 `Line2D` 的 f64 权威数据；只在 data revision 变化时：
  - 扫描 `is_finite`，切 run；
  - 折叠/跳过重复点、零长度；
  - 选 anchor；
  - 生成 local f32 点；
  - 上传点 buffer（全量或脏区间）；
  - 更新 run 表/点数。
- 样式 revision：写 width/color uniform。
- 视图 revision：用 f64 算 `anchor - view_origin`、scale、viewport，写 uniform；**不遍历点**。
- 调度 draw；不读回像素；不调用 `StrokeGenerator`。

**GPU：**

- 读 points storage；
- 每节点 6 个顶点，triangle strip；
- 2D 变换到屏幕/NDC；
- join/cap 展开；
- fragment 形状/颜色；
- MSAA 4x；
- 可选 SDF discard。

**不做：**

- 不在 render loop 里 CPU 逐点 map/三角化；
- 不在 view 变化时 `write_buffer` points；
- 不在 display 路径 readback；
- 不为普通实线加 compute pass。

### 4.2 GPU buffer 布局、更新协议、资源生命周期

建议首版：

```text
points:      array<vec2<f32>>      // 8 bytes/point; local = p - anchor
uniforms:    View/Style            // 小 buffer; 每线或每 draw
runs:        CPU-side Vec<Range<u32>> // 首版不上 GPU；按 run draw
pipeline:    triangle strip, 6 vertices/node, no index buffer
```

- `points`：`STORAGE | COPY_DST`；read-only storage，vertex visibility。
- `uniforms`：`UNIFORM | COPY_DST`；vertex + fragment。
- `runs`：CPU 持有；每个 run 用 `draw(0..6*run_len, 0..1)`；如果 run 很多，再考虑把 run 表放 GPU/用 break sentinel；首版不要为断线引入复杂 shader。
- `anchor`：CPU f64；每线一个，后续可每块一个；通过 uniform 传 `anchor - view_origin`。
- 线资源：`LineId -> GpuLine { buffer, capacity, point_count, runs, data_rev, style_rev }`；删除时 drop；设备丢失时从 CPU 快照重建。
- 容量：按 2 的幂增长，`try_reserve`/checked bytes；不超过 adapter limit；空/单点不建 draw。
- 更新：
  - 数据替换：全量 `write_buffer`；append/truncate 且 count 不变：只写脏 range；
  - 样式：uniform；
  - view：uniform；
  - resize/DPI：uniform，重新算 width px；
  - 不每帧 create buffer/bind group。
- 多线：首版一 line 一 buffer 一 bind group；稳定后再做 arena（一个 storage buffer + `base_index` uniform + 每线 draw range）。不要先做 arena 增加复杂度。

### 4.3 与 model / transform / render 的衔接

- `model::Line2D` 不改公开 API；GPU 路径读取 `line.data().points()` 和 `revisions()`。
- `solve::LinearTransform` 仍是 f64 权威；新增一个**不依赖 wgpu 的 plain view params**（origin/span/viewport/scale）导出，或在 `render/line` 里用同样公式构建 uniform。`solve` 不能 import wgpu。
- 新模块不要塞进 `geometry::StrokeGenerator`；GPU 线不是 CPU mesh。建议：
  ```text
  src-core/gx-engine/src/render/line/
  ├── mod.rs          // GpuLineRenderer, GpuLineBatch, 公开类型
  ├── pipeline.rs    // wgpu pipeline / bind group / draw
  ├── buffers.rs     // points buffer, capacity, dirty ranges
  ├── uniforms.rs    // View/Style/anchor
  └── line.wgsl      // 2D 子集
  ```
- `render/mod.rs` 增加 `mod line;` 和 feature 导出；不改变现有 offscreen/surface 的默认路径。
- 首版选择：支持的子集走 `render/line`；不支持的（dash/alpha/round/曲线）显式 fallback 到现有 CPU `StrokeGenerator` 或返回 `Unsupported`，不静默混用。
- 实验 crate 只调用公开接口；产品不依赖实验。

### 4.4 静态重绘与视图变化：避免重新生成/上传全部几何

| 事件 | CPU 动作 | GPU 上传 | 是否调用几何生成 |
|---|---|---|---:|
| 静态重绘 | 组 command / draw | 0 point bytes | 否 |
| 平移/缩放 | 更新 view uniform；算 anchor offset | 0 point bytes | 否 |
| 样式变化 | 更新 style uniform | 0 point bytes | 否 |
| Resize/DPI | 更新 viewport/width uniform | 0 point bytes | 否 |
| 数据替换 | 扫描/分段/anchor/local 转换 | 全量 8N bytes | 否（不是三角化） |
| 数据 append/truncate | 更新 count/run；写脏区间 | 脏区间 | 否 |
| dash（后续） | 取决于方案 | 0 或 4N | 否（用 GPU compute 或数据变更 bake） |

**验收必须验证**：视图变化期间 `geometry.generate` 调用次数 = 0；points buffer 上传字节 = 0；CPU 逐点循环次数 = 0（或只与 chunk 数相关）。

**不要把它误读成“GPU 时间也更低”。** 静态重绘和视图变化仍会每帧提交 6N 个顶点；本方案首先省掉 CPU 逐点变换/三角化、点数据重传和由此产生的慢帧。现有 CPU mesh 是有索引的三角化结果，GPU 顶点数可能更少；6N 展开的 GPU 时间是否更低，必须实测，本报告不声称。

### 4.5 精度方案

见 3.8。首版建议参数化：

- 每线一个 anchor；如果线在屏幕上跨度超过约 `1e5 px`，切 chunk；每个 chunk 一个 anchor。
- `local = f32(p - anchor)`；`anchor_offset = f32(anchor - view_origin)`；`screen = (local + anchor_offset) * scale + viewport_origin`。
- 在 view 变化时用 f64 估算 `local_span_px = local_span_model * scale` 和误差；超过预算：
  - 首版：返回明确错误/走 CPU fallback；
  - 后续：chunk/LOD/可见点选择。
- 测试：
  - `1e12 + small span`（大偏移小跨度）；
  - 反向轴；
  - 深度 zoom（声明支持/拒绝边界）；
  - 与 f64 CPU oracle 比较屏幕坐标，误差 ≤ 0.01 px（仅测试时读回/CPU 计算）。
- 不要把“anchor”说成“完整解决精度”；它解决大偏移，深度缩放仍需 chunk/guard。

### 4.6 首阶段支持范围与明确拒绝能力

**支持（目标）：**

- 2D 开放折线；
- 线性轴、反向轴；
- 单线单色、opaque、一个屏幕像素宽度（后续逐点宽度）；
- Butt cap；Miter/Bevel join（miter limit）；
- 有限 run / 断线；
- MSAA 4x；
- 数据替换、append/truncate、样式变化、视图变化、Resize/DPI；
- f64 anchor + f32 local，声明跨度/缩放范围。

**明确拒绝（首版）：**

- dash；
- 半透明/alpha；
- 自交的 single coverage；
- Round cap/join（可放第二阶段；如果 shader 已包含，产品范围仍可不声明）；
- marker、曲线、Bezier、PathEffect；
- log scale、非线性变换、任意仿射/透视；
- 多子图 clip/axes rect（可后续）；
- 逐点颜色/逐点宽度；
- 超出精度 guard 的深度缩放/超大跨度；
- 设备不支持 storage buffer in vertex / MSAA4 时的静默降级（应显式失败）。

### 4.7 Vertex Shader 展开 vs Instancing vs Compute

| 方案 | 几何生成 | 顶点规模 | 优点 | 代价/限制 | GX 首版 |
|---|---|---|---|---|---|
| **VS 展开（pygfx）** | 6 顶点/node | 6N | 顶点少；join/cap 与相邻段共享；dash 坐标插值自然；无 index | 每顶点读 3 个节点并做 3 次变换；shader 复杂；fragment SDF | **主选** |
| **逐段 Instancing（webgpu）** | N-1 instances，每 instance 10–38 顶点 | 10N–38N | 每段独立宽度/样式；join fan 显式；易做 per-segment cull | 每顶点 4 次 `getVertex`；圆角顶点多；无内置 dash/AA；半 join 连接 | 交叉参考/第二实现 |
| **Compute 预生成** | compute 写点/段/顶点 buffer，再 draw | 取决于输出 | 可一次性算 cumdist、屏幕点、LOD；减少 VS 重复 | 多一个 pass、storage 写、同步/屏障、内存；普通线不划算 | 仅 dash/复杂 LOD 时评估 |

数量级（[源码] 计数，不含驱动优化）：

- pygfx：6N 顶点；每顶点 `load_s_positions` 3 次 → 18N 次点读取；每顶点 3 次变换。
- webgpu：miter/butt 10 顶点/段 × 4 次 `getVertex` = 40(N-1) 次；round 38 × 4 = 152(N-1) 次。实际编译器是否 CSE 未验证。

**推荐**：首版 VS 展开（pygfx 的 6 顶点/node），因为 2D 折线通常 N 大、宽度一致，6N 顶点比逐段 instancing 更省；join/cap 共享也更自然。逐段 instancing 留到需要 per-segment 样式/裁剪时；compute 只在 dash 累计距离或 LOD 有明确需求时引入。

**性能声明边界**：以上是顶点/读取数量级和 CPU 职责的源码分析，不是 GPU 时间基准。6N 展开可能比现有 indexed mesh 的 GPU 顶点处理更多；必须在同条件实验中测 GPU timestamp，不能只用 CPU 上传字节下降推断整帧加速。

---

## 5. 验收设计（只设计，不执行）

### 5.1 正确性：与官方 Matplotlib/Agg 对照

固定：

- 官方 Matplotlib 3.11.2 / Agg，独立 `.venv-baseline`；
- 相同输入数据、画布物理像素、DPI、颜色空间、alpha 协议；
- 相同 cap/join/width/AA 设置；
- 相同 frame_id/输入哈希。

用例至少：

1. 普通折线、反向轴；
2. NaN/Inf 断线（x/y/z 各字段；连续 NaN；首/尾 NaN）；
3. 重复点、三连点、零长度段；
4. 尖角：近 0°、近 180° hairpin、正交、miter limit；
5. Butt/Square/Round cap；Miter/Bevel/Round join（按实际支持范围）；
6. 大偏移小跨度（如 `1e12 + 1e-3`）；
7. 深度 zoom（声明支持边界内/边界外）；
8. Resize/DPI 变化；
9. 数据替换、append/truncate；
10. 半透明（如果第二阶段；首版应明确 UNSUPPORTED，不参与 PASS）。

检查：

- 像素/ROI/边缘带；断线不能桥接；端点和 join 不能缺失；
- 与 f64 CPU oracle 比较关键节点屏幕位置；
- 当前 `stroke-gpu-v1` 阈值仍为 null，图像结果只能 REVIEW_REQUIRED；不能声称 PASS。
- 负例：故意缺线、错位、NaN 桥接、全白，确认指标能拒绝。

### 5.2 性能：三种场景分开

| 场景 | 输入/操作 | 关键指标 |
|---|---|---|
| 静态重绘 | 数据/视图不变，连续 draw | CPU active、GPU timestamp、draw calls、submit、frame interval、point upload bytes=0 |
| 缩放平移 | 只改 view uniform | CPU active、GPU、uniform bytes、point upload bytes=0、frame interval |
| 全量更新 | 替换全部点 | CPU scan/upload、point bytes、GPU、frame interval |

记录：

- CPU：update/validate、anchor/local 转换（仅数据变更）、uniform 写入、command encode、`queue.submit` 返回时间；
- GPU：timestamp query 的 vertex/fragment/total；不支持则 N/A；
- 上传字节：points、cumdist、uniform；分配次数；buffer 创建/重建；bind group/pipeline 创建；
- draw calls、instance/vertex 数、submit 次数、queue 深度；
- 显示：acquire/present/显示反馈；Fifo/Immediate/Mailbox 分开；
- 内存：CPU buffer、GPU buffer、峰值 RSS。

### 5.3 公平性

- 同一输入、同一画布物理像素、同一 DPI、同一 width/cap/join、同一 MSAA、同一颜色空间/alpha。
- 显示与读回分开计时；读回只用于导出/正确性测试，不进入显示路径。
- 独立进程、预热、配对/交替顺序、至少 5 轮；串行，不并行抢 GPU。
- **禁止**把 `queue.submit` 返回时间称为 GPU 完成或屏幕显示时间；GPU 用 timestamp，显示用 present/feedback/外部捕获。

### 5.4 防“隐藏 CPU 全量处理”闸门

为 GPU 线路径加诊断计数器（实验/测试专用，不进产品默认路径）：

- `geometry_generate_calls`：视图变化期间必须为 0；
- `point_iterations`：视图变化期间必须为 0（或只与 chunk 数相关）；
- `point_buffer_upload_bytes`：视图变化期间必须为 0；
- `uniform_upload_bytes`：应是小常数；
- `buffer_creations` / `bind_group_creations`：稳态应为 0；
- `readback_calls`：显示路径必须为 0。

如果视图变化时这些计数器不为 0，路线就没有达到“避免重新生成/上传全部几何”的目标，直接判失败，而不是用 FPS 掩盖。

### 5.5 防“精度假通过”闸门

- 大偏移测试必须用 f64 oracle 生成期望屏幕坐标；不能只看截图“看起来对”。
- 记录 anchor、local span、`local_span_px`、估算 f32 误差；超过 0.01 px 的样本必须 FAIL/REVIEW，不允许静默。
- 深度 zoom 必须覆盖“声明支持”和“声明拒绝”两侧；拒绝时返回明确错误/fallback，不能画错。
- 不能把“f64 输入”当作“GPU 精度已解决”；shader 只有 f32。

### 5.6 防“不可独立移植”闸门

- 新 pipeline 必须在**不依赖 pygfx/Python/TS** 的 crate 中编译（本次不执行）；
- WGSL 是静态文件，不经过 pygfx 模板/自动 Varyings；
- bind group layout/uniform 布局在 Rust 侧显式定义；
- 复制/改写 pygfx 代码时保留 BSD 许可；复制 webgpu 代码时保留 MIT；
- 不把 pygfx 的 `LineShader` 作为运行时依赖；
- 代码审查检查：是否偷偷调用 CPU `StrokeGenerator`、是否把点转换放在每帧、是否用 `queue.submit` 冒充 GPU 完成。

---

## 6. 审核关注点：三条硬问题

### 6.1 有没有藏着 CPU 全量处理？

**pygfx 的答案：**

- 普通实线：没有 CPU 逐点三角化；但数据上传 O(N) 只在 dirty 时发生。
- dash + screen/world：**有** CPU O(N) 每次 bake，且每次上传 4N；这是隐藏全量处理。
- loop/NaN：CPU O(N) 扫描，但只在 positions revision 变化时。
- `InstancedLine`：不是逐段 instancing，不改变上述结论。

**GX 的答案必须是：**

- 视图变化 0 次点遍历、0 点上传；
- 数据变化才 O(N)；
- 如果做不到，就不要声称“GPU 折线解决了全量更新”。

### 6.2 精度是否成立？

**pygfx/webgpu 都没有 f64/RTE。** pygfx 的手工 local origin 只是 workaround；webgpu 完全交给用户 clip-space。

**GX 必须自己做：**

- f64 anchor；
- local f32；
- f64 的 `anchor - view_origin`；
- chunk/guard；
- 深度缩放边界和 fallback；
- f64 oracle 验收。

单 anchor 不是万能；如果报告不写 chunk/guard，精度结论不成立。

### 6.3 能否独立移植？

**pygfx 的 `line.wgsl` 不能直接搬。** 它依赖：

- `$$ if` 模板；
- `pygfx.std.wgsl`；
- 自动生成的 `load_*` binding accessors；
- 自动生成的 `Varyings` / `FragmentOutput`；
- `u_stdinfo` / `u_wobject` / 3D 相机矩阵；
- `InstancedLine` 的 instance buffer；
- picking/clipping/colormap 可选路径。

**webgpu 的 WGSL 更容易独立**，但它要求用户给 clip-space，且没有 dash/AA/世界变换；它是“逐段 instancing 库”，不是完整线渲染器。

**GX 的可行路线**：独立写 2D 子集，借算法不借框架；用静态 WGSL、显式 bindings、anchor uniform、CPU run 表。这样才可移植、可审查。

---

## 7. 建议的下一步（不在本次执行）

1. 用户确认首版范围：opaque + Butt/Miter/Bevel + MSAA4 + 无 dash，是否同意。
2. 用户确认精度边界：单 anchor 支持到多少屏幕跨度；深度缩放是拒绝还是 CPU fallback。
3. 在独立实验 crate 做静态 2D 原型（不接产品），先只验证：
   - 6N triangle strip 编译；
   - join/cap 形状；
   - 视图变化 0 点上传；
   - 大偏移坐标与 f64 oracle。
4. 通过后再接 `render/line`；仍不运行正式测试，除非用户授权。
5. dash/alpha/round 作为后续独立任务，不混入首版验收。

---

## 8. 证据索引

### pygfx

- `tmp/gpu-line-research/pygfx/pygfx/renderers/wgpu/wgsl/line.wgsl`
  - 总览/6 顶点：9-15、163-165
  - 变换：145-149、221-241
  - 线宽：288-325
  - cap：389-419、423-487
  - join：518-623、626-662
  - 有限性：70-88
  - loop：182-219、664-681
  - dash：363-379、825-938
  - AA：960-981
  - alpha：1011-1015
- `tmp/gpu-line-research/pygfx/pygfx/renderers/wgpu/shaders/lineshader.py`
  - 绑定：296-366
  - 顶点数/draw：375-389
  - pipeline：368-373
  - dash bake：201-294
  - loop bake：138-199
  - Nx3 检查：313-318
- `tmp/gpu-line-research/pygfx/pygfx/resources/_buffer.py:337-391`
- `tmp/gpu-line-research/pygfx/pygfx/renderers/wgpu/engine/update.py:58-80`
- `tmp/gpu-line-research/pygfx/pygfx/renderers/wgpu/shader/bindings.py:106-160`
- `tmp/gpu-line-research/pygfx/pygfx/renderers/wgpu/shader/resolve.py:220-252`
- `tmp/gpu-line-research/pygfx/pygfx/renderers/wgpu/engine/blender.py:423-453`
- `tmp/gpu-line-research/pygfx/pygfx/renderers/wgpu/wgsl/std.wgsl:46-142`
- `tmp/gpu-line-research/pygfx/pygfx/renderers/wgpu/engine/shared.py:20-29`
- `tmp/gpu-line-research/pygfx/pygfx/objects/_base.py:131-133`
- `tmp/gpu-line-research/pygfx/pygfx/objects/_instanced.py:9-26,33-47,105-109`
- `tmp/gpu-line-research/pygfx/pygfx/materials/_line.py:92-116,249-256`
- `tmp/gpu-line-research/pygfx/docs/aa.rst:88-92`
- `tmp/gpu-line-research/pygfx/tests/renderers/test_line_dashing.py`（未运行）
- `tmp/gpu-line-research/pygfx/examples/validation/validate_line_2d.py:30-52`
- `tmp/gpu-line-research/pygfx/examples/feature_demo/line_basic.py:26-28`

### webgpu-instanced-lines

- `tmp/gpu-line-research/webgpu-instanced-lines/webgpu-instanced-lines.ts`
  - 总览/instance：1-10、436-447
  - uniform：508-527
  - 4 点窗口/getVertex：554-593
  - 无效点：549-552、607-625
  - 像素转换：660-673
  - cap/join：681-957
  - miter/hairpin/bevel：760-795、875-877
  - fragment：997-1061
- `tmp/gpu-line-research/webgpu-instanced-lines/docs/API.md:229-250,273-323`
- `tmp/gpu-line-research/webgpu-instanced-lines/README.md:66-88`
- `tmp/gpu-line-research/webgpu-instanced-lines/examples/basic.ts:14-29`
- `tmp/gpu-line-research/webgpu-instanced-lines/examples/dash.ts:25-60,178-182`
- `tmp/gpu-line-research/webgpu-instanced-lines/test/fixtures/`（仅存在，未运行）

### GX

- `src-core/gx-engine/src/model/line/mod.rs:35-39`
- `src-core/gx-engine/src/solve/transform/mod.rs:34-39,66-79`
- `src-core/gx-engine/src/geometry/stroke/mod.rs:86-90,232-266,272-283`
- `src-core/gx-engine/src/render/mod.rs:1-18,54-66,81-90`
- `docx/02-architecture-and-modules.md`
- `docx/07-line2d-first-module.md`
- `docx/09-stroke-generator.md`
- `docx/05-validation-and-baselines.md`
- `docx/10-unified-acceptance.md`

### 参考页

- https://almarklein.org/line_rendering.html（CC BY 4.0；缓存于 `tmp/gpu-line-research/almarklein-line_rendering.html`）

---

## 9. 最终建议（一句话）

**用 pygfx 的 6 顶点/node 与 SDF 思路做 GX 的 2D 子集，用 webgpu-instanced-lines 的逐段 fan/`lineCoord` 做交叉校验；首版只做 opaque、无 dash、MSAA4、anchor f32 + 单次数据上传，视图变化只改 uniform；精度和 CPU 全量处理必须按本文的闸门单独证明，不能从参考实现“看起来支持”直接推导。**
