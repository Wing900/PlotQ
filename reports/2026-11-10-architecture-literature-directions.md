# GX 架构研究：原生对象模型、图表编译器与 GPU 执行

研究日期：2026-11-10。状态：候选方向，供讨论，尚未成为 ADR。

## 问题

允许大范围修改 Matplotlib 内部实现后，如何保留常用 Python 绘图接口与科研图表语义，同时消除逐帧逐对象解释、重复准备与碎片化提交？

## 假设

统一图表语义表示、显式状态同步与原生执行计划，比单独替换光栅器或逐函数翻译更值得作为主架构。完整重算与完整重绘应为受支持的执行模式；结果缓存作为可选优化，性能路线不预设依赖缓存命中。

该判断是结合论文与既有实验形成的设计推断，无新增性能证明。

## 方法

检索作者、研究机构、论文与官方项目资料；阅读论文正文的相关章节、摘要及项目架构说明。结合旧项目报告，区分已测结论、历史归因修正、可迁移机制与 GX 待验证假设。没有启动测试、实验、构建或服务。

## 环境

- 当前工作区：`D:/project_2/matplotlib-GX-dev`。
- 历史材料：`D:/projects/plotkitycat-web`。
- 本文仅研究架构，无性能测量环境。当前 GX 目录尚无 Git 元数据，无法记录该目录 commit。
- 在线项目 `main` 内容可变；以下项目状态以本轮读取为准，落地前须锁定 revision。

## 命令与检索

本地使用 PowerShell `Get-Content`、`rg` 阅读报告与源码；在线使用搜索工具、论文 PDF/HTML 阅读与以下命令读取官方原始文件：

```powershell
moli fetch --dump markdown --wait-until done 'https://raw.githubusercontent.com/linebender/vello/main/ARCHITECTURE.md'
```

## 原始资料路径

本轮无 benchmark 原始数据、运行产物或新增数值。研究来源为下列在线原始文献和本地报告；未归档网页快照，不能用本文复原可变网页的历史状态。

本地关键材料：

- `D:/projects/plotkitycat-web/experiments/artist-table-lab/REPORT.md`：逐帧建表瓶颈及 FrameProgram 候选；其端到端长跑未完成，不能视为正式完整性能结论。
- `D:/projects/plotkitycat-web/docs/l2-runtime-acceleration-experiment-handoff.md`：纠正 L2/Python、字体布局和 SFNT 归因；属于实验设计。
- `D:/projects/plotkitycat-web/docs/native-batch-causal-attribution.md`：纠正字体、坐标轴包含树及消融归因。
- `D:/projects/plotkitycat-web/docs/l1-l2-l3-optimization-summary.md`：光栅替换、准备批量化及流水线历史材料；采用其测量边界，不跨轮计算收益。

## 结果表：文献能支持什么

