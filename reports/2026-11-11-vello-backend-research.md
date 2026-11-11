# Vello 作为 GX 通用 GPU 后端调研

状态：**只读源码调查。未修改产品代码，未运行测试、渲染或测速，未提交 Git。**  
日期：2026-11-11（Asia/Shanghai）  
工作区：`D:/project_2/matplotlib-GX-dev/matplotlib-GX`

## 0. 结论

**不能直接把 Vello compute 采用为 GX 的主 GPU 渲染后端。**

Vello compute 是一个功能很全的通用 2D 渲染器，能省掉大量“形状/曲线/join/cap/裁剪/混合/文字轮廓”的开发；但它的公开渲染模型是：

```text
CPU Scene（编码整个场景）
  → 每次 render 重新 resolve / 打包整个 Encoding
  → queue.write_buffer 上传整个 scene buffer
  → GPU compute 全管线
  → 中间 Rgba8Unorm 纹理
  → TextureBlitter 到 Surface
```

关键问题：

1. **Scene/path 不驻留 GPU。** `Scene` 是 CPU 的 `Encoding`，`render_to_texture` 每次调用都会 `Resolver::resolve` 生成 packed bytes，并 `queue.write_buffer` 上传。静态重绘也会重复打包/上传整个场景。
2. **没有公开的“只更新 transform”路径。** `RenderParams` 只有 base_color/宽高/AA；变换在 `Scene::stroke` 时被编码进 f32 transform stream。缩放/平移需要重建/`append` 场景，或低层修改 Encoding；仍然是全量打包/上传。
3. **线宽、join、cap、dash 都在 path 空间展开后再变换。** 因此线宽会随缩放变化；非均匀缩放会扭曲宽度。它不是 Matplotlib 的屏幕空间线宽。
4. **f64 在进入 Scene 时就被转成 f32。** 坐标、transform、width 都是 f32；没有 f64/RTE/anchor/chunk 方案，大偏移小跨度会丢精度。
5. **`use_cpu=false` 不是“CPU fallback 关闭”的意思。** 它表示 GPU compute 管线；CPU 仍然做 Scene 编码、resolve、打包和上传。`use_cpu=true` 也只是部分阶段走 CPU 参考实现，fine rasterization 仍需要 GPU；它不等于 `vello_cpu`。
6. **compute 输出不能直接写 Surface。** 需要中间 `Rgba8Unorm` 纹理 + `TextureBlitter`；不读回像素，但有额外纹理、全屏 blit、颜色空间/格式状态成本。

因此：

- **A. Vello compute 承担全部渲染**：不适合作为一月窗口的主后端。功能省开发，但数据模型与 GX 的视图更新/精度要求冲突。
- **B. 专用 GPU 折线 + Vello 其余图形**：可行但属于后期混合后端；Vello 部分仍是 CPU 全量 scene 打包/上传，且混合纹理、合成、顺序、颜色/AA 状态成本高。
- **C. 借鉴 pygfx 自建折线渲染**：一月窗口内最稳；能控制点数据驻留、视图变化只改 uniform、f64 anchor 精度，不被 Vello 的 Scene/Encoding 模型绑死。

**推荐：一月窗口做 C；Vello 先不接主路径。**  
Vello 适合留作后续“静态导出/通用曲线/复杂矢量图形”的实验后端，等它提供 scene 驻留/transform-only 或 GX 愿意 fork 时再评估。

---

## 1. 身份与版本

### 1.1 仓库

浅克隆到 `tmp/gpu-line-research/vello/`，已有目录未覆盖；访问日期 2026-11-11。

| 项 | 值 |
|---|---|
| URL | https://github.com/linebender/vello |
| main commit | `6293f3b74498582752c3734888608030dfd8cc0e` |
| main 日期 | 2026-11-10 |
| 最新 release tag | `v0.11.0`，commit `f3000c8d9e7a9c7e6abb09b9587238bf8b4860ff`，2026-10-02 |
| workspace 版本 | 0.11.0 |
| `vello`（compute） | 0.11.0 |
| `vello_encoding` / `vello_shaders` | 0.11.0 |
| `vello_cpu` / `vello_gpu` | 0.3.0 |
| MSRV | Rust 1.89 |
| edition | 2024 |
| wgpu | `30.0.0`（caret） |
| naga | `30.0.0` |
| 许可证 | Apache-2.0 OR MIT；`research/vello_shaders/shader` 与 CPU shader 目录另可选 Unlicense |

[源码] `Cargo.toml:46-50,108-118,144-156`；`research/vello_research/Cargo.toml`；`research/CHANGELOG.md`。

**main 与 release 的区别**：本次读的是 main `6293f3b...`，它已包含 v0.11.0 之后的 Unreleased 改动（例如 blur invert 参数、clip_color 修复）。报告中的 API 行号以 main 为准；如果后续要评估 crates.io `vello 0.11.0`，必须重新核对行号/行为。

