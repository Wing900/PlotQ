# GPU 折线模块骨架与旧 CPU/lyon 退出交接

日期：2026-11-11  
状态：**旧 CPU/lyon 产品链路已删除；新 `render/line` CPU prepare 已实现；GPU 绘制与 WGSL 未实现。**  
授权：用户已明确授权删除旧 CPU/lyon 产品路线；本次未运行测试、渲染、图像对照或 benchmark，未 commit/push。

## 1. 实际删除

| 路径/能力 | 处理 |
|---|---|
| `src-core/gx-engine/src/geometry/stroke/` | 删除旧 `StrokeGenerator`、`StrokeMesh`、`StrokeOptions`、`MeshLimits`、旧 Cap/Join、lyon Adapter 与预算 builder |
| `src-core/gx-engine/src/geometry/error.rs` | 删除仅服务旧描边的 `GeometryError` |
| `src-core/gx-engine/src/render/stroke/` | 删除旧 mesh 打包/上传/pipeline 与 `stroke.wgsl` |
| `src-core/gx-engine/Cargo.toml` | 删除 `lyon_tessellation = "=1.0.23"` 与旧 `stroke_contract` test target |
| `tests/unit/stroke.rs` | 删除旧 mesh 专用测试 |
| `experiments/2026-11-10-stroke-comparison/{Cargo.toml,src}` | 删除旧 CPU mesh 诊断可执行 target/source |
| `experiments/2026-11-10-gpu-offscreen/{Cargo.toml,src,analyze.py}` | 删除旧 mesh 离屏/benchmark target、source 与专用分析脚本 |
| `tools/gx-acceptance/src/benchmark.rs` | 删除旧 stroke benchmark 收集器 |
| Cargo workspace | 移除两个旧实验成员；`Cargo.lock` 由 Cargo 正常更新，`lyon*` 条目消失 |

旧实验目录保留说明文件：

- `experiments/2026-11-10-stroke-comparison/README.md`
- `experiments/2026-11-10-gpu-offscreen/README.md`
- 三个旧诊断 README 追加 RETIRED 说明：`draw-readback-split`、`observer-fence`、`wait-paired`

官方 Matplotlib/Agg 参考脚本已迁移到明确位置：

- `experiments/2026-11-11-gpu-line/official_agg_baseline.py`
- `experiments/2026-11-11-gpu-line/official_agg_benchmark.py`
- 新入口说明：`experiments/2026-11-11-gpu-line/README.md`

## 2. 保留

- `model::Line2D`、`LineData`、`Revision`、`LineUpdate` 与 f64 权威数据。
- `geometry::finite_runs` 的 NaN/Inf 分段语义；`geometry` 不再包含描边/mesh。
- `solve::LinearTransform` 的 f64 数学定义；新增只读 `data_origin()`、`data_span()` 访问器与 `PartialEq`。
- `solve::axis`、`Line2D` 回归源码、Surface、离屏、readback、通用 diagnostics 与时间戳设施。
- 历史 `output/`、`reports/`、fixture 输入和旧图像证据；未改写历史结果。

## 3. 新模块

位置：`src-core/gx-engine/src/render/line/`

| 文件 | 内容 |
|---|---|
| `mod.rs` | `LineCapabilities`、`LineSupport`、`LineCap`/`LineJoin`、`LineAppearance`、`LineRenderRequest`、`LineError`、`LineRenderer` |
| `prepare.rs` | `LineView`、`PrepareLimits`、`PreparedLine`、`LinePrecision`、`LinePreparer`；finite-run、f64 anchor、f32 local、data/view 分开失效与精度 guard |
| `resources.rs` | `POINT_STRIDE_BYTES`、`VERTICES_PER_NODE`、`TRIANGLES_PER_NODE`、`LineResourcePlan`、`LineResources`；当前只做容量/Revision 规划，不创建 buffer |
| `pipeline.rs` | 外层拥有的 `LineDrawTarget`、未来 `LineDrawStats`、`encode_draw` 边界 |
| `line.wgsl` | 明确标注未实现的后续静态 2D 展开文件，不含伪 shader |

关键行为：

- CPU 只在 data revision 改变时扫描/编码；view 改变只用缓存的 `max_abs_local` 与 f64 anchor offset 做 O(1) 精度复核。
- `LineRenderer::draw` 校验 cap/join 与 opaque alpha 后返回
  `LineError::DrawNotImplemented`；不 clear、不提交、不返回空白成功。
- `LineDrawTarget` 不含背景色/clear；外层 Surface/离屏负责同一帧的单次 clear 与 present。
- `LineRenderer` 不创建 device/queue，不拥有窗口。
- 无兼容 mesh、无隐藏 CPU fallback、无旧三角化换名保留。

`LineCapabilities::CURRENT` 的真实状态：

```text
CPU finite-run + anchor/local encoding: implemented
GPU draw/pipeline/WGSL:                 not implemented
2D linear/opaque/butt/miter/bevel/MSAA: not implemented
dash/transparency/round/cpu fallback:   unsupported
```

## 4. 入口适配

