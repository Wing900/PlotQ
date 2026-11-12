# 必做 C09：Rust/GPU 三维投影兼容路线

决定日期：2026-11-12。来源：用户明确选择路线②，并要求纳入开发计划、必须完成。状态：PLANNED；本文件没有对应的已实现产品模块、测试运行或性能结论。

## 1. 决定与交付范围

在 GX 内用 Rust/WGSL 实现三维相机、投影和兼容排序，参考锁定版本 Matplotlib 3.11.2 的 mplot3d 行为，复用现有 wgpu 目标、帧生命周期及二维描边能力。Python 保留输入/API/事件薄层，不承担正式三维热路径的逐点投影与逐帧大数组排序。

**C09 为必做，含三维折线、基础散点、三角网格/规则曲面、三维坐标轴/文字、相机交互、Python 接入和统一验收。** 只完成投影公式或演示一条空间曲线，不能关闭整个 C09。旧文档“3D 不进入首期承诺”的范围决定由本次用户要求取代。C01–C08 的完成也不能代替 C09。

基础范围：线性 x/y/z 轴与反向轴、正交/透视投影、elev/azim/roll、box aspect、窗口 Resize、数据/样式/相机更新、明确的裁剪与精度边界。先固定常见科研图子集，逐项登记行为；复杂三维曲线细分、体绘制、任意非线性三维坐标、任意非平面多边形填充不属于此版承诺。

三维不透明图元为第一实现阶段；受支持图元的透明排序与混合在 C04 Alpha 契约上继续完成。Painter 排序的相交/循环遮挡限制需与官方分别对照并声明，不宣称物理正确的任意透明遮挡。

## 2. 行为来源与边界

官方只读源码：`../matplotlib/`，commit `d3ca9172e392048ec242b90e8423e88d1a3000b2`，Matplotlib 3.11.2。实现任务开始时再次核对版本和许可证，移植记录具体符号、单位与改动，保留必要通知。

| 官方位置 | 参考内容 |
|---|---|
| `lib/mpl_toolkits/mplot3d/proj3d.py` | view/world 矩阵、透视与正交矩阵、齐次投影与有效性 |
| `axes3d.py::get_proj/set_proj_type/view_init` | 相机参数、轴范围归一化、box aspect、视角与投影类型 |
| `axes3d.py::draw` | `computed_zorder`、collection/patch 排序及坐标轴绘制顺序 |
| `art3d.py::Line3D.draw` | 空间折线投影、断段、mask 与二维线接入 |
| `art3d.py::Line3DCollection.do_3d_projection` | 集合投影与其深度返回规则 |
| `art3d.py::Path3DCollection.do_3d_projection` | 散点深度排序、逐点颜色/尺寸同步重排、depthshade |
| `art3d.py::Poly3DCollection.do_3d_projection/set_zsort` | 面级 average/min/max 深度键、颜色/边线重排、集合级排序 |
| `axis3d.py` 与 `axes3d.py::plot_surface/plot_trisurf` | 三维轴/网格/标签及面拓扑、颜色和 shading 入口 |

投影/排序属于 mplot3d，Agg 负责接收二维图元并光栅化。不同图元的排序粒度不同：普通 Line3D 不能擅自改成每 segment 自动深度排序；Axes 的 collection/patch 排序、collection 内部的 marker/face 排序分别实现。相同深度、mask、NaN、用户 zorder 和 `computed_zorder=False` 的规则须由官方探针固定，不自行假定统一全局排序。

兼容模式采用 Painter 顺序，不在该模式自动启用 Depth Buffer 改写遮挡结果。未来原生深度缓冲路线单独声明模式和验收，不替换本次必做兼容路线。

## 3. CPU/GPU 分工和数据路径

```text
原生三维数据 + data/style Revision + 相机参数
  → Rust 校验、有限段/网格拓扑、f64 anchor/local 编码
  → 驻留原始点/面/样式 buffer（数据变化才上传）
  → Rust 构造 f64 相机/范围变换并编码少量 uniform
  → WGSL 投影、齐次裁剪、屏幕坐标与 depth key
  → GPU reduction / 排序（按图元契约，保持样式索引一致）
  → 线条/marker/mesh 渲染与有序合成
  → 同一 Surface 或离屏目标；普通显示不读回像素
```