GX 使用 `wgpu = "=30.0.1"`；Vello 使用 `wgpu = "30.0.0"`。Cargo 的 caret 规则通常可以把两者解析为 30.0.1，但**没有运行依赖解析/构建验证**；这是一个需要实测的适配点。

### 1.2 AGENTS.md

已读 `vello/AGENTS.md`。要点：LLM 生成的改动必须由人类作者理解、审查；不得自动开 PR/issue/评论；本报告只读，不向上游提交。

---

## 2. 三个 Vello 不是同一个东西

### 2.1 Vello compute：`vello` 0.11.0

- 源码在 `research/vello_research/`。
- 原 compute-centric 渲染器；大部分工作在 GPU compute shaders。
- 上游 README 称其为 **alpha / experimental**，并列出 blur/filter、conflation artifact、GPU memory allocation、glyph caching 等未完成项。
- [源码] `README.md:18-28`；`research/README.md:1-20`；`research/vello_research/README.md:46-54`。

### 2.2 Vello GPU：`vello_gpu` 0.3.0

- Sparse Strips 架构：**CPU 预处理路径/瓦片/strips，GPU 做 rasterization + compositing**。
- 不需要 compute shaders；支持 wgpu 与 WebGL2。
- 可以直接渲染到 Surface，不需要 compute 的中间 storage texture。
- 但 CPU 侧会做 flatten/stroke/tile/strip；视图变换在生成 strips 时已经烘焙，没有 render-time 全局 transform。
- [源码] `vello_gpu/src/lib.rs:8-21,53-88`；`vello_gpu/src/scene.rs:241-267,360-471`；`vello_common/src/strip_generator.rs:119-168`。

### 2.3 Vello CPU：`vello_cpu` 0.3.0

- CPU-only，SIMD/多线程，输出 `Pixmap`。
- 不是 GPU 后端；API 与 compute/gpu 不同。
- [源码] `vello_cpu/README.md`；`vello_cpu/Cargo.toml`。

### 2.4 `use_cpu` 的准确含义

[源码] `research/vello_research/src/lib.rs:375-407`：

- `use_cpu=true` 的文档是“run all stages up to fine rasterization on the CPU”，并明确“不推荐，性能差，主要用于调试”。
- `use_cpu=false` 表示使用 GPU compute shaders；**不是**“不做 CPU 编码/打包”。
- `WgpuEngine` 根据 `use_cpu` 选择 CPU 参考 shader 或 GPU pipeline；`Shader::select` 优先 CPU。[`wgpu_engine.rs:78-87,262-281`]
- `full_shaders` 中只有部分 stage 有 `CpuShaderType::Present`；fine area/MSAA 是 `CpuShaderType::Missing`，即使 `use_cpu=true` 仍走 GPU。[`shaders.rs:102-247`]
- 因此 `use_cpu=true` 不是“无 GPU fallback”，也不是 `vello_cpu`；真正的 CPU-only 是另一个 crate。

---

## 3. compute 的真实执行路径

### 3.1 Scene::stroke 到 Encoding

[源码] `research/vello_research/src/scene.rs:344-437`：

- `Scene::stroke` 常量 `GPU_STROKES = true`（:366-367）。
- `stroke_gpu_inner`（:399-437）：
  - `Transform::from_kurbo(&transform)`，编码 transform（:403-405）；
  - `encode_stroke_style`，编码 width/join/cap/miter（:405）；
  - 无 dash：`encode_shape(shape, false)`（:418）；
  - 有 dash：`peniko::kurbo::dash(...).collect::<Vec<_>>()`，CPU 生成 dashed path elements，再 `encode_path_elements`（:408-435）。

[源码] `research/vello_encoding/src/encoding.rs:26-53`：`Encoding` 是 CPU 的 Vec 流：path_tags、path_data、draw_tags、draw_data、transforms、styles、resources。  
[源码] `Encoding::append`（:93-174）把另一个 Encoding 的所有流复制过来；带 transform 时对每个 transform 做乘法（:164-168）。  
[源码] `Scene::append` 文档明确 “This is an O(N) operation.”（`scene.rs:457-466`）。

### 3.2 坐标在 encode 时变成 f32

[源码] `PathEncoder::path_elements`（`path.rs:660-675`）：

```rust
PathEl::LineTo(p0) => self.line_to(p0.x as f32, p0.y as f32),
```

每个坐标在这里从 f64 转 f32。

[源码] `Transform::from_kurbo`（`research/vello_encoding/src/math.rs:27-33`）：

```rust
let c = transform.as_coeffs().map(|x| x as f32);
```

矩阵和 translation 也转 f32。  
[源码] `Style::from_stroke`（`path.rs:85-109`）：`line_width: stroke.width as f32`，miter limit 转 f16。  

**结论：f64 精度在 Scene 编码阶段就丢失，不是 GPU 侧才丢。**

### 3.3 GPU 侧真正做什么

[源码] `research/vello_shaders/shader/flatten.wgsl:831-922`：

