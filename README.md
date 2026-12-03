> **范围约束：千万不要做超过 Agg 以外的事情。** 全面计算迁移已停止并归档。只整理 Agg 绘制替代范围；当前缺口见 [绘制缺口清单](reports/agg-rendering-gaps.md)。

# Matplotlib-GX

## 当前：标准 Python 离屏常用二维图种

标准入口：`matplotlib.use("module://matplotlib_gx.frontend.backend")`。保留官方 Figure/Axes/Artist 与 Setter，Rust/GPU 绘制，默认4×MSAA；支持标准透明／不透明实线及现有虚线、step、o／s／^／_／| markers 和 markevery、轴刻度与普通文字、数据／样式更新、显式 RGBA 读回、尺寸／DPI 修改和关闭。常用二维批量验收见 [当前总表](reports/c07-2d-capability-map.md) 与 [综合交付报告](reports/c07-2d-completion.md)，12格示例 `examples/c07_2d_gallery.py`。

首版收尾的生命周期与图像边界见 [验收报告](reports/c07-line-boundary-cleanup.md)，运行说明与标准 API 示例见 [Python 绘图闭环](reports/c07-python-drawing-closure.md)。构建 render wheel 需要显式 `--features render`；默认 CPU-only wheel 不提供 GPU FigureRenderer。示例：`examples/c07_offscreen_plot.py`。

多子图／共享线性轴已通过 [矩阵验收](reports/c07-multiaxes.md)：16 组 sharex/sharey、GridSpec/mosaic、twinx/twiny、绘制顺序、删除重建、resize 与多 Figure 隔离；另修复 axes locator 被二次 aspect 覆盖的问题。可运行示例：`examples/c07_multiaxes.py`，当前全产品36项通过。

标准 `Axes.scatter()` 现支持 canonical o／s／^／_／|、逐点大小／face／edge／linewidth、官方 ScalarMappable 的 cmap／clim、官方 offsets 掩码及非有限中心省略。同一 collection 一个 instanced draw，保留点重叠顺序；样式更新不上传坐标。`--features render` 已包含 marker，`scatter` 保留兼容别名。原9项散点与15项 collection 边界仍通过；新增综合目录验证数组样式、mask、更新和重试。历史首版见 [散点验收](reports/c07-standard-scatter.md)，当前扩展以综合交付报告为准。

当前仍为 experimental 有限定范围：线性二维轴、DejaVu Sans Regular 普通文字与上述 marker。实测接通标准 `fill`／Polygon／PathPatch／PolyCollection／LineCollection，以及 hist、stairs、errorbar（含caps）、stem、stackplot、boxplot 的常用组合。新增 `pie`／Wedge 圆环、轴对齐 Ellipse／Circle、二／三次曲线 Path、noncrossing compound 孔洞／岛与实线 `contour`／`contourf`，9项新增产品／边界测试与旧目录同wheel通过；见 [曲线／复合孔洞验收](reports/c07-curved-compound-paths.md)，六格示例 `examples/c07_curves.py`。自交／相交路径、一般旋转／剪切transform、任意 marker、Gouraud／网格边框等剩余参数域、复杂 legend／colorbar、非线性轴等保持开放。GUI、savefig、嵌套 Axes／自动布局引擎、3D 与交互独立验收。整体 C07 保持开放，不能把常用二维目录通过写成全部二维完成。

标准 `pcolormesh`／`pcolor` 已接通：flat／nearest／auto、官方 scalar／RGB(A)／cmap／clim／mask，默认 snap=True 按官方像素边界规则处理；pcolor 使用官方 filtered polygons 并支持 opaque solid edges。新增9项产品／owned边界与曲线9、旧二维全目录同release wheel通过，颜色更新零geometry/source admission；见 [网格验收](reports/c07-grid-families.md)，示例 `examples/c07_grids.py`。每cell一个native Fill draw，未作性能达标声明；Gouraud、QuadMesh边框、snap=None和逐Artist AA仍开放。

标准透明 Stroke 已接通：Line2D 实线／现有虚线、RGBA／set_alpha、Polygon／LineCollection／fill_between 边框与 Circle retained outline，6项新增方法与旧目录同wheel通过；见 [透明描边验收](reports/c07-transparent-strokes.md)，六格示例 `examples/c07_alpha.py`。同一 Path 自重叠按 sample 去重，不同 Path 保留 Source-over；Figure 采用 linear-light 颜色。alpha Figure 当前逐 Stroke depth pass，图册186 passes／1 submit，合批性能仍开放；纯 opaque Figure 保留单 pass。

标准 `bar／barh` 的轴对齐填充 Rectangle 已接通，支持正负柱体、堆叠与更新，render wheel 即可使用。柱图现有9项真实GPU测试通过，已补齐居中实线miter边框、空心与透明边框；边宽不超过柱体显示宽高，旋转／纹理／过厚退化边框仍拒绝。见 [柱图验收](reports/c07-bars.md)、[边框验收](reports/c07-bar-borders.md)，示例 `examples/c07_bars.py`、`examples/c07_bar_borders.py`。

