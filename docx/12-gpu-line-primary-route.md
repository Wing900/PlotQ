# GPU 折线主路线与 lyon 退出计划

2026-11-12 第四轮集成：`draw/frame` 统一 slot、Line/Path 顺序和 resolved clip；`experimental-composite` 下已有 `LineCoverageSource` 逐 slot 适配器，把实线/Round/Dash/Curve 的 resident geometry 接到 `TransparentFrameExecutor`，并增加显式实验入口 `OffscreenRenderer::draw_frame_composite` / `export_composite_scene` 与 `SurfaceRenderer::draw_frame_composite`。普通 opaque 入口与单 pass 快路径保持不变，窗口显示不读回像素；首次 Dash 的 coverage pipeline 更新已定义。状态为**已实现、已编译、未运行**：透明帧仍未 GPU 验证，C03/C04 尚未验收，本轮只做 check/clippy/fmt 与 Python 静态语法检查。详见 本轮集成交接（历史记录已归档：`reports/2026-11-12-c04-integration-ds.md`）；第二轮集成（历史记录已归档：`reports/2026-11-12-c04-integration-review.md`） 保留历史。

**整合补充：Round fan 与无读回等待已合入同一代码树并完成 2026-11-11 最终复验。内部 Round join 使用外侧半圆扇区加内侧 join 三角；cap 保留完整圆盘。最终 `185313` 运行工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN；24 帧无硬失败。cap stride 已固定为 `3*N`，join stride 为 `3*ceil(N/2)+3`，CPU draw range、WGSL 解码和资源统计共用 `round_geometry.rs`。半圆 cap 与合并 cap draw 没有稳定整帧收益，已撤销。历史报告保留其原始算法和结果；最终证据见 stride 修复与优化结论（历史记录已归档：`reports/2026-11-11-round-cap-stride-verification.md`）。**

决定日期：2026-11-11。来源：用户明确选择 GPU 计算折线，停止 CPU/lyon 三角化路线。状态：旧 CPU/lyon 产品链路已实际删除；`render/line/` 的首版 2D GPU 折线已实现：CPU prepare、静态 WGSL、Surface/离屏同帧接入、Butt/Square/Round cap、Miter/Bevel/Round join、MSAA target。Square 复用 segment strip 端点截面，不增加顶点/draw。真实 DX12 shader/pipeline 创建、23 帧 Agg 图像对照、窗口显示、typed rejection 与三组性能已执行；2026-11-11 C03 基础版收尾最终运行 `152403` 的五闸门为工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN，整体 REVIEW_REQUIRED（exit 2）。矩形绘图区裁剪归 C04，本轮未实现；Round cap/join 已实现并建立 `gpu-line-round-v1` 独立标准与证据；Square cap 已实现并建立 `gpu-line-square-v1` 独立标准与证据，专项运行工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN。验证交接见 C03 基础版收尾（历史记录已归档：`reports/2026-11-11-gpu-line-c03-closure.md`）、Square cap（历史记录已归档：`reports/2026-11-11-gpu-line-square-cap.md`）、Round cap/join（历史记录已归档：`reports/2026-11-11-gpu-line-round-cap-join.md`）、GPU 折线首版验证（历史记录已归档：`reports/2026-11-11-gpu-line-validation.md`） 与 统一验收首轮（历史记录已归档：`reports/2026-11-11-gpu-line-unified-acceptance-run.md`）。

## 1. 来源与工作区

```text
matplotlib-GX-dev/
├── matplotlib/       # 官方源码，CPU/Agg 正确性参考
├── pygfx/            # GPU 算法源码参考，独立 Git 仓库，只读
└── matplotlib-GX/    # PlotQ 产品、实验与证据
```

pygfx 从 `matplotlib-GX/tmp/gpu-line-research/pygfx/` 移到工作区同级，完整保留 Git 元数据。固定参考 commit：`ef3907c3c7e8767b9028318b0be8cde63358ea9e`，BSD-2-Clause。旧研究报告中的路径为历史位置；按相同仓库内路径在新位置查找。不复制 Python 框架作为产品运行依赖，不增加指向参考 checkout 的 Cargo/path 依赖。移植源码须同时保留许可证、版权声明和修改说明，随实际移植进入版本管理；报告引用作者文章时单独遵守文章许可。

## 2. 目标执行边界

