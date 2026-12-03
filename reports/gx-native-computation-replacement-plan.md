# GX Python 计算路径完全替换：执行路线与提交契约

日期：2026-12-02；执行约束核对：2026-12-03。状态：执行中。用户在本线程原始目标中明确要求“我授权你一切测试”，该授权持续有效，满足 AGENTS.md 的“除非我要求”条件。仅由主代理执行，禁止启动子代理；验证串行执行。历史测试结果保留其原始源码身份，未验证修改不得记为验收通过。执行分支 `native-computation-replacement`。原调查结论保留，当前进度见 `native-migration-progress.md`。

## 0. 用户最新决策：先证明普通浮点数交互收益

更新日期：2026-12-03。**本节优先于下文旧兼容范围、工作顺序和进度汇报要求。**
原始章节保留以便追溯；其中要求立即完整复刻所有 dtype、警告及回调的条款
在当前阶段暂停执行，不能继续用这些旧条款扩大工作。

### 当前只做什么

- 现阶段只保最普通的浮点数画图。优先完成一条完整的二维绘图与缩放拖拽路径，
  保留正常坐标轴、刻度和文字，采用实际使用的数据量和窗口尺寸。
- 立即暂停复数、大整数、特殊 dtype、旧版数值警告、中途 Python 回调的适配工作。
  已有实现与验证记录保留；停止扩展、停止为它们继续接线，不删除用户的其他修改。
- 当前不设计复数拆列、大整数重定基准等新导入功能。日后恢复时单独约定转换含义、
  精度和能力范围；禁止静默转换后宣称保持旧语义。
- Python 可以接收输入和事件、传递变更、展示结果。内置范围、变换、刻度、文字布局
  和几何计算应在原生引擎内完成；中途不返回 Python 做内置求解。

### 数据只在需要更新时传入

- 首次输入或数据确实改变时批量接收。记录跨 Python/Rust 边界次数、字节数及复制量；
  满足所有权和不可变性要求时才借用缓冲，必要的复制必须计入更新耗时。
- 稳定重绘不重新扫描、提取、复制整批输入，不逐元素往返 Python/Rust。
- 缩放、拖拽和窗口尺寸改变只传递必要的小量变更，原生引擎使用已持有的数据计算。
- CPU/GPU 之间必要的数据上传单独计量，不承诺物理上的零传输。数据和结果能驻留时
  应复用；普通浮点数绘图热路径不得承担暂停中的特殊数值兼容逻辑。
- 检查当前失败恢复实现是否引入每帧全量复制，记录具体复制字节和耗时。优先使用
  不可变共享数据、可重复执行的状态更新及双缓冲/指针切换；未经测量不能断言现有
  实现过重，也不能为减轻开销丢掉已接受画面或破坏失败恢复。

### 下一项交付：真实调用与交互耗时证据

先停止新增零散算术兼容组件。调查同一完整浮点数绘图功能，从输入、缩放拖拽到
显示结果，交付可复现的对照，再决定继续采用或调整接入方式：

1. 固定数据、场景、环境和源码/二进制身份，对比原 GX 与当前迁移版本；
   原 GX 的未提交修改必须记录，不能把不同能力或不同画面当成同一对照。
2. 同时记录首次绘制、稳定重绘、数据更新、范围变化和窗口尺寸变化。提供完整调用栈
   或 Profiler/火焰图，标记 Python 内置求解实际执行位置、次数、耗时，及边界传输。
3. 当前切换闸门：所选完整功能的缩放拖拽中，**Python 内置求解执行次数为零**，
   所有相关输入变更进入同一原生处理路径；事件接收本身不计为求解。
   不能靠隐藏坐标轴、移除文字、只测缓存命中来过关。
4. 性能必须同时看实际交互与整帧耗时。报告中位数、尾部耗时、最慢帧、明显停顿，
   区分 CPU 返回、GPU 完成和显示时间。提供用户能运行的演示和操作步骤。
   对照正确性及画面保持一致；先测可比较样本，再按后文正式性能闸门完整验收。
5. 零 Python 求解是当前结构闸门，不能代替速度证据。单个 Python 调用也不必然造成
   数十毫秒，GPU 亦非只支持 f32；实际取舍由设备能力、精度要求和测量决定。
   当前完整路径若无明显收益，先调整数据持有、调用粒度或调度，不继续盲目扩大迁移。

### 以后如何汇报

用户只看两件事：

1. **哪一个完整功能已经彻底删掉旧 Python 计算代码。** 写明用户能操作的功能、
   删除范围和仍未完成之处。仅新增原生组件或提供器不能报为该功能完成。
