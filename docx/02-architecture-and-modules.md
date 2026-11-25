# 目录、模块与接口边界

> **C10 架构增量（实验中）：** 设备无关的 `interaction/` 协议模块已建立并接入原生窗口，覆盖稳定数据身份、单次在途编辑、稀疏预览、延迟确认/修正及候选换选；见 [32：原生交互模块与数据编辑协议](32-c10-native-interaction.md) 和 [首切片报告](../reports/c10-window-protocol.md)。固定拓扑局部上传和 source/index/uniform 及资源创建计数已通过验证，见 [局部上传报告](../reports/c10-local-upload.md)；单槽移动合并、窗口按需重绘和 8 项模拟确认队列已验证，见 [调度报告](../reports/c10-demand-scheduling.md)；规模、完整 OS 输入及完整资源验收尚未关闭。`model` 保存数据身份/版本与权威状态；`interaction` 负责命中候选、捕获、稀疏预览和编辑提案；`solve/camera3d` 提供坐标求解；`render` 消费预览及局部更新；宿主/未来 Python 适配层路由拥有者确认。核心不回调 Python，不依赖窗口，数据拥有者决定接受、修正或拒绝。C09 已按原生桌面首版结项，以下历史三维 Painter 兼容路线不作为当前验收要求，见 [C09 结项报告](../reports/c09-native3d-closure.md)。

## 1. 目录负责存放，模块负责语义

工作区包含 Matplotlib 官方只读源码、pygfx 算法只读源码与 GX 产品三个入口。产品、实验、验证和证据都归 GX 管理。历史目录迁移记录见项目 README；不要同时保留两个可写的实验或报告入口。

2026-11-11 主路线执行：折线逐点变换和几何展开迁往 GPU，`render/line/` 为新能力目录。旧 `geometry/stroke/`、旧 `render/stroke/`、lyon 直接依赖及旧 mesh 专用测试/实验已实际删除；不保留兼容 mesh 或 CPU fallback。当前 `render/line/` 已实现 CPU finite-run、anchor/local 编码、静态 WGSL segment/join 展开、Surface/离屏同帧接入与显式能力状态。迁移契约见 [12](12-gpu-line-primary-route.md)。

```text
matplotlib-GX-dev/
├── matplotlib/                   # 官方只读源码，对照
├── pygfx/                        # GPU 折线算法只读参考
└── matplotlib-GX/
    ├── README.md
    ├── docx/                     # 当前手册
    ├── python/matplotlib_gx/     # Python 产品模块
    ├── src-core/                # Rust workspace 成员
    ├── tests/                   # 正式验证
    │   ├── unit/                # 纯逻辑、状态、数值
    │   ├── api/                 # 公开接口兼容
    │   ├── image/               # 图像及动态序列
    │   ├── resources/           # 所有权、释放与预算
    │   ├── perf/                # 独立 benchmark
    │   ├── upstream/            # 选定的官方回归入口与映射
    │   ├── fixtures/            # 确定性数据与场景工厂
    │   └── baseline/            # 审核冻结的图片与 manifest
    ├── experiments/             # 实验调用器、原型、探针
    ├── reports/                 # 任务、结论、ADR、验收、交接
    └── output/                  # 自动产物，不入库
```

上图为职责地图。当前仅创建必要目录；模块源码与构建文件随任务落地，禁止空文件堆出“已经实现”的印象。依赖环境可放被忽略的 `.venv/`，构建缓存须配置到 output 的独立运行/构建目录；第三方受管工具缓存不冒充项目证据。

## 2. Rust-first 与 Python 薄层

引擎、坐标变换、几何、布局求解、绘制调度、算法原型和性能计时驱动均用 Rust。Python 仅负责 Matplotlib API/事件适配、声明转交和官方 Baseline 调用。不得在薄层新增逐点算法、文字/刻度计算热循环或旧式补丁。

`frontend/artists/` 只能提取并提交既有 Artist 语义；内置类型的新执行逻辑放 Rust。Matplotlib 原有 Formatter 等 Python 扩展若需要调用，必须列为兼容成本，不冒充 Rust 零回调路径。