- CPU 保留 f64 权威输入、Revision、事件、刻度、布局和资源调度。
- 仅数据改变时，CPU 扫描有限 run、选择 anchor、编码 local 点并上传。现有 model 仅支持全量替换，不虚构 append/脏区间 API。
- GPU 从驻留 storage 点读取邻接数据，完成坐标变换、线宽、Join/Cap 展开及光栅化。参考 pygfx 的每节点 6 虚拟顶点方案；PlotQ 用 segment/join 两条 strip，每 strip 6 顶点/node，合计 12N 顶点、每 run 2 draw。独立实现静态 WGSL。
- 支持范围内的静态重绘、平移、缩放、Resize/DPI 变化不做 CPU 全点变换、三角化或点上传。按 line/chunk 更新少量参数，另记录 chunk/run 数和调度成本。
- 普通显示只走 GPU Surface；离屏和按需读回复用既有设施。官方 Agg 继续独立 CPU 出图，作为图像参考。
- 不建设自动 CPU 几何 fallback；不支持的能力、超出精度预算和设备限制均显式报错。

## 3. 模块与依赖

```text
model/line/              保留：权威数据与提交
solve/axis/              保留：刻度与标签
solve/transform/         保留：f64 数学定义、view 参数与参考计算
render/primitives/stroke/  （2026-11-15 自 render/line 迁入，目录内布局不变）
  mod.rs                   声明与公开 re-export
  types.rs / error.rs      请求、样式、能力矩阵与错误
  renderer.rs              驻留对象与 prepare/compute/draw 帧调度
  renderer/diagnostics.rs   显式状态/点读回，与普通显示分离
  draw_ranges.rs           精确 draw range
  prepare.rs               Line2D 分段、anchor/local、精度
  resources/
    mod.rs                 实线更新、Revision 缓存
    plan.rs                容量与 draw 成本
    buffers.rs             Buffer、bind group、容量增长
    encoding.rs            上传字节 ABI
  pipeline.rs              帧计划与实线 pipeline
  round_geometry.rs        共享 stride 与弦高数学
  line.wgsl                GPU segment/join/Round 展开
  dash/
    mod.rs                 参数、单位、相位与容量规则
    cache.rs               resident/pending 转换
    resources.rs           更新、compute 与 draw 调度
    pipeline.rs            Dash pipeline
    buffers.rs             Buffer 与 bind group
    encoding.rs            pattern/run/uniform 编码
    dash.wgsl / dash_render.wgsl
  curve/
    mod.rs / types.rs      公开契约、容差、上限
    prepare/
      mod.rs               PreparedCurve 私有状态与缓存
      topology.rs          子路径、ClosePath 与命令编码
      bounds.rs            容量 bound（CPU，无细分）
      precision.rs         anchor/local 精度
      tests.rs             准备逻辑回归源码
    resources.rs           曲线驻留缓存与 compute/draw 调度
    pipeline.rs            count→scan→emit→args pipeline
    buffers.rs             容量增长与 bind group
    encoding.rs            命令/参数字节 ABI
    flatten.wgsl           GPU 曲线细分
  tests.rs                 帧代号、draw range 等回归源码
render/line/                 已迁移为 render/primitives/stroke/（见 24 号文档）；结构：
  mod.rs                   声明与公开 re-export
  types.rs / error.rs      请求、样式、能力矩阵与错误
  renderer.rs              驻留对象与 prepare/compute/draw 帧调度
  renderer/diagnostics.rs   显式状态/点读回，与普通显示分离
  draw_ranges.rs           精确 draw range
  prepare.rs               Line2D 分段、anchor/local、精度
  resources/、pipeline.rs、round_geometry.rs、line.wgsl、dash/、curve/、instanced/、frame.rs、depth.rs
render/core/                 目标契约、共享 arena、帧上传、诊断（无 render 内依赖）
render/backends/             offscreen/surface 帧协调与唯一 queue.submit、readback
render/depth/                有序深度路线
render/surface/              迁移为 render/backends/surface/
render/offscreen/            迁移为 render/backends/offscreen/
render/readback/             迁移为 render/backends/readback/
render/diagnostics/          保留并适配：CPU/GPU 计时与工作量
```

数据准备不创建窗口或发起 present。绘制管线接受外层提供的目标，在同一帧中与其他图元共享编码和有序合成，禁止为每条线单独 clear 画面。solve 不引入 wgpu。实验调用正式模块，产品不依赖实验。无需预先创建没有实现的 Rust 空模块。

### 当前已落实接口