- `render::RenderOptions` 删除旧 `foreground_srgb8`；背景色保留为外层 target 属性。
- `OffscreenRenderer::draw_line(LineRenderRequest)` 与 `SurfaceRenderer::draw_line(...)` 使用新 line 入口，旧 mesh 参数删除。
- `render/diagnostics/timestamps` 改为 `LineRenderRequest`；当前在 timestamp 写入前返回未实现错误。
- `experiments/gx-window-demo` 改为新 line view/request；首次 `DrawNotImplemented` 打印一次并停止重绘，不每帧刷错误。
- `tools/gx-acceptance` 固定语义命令改为 `line2d_contract` + `axis_ticks_contract`；旧 image/benchmark 构建命令删除。
- `--execute-images` / `--execute-benchmarks` 当前明确返回 unsupported 配置错误，不启动旧 target，不伪造 PASS。
- `acceptance/standards/stroke-gpu-v1.json` 标记 RETIRED；新 GPU line profile 待 WGSL/runner 落地后创建。

## 5. 活跃引用检查

产品、验收工具、测试和实验 Rust 源码中不再有：

- `lyon_tessellation` / `StrokeGenerator` / `StrokeMesh` / `StrokePass` / `GeometryError` 的调用；
- `render::stroke` / `geometry::stroke` 模块；
- `stroke_contract` test target 或旧实验 Cargo target；
- `foreground_srgb8` 或旧 mesh draw 参数。

仍保留的 `lyon`/mesh 字样只出现在：

- 历史 `reports/`、`output/`（未改动）；
- 已退役 `docx/09` 与迁移文档中的删除说明；
- 旧实验 README 的 RETIRED 说明；
- `tmp/` 历史临时材料（非产品依赖）。

## 6. 构建与 lint 实际结果

以下命令本次实际执行，全部成功：

```text
cargo fmt --all -- --check
cargo build --workspace --locked
cargo build -p matplotlib-gx-core --lib --locked
cargo build -p matplotlib-gx-core --lib --features gpu --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

结果：均为 `Finished`，无 warning/error。`cargo tree -p matplotlib-gx-core --locked` 仅显示核心自身；`--features gpu` 仅增加 `pollster`/`wgpu`，无 `lyon`。`Cargo.lock` 中旧 `lyon*` 与 `gx-gpu-offscreen`/`gx-stroke-comparison` 包条目已消失。

## 7. 当前不可用的绘图能力

- 任何 GPU 折线 draw 都不可用；返回
  `GPU line rendering is not implemented (GPU 折线尚未实现); WGSL and pipeline are pending`。
- 无 2D 线性轴、opaque、Butt/Miter/Bevel、MSAA 4x 的实际 GPU 输出。
- 无 dash、透明、Round、逐点颜色/宽度、曲线、clip、完整图表。
- 窗口 demo 会创建窗口/设备并显示“未实现”后暂停；不会持续重绘。
- 离屏 renderer 可创建 target，但在 draw 阶段返回上述错误；不能把 readback 的背景图当作绘制成功。

## 8. 下午 WGSL 的准确接口

- Shader：`src-core/gx-engine/src/render/line/line.wgsl`
- Rust 数据：`PreparedLine::{anchor, points, runs, point_count, max_abs_local}`
- View：`LineView::{transform, scale, anchor_offset, dpi}`
- Style：`LineAppearance { cap, join, miter_limit }`；颜色/宽度来自 `Line2D::style()`
- GPU 边界：`render/line/pipeline.rs::encode_draw(&LineDrawTarget, &PreparedLine, &LineView, LineAppearance)`
- 资源规划：`render/line/resources.rs::LineResources::plan`；`LineRenderer::prepare_and_plan` 在一次调用中返回 `(PrepareOutcome, LineResourcePlan)`。

建议下午按以下顺序接入：

1. 在 `pipeline.rs` 创建 pipeline/bind group layout，读取 `line.wgsl`；不新增 device/queue。
2. 在 `resources.rs` 按 `LineResourcePlan` 创建/复用 points storage 与 uniform；只在 data revision 改变时上传点。
3. view/style 变化只写 uniform；每帧不遍历点。
4. 由外层 `SurfaceRenderer`/`OffscreenRenderer` 创建 render pass 并做一次 clear，再调用 line encode；line 模块不 clear。
5. 首版只接受 Butt + Miter/Bevel + opaque + MSAA 4x；其他能力继续返回 `Unsupported`。

## 9. 未执行验证

明确未执行：

- `cargo test` / `pytest` / 任何测试 target；
- 任何窗口渲染、离屏渲染、PNG 对照、GPU 设备探针；
- 任何 benchmark 或性能/内存测量；
- `cargo accept run/evaluate`。

因此：

- 未证明新 GPU line 管线的图像正确性；
- 未证明性能优于旧 CPU mesh 或官方 Agg；
- 旧 43/43 测试、旧四场景 REVIEW_REQUIRED、旧测速结果都不能用于当前树；
- 本次没有因删除测试而声称通过率或质量提高。

## 10. 后续最小验收

- 先实现 WGSL 与 pipeline，再运行用户授权的 shader 编译/窗口/离屏验证；
- 用 `line2d_contract` + `axis_ticks_contract` 验证保留语义；
- 新建 GPU line profile，冻结输入、阈值与基线后再谈图像/性能 PASS；
- 历史 stroke fixture 可作为输入参考，但不能作为新管线正确性证据。