| 原始来源 | 已阅读范围与机制 | 对 GX 的推断及边界 |
|---|---|---|
| [Reactive Vega，TVCG/InfoVis 2016](https://vis.mit.edu/pubs/reactive-vega.pdf) | 论文正文相关章节：数据、交互、场景统一为数据流，运行时可扩展图结构，支持编译及运行优化 | 图表依赖可以显式建模；其声明式输入与 Matplotlib 任意 Python 对象语义不同，不能直接继承兼容性 |
| [Weld，CIDR 2017](https://people.csail.mit.edu/malte/pub/papers/2017-cidr-weld.pdf) | 论文 IR、融合与框架集成章节：跨函数融合，减少中间物化，调整数据布局 | 变换、有效值处理、打包可整体优化；科研计算案例倍数无法作为 GX 预测 |
| [JAX 高层追踪，SysML 2018](https://research.google/pubs/compiling-machine-learning-programs-via-high-level-tracing/) | 论文摘要：通过追踪把适合的程序段交给加速器编译器 | 借鉴分阶段执行；没有证明任意 Artist、回调、字体对象能够自动追踪 |
| [JAX 官方 tracing 说明](https://github.com/jax-ml/jax/blob/main/docs/101/transformations.md) | 可追踪运算、函数纯度与副作用边界 | GX 首先对内置语义显式 Lowering，自定义 Python 单独设边界 |
| [Attribute Grammars for Incremental Scene Graph Rendering，GRAPP 2019](https://www.vrvis.at/en/publications/PB-VRVis-2019-004) | 研究机构摘要：合成一等绘制命令对象，通过增量求值处理动态变化 | 依赖图与命令生成应解耦；本轮未阅读全文，不据此判断具体布局算法 |
| [Datoviz，CiSE 2021](https://discovery.ucl.ac.uk/id/eprint/10133838/) | 作者接受稿记录与摘要：面向科学可视化的中层 GPU 引擎 | 支持科学图元专用 GPU 执行层方向；无法证明 Matplotlib 视觉和扩展兼容性 |
| [GPU-friendly Stroke Expansion，2024](https://arxiv.org/html/2405.00127v2) | 正文描边、GPU 管线与局限章节：并行描边扩展、几何误差与输出存储 | 描边值得独立模块化；论文中的长虚线案例仍在 CPU 分段，全 GPU 虚线不能视为已解决 |
| [Vello 官方架构](https://github.com/linebender/vello/blob/main/ARCHITECTURE.md) | CPU/GPU Sparse Strips 与 Compute 研究管线并存；前者在 CPU 做几何预处理 | 通用向量引擎可复用；混合管线与 Compute 管线需分别评估 |
| [Loop–Blinn，SIGGRAPH 2005](https://www.microsoft.com/en-us/research/publication/resolution-independent-curve-rendering-using-programmable-graphics-hardware/) | 作者机构摘要：隐式曲线及 GPU 像素内外测试 | 提供曲线绘制算法方向；无法单独覆盖整个 Matplotlib 描边、裁剪与混色模型 |
| [Piko，TOG 2015](https://arxiv.org/abs/1404.6293) | 论文摘要：分离管线阶段、空间分桶与调度，面向 CPU/GPU 编译 | 算法语义与硬件调度分开；首期无需自行建设通用编译器 |
| [High-Performance Software Rasterization on GPUs，HPG 2011](https://research.nvidia.com/publication/2011-08_high-performance-software-rasterization-gpus) | 摘要与引言：Compute 软件管线保留顺序、抗锯齿约束；相对固定硬件存在成本 | Compute 提供控制力；不能推导所有图元都应改为 Compute |

## 候选架构

三个候选表示执行模型选择；光栅算法作为独立维度评估，可以组合。

### A：原生 Retained Scene

Rust 成为状态权威，Python Artist 作为代理。Setter 直接提交状态；原生循环遍历类型化场景、求解图表并绘制。

优点：路径直接，资源所有权统一，无须每帧重建 Python Table。

代价：对象模型、更新协议、同步 getter 与回调语义需要设计；仅把对象树逐字翻译为 Rust 仍可能留下细碎调用和重复计算。不要承诺语言替换自然带来量级收益。

### B：图表编译器 + FrameProgram（倾向主线）

Python 接口提交语义操作。Chart IR 表达 Scale、Axis、Text、Legend、Geometry 与依赖；Lowering 生成带类型输入槽、算子、资源引用的 FrameProgram；求解之后生成有序 Draw IR，由 GPU 后端执行。

编译表示结构与执行计划的生成，首期可用手写 Rust kernel 和执行器；不要求 LLVM/JIT。结构改变可以局部或整体重新 Lowering；文字长度、刻度数量和几何拓扑变化必须支持可变长结果。

全量模式：每帧执行全部相关语义求解与绘制；增量模式：依赖驱动重算。二者共享语义并可作正确性对照，完整模式也可复用工作内存与 GPU Pipeline。

优势：保留跨阶段优化空间，CPU/GPU 放置可调整，绘图语义与执行器解耦。代价：IR、状态事务、重编译边界和 Python 扩展处理需要较大投入。

### C：GPU 常驻图表执行

在 B 的语义边界上，进一步将大规模变换、几何准备、描边等迁至 Compute；交互参数更新后由 GPU 生成并消费绘制数据。

优势：减少大数据回到 CPU 与重复上传；适合密集点线等任务。代价：刻度和文字等小规模任务未必适合 GPU，变长输出、内存预算、同步与数值精度复杂。保留为有明确工作负载的研究方向，不作为第一阶段全量实现要求。

## 图形后端的独立选择

1. 通用向量引擎：复用 Vello 等已有填充、描边、裁剪、混色能力，集中解决图表语义。
2. 科学图元专用管线：PointCloud、Polyline、Image 等保留批量数据与结构，在 GPU 端专用处理；避免在前端展开为百万个通用 Path。
3. 组合方向：Draw IR 同时容纳科学批量图元与通用 Path/Glyph/Image，后端再选择执行方式。跨管线必须维护全局绘制顺序、透明混色、裁剪和颜色空间；整层 Overlay 可能破坏对象交错关系，不视为默认万能兼容方案。

## 结论：建议讨论的重写边界

建议选择 B，运行时采用 A 的原生资源与状态管理；C 留作可独立替换的 kernel 方向。大规模重写集中在：

- Artist 内置类型的声明与 Lowering 协议。
- Setter/getter、回调、失效与事务同步协议；明确定义 NumPy 原地修改的数据版本行为。
- Scale、Transform、Axis、Tick、Layout 的原生语义求解模块。
- 帧执行与批量绘制协议、资源生命周期及 Surface 调度。

优先复用成熟字体与公式能力。自定义 Formatter、Locator、Transform、Artist 分为可原生 Lowering、Python 预处理、兼容执行三类；兼容执行次数与耗时必须可见，不能对任意 Python 扩展承诺零回调。

原生状态作为受支持类型的渲染权威；Python 对象管理公开身份与扩展行为。绘制线程读取已提交快照。同步查询须规定 flush/求解边界，避免两套可写状态发生漂移。

## 局限

- 全部架构建议均未在 GX 实测；没有 FPS 或延迟预测。
- 当前旧实验偏重 3D，GX README 的目标为 2D，迁移证据有限。
- 未证明完整 Matplotlib 扩展兼容性；私有字段兼容、任意回调及原地数组修改仍需契约。
- 布局可能包含文本度量、坐标轴尺寸与刻度选择之间的反馈，不能未经论证假设整个图表总能形成单次拓扑执行的 DAG；需定义阶段或有界迭代与收敛规则。
- GPU float32 对科学坐标的精度影响、颜色混合、DPI 与文本度量尚未解决；可能需要 CPU float64、局部原点等混合表示。
- 主工作区没有 Git 元数据；本报告无法绑定 GX 实现 commit。未修改只读 Matplotlib 源码与历史项目文件。

## 下一步

先讨论兼容契约、状态权威和 IR 边界。随后由用户另行决定实验：做包含动态曲线、坐标轴、刻度文字、范围及尺寸更新的 2D 垂直切片，逐段量出状态提交、语义求解、命令生成、GPU 执行和呈现。全量重算必须能工作，缓存优化另行评估。未经用户要求不启动测试。

后续修订只追加新段落，不静默覆盖本文结论。