2. **用户实际操作快不快、卡不卡。** 给出可运行入口、相同操作的前后对照及停顿情况；
   未测量就直说尚未证明，不能以通过检查的数量推断速度。

禁止在用户进度汇报中使用阶段代号、事务、快照、生命周期等概念词；不报局部单元
测试数量，不再提供无依据的总百分比。内部文档可保留技术名词和原章节编号用于追溯。
在完整功能删除旧 Python 计算且真实操作验证完成前，不能向用户声称该项已完成。

## 1. 交付目标

Python 保留标准 API、对象身份、参数提取、事件与用户回调；受支持内置类型的范围、变换、刻度、文字布局、几何派生和帧求解全部由 Rust/GPU 承担。首次和更新帧均使用新路线。最终产品删除旧 Python 求解调用及其 fallback、环境开关和动态补丁。不得通过关闭坐标轴、移除文字、缩小支持域、只测 native 或只测缓存命中来交付。

原异构子图目标继续有效：2D/3D 任意受支持组合、独立相机、顺序/重叠、共享轴、动态增删、窗口/离屏、失败恢复、双圆锥与二维截面应用。5 ms 是用户要求的整帧目标，原有 10–35 ms 尖峰仍未解决。迁移语言本身不保证达标。

本计划中“全量模式”指同一套新 Rust 求解器绕过缓存。官方 Matplotlib 仅允许在独立对照程序中运行，产品运行时不得调用旧求解器。历史文档、对照数据可留档，旧可执行产品分支必须删除。

## 2. 仓库事实与遗漏清单

调查 HEAD：`17f96346357d577bc57df593fec332a7566dc56d`。调查时 `git status --porcelain` 有 48 项条目（含整个未跟踪目录），当前工作树有大量尚未提交的 composition 改动。该 HEAD 不代表工作树全部代码。执行者必须先冻结完整源文件清单与哈希。

`docx/02-architecture-and-modules.md` 明确 Rust-first；`reports/c07-python-drawing-design.md` 第 3 节又保留官方 Axis/Text 求解作为兼容成本。当前 `frontend/backend.py → composition.py → semantics.py` 延续该成本。应更新 C07 契约，消除两份架构说明的冲突。

| 路径 | 已观察到的 Python 计算 | 触发/风险 | 替换落点 |
| --- | --- | --- | --- |
| `frontend/axis_layout.py` | `_update_ticks`、tick bbox、label/offset 布局；临时覆写 `_update_ticks` | 每帧轴布局，已测主要耗时 | `solve/axis`、`solve/axes/layout` |
| `frontend/semantics.py` | `Text._get_layout`、title 位置、装饰线变换、spine 位置、视口逆变换 | 每帧文字/装饰重建 | 原生文本定位、轴装饰输出 |
| `frontend/composition.py` / `scene3d/scene.py` | `_get_draw_artists`、`_unstale_viewLim`、`apply_aspect` | 延迟范围/aspect 带入官方求解 | 原生范围、subplot/aspect、共享依赖 |
| `scene3d/scene.py` | `get_proj`、`proj_transform`、矩阵求逆、轴标签投影与边界夹取 | 相机及普通重绘；逐标签计算 | 复用 `solve/camera3d`，新增轴标签求解 |
| `frontend/numeric_math.py` | `MathTextParser._parse_cached` | 数字科学计数文字首次/失效时计算 | `text/numeric` 补齐现有语义 |
| `artists/quiver.py` | `_init`、`_make_verts`、逐箭头 Path 装配、整批坐标变换 | 数据/视图失效时 O(N)，疑似卡顿 | 原生向量场几何/实例参数 |
| `artists/arrow.py`、`annotation.py` | 显示空间 arrow Path、annotation 定位 | 更新/视图相关，需量化调用频次 | 原生连接线、箭头、注释布局 |
| `artists/linemarker.py` | 非仿射 TransformedPath、`_mark_every_path`、有限值筛选 | float markevery 随视图变化可 O(N) | 原生采样与变换依赖 |
| `artists/line2d.py`、`scales.py` | 官方 processed Path/非仿射路径、AxLine 变换 | recache/scale 更新触发；禁止重复投影 | 原生 scale/transform 与线语义 |
| `artists/pathcollection.py` | ScalarMappable、有限性/掩码扫描、数组选择 | 部分校验每次 sync 扫描；颜色更新扫描 | 原生 normalize/LUT、mask、属性验证 |
| `artists/quadmesh.py`、`paths.py`、`fillbetween.py` | 需逐函数盘点网格、路径、颜色、变换与数组构造 | 数据/样式/视图不同频次，当前未完整量化 | 原生批量图元与派生几何 |
| `artists/axesimage.py` | profile/LUT key、更新时 masked 数据转换和扫描 | 更新成本与每帧 profile 成本须分测 | 复用原生 image，迁移剩余转换 |
| `scene3d/lines.py`、`collections.py` | column_stack、finite/mask 扫描、array_equal、面三角索引生成 | 源更新/dirty 触发，不能当作每帧已发生 | 原生数据接收、校验与拓扑构建 |
| `events.py`、`backend.py`、窗口桥 | 导航范围更新、事件转换、官方 3D 交互 | 连续输入链需完整审计 | 原生 interaction、camera/range 更新 |