标准 `Axes.imshow()` 已接通：`--features render` 即可使用，支持 nearest、有限二维标量＋标准 Normalize／colormap，以及 uint8 RGB／RGBA；保留官方 AxesImage、extent／origin／clim／cmap／alpha／set_data 更新。12项真实GPU产品与7项owned边界测试通过；与线／文字／scatter／Rect共用有序Figure事务。掩码／非有限像素、float RGB、其他插值／归一化／自定义Colorizer仍拒绝。见 [imshow验收](reports/c07-standard-imshow.md)，示例 `examples/c07_imshow.py`。

标准 `fill_between／fill_betweenx` 已接通：`--features render` 可用，保留官方 FillBetweenPolyCollection 的 Path 与 `set_data`／颜色更新；支持有限简单非退化路径、where多区域、step和已验收的interpolate交点，统一face；当前实线边框支持 alpha，`facecolor='none'` 支持仅边框绘制。原8项与新增透明目录均通过真实GPU验证。一般 PolyCollection 的简单区域现可逐面着色／更新；自交／零面积面、hatch、孔洞和曲线仍拒绝。历史见 [填充验收](reports/c07-standard-fill-between.md)，当前扩展见综合报告。

以下为带日期的历史检查点，保留其原始范围与当时结论，不覆盖上面的当前入口。

**当前执行：原生二维图元底座已收口（STATIC_CHECKED / RUNTIME_NOT_RUN；Marker 已按静态复审 R1–R6 返工）。** 按 [执行任务书与依赖图](tmp/native-primitives-closure/task.md) 完成 Fill/Image 收尾、Marker 产品接入与公共帧契约。`gpu-marker` 特性与 `render/primitives/marker/` 已落地，接入 `SceneItem::Marker`、`SceneFrame`、`SceneResources`、两个后端与 `SceneReport`；静态复审判定首次交付的 Marker 不可用后已返工：索引、坐标、事务三条协议先行写入 `marker-contract.md`，`marker/resources.rs` 拆为 `layout`/`resident`/`upload`/`encode`。9 组 `cargo check` 与 4 组 `clippy -D warnings` 全部通过。按用户“未经明确要求不启动测试”的约束，测试、GPU 对照、像素与测速全部 **NOT_RUN**。见 [收口报告](reports/2026-11-17-native-primitives-closure.md) 与 [设计](docx/31-native-primitives-closure.md)。C07 后置，玩具停止投入，C09 在底座接口闭合后推进。工作区分区与开放项见 [Checkpoint](reports/2026-11-17-workspace-checkpoint.md)。以下带日期内容保留历史状态，不自动授予当前源码验收通过。

**2026-11-17 Image 产品接入（PARTIAL）。** `gpu-image` 已接入共享 FrameUploads 纹理事务、Scene 排序与 Offscreen/Surface 出口；7 种 Feature 组合编译零警告，fmt/clippy 全绿，CPU 契约 16 项通过。产品像素（Agg 3.11.2 对照）、设备生命周期与 Release 性能矩阵 **NOT_RUN**，自检退出 1。见 [报告](reports/2026-11-17-image-product-integration.md) 与 [设计](docx/28-image-product-integration.md)。

**2026-11-17 Fill 产品验证：** `gpu-fill` 已接入共享 FrameUploads、Ordered MSAA 和 Offscreen/Surface 出口。定向 CPU 3 项、GPU 4 项通过；1000 区域静态完成 p50 **0.3449 ms**，1 Draw，热帧上传 0。慢帧、启动成本与待验收项见 [运行报告](reports/2026-11-17-fill-product-validation.md)，架构见 [接入设计](docx/27-fill-product-integration.md)。

**当前执行：[Render Core / Primitives 解耦计划](docx/24-render-core-primitives-decoupling.md)。** D0–D7 已完成：`render/` 现为 core（target/memory/diagnostics）、primitives（stroke/text）与 backends（offscreen/surface/readback）三层；`OffscreenRenderer`、产品 Submit 与 Upload Recovery 均归 Backend。D7 将 Frame Plan、Stroke Resources、Frame Upload 和 Offscreen Draw 按职责拆开，提交为 `af1837a`、`12bab43`、`ebdab0c`、`0f4181c`。迁移阶段未修改描边数学、Shader ABI、颜色契约或性能阈值。

**2026-11-15 旧透明路线已退役。** 产品树已删除 `render/composite/`、`render/coverage/`、`line/coverage.rs`、`experimental-composite`、`LayerPaint`、`TransparentStrategy/Auto/Fallback` 与 Offscreen/Surface 旧入口。删除后 Feature Matrix、Workspace 测试、Depth GPU 6项、Text+Depth GPU 31项通过；T3 新证据保持单帧1 submit，三个透明场景的预乘不变量成立且双导出路径最大差为0。见[退役报告](reports/2026-11-15-composite-retirement.md)。

**2026-11-15 渲染路线决策：Ordered MSAA（路线 1）是 2D Stroke 唯一产品目标。** Coverage/Composite（路线 2）只保留历史报告与输出证据；产品实现、开关、资源和活动测试已经删除。完整决策与删除清单见[路线 1 主线及路线 2 退役计划](docx/22-ordered-msaa-primary-and-composite-retirement.md)。

**2026-11-15 当前状态：C04 统一执行与交接收口，整体 REVIEW_REQUIRED。** 工程、407项定向测试与真实Surface 20阶段通过；17帧Agg对照无硬失败，资源与五轮配对测速已执行。正式图像阈值及性能/内存预算待审核；1 ms prepare / 2 ms完整帧目标继续开放。入口和复现步骤见[统一验收说明](docx/21-c04-unified-acceptance.md)，结果见[本轮报告](reports/2026-11-15-c04-root-close.md)。