- 每条 path segment 一个 compute invocation；
- 读取 f32 path points 和 f32 transform；
- 对 stroke：
  - `linewidth` 从 style 读 f32（:861）；
  - `offset = 0.5 * linewidth`（:862）；
  - 在 **path 空间** 生成 offset curves（:897-899）；
  - `draw_cap` / `draw_join` 生成 cap/join 线段（:901-907）；
  - 最后 `write_line_with_transform` 才应用 transform（:776-779）。
- 对 fill：offset=0 后 flatten（:910-912）。

[源码] `render.rs:250-508` 的 compute 阶段：

- pathtag_reduce / pathtag_scan
- bbox_clear
- flatten（stroking/flattening）
- draw_reduce / draw_leaf
- clip_reduce / clip_leaf
- binning
- tile_alloc
- path_count_setup / path_count
- backdrop
- coarse
- path_tiling_setup / path_tiling
- fine_area / fine_msaa8 / fine_msaa16（`render.rs:560-617`）

GPU 负责 flatten、stroke expansion、join/cap、bbox、binning/tiling、coarse/fine rasterization、blend。CPU 负责路径编码、样式/transform 编码、资源解析/打包/上传。

### 3.4 每次 render 都 resolve + pack + upload

[源码] `lib.rs:476-517` `render_to_texture`：

```rust
let (recording, target) = render::render_full(scene, &mut self.resolver, ...);
self.engine.run_recording(...);
```

[源码] `render.rs:84-112` `render_full` → `render_encoding_full` → `Render::render_encoding_coarse`：

- `Resolver::resolve(encoding, &mut packed)`（`render.rs:148`）；
- `scene_buf = recording.upload("vello.scene", packed)`（`render.rs:229`）；
- `recording.upload_uniform(config)`（:230-232）；
- 各 stage 创建/复用 buffer，dispatch。

[源码] `resolver.rs:181-191`：`resolve` 总是 `data.clear()`，再按布局复制 path_tags/path_data/draw_tags/draw_data/transforms/styles；没有“scene 未变就跳过”的缓存。  
[源码] `wgpu_engine.rs:399-414`：`Command::Upload` 总是 `queue.write_buffer(&buf, 0, bytes)`。  
[源码] `ResourcePool::get_buf`（:974-1000）按 size/usage/name 复用 GPU buffer，**复用 allocation 不代表内容不重写**；每次 render 仍写整个 scene bytes。  
[源码] `render.rs:505` 在 coarse 后 `recording.free_resource(scene_buf)`；下一帧从 pool 取回，再 `write_buffer`。

**因此：**

- **Scene 可以驻留 CPU、避免每帧重新 `Scene::stroke`**；
- **但 `render_to_texture` 仍会每帧 resolve/pack/upload 完整 scene encoding**；
- **没有公开的 GPU-resident Scene/Path**；
- **没有 scene revision，无法跳过未变更上传**；
- **`Scene::append` 的 transform 也是 O(N) 拷贝**。

### 3.5 视图变化：公开 API 没有 transform-only

[源码] `RenderParams`（`lib.rs:359-371`）只有：

```rust
base_color, width, height, antialiasing_method
```

没有全局 transform。  
[源码] `Scene::stroke` 的 `transform` 参数在编码时写入 `transforms` stream；`Renderer` 不接收视图矩阵。  
[源码] `Scene::append(other, Some(transform))` 会复制整个 encoding，并对每个 transform 乘矩阵（`scene.rs:457-466`；`encoding.rs:164-168`）。  
[源码] 例子 `research/examples/with_winit/src/lib.rs:552-561` 每帧 `scene.reset()` 再 `scene.append(&fragment, Some(transform))`；缩放/平移动画就是这样重建。

低层 `Encoding` 的 `transforms` 是 public 字段，`Scene::encoding_mut()` 可访问；理论上可以原地改一个 transform，再靠自定义 recording 只上传 transform stream。但：

- 这是低层/未设计接口；
- 仍要重新 resolve/pack/upload（公开 Renderer 没有 delta 上传）；
- 线宽是 path 空间，改 transform 会改变屏幕线宽，需重算 width；
- `low_level` 文档明确“not carefully designed”。[`lib.rs:122-136`]

**结论：公开 API 做不到“视图变化只更新变换参数”。**

### 3.6 输出到 Surface

[源码] `lib.rs:462-475`：

- `render_to_texture` 要求目标纹理为 `Rgba8Unorm`，有 `STORAGE_BINDING`；
- 推荐先渲染到中间纹理，再用 `TextureBlitter` blit 到 Surface；
- 直接把 SurfaceTexture 用于 compute 通常不建议，因为 GPU 可能假设 Surface 不会被 compute 写。

[源码] `util.rs:192-213`：`RenderSurface` 的中间纹理是 `Rgba8Unorm`，usage `STORAGE_BINDING | TEXTURE_BINDING`；`TextureBlitter` 再拷贝。  
[源码] `with_winit/src/lib.rs:653-670`：先 `render_to_texture`，再 `blitter.copy`，再 `queue.present`。

**不读回 CPU 像素**是可行的；代价是：