| 模块 | 输入 → 输出 | 负责 | 禁止 |
|---|---|---|---|
| `frontend/backend.py` | Figure/事件 → 帧请求 | Canvas、Manager、事件入口 | 私有 GPU Buffer 管理 |
| `frontend/artists/` | 内置 Artist → 类型化描述/变更 | 数据、样式、变换语义适配 | 每帧无条件重建整树、实验猴子补丁常驻 |
| `frontend/extensions.py` | 自定义扩展 → 支持判定/显式兼容任务 | 扩展注册和能力声明 | 静默忽略图元或效果 |
| `runtime/session.py` | Figure 身份 → 独立引擎会话 | 创建、关闭、多图隔离 | 进程级可变 Renderer 单例 |
| `runtime/transaction.py` | 变更集合 → 一致提交 | 合并状态、同步查询边界 | Setter 私自触发全帧阻塞 |
| `runtime/callbacks.py` | 事件/查询 → Python 行为 | 顺序、重入与回调生命周期 | 在 Native 热循环中隐式逐点回调 |
| `_native.pyi` | 绑定声明 | 类型、单位、错误与所有权说明 | 与真实绑定接口长期漂移 |

包名 `matplotlib_gx`，原生扩展模块建议 `matplotlib_gx._native`。公开接口提供类型与 docstring，内部复杂函数说明前置条件、单位、所有权和错误。

## 3. Rust 层：核心先行，绑定按需

- `src-core/gx-engine/`，crate `matplotlib-gx-core`：已建立，引擎实现，禁止依赖 PyO3 和 Python 对象。
- `src-core/gx-python/`，crate `matplotlib-gx-python`：尚未建立；需要 Python 接入时再用 PyO3 处理 NumPy 边界、错误映射，并依赖核心引擎。

Cargo workspace 已位于项目根；Rust 固定 1.99.1，Cargo.lock 固定当前依赖，构建缓存进入 output/build/cargo。Python 构建与根 pyproject.toml 在绑定任务接入。先通过 Rust module 隔离职责，需要独立发布或依赖隔离时再拆 crate。当前源码契约见 [07](07-line2d-first-module.md)。

当前核心已实现 model、`solve::LinearTransform`、`solve::axis` 的线性刻度定位/格式化子集、`geometry::finite_runs`，以及 `render::primitives::stroke` 的 2D GPU 折线；不再直接依赖 lyon。solve 与 geometry 不依赖 wgpu 或 Python；render 树按 core/primitives/backends/depth 分层（见 [24](24-render-core-primitives-decoupling.md)）：`render::core` 持 target 契约、共享 arena、帧上传与诊断；`render::primitives` 的 stroke/text 只做 prepare/encode，永不 submit；`render::backends` 持 offscreen/surface 帧协调与唯一 queue.submit；`render::depth` 为有序深度路线。折线原语通过 `gpu` feature 编译，只接收外层提供的 target，不拥有窗口或第二套 device/queue。构建、严格 lint 与 Naga WGSL 解析/验证结果见 [GPU 折线首版实现交接](../reports/2026-11-11-gpu-line-implementation.md)。2026-11-11 统一运行已执行核心 47/47、验收工具 19/19、workspace 全 feature 66/66 测试与真实 GPU 图像/配对测速；主性能端点已改为 `update_and_draw_to_render_target_completion`（无像素读回）；五闸门总状态 REVIEW_REQUIRED。线性轴官方对照 15/15 MATCH 属于历史证据；旧 43 个回归结果不能证明当前树，stroke 专用用例已随旧实现删除。

| 核心模块 | 职责与契约 | 典型验证 |
|---|---|---|
| `model` | 稳定 ID、类型化状态、Revision、资源引用；明确单位和权威 | 状态迁移、无效句柄、删除后访问 |
| `compile` | 支持类型 Lowering、依赖与执行计划、结构失效；候选模块，按 H02 决定引入深度 | 结构改变与直接执行等价 |
| `solve/scale` | 数据范围到轴空间，常用 Scale | 极值、逆映射、非法域 |
| `solve/transform` | 复合变换、仿射与非仿射边界 | 坐标锚点、大偏移小范围 |
| `solve/axis` | experimental：线性刻度位置、标签、offset/科学计数轴级信息；显式 view 与 tick_space | 反向轴、范围变化、退化范围、刻度数/精度上限 |
| `solve/layout` | 文字度量输入、布局约束、迭代上限 | DPI、Resize、布局收敛 |
| `solve/text` | 文字与 Mathtext 适配、度量和 Glyph Run | 基线、旋转、字体回退 |
| `geometry` | experimental：仅保留 finite-run 分段；旧描边/mesh 已删除 | NaN/Inf 断段、单点/空段、不跨断点连接 |
| `draw` | 有序命令、Clip、Alpha、颜色语义 | zorder、交错半透明、嵌套裁剪 |
| `render` | wgpu 目标、Surface/离屏、读回、诊断；`primitives/stroke` 的 prepare、静态 WGSL 与同帧 draw，`backends` 统一帧协调与提交 | 设备限制、目标管理、显式读回；不支持能力类型化报错 |
| `runtime` | 帧快照、资源预算、任务队列、关闭与设备恢复边界 | 生命周期、背压、多 Figure |