GX-T 的 T1/T2 与 T3 glyphon GPU 基线均已由 A/B 交付到工作区。样式感知缓存键 `(text, StyleKey)` 与 Ordered MSAA 最终颜色目标接线已完成；T3 的 v3–v5 证据分别记录 CPU 提交、GPU 完成与吞吐三个端点，提交耗时仍不等于完整文字帧耗时。T4–T6 未开始。各阶段当前状态与来源链接见 [GX-T 阶段表](docx/20-gx-t-text-and-layout-plan.md)，基础切片收尾见 [C05/C06 收尾报告](reports/2026-11-17-c05-c06-closure.md)。以下按日期保留历史状态，旧描述不覆盖本段最新结论。


**2026-11-14 本轮收工：[C04 批量更新检查点](reports/2026-11-14-c04-round-closure.md)。** 产品已有短线1 draw/2 copy与惰性legacy上传；A最新30帧筛选为5000短线更新p50约8.49–9.45 ms，固定A/B/A图像跨臂一致；2 ms目标未达。B已完成独立GPU计时端点修正，其冻结版本成绩不能代替A产品。当前整体仍为experimental / REVIEW_REQUIRED，路由、shadow恢复与统一验收尚待收口。本轮主审只做格式/构建/静态检查，未重新运行测试或GPU。

**当前交接：[C04 接入交接](docx/19-c04-integration-handoff.md)。** 夜间已完成资源身份缓存、静态/稀疏编码复用与shadow边界修复；明早推进C05/C06隔离开发，共享render由唯一集成人写入。C04正式状态仍为REVIEW_REQUIRED，预算与Surface/在途专项待收口；1 ms / 2 ms目标继续独立跟踪。

**GX-T新规格：** [文字与增量轴布局计划](docx/20-gx-t-text-and-layout-plan.md)。固定文字依赖预检通过；A负责T2轴布局，B先交T1文字服务、待T2通过后交T3原版glyphon基线。T4持久实例以T3实测为前置，当前各产品阶段NOT_RUN。

最新事实见[2026-11-15夜间报告](reports/2026-11-15-c04-night-handoff.md)：5000条线稳定prepare查找归零，静态热帧0扫描/0点上传/0 copy；全量更新prepare约2.04 ms持平，静态/稀疏约1.68–1.72 ms。

**E6 收口实测：** [融合准备与配对报告](reports/2026-11-14-e6-root-close.md)。5000 条透明短线全更新，五轮 p50 中位数 prepare 3.67→2.08 ms、完整帧 6.01→4.18 ms；copy 3→2、lookup 15000→5000、draw/wait 区间分配 10144→106。51 个跨版本状态与36个混合路由状态图像一致。1 ms / 2 ms 目标和 E6 GO 门槛仍未达到，正式测试与统一验收未重跑。


2026-11-13 调度产品接入：`experimental-depth` 有序 MSAA4 透明路线与共享 GPU arena 已进入内核，复用现有 device/queue/描边算法；默认仍保留原策略，调用方显式选择 `Auto` / `OrderedMsaa`，arena 经 `RendererConfig.storage = StorageStrategy::SharedArena` 启用，与旁通道、短线合批同在一个 `RendererConfig` 里。C 的修复前产品实验中，5000 条透明短线约 19 ms、长线约 47 ms，仍约 10000 次 draw。主审已补齐窗口纹理用途、统一提交回收、实线/虚线存储迁移与 legacy Atlas 回退；本次仅构建和静态检查，修复后 GPU/窗口/测速尚未运行，保持 experimental。详见 [产品收尾记录](reports/2026-11-13-scheduling-product-closure.md)、[实验计划14](docx/14-render-scheduling-experiment-plan.md) 和 [主审发现](reports/2026-11-13-scheduling-product-root-review.md)。下一项是短线 instancing 合批；旧轮次性能不能代替修复后源码验收。

**2026-11-11 最终 Round 复验：修复 cap stride `3N+3`/`3N` 混用，cap 与 join stride 分离；最终运行 `185313` 完成工程/语义/24 帧图像/六组五轮配对，图像与性能保持 REVIEW_REQUIRED，资源 NOT_RUN。半圆 cap 与合并 cap draw 经配对测速后没有稳定收益，已撤销；最终保留完整圆盘 cap 和每 run 两个 cap draw。见 [stride 修复与优化结论](reports/2026-11-11-round-cap-stride-verification.md)。**

从零建设 Rust 原生图表引擎，探索在保留常用 Matplotlib 2D API、冻结的 mplot3d 三维子集与科研图表语义的前提下，加速完整更新和完整重绘。允许大范围内部重构；速度、保真度与兼容性分别用证据验收。

**2026-11-12 必做范围增加 C09：采用 Rust/GPU 实现三维相机、投影与 mplot3d 兼容排序，交付三维折线、基础散点/曲面、三维轴/交互、Python 接入和验收。当前为 PLANNED；完成二维切片不能代替三维交付。原四周日期和 70% 分母需重估，不以删除 3D 维持旧目标。** 见 [三维实施计划](docx/13-native-3d-compatibility-plan.md) 与 [更新后的开发计划](docx/08-one-month-delivery-plan.md)。