- 额外一张全尺寸 `Rgba8Unorm` 纹理；
- 每帧一次全屏 blit；
- Surface 格式/颜色空间约束；
- 与 GX 现有 `Rgba8UnormSrgb`/`Bgra8UnormSrgb` 的转换需要单独验证。

Vello GPU（Sparse Strips）可以直接渲染到 Surface，没有 compute 的中间纹理，但它的 CPU 预处理模型不同（见 §6）。

---

## 4. 静态重绘 / 缩放 / 样式 / 全量更新分别重建/上传什么

| 场景 | Vello compute 公开 API | Vello GPU（Sparse Strips） |
|---|---|---|
| 静态重绘 | Scene 可保留；每次 `render_to_texture` 仍 resolve/pack 全 Encoding，`queue.write_buffer` 全 scene bytes；GPU 全管线重跑 | Scene 的 strips 可保留；每次 render 仍调度、上传 strips/alphas/paints；GPU 重绘 |
| 缩放/平移 | 无 render-time transform；重建/append Scene（O(N) 拷贝）或低层改 transform；仍全量 pack/upload；线宽/join/cap 随 transform 变 | transform 在生成 strips 时烘焙；必须重建 Scene/strips；CPU flatten/stroke/tile 重新做；再上传 |
| 样式变化 | style 编码在 Scene；改样式需重建/重编码；全量 pack/upload | 改样式需重建/重生成 strips；全量上传 |
| 全量数据更新 | 重建 path、resolve/pack/upload；O(N)；GPU 全管线 | 重建 path、CPU flatten/stroke/tile/strips；O(N)；上传 |
| Resize | `RenderParams` 宽高/AA；输出目标重建；scene 仍全量 pack/upload | `Scene::reset_and_resize/Scene::new`；strips 重建；渲染目标/深度纹理调整 |
| 文字 | `draw_glyphs` 编码 glyph run；resolver 缓存 glyph；每次仍 pack/upload scene；无字形布局 | `glifo`/glyph run；CPU 预处理；缓存实验性；仍上传 |

[源码依据] compute：`lib.rs:476-517`、`render.rs:84-112,148,229`、`resolver.rs:181-191`、`wgpu_engine.rs:399-414`。  
[源码依据] Vello GPU：`vello_gpu/src/scene.rs:360-471`、`strip_generator.rs:119-168`、`render/wgpu/mod.rs:410-447`、`render/wgpu/passes/strip.rs:356-375`。

**关键结论：**

- compute 的“GPU compute”并不意味着点/路径驻留 GPU；
- 它每帧仍做 CPU 全量 scene encoding 打包 + 全量 GPU buffer 写入；
- 静态重绘也不例外；
- `vello_gpu` 的 CPU 预处理更重，但可以把 strips 保留在 CPU 侧，避免每帧重做 flatten/stroke；可是视图变化仍要重建 strips。

---

## 5. 精度、线宽与图元支持

### 5.1 f64 在哪里变 f32

| 位置 | 源码 | 结果 |
|---|---|---|
| path coordinates | `path.rs:660-675` | 每个 point `f64 as f32` |
| transform | `math.rs:27-33` | 矩阵/translation f32 |
| stroke width | `path.rs:85-109` | `line_width: f32` |
| miter limit | `path.rs:105` | f16 |
| GPU transform | `flatten.wgsl:646-660` | f32 读回并应用 |
| GPU offset | `flatten.wgsl:861-899` | f32 path-space offset |

**没有** f64 shader、RTE、origin rebasing、anchor/chunk 支持。

### 5.2 大偏移、小跨度、深度缩放

- 大偏移：在 `Scene::stroke` 编码时就已经 f32 量化；之后再怎么 GPU 变换都救不回来。
- 用户可手工把路径坐标减去一个 origin 再编码，但 transform translation 仍是 f32；且视图变化要重建 Scene。
- 深度缩放：没有按视图选择 anchor/chunk；路径在 view 变化时必须重建或重写 transform；没有 RTE。
- 结论：**Vello 不解决 GX 的大偏移/小跨度精度问题**；GX 若采用，必须在 Scene 之外建立自己的 f64→局部 f32 管线，并且接受视图变化重建/上传。

### 5.3 线宽、join、cap：path 空间，随 transform 变

[源码] `flatten.wgsl:860-907`：

```wgsl
let linewidth = bitcast<f32>(scene[style_base + style_ix + 1u]);
let offset = 0.5 * linewidth;
...
flatten_euler(pts, ..., offset, ...);
...
draw_join(...);
```

然后 `write_line_with_transform` 才把生成的线 soup 应用 transform（:776-779）。

因此：

- 线宽是 path/geometry 空间单位，不是屏幕像素；
- 缩放时线宽随 transform 缩放；
- 非均匀 transform 会让线宽各向异性；
- cap/join/dash 的几何也随 transform 缩放/变形；
- 要模拟 Matplotlib 的固定屏幕线宽，必须在每次视图变化时改 `Stroke.width` 并重建/重编码 Scene，仍然全量上传。