```text
model::Line2D (f64 authority)
  + LineView { LinearTransform, dpi }
  + LineAppearance { cap, join, miter_limit }
        ↓
LinePreparer::prepare(line, view)
  -> PrepareOutcome { prepared, data_changed, view_changed }
  -> PreparedLine { f64 anchor, f32 local points, runs, max_abs_local }
        ↓
LineRenderer::prepare_frame(device, queue, target, requests)
  -> LineFramePlan { items, stats }；点/run-id 必要时上传
        ↓
LineRenderer::encode(&existing_pass, &plan)
  -> segment/join triangle-strip draw；外层 pass 已 clear
```

外层 target 提供共享 device/queue、render pass、MSAA target/resolve view 和单次 clear；line 模块不 clear、不 present、不读回。GPU 编码入口为 `LineRenderer::prepare_frame` + `LineRenderer::encode`，shader 文件为 `render/line/line.wgsl`。能力矩阵 `LineCapabilities::CURRENT` 标记 2D/opaque/Butt/Square/Round/Miter/Bevel/MSAA4 与 dash pattern/offset/GPU phase scan 已实现；默认 `LineRenderer` 仍拒绝半透明，透明只由 `experimental-composite` 的显式 Offscreen/Surface 入口提供且未 GPU 验证；CPU fallback 不支持。Dash 走独立 `LineDash` 请求、资源与 pipeline，实线不进入。Square 在屏幕空间沿线段方向把 run 首/末截面各外移半宽，复用现有 6N vertex strip，不增加 draw。Round 使用 triangle-list 圆盘 fan；密集折线的实测成本单独报告。

缓存不变量：`LinePreparer` 绑定单个 `LineId`，身份变化时清空并重建；`LineFramePlan` 携带准备时的单调 `frame_id`，`encode` 拒绝已被新 prepare 取代的旧计划，`remove_line`/`clear` 也使旧计划失效。每条 run 两条 strip，合计 12N 顶点、2 draw/run。

### 曲线（C03 下一项）

`model::Path2D` 与 `Line2D` 并列：`PathId`、`PathData`、`PathCommand`（`MoveTo`/`LineTo`/`QuadTo`/`CubicTo`/`ClosePath`）、`PathRevisions` 与 `PathUpdate` 复用既有 Revision 语义，数据与样式分别可提交。`ClosePath` 表示闭合子路径：末点连回子路径起点，接缝用 join 不用 cap；填充、裁剪与透明不在范围内。

```text
Path2D (f64, 多 open subpath)
  + LineView + LineAppearance + CurveTolerance + CurveLimits
        ↓
CurvePreparer::prepare(path, view, appearance, tolerance, limits)
  -> PreparedCurve { anchor, anchor-local f32 cubics, per-command leaf bound,
                     cap points, run count, precision }
        ↓
LineRenderer::prepare_frame_with_paths(device, queue, target, lines, paths)
  -> 命令/点/cap buffer 按分项 Revision 上传；展开失效时标记 compute
        ↓
LineRenderer::encode_compute(&plan)    // count → exclusive scan → emit
LineRenderer::encode(&pass, &plan)     // 复用 segment/join/cap pipeline，indirect draw
```

- **GPU 展开**：`LineTo` 写成退化三次曲线（`p1=p0, p2=p3`），`QuadTo` 在 CPU 转三次。count pass 以屏幕空间 flatness 判据决定每条命令的叶节点数，scan pass 给出基址，emit pass 精确复现同一判定后写出常驻折线；无原子写、无乱序点、无固定采样数。四条 indirect 记录（含 round cap）都由同一份 counts 与参数块推导。
- **容差**：默认 `DEFAULT_CURVE_TOLERANCE_PX = 0.25`，`CurveTolerance::agg_parity()` 提供 0.5 px 的 Agg 对照口径。判据在设备像素空间，宽度无关；缩放改变叶节点数，平移不变。
- **缓存键**：数据 Revision、样式 Revision、视图（scale/anchor offset）、目标尺寸与 DPI、容差与上限共同决定展开是否失效。纯平移只重传 uniform。上限 `max_subdivision_depth` 16（硬上限 20）、`max_segments_per_curve` 4096、`max_points` 1_048_576、`max_commands` 65_535；超限或深度截断时 `CurveStatus`（`DEPTH`/`LEAVES`/`CAPACITY`）置位并把四条 indirect 记录（segment、join、round join、round cap）的顶点数全部清零，失败闭合。
- **顺序**：scan 按命令连续分块，每个线程处理一段连续命令，offsets 始终跟随命令顺序；命令数超过 workgroup 大小时不会打乱子路径。回归覆盖 255/256/257/512 条命令与同帧不同展开长度。
- **Dash 拒绝**：`CurveRenderRequest::dash` 非空时 `prepare_frame_with_paths` 返回 `LineError::Unsupported { feature: "dash curve path" }`，不静默退化成实线。
- **描边复用**：曲线与折线共享 segment/join/round-cap pipeline、MSAA 4x target 与同帧 render pass。整段生成的折线用一次 draw 提交，因此 join 采用外侧半圆扇区加内侧三角；round cap 走 CPU 常驻 `cap_points` 加 `cap_group`。内部细分节点在 join 阈值下折叠为单点，不产生可见端点或接缝。