**当前已实现 experimental Line2D 输入/更新、f64 LinearTransform、finite-run 分段、线性轴刻度定位/格式化，以及 `gpu` feature 门控的 `render/line/` 首版 2D GPU 折线：CPU anchor/local prepare、静态 WGSL、Surface/离屏同帧接入。旧 CPU/lyon 三角化产品和旧 mesh 管线已于 2026-11-11 删除。当前实现支持 opaque、Butt/Square/Round cap、Miter/Bevel/Round join、MSAA 4x。Square 复用 segment strip 的端点截面，不增加顶点或 draw；专项 `gpu-line-square-v1` 运行 26 帧无硬失败，工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN。2026-11-11 主性能端点复验：核心测试 47/47、验收工具 19/19、workspace 全 feature 66/66；真实 Intel Iris Xe / DX12 / MSAA4 离屏 23 帧对照官方 Matplotlib 3.11.2/Agg，硬性失败 0，图像仍 REVIEW_REQUIRED。`gpu-line-v2` 主端点从更新前计到绘制完成，双方无 CPU 像素读回；干净运行 `153036` 为工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN，整体 REVIEW_REQUIRED。窗口动画/resize/最小化恢复与 C03 数据保留为历史证据。矩形裁剪归 C04；Round 与 Square 已整合并完成专项复验，仍保持 experimental，性能和图像阈值待审。** 核心模块、算法原型、实验驱动和性能计算使用 Rust；Python 仅保留 Matplotlib API 兼容、薄绑定及官方 Baseline 对照入口。不沿用旧项目的 Python 热路径补丁实现。

## 开发前必读

2026-11-12 主代理已实际执行 C04 验收：399项正式回归和6项额外GPU用例通过，17帧图像/14个负例无硬失败，窗口8帧及资源复用检查已跑。修正更新协议后的5轮配对中，当前5-Artist透明合成场景GX约为Agg的2.1倍（alpha更新）/4.0倍（几何更新）耗时；双方均无像素读回。整体保持REVIEW_REQUIRED，功能可继续集成，提速目标尚未达到。详见 [本次验收结论与证据](reports/2026-11-12-c04-owner-acceptance.md)。

2026-11-13 主代理性能调查：C04 每帧 alpha/geometry 分别执行 5/25 次小上传，共 160/920 B；隔离 batch staging spike 保持绘制数学与 MSAA4，三轮 geometry 耗时降低 44.8%–48.6%，六组末帧 A/B PNG 哈希一致。产品尚未接入该优化。归因、GPU timestamps、复现证据与模块化实施建议见 [C04 性能调查](reports/2026-11-13-c04-performance-diagnosis.md)。

2026-11-12 C04 第四轮集成：透明帧执行器已通过逐 slot `LineCoverageSource` 连接真实 resident geometry（实线、Round、Dash、Curve），并在 `experimental-composite` 下增加显式实验入口 `OffscreenRenderer::draw_frame_composite` / `export_composite_scene` 与 `SurfaceRenderer::draw_frame_composite`。普通 opaque 入口与单 pass 快路径未变，窗口显示不读回像素，首次 Dash 的 coverage pipeline 更新已定义。状态为**已实现、已编译、未运行**：透明帧仍未 GPU 验证，C03/C04 尚未验收。本轮只做 check/clippy/fmt 与 Python 静态语法检查。见 [本轮集成交接](reports/2026-11-12-c04-integration-ds.md)；[第三轮审查](reports/2026-11-12-c04-finish-review.md)、[第二轮集成](reports/2026-11-12-c04-integration-review.md) 与 [第一轮审查](reports/2026-11-12-c04-parallel-review.md) 保留历史。

**2026-11-11 主路线决定与执行：折线采用 GPU 坐标变换与几何展开，参考同级只读源码 `../pygfx/`。旧 lyon/CPU 三角化实现、旧 mesh render/stroke 管线、lyon 直接依赖及旧 mesh 专用测试/可执行实验已实际删除；不建设 CPU fallback，不保留兼容 mesh。新 `render/line/` 已实现 CPU finite-run、重复点折叠、f64 anchor/f32 local 编码、静态 WGSL segment/join 两条 triangle strip、Surface/离屏同帧接入与 typed precision 拒绝。** 迁移与验收见 [GPU 折线主路线](docx/12-gpu-line-primary-route.md) 和 [本次验证交接](reports/2026-11-11-gpu-line-validation.md)。

窗口交互采用 GPU 直显。目标路线中 CPU 处理输入、状态、数据变更时的分段和精度编码，GPU 完成逐点变换、线条展开和绘制。普通刷新不读回像素。截图、PNG 导出和图像对照按需显式读回。官方 Matplotlib/Agg CPU 出图继续作为独立正确性参考。 [窗口与导出路径](docx/02-architecture-and-modules.md)

按以下顺序阅读；接手开发还需阅读最近的交接报告。