这对 GX 是硬语义差异，不是小适配。

### 5.4 NaN / Inf

[源码] compute：

- `Scene` 顶部 TODO 还写着 “What happens when we pass a transform matrix with NaN values?”（`scene.rs:29-32`）。
- `PathEncoder` 不拒绝 NaN；`flatten.wgsl` 没有 `is_finite`/NaN 检查（搜索 `research/vello_shaders/shader` 没有对应处理）。
- 因此 NaN/Inf 的行为**没有明确契约**；可能污染 bbox/atomic、产生退化几何或未定义像素。**待验证，不能依赖。**

[源码] Vello GPU：

- `flatten::fill` 只要路径中检测到 NaN，就 `warn!` 并清空整个 `line_buf`（`vello_common/src/flatten.rs:211-216`）。
- 这会把整条路径丢弃，而不是 GX 需要的“按 NaN 分段、保留前后段”。

结论：GX 必须在进入 Vello 之前自己按 finite run 切分，不能把 NaN 交给 Vello。

### 5.5 Dash

[源码] compute：

- `Scene::stroke` 在 dash pattern 非空时用 `peniko::kurbo::dash(...).collect::<Vec<_>>()`（`scene.rs:408-435`）。
- 这是 CPU 路径切分 + allocation，不是 GPU 累计距离。
- dash 在 path 空间切分；transform 应用后 dash 屏幕长度随缩放变化。
- 没有 render-time dash phase/transform-only 更新。

[源码] Vello GPU：

- `kurbo::stroke_with`/`flatten::stroke` 在 CPU 展开 stroke；dash 同样在 CPU 路径处理。
- `vello_gpu` 没有 screen-space dash 参数。

### 5.6 透明度、自交、连接处覆盖

[源码] compute 的 fine rasterizer 是 coverage/winding 架构，支持 blend/layer/alpha；它比 pygfx 的 fragment line shader 更接近“每个 path 一次 coverage 合成”。  
但**没有专门的自交处理 API**；`Scene::push_layer` 支持混合/alpha，`push_clip_layer` 还有已知限制（blend layers 在 clip layer 内不正确，`scene.rs:161-174` 引用 #1198）。  
透明度/自交/AA 与 Agg 是否一致**未验证**；不能推定像素一致。

Vello GPU 的已知限制更明确：mask layers、复杂 filter、部分 non-isolated blend 会 panic；见 `vello_gpu/README.md:83-99`。

### 5.7 裁剪、文字、曲线

- 裁剪：compute 支持 `push_layer`/`push_clip_layer`；矩形/路径/描边 clip；但 clip/blend 交互有限制；Vello GPU 支持 clip rect/path，但部分 layer/blend 仍有限制。
- 文字：compute 的 `Scene::draw_glyphs` 接受 glyph run（glyph id + position + font），用 `skrifa` 取 outline/COLR/bitmap；**不做文本 shaping/layout**，默认 `hint=false`；glyph caching 仍是 TODO（上游 README）。GX 的轴标签、字体回退、Mathtext、文本度量仍需自己做。
- 曲线：compute/GPU 都支持 Bézier；这是 Vello 相对自建折线的长期优势。
- 多线/坐标轴/文字：`Scene` 是扁平命令流，可按顺序放多个 line/fill/glyph；但 GX 仍要自己构建场景、zorder、clip、文本布局；没有 retained scene graph。

---

## 6. Vello GPU（Sparse Strips）补充

如果你考虑“通用 GPU 后端”，不能只看 compute；`vello_gpu` 是当前生产方向。

[源码] `vello_gpu/src/lib.rs:8-21`：CPU processes paths/tiles/schedules sparse strips；GPU rasterizes/composites；compact strip representation limits data transfer。  
[源码] `vello_gpu/src/scene.rs:241-267`：`Scene` 持有 `StripStorage`、recorder、viewport；`stroke_path` 在调用时调用 `StripGenerator::generate_stroked_path`（:434-471），CPU 立即做 flatten/stroke/tile/strips。  
[源码] `vello_common/src/strip_generator.rs:145-168`：`generate_stroked_path` → `flatten::stroke` → tiles → strips。  
[源码] `vello_common/src/flatten.rs:221-247`：`stroke_with` 在 CPU 展开 stroke；输出 f32。
[源码] `vello_common/src/flatten_simd.rs:222-232`：曲线相对起点 flatten，以缓解大坐标精度；但输出仍是 f32。
[源码] `vello_gpu/src/render/wgpu/mod.rs:256-311,394-480`：`Renderer::render` 直接记录到目标 view；`ScenePreparer::prepare` 重新调度，`resources.prepare` 上传 alphas/paints，`strips_arena` 上传 strips。
[源码] `vello_gpu/examples/wgpu_webgpu/src/lib.rs:225-270`：每帧 `scene.reset()`、重建 scene、直接渲染到 SurfaceTexture；没有 blit/readback。

因此：