### 必做三维模块（2026-11-12 新增，PLANNED）

用户选择 Rust/GPU 三维投影兼容路线，纳入必做 C09，不能以二维内核完成替代。目标模块如下；仅对应任务开工时创建目录，当前不表示已有实现。

| 层 / 模块 | 职责 | 边界 |
|---|---|---|
| `model/line3d`、`scatter3d`、`mesh3d` | f64 三维点/面、逐图元样式、ID/Revision 与原子更新 | 无 wgpu、无 Python 对象 |
| `solve/camera3d` | f64 相机/世界/投影定义、参数与精度约束、数值参考 | 大批量逐点投影由 GPU 执行 |
| `solve/axis3d` | 三维轴边/tick/标签锚点，复用 axis/text/layout | 不复制二维文字引擎 |
| `render/projection3d` | WGSL 投影/齐次裁剪、屏幕点/深度与驻留缓存 | 原始点按数据变化上传；相机变化不经 CPU 投影数组 |
| `render/sort3d` | 分图元的 depth key/reduction、排序与属性索引 | 匹配 mplot3d 粒度；不读回大数组到 Python 排序 |
| `render/line3d` | 投影后显存点接入现有描边 | 不重写二维折线算法、不读回投影点来调用 CPU prepare |
| `render/marker`、`render/mesh` | 共用 marker 与三角填充/边线消费 | 三维散点和曲面的必需依赖，分别按职责实现 |

共享 Surface/离屏目标、单帧 clear/resolve、C04 有序绘制/Alpha、C05/C06 轴/文字和 C07 薄绑定。Painter 兼容排序与未来 Depth Buffer 模式分别建契约；本次不要求另建游戏引擎式 3D，也不宣称任意相交/透明几何都物理正确。目录、来源、子任务和验收见 [13：原生三维计划](13-native-3d-compatibility-plan.md)。

`gx-python` 对输入做 dtype/shape/stride/生命周期处理，完成后传入核心类型。释放 GIL 前明确快照或独占策略；保留数组引用只能保证存活，无法保证内容不被并发修改。

## 4. 依赖规则

```text
frontend / Python runtime
            ↓
        gx-python
            ↓
 gx-engine runtime：编排
   model → compile / solve → geometry → draw → render
```

箭头表示主要数据流。基础类型放 model 或各模块公开契约，禁止为了取一个类型反向 import 整个渲染器。solve 不依赖 wgpu；render 不解析 Artist；核心不回调 Python。确需兼容执行的任务在 Python 边界调度，并单独计数。

Shader 跟随所属 render pipeline 存放，格式、绑定布局与对应 Rust 类型相邻维护。避免无边界的 `utils.py`、`manager.rs` 或集中所有功能的 Renderer。

主要能力采用目录组织，`mod.rs` 提供模块入口，内部按职责增加文件。当前源码结构如下。

```text
model/line/                 线条状态与更新
solve/transform/            坐标变换（f64 数学定义）
solve/axis/                 线性刻度定位与标量标签格式化
geometry/                   仅 finite-run 分段（旧 stroke 已删除）
render/
├── mod.rs                  公开配置、类型导出与共享状态
├── line/                   GPU 折线主路线：prepare、静态 WGSL、Surface/离屏接入已实现
│   ├── mod.rs              能力矩阵、类型、typed error、LineRenderer
│   ├── prepare.rs          finite-run、anchor/local、Revision 与精度 guard
│   ├── resources.rs        点/run-id/uniform buffer、容量与 resident Revision
│   ├── pipeline.rs         外 target、frame plan、两条 pipeline 与 WGSL 创建
│   └── line.wgsl           segment/join 两条 triangle-strip 静态展开
├── surface/                窗口目标与呈现
├── offscreen/              离屏目标与绘制入口
├── readback/               显式像素读回
└── diagnostics/            等待和时间戳诊断
```

`model/error.rs` 保存模型错误类型；旧 `geometry/error.rs` 已随描边实现删除。后续 axis、text、layout 在开始实现时创建各自目录。公开导出保持稳定，实验通过公开接口调用这些能力。