最近模块审查：[几何核心审查](reports/2026-11-10-geometry-core-review.md)（历史，含已删除的 CPU 几何）。最近对照：[首轮描边几何对照实验](reports/2026-11-10-stroke-comparison.md)（历史，不得用于新 GPU 管线）。最新交接：[GPU 折线主性能端点](reports/2026-11-11-gpu-line-render-completion-baseline.md)；Square cap：[Square 实现、图像与测速](reports/2026-11-11-gpu-line-square-cap.md)；C03 收尾：[GPU 折线 C03 基础版收尾](reports/2026-11-11-gpu-line-c03-closure.md)；历史验证：[GPU 折线首版验证](reports/2026-11-11-gpu-line-validation.md)；实现记录：[GPU 折线首版实现](reports/2026-11-11-gpu-line-implementation.md)；前序骨架：[GPU 折线模块骨架](reports/2026-11-11-gpu-line-skeleton.md)。旧 GPU 离屏实线交接：[真实 GPU 离屏实线](reports/2026-11-10-handoff-ds1017-offscreen-gpu.md)，仅记录已删除 mesh 管线；风险探针：[Python 更新边界 ADR](reports/2026-11-10-adr-002-python-update-boundary.md)、[文字度量 ADR](reports/2026-11-10-adr-003-text-metrics.md)。基础环境交接：[Rust workspace 与 Line2D 开工记录](reports/2026-11-10-handoff-rust-line2d-bootstrap.md)。

1. [项目目标与假设](docx/01-project-and-hypotheses.md)：为什么做、哪些已确定、哪些待验证。
2. [目录与模块边界](docx/02-architecture-and-modules.md)：Rust 模块职责、薄层边界、数据与状态协议。
3. [每日开发流程](docx/03-development-workflow.md)：每天做什么，实验、正式测试、验收和提交如何衔接。
4. [性能代码规范](docx/04-performance-code-standard.md)：拒绝性能异味；解耦实现为交付要求，先定义文件职责、依赖和状态 owner，再写功能。
5. [质量与 Baseline 验收](docx/05-validation-and-baselines.md)：如何说明这幅图正确、加速真实。
6. [工作模板](docx/06-work-templates.md)：任务卡、模块说明、报告、提交与收工交接。
7. [首个 Line2D 模块](docx/07-line2d-first-module.md)：已实现接口、所有权、更新协议、限制与开发命令。
8. [一个月实施计划](docx/08-one-month-delivery-plan.md)：每周交付、助手时间盒、70% 提议分母及验收条件；分母尚待用户确认。
9. [已退役：显示空间几何生成器](docx/09-stroke-generator.md)：保留旧 CPU/lyon Mesh 契约作为历史说明；当前实现已删除，替代入口为 `render/line/`。
10. [统一验收入口](docx/10-unified-acceptance.md)：版本化标准、plan/run/evaluate、五闸门状态、执行授权和统一证据输出。
11. [线性坐标轴刻度](docx/11-linear-axis-ticks.md)：AutoLocator/MaxNLocator、ScalarFormatter 子集、显式 Axis 依赖与待验证边界。
12. [GPU 折线主路线](docx/12-gpu-line-primary-route.md)：GPU-resident line、lyon 退出、精度边界与统一验收状态。
13. [必做 C09：三维投影兼容](docx/13-native-3d-compatibility-plan.md)：Rust/GPU 路线、目标模块、阶段任务、相机/排序与完整验收。
14. [原生二维图元底座收口](docx/31-native-primitives-closure.md)：Fill/Image/Marker 支持表、Marker 的数据坐标与视图解耦、三条独立 revision、失败边界与未执行项。

完整入口：[docx/README.md](docx/README.md)。本目录存放 Markdown，名称按项目约定保留。

## 每天怎么开发

```text
选能力与验收 profile，plan 查看所需检查
          ↓
tmp/<task-id>/ 写任务草稿和执行指令
          ↓
直接写 Rust 模块 ─── 或 ─── 先做 Rust 独立原型
          ↓                         ↓
Rust 实验调用模块 ←────── 提取清晰的模块接口
          ↓
按授权 run，或 evaluate 既有证据
          ↓
补充回归源码，读取 acceptance.json / summary.md
          ↓
评审 → 验收 → 按授权提交 → 收工交接
```

模块可以直接进入产品目录，标为 experimental；无需全部先写到实验目录再搬运。实验负责调用、观察与证明假设；正式测试锁定稳定行为。确定性修复可直接开发与回归，无需人为增加实验。

依赖方向始终为 `experiments/ → 产品模块`、`tests/ → 产品模块`。产品禁止依赖实验、测试或产物目录。2026-11-16 用户已授权后续派发的开发/实验计划执行任务相关测试、GPU/窗口验证、Agg 对照和测速，计划须列明范围及命令，无需重复申请；详见 [开发流程](docx/03-development-workflow.md)。Draft 可以保存未验收进度，正式能力需要完整证据。下一阶段研究入口：[Fill / Marker / Image 算法调研情境](docx/25-fill-marker-image-research-context.md)。

本轮由助手 AI 承担主要代码实现与已授权对照实验，主代理负责接口拆分、时间盒、代码/证据审核和集成。每位助手独占指定文件，任务写明绝对截止时间，到期交接实际产物和未完成项。单机性能计时串行；不以多个助手同时跑基准代替有效测量。完整安排见一个月实施计划。