- Vello GPU 可直接写 Surface，不需要 compute 中间纹理/blit；
- 但视图变化需要重建 Scene/strips，CPU flatten/stroke/tile 是 O(N)；
- 静态重绘可保留 strips，但每次 render 仍会上传 strips/alphas/paints；
- 线宽同样在 path 空间展开后变换；
- 没有 transform-only；
- 对 GX 的“视图变化 CPU 不逐点、点不重传”同样不满足。

---

## 7. 与 GX 的适配成本

### 7.1 wgpu / 颜色 / AA

- Vello 30.0.0 vs GX `=30.0.1`：大概率可合并，但需构建验证；未运行。
- Vello compute 输出 `Rgba8Unorm`、unpremultiplied RGBA8；GX 当前目标是 `Rgba8UnormSrgb`/`Bgra8UnormSrgb`，且 CPU shader 输出线性色。需要中间纹理 + blit + 明确 sRGB/linear 转换；不能直接复用现有 SurfaceRenderer。
- Vello compute 的 AA 是 `AaConfig::Area/Msaa8/Msaa16` 的 compute/coverage 方案，不是 GX 的硬件 MSAA4。切换会改变边缘/半透明结果，不能假定与 Agg 一致。
- `RendererOptions.antialiasing_support` 决定编译哪些 variants；启动时 shader 编译成本需要计入。
- `TextureBlitter`/Surface 格式、alpha mode、color space 需要单独验证。

### 7.2 资源生命周期

- Vello compute `Renderer` 拥有 engine、pipeline、buffer pool、image/glyph cache；`Scene` 是 CPU 对象。
- 每次 render 从 pool 复用 buffers，但重写 scene bytes；没有 per-scene GPU lease。
- Resize 需要重建中间目标/Surface；Vello `util::RenderSurface` 管理 target texture/blitter；GX 当前 `SurfaceRenderer` 管理自己的 swapchain/pipeline。
- 文字/图像 atlas 缓存是 Vello 的；GX 的资源预算/释放策略需要重新映射。
- `vello_gpu` 的资源生命周期 API 上游自己都说“suboptimal”；部分失败 panic。

### 7.3 是否需要 fork / 不稳定内部接口

**如果接受每帧全量 Scene 打包/上传**：不需要 fork，直接用 `vello::Renderer` 即可；但这已经违反 GX 的视图更新目标。

**如果要求视图变化不逐点、不重传点数据**：需要改 Vello 内部：

1. 持久化 GPU scene/path buffer，按 scene revision 缓存 packed bytes；
2. 增加全局 transform uniform，并在 flatten/bbox/tiling 阶段应用，而不重建 path；
3. 支持 transform/style dirty range 上传；
4. 把线宽从 path 空间改成屏幕空间（至少 2D 轴对齐/非均匀缩放）；
5. NaN 分段、dash/width/文本布局；
6. 颜色/Surface/AA 适配。

这会触及 `Scene`、`Encoding`、`Resolver`、`Render`、`WgpuEngine`、`flatten/bbox/tiling` shaders，且 compute renderer 本身在 `research/`、alpha 状态。工作量不是“接一个 crate”，而是维护一个 fork；一月窗口不现实。

`low_level` 暴露 `Recording`、`Render`、`Encoding`，但 `WgpuEngine` 私有，文档说 API 未仔细设计；不能作为稳定替代。[`lib.rs:122-136`]

### 7.4 与 Agg 的潜在差异

- AA：Area/MSAA compute vs Agg scanline/coverage；边缘和细线不同。
- 线宽：path-space vs Agg points/screen-space；缩放/非均匀变换不同。
- 文本：Vello glyph outline/bitmap + 默认无 hinting；Agg/FreeType hinting、字体回退、Mathtext 不同。
- dash：CPU path 切分 + path-space 长度；Agg dash phase/joins 可能不同。
- 颜色/Alpha：Vello `Rgba8Unorm` unpremultiplied vs GX sRGB target；需要显式转换。
- 自交/透明重叠：coverage 模型不同；不能推定像素一致。
- blur/filter/conflation：compute README 明确未完成。
- **结论：任何图像对照必须 REVIEW_REQUIRED，禁止假定像素一致。**

---

## 8. A/B/C 架构比较

| 维度 | A. Vello compute 全包 | B. 专用折线 + Vello 其余 | C. 借鉴 pygfx 自建 |
|---|---|---|---|
| 图形覆盖 | 最广：形状/曲线/文字/裁剪/混合/渐变/图片 | Vello 覆盖非线图形；折线自建 | 首版只折线；轴/文字另做 |
| 开发量 | 接 Scene/文本布局/颜色/Surface/精度/验证；看似省图形算法，实际集成大 | 两套后端 + 合成/顺序/裁剪/颜色/AA；最大 | 折线 shader/join/cap/AA/anchor；中等，可控 |
| 长期维护 | 依赖 alpha compute；易受上游 API 变动；fork 风险 | 两套栈；状态/合成长期复杂 | 自持折线，依赖小；后续补文字/曲线 |
| 视图变化 CPU | 全 scene pack/upload；无 transform-only | Vello 部分全 scene；折线部分可 O(1) uniform | 折线 O(1) uniform；点不重传 |
| 数据驻留 | Scene CPU；GPU 仅 transient buffers | 折线可驻留；Vello 不驻留 | 折线点 buffer 驻留 |
| 精度 | encode 时 f32；无 RTE | Vello 部分 f32；折线可 anchor | f64 anchor + f32 local，可控 |
| 顺序/裁剪/混合 | 内建，但语义与 Matplotlib 不同 | 跨后端最复杂 | 首版简单 opaque；后续按需 |
| 性能未知项 | CPU pack/upload、compute 全管线、blit；全部待验证 | 两套 GPU 管线 + 合成；未知更多 | 6N 顶点 vs indexed mesh；待验证 |
| 一月窗口 | 不适合 | 不适合作为首版 | **最合适** |