## 4. lyon 退出与删除结果

停止新增 CPU mesh 产品能力。以下旧链路已于 2026-11-11 实际删除：

- `geometry/stroke/` 的 CPU lyon 三角化实现及只服务该实现的 `GeometryError`、mesh 类型和重导出。
- `render/stroke/` 的旧 mesh 上传、重复颜色打包、pipeline 和 `stroke.wgsl`。
- Cargo 中不再被其他能力使用的 `lyon_tessellation` 直接依赖及其 lock 条目；lock 由 Cargo 正常解析更新。
- 旧 mesh 专用 `tests/unit/stroke.rs`、`gx-stroke-comparison` 与 `gx-gpu-offscreen` 可执行 target/source；旧实验说明保留，官方 Agg 脚本迁到 `experiments/2026-11-11-gpu-line/`。

保留：common finite-run 语义、`Line2D`、Revision、`solve`/axis、f64 变换数学定义、Surface、离屏、读回和通用诊断设施。历史报告和原始证据保留，不篡改旧结果。

没有保留兼容 mesh，没有把旧三角化搬到别处换名，也没有自动 CPU fallback。官方 Agg 继续作为独立正确性参考；PlotQ CPU mesh 不再承担图像 oracle。

## 5. 分阶段交付状态

1. 数据/精度协议：**首版已实现**。`prepare.rs` 固定 anchor/local 编码、finite run、重复点折叠、Revision 消费和精度 guard；`resources/` 已接入 points/run-id/uniform buffer 与容量/Revision 状态。
2. GPU 子集：**已实现**。2D 线性/反向轴、单色 opaque、屏幕宽度、Butt/Square/Round cap、Miter/Bevel/Round join、miter limit、MSAA 4x；NaN/Inf 断线、重复点与空/单点策略由 prepare 分段。Square 的屏幕方向、反向轴、DPI、极短线、折返、多 run 与 join 组合已做专项图像/回归；Dash 已完成 52 帧专项与六组配对；透明、曲线仍单列。
3. 接入：**首版完成**。Surface/离屏/窗口 demo/诊断已改用 `LineRenderRequest`；同帧先 prepare，再在一个已有 render pass 中 clear 一次并编码多线/多 run。
4. 验证：**已执行**。核心契约 52/52、验收工具 19/19；真实 Intel Iris Xe / DX12 / MSAA4 离屏 23 帧基础图像与 24 帧 Round 图像对照官方 Agg，硬性失败 0，图像 REVIEW_REQUIRED；窗口捕获为历史证据；静态/缩放/更新性能已测量。
5. 统一验收：**C03 基础版收尾与 Round 复验已执行**。C03 历史运行 `152403` 的 `gpu-line-v1` 为工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN。最终 `gpu-line-v2` 运行 `output/2026-11-11/165452-final-gpu-line-v2/` 为工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN；最终 `gpu-line-round-v2` 运行 `output/2026-11-11/164521-optimized-round-v2/` 同状态。源码 `570be9e7…`，23+24 帧无硬失败；small p95 与 dense p95 仍退化，预算未冻结。图像阈值、Baseline、SSIM、资源 runner 在这些 profile 上仍未冻结/实现；闭合路径 profile 于 2026-11-12 单独冻结了 Baseline 与阈值并启用 SSIM 重算。详见 复验与优化报告（历史记录已归档：`reports/2026-11-11-round-verification-optimization.md`）。
6. 主性能端点：**已改为 render-target completion**。`gpu-line-v2` 从更新前计到官方 Agg `canvas.draw()` 返回或 PlotQ 本次 submission 的 `Device::poll(Wait)` 完成，双方无 CPU 像素读回；`gpu-line-v1` 保留为历史读回/导出 profile。最终 `165452` 与 `164521` 均为 REVIEW_REQUIRED，small p95 与 dense-update p95 仍退化，预算未冻结。详见 主端点交接（历史记录已归档：`reports/2026-11-11-gpu-line-render-completion-baseline.md`） 与 复验与优化报告（历史记录已归档：`reports/2026-11-11-round-verification-optimization.md`）。
7. 后续：C04 矩形绘图区裁剪已实现 `draw/clip` 与 coverage/composite 的逐 slot 接线，并在 `experimental-composite` 下有显式 Offscreen/Surface 入口，但尚未 GPU 验证、默认产品入口未开放、验收未完成；Round cap/join 已实现并完成 24 帧复验，仍保持 experimental。join 采用外侧半圆扇区加内侧三角，cap 保留完整圆盘；Round/Round 每 run 4 draw。曲线描边已实现 `line.wgsl`/`curve.wgsl` 双 pass（count→scan→emit）与 15 帧冻结图像、8 组配对测速，运行 `000600` 为工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN。`ClosePath` 已在同一曲线路线上实现：闭合子路径的首尾在生成点层面重复，接缝因此是普通内部 join，`RUN_CLOSED` 位让 Square cap 不外扩，全闭合路径不产生 cap 点；33 帧冻结图像对官方 Agg、8 组 `curve-closed-v1` 配对测速的运行 `084902` 已冻结 Baseline 与图像阈值（含 SSIM 重算），为工程/语义/图像 PASS、性能 REVIEW_REQUIRED、资源 NOT_RUN。填充、裁剪与曲线+Dash 仍拒绝。详见 曲线报告（历史记录已归档：`reports/2026-11-11-gpu-line-curve.md`） 与 闭合路径报告（历史记录已归档：`reports/2026-11-12-gpu-line-close.md`）。