统一入口提供 `cargo accept plan/run/evaluate`。[gpu-line-v2 标准](acceptance/standards/gpu-line-v2.json) 是当前主性能 profile：端点 `update_and_draw_to_render_target_completion`，官方 Agg 停于 `canvas.draw()` 返回，GX 等待本次绘制 submission 完成，双方均无 CPU 像素读回，也不含窗口 present/vsync。`gpu-line-v1` 保留为历史 CPU-readable-RGBA/导出 profile。2026-11-11 干净完整运行 `output/2026-11-11/153036-accept-gpu-line-v2-clean/` 为 engineering/semantics PASS、image/performance REVIEW_REQUIRED、resources NOT_RUN，总状态 REVIEW_REQUIRED（exit 2）。Baseline、图像/性能阈值、SSIM、资源生命周期仍待完成，不能宣称统一 PASS。 [执行协议](docx/10-unified-acceptance.md) / [主端点交接](reports/2026-11-11-gpu-line-render-completion-baseline.md)

## 目录：开发只进 GX 项目

```text
matplotlib-GX-dev/
├── matplotlib/                 # 官方只读源码镜像
├── pygfx/                      # GPU 折线算法只读参考，独立 Git 仓库
└── matplotlib-GX/              # GX 项目根
    ├── README.md               # 入口
    ├── docx/                   # 当前设计、假设、规范、流程
    ├── Cargo.toml / Cargo.lock # Rust workspace 与依赖版本
    ├── rust-toolchain.toml     # Rust 1.99.1、rustfmt、clippy
    ├── .cargo/config.toml      # 构建缓存写入 output/build/cargo
    ├── environments/baseline/ # 官方 Python 环境声明与哈希锁
    ├── acceptance/standards/  # 版本化验收 profile 与阈值/证据要求
    ├── tools/gx-acceptance/   # Rust 统一验收 CLI
    ├── tmp/<task-id>/         # 临时任务指令、脚本、方案草稿
    ├── python/                 # Python 兼容薄层，包名 matplotlib_gx
    ├── src-core/               # Rust 核心、PyO3 绑定
    ├── tests/                  # 正式验证与审核冻结的 Baseline
    │   ├── unit/               # 状态、数值、纯逻辑
    │   ├── api/                # Matplotlib 接口兼容
    │   ├── image/              # 图像、动态更新、关键区域
    │   ├── resources/          # 所有权、释放与内存预算
    │   ├── perf/               # 独立性能基准
    │   ├── upstream/           # 选定官方回归的映射与入口
    │   ├── fixtures/           # 确定性输入与场景
    │   └── baseline/           # 经审核的图片与 manifest
    ├── experiments/            # Rust 实验 crate、调用程序与探针
    ├── reports/                # 任务、实验结论、ADR、验收与交接
    └── output/                 # 自动产物，不入库
```

模块与目录职责见 [模块文档](docx/02-architecture-and-modules.md)。代码模块与构建配置按任务逐步落地，目录图不代表已实现。只有需要修改上游核心时才另建 `../matplotlib-fork/`，保留官方镜像只读；本轮未创建 Fork。

## Rust 模块划分

先实现核心 crate，Python 接入时再增加绑定 crate：

- `src-core/gx-engine/`：crate `matplotlib-gx-core`，已实现 model、solve 的 LinearTransform 与线性轴刻度、geometry 的 finite-run 分段，以及 `gpu` feature 下的 `render/line` 首版 2D GPU 折线。旧 `geometry::StrokeGenerator`、旧 `render::stroke`、`StrokeMesh` 和 lyon 直接依赖已删除。首版覆盖 anchor/local prepare、静态 WGSL、MSAA target 接入、多 run/多线同帧编码；Butt/Square/Miter/Bevel 每条 run 两条 strip，合计 12N 顶点、2 draw/run；Round 另加 triangle-list 圆盘 fan；Dash 通过独立 `LineDash` 请求、GPU 相位扫描与三角化实现 pattern/offset 及 dash cap/join。`render/line/curve/` 承载 `Path2D` 的 LineTo/QuadTo/CubicTo/CLOSEPOLY：GPU count→scan→emit 展开复用 Agg `curve4_div` 的屏幕空间 flatness 判据，默认 0.25 px 容差，帧缓存按视图失效；闭合子路径把首尾在生成点层面重复，接缝因此是普通内部 join，`RUN_CLOSED` 位关闭 Square cap 外扩，全闭合路径不产生 cap 点；曲线或闭合路径与 Dash 组合明确拒绝。透明与 CPU fallback 明确不支持。compile、其余 scale/layout/text 求解、draw、runtime 按后续任务建设。
- `src-core/gx-python/`：尚未创建；未来用 PyO3 处理数组和生命周期边界，导出 `matplotlib_gx._native`，届时接入 maturin。

`solve` 负责 Scale、Transform、Axis、Layout、Text；当前已有 experimental 的 LinearTransform 与 `solve::axis` 刻度/格式化子集，`render` 负责 GPU 目标与绘制边界。Python 薄层不新增几何、刻度、布局算法热循环。Cargo workspace 已建立，包含核心与独立实验 crate，默认成员仅核心。wgpu 30.0.1 通过核心可选 `gpu` feature 接入（默认构建不含设备依赖）。Surface/离屏目标、MSAA 4x resolve 与显式读回保留；默认 opaque 路线仍拒绝透明，透明仅由 `experimental-composite` 的显式 Offscreen/Surface 入口提供且未 GPU 验证；轴绘制与文字仍不在已实现范围内；`solve::axis` 仅提供独立的刻度数值与标签结果。pyproject.toml 和 Python 绑定按需建设。