- CPU：状态、Revision、数据校验/编码、相机矩阵、资源容量、命令编排、轴文字布局与事件；旋转时允许工作随对象/轴标签数增长，禁止默认重新遍历全部点/面并上传投影数组。
- GPU：大量点的三维投影、屏幕端裁剪结果生成、需要的 depth reduction 与大数组排序、最终几何与光栅化。排序索引连同颜色/尺寸/面属性在显存内消费，不读回 CPU 重排。
- GPU 排序算法尚未选型。先调查成熟的 WGSL/WebGPU sort/reduction，再限定键类型、稳定性、tie-break、非有限值和容量；选型必须有依据，不能借计划声称已有可用实现。
- 少量对象层级排序若采用 Rust，必须写明输入键来源、规模、同步成本与阈值；不得引入每帧等 GPU 回传 depth key 的隐藏同步。无法满足时由 GPU 输出顺序/indirect commands，不能静默退回 Python。
- 不直接对大偏移 f64 世界坐标做 f32 强转。相机相对 anchor、旋转、齐次 w、深度键误差一并预算；w 接近零、近平面跨越和超预算输入需要明确裁剪/拒绝规则。
- 不先做透视除法再生硬丢点：线段/三角形跨近平面时须有一致的 clipping，避免倒置、跨断点连桥和无限大几何。具体支持域经官方对照固定。
- 复用现有二维线宽、cap/join 数学；增加投影后驻留点到描边消费的明确接口。现有 `line.wgsl` 的二维局部点契约不能直接被三维点替换；投影与适配单独实现，禁止重写已有二维折线算法或 GPU→CPU→GPU 转接。

相机旋转时，GPU 逐点投影和深度排序仍有工作量；“只上传 uniform”不等于零计算。相机、数据、样式、排序策略、DPI/尺寸与资源增长各自定义失效键，覆盖连续 prepare 和 A→B→A。

## 4. 目标目录与模块边界