## 6. 精度和验收

anchor/local 是候选编码，不是精度保证。f64 anchor 与 view_origin 之差在 CPU 计算；`prepare.rs` 已保存 local 上界并在视图变化时用 O(1) 误差预算复核，超预算返回 `PrecisionBudgetExceeded`。误差预算尚未包含实际 shader 运算、顶点展开和光栅化差异。单 anchor 无法保证深度缩放；首版声明支持范围并校验，超出报错；后续高低位编码/分块方案独立论证，不能缩放时隐式重新编码全点而声称零上传。

工作量闸门：数据不变时，CPU 全点遍历=0、CPU 三角化调用=0、点上传字节=0；稳态不创建 buffer/bind group；显示 readback=0。GPU 仍每帧执行顶点/片元工作，不声称开销归零。

正确性：关键坐标对 f64 oracle；图像对锁定 Matplotlib/Agg；覆盖断线、尖角、反向轴、宽度、DPI、巨大偏移和支持边界。沿用语义与图像双闸门，未冻结图像阈值时保留 REVIEW_REQUIRED。

性能：主端点分别测静态重绘、缩放平移、全量替换；配对、相同画质/分辨率。`gpu-line-v2` 不含像素读回，`gpu-line-v1` 的读回结果只作历史/导出参考，不能与新端点拼接成加速结论。基础 Butt/Miter/Bevel 每次 run 提交两条 strip、合计 12N 顶点与 2 draw；Round/Round 优化后为 segment `6N`、cap `2*3*N_arc`、join `3*ceil(N_arc/2)+3` 顶点/内部节点，合计 dense 2 pt 344,082 顶点与 4 draw/run。旧 6N 假设不能沿用；收益必须实测。记录 CPU 活跃时间、Render Pass GPU timestamp、上传字节、分配/资源创建、draw/submit 次数和帧延迟。普通 timestamp 不直接拆分 Vertex/Fragment 时间；submit 返回不等于 GPU 完成。无阈值或正式对照时只报告测量。


## 2026-11-12 Rust 职责拆分

接口路径、GPU 主路线与 WGSL 保持。CPU 负责权威数据、更新校验、子路径拓扑、精度、容量 bound、缓存与命令提交；GPU 负责变换、描边展开、Dash/曲线生成与光栅化。数据变化上传、静态驻留、普通显示无像素读回。

ClosePath 审查发现两项 P1，C03 保持未闭环；历史 `084902` 的 33 帧图像 PASS 保留原来源与范围。新源码仅完成构建/静态检查，未重跑测试或 GPU。详见 结构重构与审查报告（历史记录已归档：`reports/2026-11-12-render-modularity-review.md`）。