Chart IR / FrameProgram 是架构候选。先允许直接 Rust 批量执行，再根据证据决定编译层深度。完整重算应能工作；增量计算和结果缓存独立评估。禁止把语言替换视为自动提速证明。

## 质量与提交规则

采用双闸门：语义、数值、状态和资源检查；官方图像对照、关键区域指标与必要人工审核。

- 官方参考固定版本、字体、输入、实际画布/DPI 和颜色/Alpha 协议。
- SSIM 配合像素差、关键区域、几何与文字度量。全图高分无法覆盖缺线、错字、错误裁剪等失败。
- 初始 SSIM 0.98、文字边界 0.5 像素属于待校准候选门槛；case 冻结时确定阈值与负例，单项分数无法自动完成验收。
- 首次 Baseline 和阈值变更需要显式审核；禁止用候选输出覆盖官方参考来修复失败。
- 正确性与性能独立运行，使用相同输入序列；kernel、整帧、吞吐与端到端延迟分别报告。
- 性能任务需要同条件、配对轮次、原始数据与限制；持平或失败如实记录。60/120 FPS 等早期愿望不构成已达成指标。
- experimental 代码可保存，正式支持只在对应范围验证和评审后标 accepted。未执行项写 NOT_RUN，禁止虚构通过。

具体每天的交付和提交前检查见 [开发流程](docx/03-development-workflow.md)，完整判定见 [验收文档](docx/05-validation-and-baselines.md)。

## 输出与报告

运行产物统一写入 `output/YYYY-MM-DD/HHMMSS-<slug>/`，包含自动生成的 run.json、raw/ 和 traces/。记录真实源码身份、dirty 状态、环境、输入哈希、命令、画布、结果和退出状态；不覆盖历史运行。环境变量采用相关白名单，避免记录密钥。

统一验收每次在新的 output 目录生成 `acceptance.json` 与 `summary.md`，交接引用结果与待决问题，无需再手写重复验收报告。工具运行的源码/配置/日志与图像身份仍属于 output 证据。中间任务提示词、`task.md`、`commands.ps1`、`dispatch.json` 和方案草稿集中在 `tmp/<task-id>/`；已采纳规范进入 docx，重要决策/结论进入 reports。清理 tmp 前确认活动引用、独有信息与证据归档，禁止按年龄自动删或处理仍在用的 ds 任务；当前未执行历史清理。

报告使用 `reports/YYYY-MM-DD-<类型>-<slug>.md`，历史实验事实追加修订。原始数据由报告引用；output 默认不入库。首次生成 Baseline 在 output，经审核后选定图像及 manifest 冻结到 tests/baseline。实验目录禁止留下截图、二进制和日志。

实验建议使用 `experiments/YYYY-MM-DD-<slug>/` Rust crate 或多文件目录。已有单文件工具链 smoke 只是环境材料。禁止产品导入旧项目或 experiments。

## 官方基线与环境

- 官方源码：`../matplotlib/`，v3.11.2。
- 记录提交：`d3ca9172e392048ec242b90e8423e88d1a3000b2`。
- [历史拉取记录](reports/2026-11-10-matplotlib-baseline-pull.md)。该报告早期允许直接改 clone 的建议已被只读基线规则取代。
- 当前开发环境：Python 3.12.1、Rust 1.99.1、MSVC/Windows SDK、Intel Iris Xe；已实际构建 Rust 并执行 DX12 队列探针。
- 独立 `.venv-baseline/` 已安装并核验官方 wheel Matplotlib 3.11.2 / Agg；[环境锁与恢复说明](environments/baseline/README.md)。系统 Python 的 Matplotlib 3.10.8 不作为官方对照入口。此 wheel 环境与只读源码 checkout 分别记录身份；已有诊断对照原始输出，尚无经审核冻结的图像 Baseline。
- GX 在 `matplotlib-GX/` 内使用独立 Git 仓库。官方 Matplotlib 源码在相邻的 `matplotlib/`，有自己的版本历史。构建产物、运行证据、临时材料和本地 Python 环境按 `.gitignore` 管理。

## 当前状态与第一步

2026-11-12：`render/line` 已按接口、帧调度、拓扑、Buffer、字节编码与缓存职责拆分，GPU 主路线保持，四份 WGSL 与拆分前逐字节一致。ClosePath 审查发现的两项 P1 已修复，设备用例与按新源码重跑的 33 帧图像闸门均通过；C03 仍因性能预算未冻结与资源 runner 缺失而尚未闭环。目录、问题与本轮检查见 [结构重构与审查报告](reports/2026-11-12-render-modularity-review.md)。

已有：开发手册、架构研究、Cargo workspace、experimental Line2D 状态与原子更新、LinearTransform、finite-run 分段、`render/line` 首版 GPU 折线、Rust 模块调用程序、DX12 硬件队列探针、独立官方 Python 环境。新增 `tests/unit/gpu_line.rs` 边界回归源码（prepare 失效/重复点/精度/join 参考数学）与 `gx-gpu-line` 离屏验证/拒绝/性能入口。主性能端点复验实际执行：核心 47/47、验收工具 19/19、workspace 全 feature 测试 66/66、20 cases/23 帧 GPU/Agg 图像对照（0 硬失败，REVIEW_REQUIRED）、六组五轮配对测速（新端点无像素读回）。C03 的窗口捕获、typed rejection 与历史回执保留。历史 stroke 专用用例随旧实现删除，不能用历史 43/43 证明当前树。尚无冻结图像阈值或已确认的性能收益。