### 推荐

**一月窗口：C。**

理由：

1. GX 的核心需求不是“能画所有 2D”，而是“折线在视图变化时不 CPU 逐点、不重传数据、精度可控”。Vello compute 的公开模型恰好在这三点上不满足。
2. Vello 的通用图形能力是真的，但它不替 GX 做 Matplotlib 文本布局/字体回退/Mathtext，也不替 GX 做 f64 精度和屏幕线宽。
3. B 的混合后端会把“Vello 的 scene 全量上传”和“自建折线的数据驻留”混在一起，还要处理中间纹理、合成、顺序、颜色/AA；一月内风险最高。
4. C 可以先用 pygfx 研究的 6 顶点/node 思路，把折线做对；轴/刻度继续走现有 CPU solve；文字作为下一阶段。后续如果需要通用曲线/静态导出，再把 Vello 作为**独立实验后端**，不混主路径。

**Vello 的合理定位：**

- 后续“静态导出/复杂矢量图形/曲线”实验后端；
- 或者等 Vello GPU/Compute 提供 retained scene/transform-only/GPU path cache 后重新评估；
- 不是现在的主窗口渲染后端。

---

## 9. 下一步最小验证（不要接产品）

只做一个独立、最小、可判死的 Vello compute 探针：

1. **静态重绘上传字节**  
   建一个 16k 点 Scene，保持 Scene 不变，连续 `render_to_texture` 300 次。  
   在 `Resolver::resolve` 后记录 `packed.len()`，在 `Command::Upload`/`queue.write_buffer` 处记录 scene bytes。  
   **预期（源码推断）**：每帧仍上传完整 scene；若不是，源码理解有误，需回查。

2. **transform-only**  
   尝试只用公开 API 改视图：`Scene::append(fragment, Some(transform))`、`Scene::encoding_mut().transforms`、`RenderParams`。  
   记录 CPU 时间、复制字节、上传字节。  
   **预期**：没有公开 transform-only；append O(N)；仍全量 pack/upload。

3. **线宽语义**  
   同一条线在 scale=1/2/4 下渲染，测像素宽度。  
   **预期（源码）**：线宽随 transform 缩放；与 Matplotlib 固定屏幕线宽不同。

4. **大偏移/小跨度**  
   输入 `1e12 + [0, 1e-3]` 级别坐标，比较 f64 oracle 的屏幕位置与 Vello 输出。  
   **预期**：encode f32 后丢精度；除非外部先做 anchor，且视图变化重建。

5. **NaN/dash/text 冒烟**  
   NaN 断线、dash、一个 glyph run；只记录行为/错误/像素，不判 PASS。

6. **Surface/颜色**  
   compute 输出 `Rgba8Unorm` → `TextureBlitter` → sRGB Surface；外部截屏验证，不 CPU readback。  
   记录中间纹理、blit、颜色空间差异。

这些验证不需要改 GX 产品代码；应放在独立实验 crate。若第 1、2、3、4 项符合源码预期，A 路线基本可以判死；若不符合，说明我们对 Vello 的理解需要修正。

---

## 10. 公平对照设计（不执行）

### 10.1 正确性

- 官方 Matplotlib 3.11.2/Agg，固定输入/画布/DPI/颜色/Alpha。
- case：NaN 断线、尖角、端点 cap、dash、透明、自交、大偏移、文字、裁剪、Resize。
- A/B/C 相同输入；Vello AA 与 GX MSAA 不是同一算法，图像差异要单列，不能直接判“实现错误”。
- 当前 GX 阈值仍为 null；图像结果只能 REVIEW_REQUIRED，不能声称 PASS。

### 10.2 性能

- 场景：静态重绘、缩放平移、全量更新、样式变化。
- 分别记录：
  - CPU：Scene build、resolve/pack、upload、encode/submit；
  - GPU：timestamp query；
  - 上传字节：scene bytes、points、strips、alphas、paints、uniform；
  - 分配/复用：buffer 创建、pool 命中、bind group/pipeline 创建；
  - draw/dispatch/submit 次数；
  - 显示：acquire/present/blit；读回单独计。