以下为待实施目录，只在对应任务开始时创建；禁止用空文件冒充落地。最终文件数由职责决定，遵守 [04 第 3.1 节](04-performance-code-standard.md#31-解耦实现开工与交付的必需条件)。

```text
src-core/gx-engine/src/
  model/
    line3d/                 f64 点、有限段、样式、ID/Revision
    scatter3d/              marker 输入与逐点属性
    mesh3d/                 三角面索引、颜色、边线与更新
  solve/
    camera3d/               f64 相机/投影定义、参数校验、CPU 数值 oracle
    axis3d/                 轴边选择、tick/网格/标签锚点；复用 axis/text
  render/
    projection3d/           GPU 投影/裁剪、precision、pipeline/buffers/ABI
    sort3d/                 图元级 depth key/reduction、排序与索引契约
    line3d/                 投影后驻留点接入既有描边算法
    marker/                 2D/3D 共用 marker 绘制；随基础散点任务建立
    mesh/                   三角填充、面/边属性与有序消费
    line/                   既有二维描边；保持公开接口和数学
    surface/ offscreen/     共享帧目标，单次 clear/resolve
  [Python 接入层]           按 C07 的实际模块结构接入，禁止复制引擎
```

model/solve 保持无 wgpu 依赖；render 接受明确类型和输入，不解析 Python Artist。跨模块类型由其语义 owner 导出，禁止以 renderer 单例作为状态总管。投影、排序、描边、面填充分别有资源所有者和缓存，不把新计算堆入现有 `line/renderer.rs`。

三维网格需要额外的三角填充能力；C04 只完成顺序/clip/Alpha 时不能声称已支持曲面。三维坐标轴需要 C05/C06，Python 创建/更新/关闭与事件需要 C07；上述依赖同为必做工作，不以“尚无依赖”为由删除 C09。

## 5. 分阶段任务和完成条件

| 子项 | 交付 | 必须核查的条件 | 前置 |
|---|---|---|---|
| C09.1 | 相机与精度协议 | f64 世界/视图/投影矩阵、正交/透视、反向轴、aspect、elev/azim/roll，数值锚点与官方一致 | C02；可先做独立协议/调研 |
| C09.2 | GPU 投影与三维折线 | 驻留 xyz、camera uniform、裁剪/断段、屏幕线宽/cap/join、旋转/缩放/更新；无投影点回传 | C03 描边接口与语义修复稳定、C04 目标/顺序接口、C09.1 |
| C09.3 | 兼容排序 | collection/patch 与内部 face/marker 分层规则、zsort、tie-break、属性同步、GPU sort/reduction 及边界容量 | C04、C09.1；与折线任务共享协议 |
| C09.4 | 基础三维散点 | 冻结 marker 子集（至少圆点）、point² 尺寸、颜色、mask、depthshade 开关、相机变化正确重排 | 共用 marker、C09.2/3 |
| C09.5 | 基础曲面 | `plot_trisurf` 三角网格、规则 `plot_surface` 网格；面色/边线、三种 zsort、冻结的 shading/Alpha 子集、排序限制清楚 | mesh 填充、C04、C09.2/3 |
| C09.6 | 三维轴与交互 | 三轴/tick/标签/网格/面板、普通文字、旋转/缩放、Resize；事件最后状态收敛 | C05/C06、相机、事件薄层 |
| C09.7 | Python 兼容和生命周期 | 冻结的 Axes3D 创建、plot/scatter/surface、view_init/set_proj_type、更新/关闭入口进入 GX；不支持项显式拒绝 | C07、C09.2–6 |
| C09.8 | 完整验收 | 分层数值/图像/资源/性能证据、统一 runner、安装/能力清单、同一场景从 Python 到 GPU 输出 | C08、C09.1–7 |

每个子项分别报告 PLANNED/IMPLEMENTED/待验证/accepted。图元子集和 API 清单必须在实现前固定；新增细节可追加，禁止交付时默默删除表内目标。首版不承诺完整 Matplotlib 3D API 覆盖率。

## 6. 调度与时间影响

用户于 2026-11-12 调整顺序：A 收尾 C03，三位工兵并行开发 C04，更新此前串行安排；C03 的完整验收责任仍保留。C09 可先做独立接口设计、官方探针方案与资料研究；产品 GPU 集成依赖稳定的 C03 描边语义/接口和 C04 公共帧接口。文档列任务不授予自动派发助手或启动实验的权限。

推荐集成顺序：C03 收尾与 C04 实现并行 → C09.1/2 最小三维折线；之后 C09.3/4/5 与 C05/C06/C07 按接口独立推进，最终收敛到 C09.6/7/8。轴、文字和 Python 工作继续沿原模块开发，避免三维分支复制一套。

旧四周表只覆盖原二维切片，不能作为新增三维后的全量工期承诺。C09 先按约 4–6 个有效工作周安排容量：相机/折线约一周，排序/散点约一周，网格/曲面约一周，轴/交互/API 与验收约一至三周；部分工作可与原模块重叠。该数字是未开展 spike 的粗估，遇到 GPU sort、透视裁剪或参考语义难点须更新工期，禁止通过删掉 3D 维持旧截止日。

C09.1/2 首轮实际实现后重新估算所有剩余任务。原“一个月 70%”权重表保留历史版本；新增 C09 后，新的加权分母尚未冻结，禁止拿旧分母宣称当前全部计划已完成 70%。必做范围已经确定，无需等待百分比分配才推进。

## 7. 验收与测速

- 参考固定 Matplotlib 3.11.2/mplot3d + Agg；保存相机矩阵、投影类型、范围/aspect、图元类型、zorder/zsort、clip、shade/depthshade、DPI 和输入哈希。
- 语义先于像素：独立 f64 投影锚点、近平面/屏幕外/NaN/断段、排序索引和属性对应；正交/透视、相同深度、空输入、多对象、反向轴、大偏移、宽线、相机循环与缓存失效。
- 图像采用语义＋冻结 Baseline/全图/ROI 双闸门。遮挡、交叉、相机朝向、线宽、marker 面积、曲面面色与接缝设置关键 ROI，并设置缺图、错序、连桥和缺面负例。
- 分层 profile 计划为 `gpu-3d-line-v1`、`gpu-3d-scatter-v1`、`gpu-3d-surface-v1` 和完整图表集成 profile；目前均未建立，不能运行或宣称已接统一验收。
- 主性能端点继续采用更新开始到 render-target completion，双方无像素读回、无 present/vsync。官方 `canvas.draw()` 需要包含 mplot3d 投影/排序；GX 包含相机更新、prepare、上传、GPU 投影、排序、描边/填充、提交和完成等待。
- 同一中立输入配对测 small/dense static、camera-rotate、camera-zoom、data-update；分别覆盖线、散点和网格。原二维视图不变缓存计数不能代替三维相机变化证据。
- 计数包含原始点/面上传、CPU 扫描点/面、GPU 投影数、sort/reduction 工作、dispatch/draw、Buffer 增长、像素/中间结果读回与等待。正常相机旋转要求原始点上传 0、CPU 逐点投影 0、中间结果读回 0；GPU 工作量据实报告。
- 正确性导出/诊断可显式读回，与性能端点分开。正式端点禁止读回投影点来调用二维 CPU prepare。
- 资源覆盖旋转长序列、反复创建/关闭、容量增长、多 Figure、队列背压；未实现 runner 的项保持 NOT_RUN。
- 性能阈值未冻结时为 REVIEW_REQUIRED。声明加速需可重复配对证据，GPU 投影或排序微基准不能代表完整图表收益。

## 8. 当前下一动作

1. 完成 C03 当前修复的独立审查，状态以最新源码和新证据为准。
2. C04 开工任务中固定三维会复用的有序 draw/Alpha/目标生命周期接口；保持 2D 行为。
3. 准备 C09.1 任务卡：相机/投影单位、参考符号、精度与裁剪支持域、文件职责和依赖；随后准备 C09.2 驻留投影到现有描边的接口。
4. C09.3 研究固定 GPU sort/reduction 候选与排序稳定性。每个助手独占明确文件；实验/测试必须取得对应执行要求后才启动。