本轮主端点修改已执行构建、严格 Clippy、核心/验收测试、真实 GPU 离屏图像对照与无读回配对测速；C03 的窗口实验保留为历史证据。统一验收主性能端点为 **REVIEW_REQUIRED**（exit 2）：工程/语义 PASS，图像/性能待审，资源 NOT_RUN；图像阈值与性能预算未冻结，不能写成通过。 [主端点交接](reports/2026-11-11-gpu-line-render-completion-baseline.md)；[C03 收尾](reports/2026-11-11-gpu-line-c03-closure.md)；[首轮统一验收历史](reports/2026-11-11-gpu-line-unified-acceptance-run.md)。旧 `gx-stroke-comparison` 的 CPU 网格诊断与 `gx-gpu-offscreen` 的真实 GPU 候选均为历史结果，全部 REVIEW_REQUIRED，且对应实现已删除；CPU/GPU 历史图片都不能证明新管线正确或更快。需要 Python API 时才增加 gx-python/maturin。第一个完整验收切片包含线、轴、刻度文字、范围/数据更新和 Resize；设备探针、CPU 网格和旧 GPU 候选均不能代替新 GPU line 的完整图表结果。

本轮新增 `Path2D` 与 GPU 曲线描边：QuadTo/CubicTo 控制点常驻 GPU，shader 按屏幕空间误差判据展开，scan 按命令连续分块因此任意命令数都保持路径顺序，四条 indirect 记录（含 round cap）统一受失败状态关闭，缩放/非均匀变换/Resize/DPI 变化才重展开，纯平移零上传零重展开；15 个冻结曲线图像帧经 `curve_mask_checks.py` 与逐点 0.25 px 双向偏差检查复核，8 组 `curve-chain-v1` 配对测速，统一运行 `output/2026-11-12/000600-accept-gpu-line-curve-p1-fix/` 为工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN，曲线+Dash 以 typed error 拒绝。实测帧时跨会话漂移 30–40%，静态/平移不宣称更快。详见 [曲线报告](reports/2026-11-11-gpu-line-curve.md)。

本轮在同一路线上实现 `ClosePath`（闭合路径描边）：末点连回子路径起点，接缝由重复生成点表达，因此使用配置的 join 且不产生首尾 cap；显式重复起点在闭合前被去掉，两点子路径与 Agg 一样退化为带 cap 的开放线段，连续 `ClosePath` 与单点/全重复点子路径不产生任何几何。33 个冻结图像帧对官方 Matplotlib 3.11.2/Agg 无一超出 1 px 定向掩码半径（0 未覆盖像素），三个负例（漏闭合边、接缝上的 cap、跨子路径连桥）全部被检出；该 profile 已冻结 Baseline 哈希、五项图像阈值与 SSIM 重算，运行 `output/2026-11-12/084902-accept-gpu-line-close-approved/` 为工程/语义/图像 PASS、性能 REVIEW_REQUIRED、资源 NOT_RUN。8 组 `curve-closed-v1` 配对测速见运行 `output/2026-11-12/083955-accept-gpu-line-close/`；闭合/开放的同构建对比只作几何成本，比值在本机噪声内（0.97–1.12×）。2026-11-12 结构审查另发现两处接缝缺陷（末段曲线恰回起点缺 join、退化闭合 run 的 Round cap 取旧末点），源码已修复：准备级单测与文本契约通过（`--lib` 54 passed, 5 ignored），`gpu_curve_contract` 23 passed 含两个新设备用例；按新源码重跑的 `output/2026-11-12/100431-accept-close-seam-fix-final/` 33 帧图像闸门 PASS、性能 REVIEW_REQUIRED、资源 NOT_RUN，`output/2026-11-12/100736-accept-curve-seam-fix-final/` 为图像/性能 REVIEW_REQUIRED。详见 [闭合路径报告](reports/2026-11-12-gpu-line-close.md) 与 [曲线报告](reports/2026-11-11-gpu-line-curve.md) 第 13 节。

一个月目标按 [本月功能清单提议版](docx/08-one-month-delivery-plan.md) 排期：核心切片合计 70 权重，扩展项合计 30。该分母仍待用户确认；当前既不声明整个 Matplotlib 的覆盖率，也不预记 accepted 得分。

当前权威规则以本 README 和 docx 手册为准；历史报告保留当时事实与建议，不能覆盖后续规则。[架构研究](reports/2026-11-10-architecture-literature-directions.md) 仅作研究依据，不作为必须实现的架构清单。

## 目录调整记录

本轮只整理本工作区已有文件，未从旧项目迁入实验或实现：

| 旧位置（工作区根） | 新位置（GX 项目根） |
|---|---|
| exp/ | experiments/ |
| test-GX/ | tests/ |
| test/ | tests/upstream/ |
| report/ | reports/ |
| output/ | output/ |

历史报告中的绝对路径及当时的目录描述保持原文；查找旧文件时按本表映射。迁移时 experiments 只有工具链 smoke 源文件；后续新增模块调用、设备探针和几何对照 Rust 实验。迁移记录不代表已完成渲染实验。工作区根仅保留两个主要目录及忽略配置。