前五行已读取实际调用点；其余为源码发现的计算或待深入审计项，尚无证据把每项都归为已确认瓶颈。搜索命中不等于耗时结论。执行清单必须补齐触发条件、输入规模、调用次数、字节数、实际时间、原生替代模块及删除证据。

重点纠正：原生布局并非空白。已有 `solve/axis/{locator,formatter}.rs`、`solve/axes/layout/{dependencies,cache,product_cache,chart_convergence}.rs`、`text/{service,metrics,numeric}.rs`。`product_cache` 已设计稳定帧返回驻留结果；`dependencies` 已区分范围、字体、标题、旋转等。先核对实际实现及覆盖域，复用并补齐，禁止再造第二套同职能缓存。早期 `axes/mod.rs` 注释和后续 layout 子模块存在年代差异，不能只凭模块头注释认定能力不存在。

## 3. 论文与公开实现：采用范围

以下为本轮查阅的第一手资料；论文结果仅支持设计参考，不构成 GX 的速度证据。

| 资料 | 可借鉴内容 | GX 决策 |
| --- | --- | --- |
| [Adapton，PLDI 2014，作者论文入口](https://matthewhammer.org/adapton/) | 按需增量求值，区分输入变化与输出需求 | 隐藏视图保存 dirty，恢复显示时求解；先采用明确的领域依赖表，无需引入通用语言运行时 |
| [Reactive Vega，TVCG/InfoVis，作者论文入口](https://vis.mit.edu/pubs/reactive-vega/) | 数据、场景和交互共同进入数据流 | 输入变更批次驱动原生求解与场景更新，禁止各 adapter 自行提交帧 |
| [Vega Pulse 实现](https://raw.githubusercontent.com/vega/vega/main/packages/vega-dataflow/src/Pulse.js) | add/rem/mod、字段变更标记与时间戳 | 参考显式变更集合；GX 仍使用自己的 ID/generation/事务协议 |
| [D3 ticks 实现](https://raw.githubusercontent.com/d3/d3-array/main/src/ticks.js) | 独立数值刻度模块、步长与逆向范围处理 | 仅作模块化参考；其刻度选择不能直接替代 Matplotlib 等价算法 |
| [cosmic-text 官方实现](https://github.com/pop-os/cosmic-text) | Rust 多行文字处理实现 | 作为候选参考；先复用仓库 TextService，选型需核对基线/字距/字体指标与许可证，禁止直接换库宣称等价 |

实现前冻结实际参考源码 commit、许可证与摘录位置。上述 main URL 可变化。Matplotlib 语义对照以本地固定 3.11.2 源码为准，逐项记录 locator、formatter、Text、transforms、quiver、art3d 来源。论文摘要和实现源码已查阅；完整论文算法细节需由负责模块的人继续核对。

## 4. 单一原生执行路线

```text
Python API / Artist 输入 / 用户事件
           ↓ 声明与变更批次（原始数据、样式、范围意图）
gx-python：类型/shape/所有权边界
           ↓
原生 Figure 状态：对象、共享范围组、视图、结构与各类 revision
           ↓
solve：range → scale/transform → ticks → text metrics → layout
           ↓                           ↓
派生几何/三维标签                 驻留求解结果
           └─────────────┬─────────────┘
                   统一 FramePlan
                         ↓
           GPU prepare/encode → 一次 submit/present
                         ↓
          发布接受版本；按 completion 退休资源
```

Python 输入采集允许有限元数据比较及必要的 dtype/所有权转换；禁止在每帧扫描 N 点来发现变化、计算像素坐标、生成几何、格式化内置刻度。输入更新时 O(N) 数据接收不可消除，必须计入端到端更新成本。NumPy 向量化仍属 Python 路径计算，不能据此豁免。

原生按 data/style/range/camera/layout/font/structure/target 分离版本。固定范围下更新线数据不使刻度失效；autoscale 开启且数据边界改变时才传播到范围与刻度。窗口尺寸改变可能改变 tick_space，因此不能照搬旧依赖表中“尺寸只影响摆放”的假设。颜色更新不重新测量文字。相机变化只影响对应视图投影和标签位置。

每帧以不可变输入快照运行；失败不发布接受版本、不清未消费 dirty、不丢隐藏更新。共享范围、共享 formatter、轴对齐组都要有独立 owner；所有缓存有容量/释放协议。保留原生全量求解作增量正确性的对照。

标准 Setter、懒查询和 callback 必须明确同步点：例如 get_xlim、get_window_extent、get_proj、DrawEvent.renderer、ax.M/invM。需要结果时通过 native query 取得，写回派生状态不得递归触发用户事件。首次接入已有 Figure 允许批量提取现有输入；后续默认内置求解不再委托 Python。自定义 formatter/locator/transform 不得隐式恢复旧路线：现有支持项必须实现相应原生语义；新增任意 Python 求解扩展明确报能力错误，单独提出扩展协议，不能借此删减既有内置支持。

## 5. 可派发路线与 commit 顺序

每行是一个职责单元，可拆成更小可编译 commit；所有权由用户指定执行者。模块实现可在接口冻结后并行，性能测量始终串行。最终接线由一名集成人负责。

| 顺序 / 建议提交主题 | 前置 | 工作与交付 | 完成证据 |
| --- | --- | --- | --- |
| C0 `docs: freeze native migration inventory` | 无 | 冻结当前脏树清单；逐 adapter/事件/查询列出输入、计算、频率、能力域与替代点 | 全路径清单，原支持矩阵、源码哈希 |
| C1 `refactor: consolidate figure composition` | C0 | 整理现有未提交 composition/bridge 改动为可编译依赖链；保留其正确性边界 | 多视图资源与唯一提交证据；不能声称已消除 Python 求解 |
| C2 `feat: add native figure input revisions` | C1 | 模型、变更协议、共享 owner、查询结果与失败提交契约 | 输入版本/生命周期及边界规范 |
| C3 `feat: solve ranges and transforms natively` | C2 | 范围/autoscale/relim、aspect、subplot/GridSpec/mosaic/shared/twin、既有 scale 和非仿射变换 | 官方数值对照、共享组传播、反向/退化范围 |
| C4 `feat: complete native axis and text layout` | C2,C3 | 扩展既有 axis/layout/TextService；top/right/minor/grid、字体指标、多行/旋转、科学计数、标题/offset | 受支持域逐项等价；全量/增量一致 |
| C5 `feat: move derived artist computation native` | C2,C3 | quiver、arrow/annotation、markevery、mask、normalize/LUT、网格与路径、3D 拓扑派生 | 各类静态/数据/样式/视图更新成本与画面对照 |
| C6 `feat: solve 3d decorations and navigation native` | C2,C3,C4 | 三维轴标签投影、矩阵逆/查询、导航，复用 camera/interaction | 独立相机、事件顺序、命中与查询一致 |
| C7 `refactor: cut over frontend to native solving` | C3–C6 | 原子替换全体受支持入口；删除旧计算函数/补丁/旁路；保留薄参数适配 | 首帧、冷失效、热帧的禁用旧调用 guard；产品调用图审计 |
| C8 `perf: resolve remaining frame stalls` | C7 | 原生 decode/poll/solve/text/upload/encode/submit/commit 分项计时，定位并修复尾延迟 | 逐帧分项和独立 GPU 时间；每项修复独立 commit |
| C9 `docs: publish replacement acceptance` | C8 | 完整验收、源码/二进制身份、删除清单、升级说明、清理矛盾文档 | 所有闸门通过；干净检出可复现；正式合入 |

C3–C6 的原生组件可以先独立落地，C7 统一接线前不算完成替换。禁止把“新默认加旧 fallback”作为 C7 交付，禁止把 C7 前的中间状态发布成最终能力。

## 6. 旧路径删除清单

- 删除产品中的 `axis_layout.py` 官方 tick/bbox 调用和 `_update_ticks` 动态覆写。
- 删除 `semantics.py` 的官方 Text layout/title/spine 求解及显示坐标计算；内容适配改为输入声明。
- 删除 `numeric_math.py` 的官方 MathText 求解入口，数字记法由原生负责。
- 删除 `scene3d/scene.py` 的 get_proj/proj_transform/inv 与标签布局；原生统一输出矩阵查询和装饰。
- 删除 quiver `_make_verts`、arrow `_get_path_in_displaycoord`、markevery 官方采样、非仿射 TransformedPath 计算、重复批量验证/颜色计算的产品依赖。
- 审计并替换 `_get_draw_artists`、`_unstale_viewLim`、apply_aspect 等复合调用，避免“只调用取值函数”实际触发旧求解。
- 清理旧入口、未使用 import、feature flag、环境变量和 packaged wheel 残留。旧 ABI 若必须保留，只允许转发新原生协议；原有 Python 求解器不进入 wheel。
- 最近新增字体高度 Python 缓存随原生文字接管评估删除；不能作为第二套布局引擎长期保留。

## 7. 验收与性能端点

以下是交给执行者的验证要求；本次未启动任何测试。按用户授权执行时，每个检查记录命令、退出码、版本、输入、样本和源码哈希。

1. **结构闸门：** 产品 draw、失效更新、同步 query、事件导航均不调用旧求解。静态搜索加动态 guard；在独立验证进程让旧 Axis/Text/MathText/projection/quiver 等函数抛错，覆盖首次绘制与全部更新类型。仅热帧缓存命中不能过关。
2. **能力闸门：** 从实际已支持矩阵提取全部用例，包括线性/log、共享轴、GridSpec/mosaic/twin、数字记法、已有二维图种、3D、隐藏/animated、重排、删除重建、DPI/resize、查询和 callback。已有支持不得收缩。
3. **语义闸门：** Rust 全量与增量相同；官方固定版本独立对照刻度值/字符串、坐标/边界、输入响应和画面。相同 renderer 的路径替换应逐像素比较；不同 renderer 的容差逐项冻结，禁止放宽阈值掩盖错误。
4. **事务与资源：** 最后视图失败、上传/文字自然压力、Surface 暂不可用、device loss、close、多 Figure 和隐藏数据修改；验证接受版本、旧帧、恢复、退休与内存上界。
5. **完整性能：** 主端点为用户输入更新开始到本次 render-target GPU completion；另列 `canvas.draw()` CPU 返回、窗口 present/vsync 与输入到显示延迟。普通 draw 保持异步，completion 测量只在独立诊断驱动中等待。提交快不代表画完快。
6. **矩阵：** 2D×4、3D×2、2D+3D、3D+2D+3D、3D×4、双圆锥+截面；静态、相机、数据、样式、范围、文字、resize；保留现有 600×400 和 native 小场景，增加实际应用尺寸/点数，禁止只取易过小图。每例至少三轮交替配对、预热与冷启动分列，稳态每轮不少于 1000 帧。
7. **输出：** p50/p95/p99/max、超过 5 ms 次数、未提交/延后帧、上传字节、求解节点/次数、数据复制字节及资源峰值。失败/延后帧必须计数，不能从分母消失。各帧分项相加必须对应同一帧，禁止相加不同分位数。

历史四二维字体优化 p50 仍约 11 ms，混排仍有约 36 ms 样本，不能批准合入。5 ms 闸门保持；若受设备/驱动/调度影响仍失败，交付证据并继续定位，不擅自改成中位数通过，也不承诺通用操作系统永不出现调度长尾。

## 8. 每个 commit 保持干净

执行前将现有 48 项变更逐文件/逐 hunk 归属到 C1 或其他明确任务；备份未跟踪源码和哈希。禁止 `git reset --hard`、`git clean` 或一把 `git add .`。使用专用 branch/worktree，其他工作完整留在原处。本计划不授权丢弃任何已有改动。

每个 commit 必须满足：单一职责；包含必要接口、实现、文档及授权验证；无临时日志/二进制/凭据；编译和格式检查通过；不依赖未提交文件；提交后专用 worktree 的 `git status --porcelain` 为空。功能与对应验证必须在同一 commit 或其明确已存在的依赖中，禁止留下先坏后修的历史。

先创建本地候选提交，再在干净检出复现该 commit 的检查；失败则修整未共享提交，重新验证后再交付。提交说明写清输入变化、行为变化、验证命令和剩余范围。最终逐 commit 检查 diff 和依赖，确认分支末端删除清单全部闭合；未经完整性能验收不合入内核主线。历史证据标注对应源码身份，不用新哈希冒充旧运行。

执行已启动；C0–C9 与所有验收闸门继续有效。阶段性原生模块通过检查不能代替 C7 全路径切换及 C8 完整性能验收。