窗口宿主通过 `surface/` 的 `SurfaceRenderer` 接入，负责提供窗口句柄和物理像素尺寸。窗口端取得可呈现纹理，创建一次 render pass 与 clear，把 pass 交给 `render/line` 编码，再请求显示。line 模块不创建 device/queue、不清屏、不读回。窗口尺寸变化由宿主调用 `resize`，同时按新尺寸更新 `LineView`。零尺寸暂停取帧，遮挡或暂时取不到图像时返回 `Skipped`。窗口系统可能在取帧时施加背压，`Submitted` 表示已请求显示。窗口 demo 每帧提交新数据并重绘。

窗口刷新时，CPU 处理事件、更新模型和视图；数据 revision 变化时才在 `render/line/prepare.rs` 做分段与 anchor/local 编码，视图变化只更新参数和精度检查。GPU 将完成逐点变换、线条展开和绘制。窗口链路没有常规像素读回或显式等待 GPU 完成的步骤。导出与图像验收通过独立离屏目标按需读回；要求 CPU 像素的截图也只在请求发生时读取。旧 mesh 上传、打包和 shader 已删除，不存在自动 CPU fallback。

交互按事件与视图状态组织。连续拖动、缩放和数据刷新可以合并到最新状态，避免积压过期帧。点击、释放等离散事件按顺序处理。命中测试优先用 CPU 已有的数据和几何，指针坐标、轴范围及绘制网格使用一致的视图版本。窗口尺寸或 DPI 变化时更新物理像素尺寸与变换。回归覆盖最终输入能显示、缩放位置正确、暂停后恢复，以及取帧受背压时队列保持有界。

## 5. 数据与状态协议先于并行优化

每个字段和数组记录：权威位置、所有权、可变性、单位、Revision 触发、提交时机、查询一致性。

- 支持类型倾向原生持有渲染快照；Python 保留公开对象身份与扩展行为。这是待验证方案，落地前写 ADR。
- Setter 更新输入；commit 形成原子可见状态；帧只读一个一致快照。
- Getter 区分已提交输入、最近求解结果和必须同步求解的结果，禁止返回旧值却声称当前状态。
- 原地修改 NumPy 数组必须明确采取复制快照、显式 update/revision 或受控共享中的哪一种。
- 数据、样式、视口、布局、结构分别失效；拓扑变化、删除、Resize、DPI 和字体替换有明确路径。
- 保留全量求解模式；增量模式与之对照，避免缓存失效错误被掩盖。

## 6. 实验和模块如何配合

示例任务“线条数据更新”：

1. 在 `model` 定义输入与更新语义，在 `geometry` 实现准备算法。
2. 先提供 Rust 公开接口；需要 Python 接入时再加薄绑定，负责数组验证和会话。
3. `experiments/YYYY-MM-DD-line-update/` 使用 Rust 实验 crate 或驱动程序，构造输入并调用 Engine 公开接口；上传存在后再记录上传量，禁止虚构未实现阶段的数据。
4. 契约确定后，`tests/unit/` 覆盖数值与失效，`tests/image/` 覆盖画面，`tests/perf/` 覆盖规模与动态更新。
5. 产品模块无需搬家；实验继续保留为探针或复现实验。

Rust 实验使用日期目录，直接依赖 `matplotlib-gx-core`；独立实验 Cargo 配置不作为产品依赖。需要 API 兼容或官方对照时才增加薄 Python 驱动。任何实验可粗糙，进入默认产品路径的代码必须满足接口、错误、资源和验证规范。

## 7. 修改 Matplotlib 的边界

允许修改内部结构；官方 `../matplotlib/` 永久保留只读。确需 Fork 时另建 `../matplotlib-fork/`，固定来源和 GX 兼容版本，通过隔离环境安装，不通过硬编码源码路径或 PYTHONPATH 污染导入。

优先把声明/更新/绘制调度的接入协议放 Fork，GX 算法与 GPU 实现放本库。每项 Fork 改动注明依赖的公开/私有 API 和版本；文档中的只读规则不限制新 Fork 的合法开发。

## 8. 新增模块的检查

新增前写一段模块说明：解决什么问题、输入输出、数据规模、每帧工作、跨语言次数、内存/上传预算、错误和释放路径、验证用例。先找既有职责，避免按每次性能问题新增一个补丁模块。拆分依据为职责与依赖，避免每个小函数独立成包。