- **禁止**把 `queue.submit` 返回时间称为 GPU 完成或屏幕显示时间。
- 同画布、DPI、颜色、线宽、AA 设置；Vello 与 GX 的 AA 无法完全同算法，需记录差异。
- 独立进程、预热、配对/交替、至少 5 轮，串行。

### 10.3 防“全量编码/上传”闸门

- 静态重绘时：scene packed bytes、scene upload bytes 应为 0（如果声称有缓存）。
- 视图变化时：scene build/point iteration/point upload 应为 0，只允许 transform/uniform。
- 若 Vello 路线无法做到，直接判“不满足 GX 要求”，不要用 GPU FPS 掩盖。
- 记录 `Scene::append`/`reset` 调用次数；记录 `queue.write_buffer` 总字节。

---

## 11. 最终回答

### 能否直接采用 Vello？

**不能作为 GX 主 GPU 后端直接采用。**  
可以作为静态导出/通用矢量图形的后续实验后端；compute 是 alpha/experimental，Vello GPU 仍 CPU 预处理且有已知 panic/限制。

### 能否满足视图变化时 CPU 不逐点处理、点数据不重传？

**公开 API 不能。**

- compute：Scene 是 CPU Encoding；每次 render resolve/pack/upload 全 scene；没有 transform-only；`Scene::append` O(N)；静态重绘也全量上传。
- Vello GPU：transform 烘焙进 strips；视图变化重建 Scene/strips；每次 render 上传 strips/paints/alphas。
- 只有 fork/低层持久化 scene + transform uniform + 增量上传才可能；不是现成能力。

### 哪些要求需要改造，改造有多大？

- 持久 GPU scene/path buffer + revision/dirty range；
- 全局 transform uniform，避免重建 path；
- 屏幕空间线宽/join/cap/dash；
- f64 anchor/chunk 精度；
- NaN 分段；
- 文本布局/shaping/字体回退；
- 颜色/Surface/AA/混合；
- 资源生命周期/缓存预算。

这会改 Vello 的 Scene/Encoding/Resolver/Render/WgpuEngine 和多个 compute shaders；属于 fork 级改造，不是一月集成。

### 下一步最小验证

先做独立 Vello compute 探针，量：

1. 不变 Scene 每帧 scene packed/upload bytes；
2. 视图变化是否有 transform-only；
3. 线宽是否随 transform 缩放；
4. 大偏移小跨度是否丢精度；
5. Surface/颜色/AA 差异。

**在这些数字出来之前，所有性能结论都是待验证。**

---

## 12. 证据索引

### Vello compute

- `tmp/gpu-line-research/vello/README.md:18-28`
- `ARCHITECTURE.md:20-35`
- `research/vello_research/README.md:46-54`
- `research/vello_research/src/lib.rs:359-371`（RenderParams）
- `lib.rs:375-421`（use_cpu/default）
- `lib.rs:476-517`（render_to_texture）
- `lib.rs:462-475`（Rgba8Unorm + blitter）
- `research/vello_research/src/scene.rs:29-32`（NaN TODO）
- `scene.rs:344-437`（stroke / GPU_STROKES / dash）
- `scene.rs:457-466`（append O(N)）
- `scene.rs:85-187`（clip/layer）
- `research/vello_encoding/src/encoding.rs:26-53,93-174,197-230`
- `research/vello_encoding/src/path.rs:10-34,85-109,426-709,743-759`
- `research/vello_encoding/src/math.rs:12-33,75-77`
- `research/vello_encoding/src/resolve.rs:107-153,181-191`
- `research/vello_research/src/render.rs:84-112,135-229,250-508,560-629`
- `research/vello_research/src/wgpu_engine.rs:78-87,262-281,399-427,974-1000`
- `research/vello_research/src/shaders.rs:102-247`
- `research/vello_shaders/shader/flatten.wgsl:523-631,646-660,776-779,831-922`
- `research/vello_shaders/shader/fine.wgsl:44,1409`
- `research/vello_research/src/util.rs:192-213,223-230`

### Vello GPU

- `tmp/gpu-line-research/vello/vello_gpu/README.md:83-99`
- `vello_gpu/src/lib.rs:8-21,53-88`
- `vello_gpu/src/scene.rs:241-267,360-471,925-930`
- `vello_gpu/src/render/wgpu/mod.rs:256-311,394-480`
- `vello_gpu/examples/wgpu_webgpu/src/lib.rs:225-270`
- `vello_common/src/strip_generator.rs:119-168`
- `vello_common/src/flatten.rs:211-216,221-247`
- `vello_common/src/flatten_simd.rs:222-232`

### 身份/版本

- `tmp/gpu-line-research/vello/Cargo.toml:46-50,108-118,144-156`
- `research/vello_research/Cargo.toml`
- `vello_cpu/Cargo.toml`
- `vello_gpu/Cargo.toml`
- `research/CHANGELOG.md`
- `LICENSE-APACHE`, `LICENSE-MIT`

### 前一份研究

- `reports/2026-11-11-gpu-line-research.md`（pygfx/webgpu-instanced-lines 折线路线）
