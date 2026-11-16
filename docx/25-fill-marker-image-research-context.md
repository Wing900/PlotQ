# Fill / Marker / Image：GX 算法调研情境

日期：2026-11-16。用途：交给研究者寻找论文、成熟源码和解决方法，再据此制定三路实验计划。本文不直接选定算法，不启动实现或实验。

## 1. 我们正在解决什么

GX 是 Rust + wgpu 科学绘图引擎，目标包括 Matplotlib 风格绘图、数学交互与动画。目前描边、二维轴布局、基础文字已接通 GPU 显示。下一步补齐三类图元：

1. **Fill**：多边形、曲线下面积、带孔区域、数学区域的填充。
2. **Marker**：散点、数据标记、数学对象控制点，支持大量实例。
3. **Image**：图片、矩阵、规则网格热力图与动态标量场。

我们需要可嵌入现有引擎的局部算法与资源组织方法。研究重点同时覆盖几何/覆盖率正确性、GPU 工作量、增量更新成本与批量调度。

## 2. 已有底座：算法必须接在这里

### 2.1 当前真实目录

```text
src-core/gx-engine/src/
  model/                         # 权威模型与更新版本
  solve/                         # f64 坐标变换、刻度、轴布局
  text/                          # 固定字体、整形、度量和栅格缓存
  render/
    core/
      memory/                    # Arena、Upload Collector、回收
      target/                    # 颜色、Alpha、Resolve、Export 契约
      diagnostics/               # 完成等待与诊断基础
    primitives/
      stroke/                    # 驻留点、GPU 描边与短线实例化
      text/                      # glyphon、共享 Atlas、文字编码
    chart/                       # ChartLayout -> Primitive Request
    backends/
      offscreen/                 # 离屏 Frame Coordinator
      surface/                   # 窗口 Frame Coordinator
```

Fill/Marker/Image 尚未进入产品模块；目录里的共享设施并不自动等于三类图元已经具备批处理。

### 2.2 CPU 与 GPU 分工

```text
CPU 权威数据与 Revision
  -> 判断哪些派生资源过期
  -> 更新必要参数、点或像素数据
  -> 合并上传与有序 Batch
  -> Encoder：必要 Compute + Ordered MSAA Render
  -> 文字层（当前在 Resolve 后叠加）
  -> 一次主帧 Submit
  -> GPU Present
```

- CPU 仍处理输入事件、布局、资源管理和命令编码。
- GPU 负责当前描边几何展开、光栅化、混合、MSAA Resolve 和显示。
- 正常窗口显示不读回 CPU 像素；Readback 只用于显式截图、导出和验收。
- Primitive 只准备和编码，Backend 持有目标与最终 Submit 权限。
- 当前存在上传恢复等异常路径；不能将“一次主帧 Submit”误写成所有失败路径也只有一次。

### 2.3 已证明有价值的调度机制

- **驻留资源**：拓扑、点、字形等可长期留在 GPU；按 Revision 更新。
- **按消费者准备**：本帧没有消费的旧资源不重复生成。
- **Shared Arena**：复用容量与 Buffer，降低大量小对象分配。
- **合并脏区间上传**：减少零碎写入与 Copy 编码。
- **Instancing**：已支持范围内的短线可合批。普通多点线、Round、Dash、Curve 不应据此宣称全都一个 Draw。
- **有序 Batch**：保持 Artist 画家顺序，Clip、Pipeline、目标等变化可能形成 Barrier。
- **提交事务**：Prepare/Pending、Encode、Submit/Commit、GPU 完成后的 Retirement 各自有 owner；未提交数据不能冒充 Resident。

研究候选需要解释自己如何复用上述机制。不得给每个新模块再创建 FontSystem、Queue、上传池或一套独立 Frame Scheduler。

### 2.4 颜色、透明与精度约束

- 当前 Ordered 路线：MSAA4、`Rgba8Unorm`、sRGB 编码域的预乘 Alpha，最终由统一出口处理显示/导出。
- Painter Rank 深度用于当前描边中同 Artist 覆盖去重。成立前提包含统一颜色/Alpha、二值 sample 覆盖；该技巧不能未经验证推广到连续 coverage、纹理、渐变或带内部颜色变化的图元。
- 不同 Artist 的透明 Source-over 顺序不可乱排。同样大小、颜色的实例也不能随意跨 Artist 重排。
- 科学坐标以 f64 为权威；GPU 采用 anchor/local 或等价受控精度方案。必须覆盖大偏移与深度缩放，声明误差预算。
- 现有文字在 Resolve 后绘制；未来线、填充、散点、图片与文字任意交错的全局 Painter Order 尚需统一 Frame Slot 接口，不能假定已全部实现。

### 2.5 设备与已知速度边界

当前主要实测设备是 Intel Iris Xe / DX12，wgpu 30.0.1；后续算法应说明 WebGPU/WGSL 可移植性、存储限制与可选 Feature。

小型完整图的静态离屏重绘测得 GX 完成 p50 约 0.589 ms、Agg draw 约 14.705 ms。窗口 Immediate 模式曾观察约 1564 提交 FPS / 0.60 ms CPU frame。它们属于特定小场景与不同端点，不能预测百万散点或大纹理的成本。

参考当前源码和 `reports/2026-11-16-chart-frame-integration.md`，历史报告只证明其记录的版本与负载。

## 3. 问题 A：Fill 应采用什么算法

### 3.1 真实场景

- 数学教学：圆内部、扇形、函数与坐标轴之间的区域、两个函数之间的面积。
- 科学绘图：`fill_between` 风格带状区域、不确定性带、多边形集合。
- 动画：数百或数千区域只移动/缩放，或每帧改变边界顶点。

需区分：简单凹多边形、多个子路径、孔洞、自交、EvenOdd/NonZero Fill Rule、直线与曲线边界。它们的算法前提不同。

### 3.2 关键研究问题

1. CPU Triangulation + GPU Indexed Draw、GPU Compute Triangulation、Stencil/Winding、Tile/Analytic Coverage 分别在哪些负载占优？
2. 对拓扑固定、顶点变化的凹多边形，旧三角索引何时仍合法？顶点数不变不能当作可复用索引的证明。
3. 对大量简单区域，能否共享 Point/Index Arena，用有序实例或 Vertex Pulling 合并不同大小的图元？描述符体积和顶点浪费多少？
4. 带孔和自交语义如何实现？能否先保留明确首版子集，其他输入 Typed Reject？
5. 如何避免同一 Artist 的重叠三角形重复透明混合，又不错误遮掉不同 Artist？与当前 Rank Depth 是否兼容？
6. 曲线 Flatten 的容差、屏幕尺度和拓扑变化如何影响缓存、三角化与边缘接缝？
7. CPU 方案若作为拓扑冷路径，动态形变的 CPU 预算是多少？GPU 方案是否增加多级 Scan、临时存储和 Dispatch 固定成本？

请给出可运行成熟实现、论文或源码，写明输入前提和失败情形。候选方向可以包括通用二维路径渲染、成熟 Tessellation 与 GPU Path Filling；暂不决定是否采用某个库。

### 3.3 后续实验设计

三角形、凸/凹多边形、孔洞、自交、退化边、重复点、CW/CCW、大坐标；透明重叠、多 Artist、矩形 Clip。规模按 1/100/1000 区域 × 4/32/256 顶点，再加一条复杂长边界。分别测 Static、Transform、Color、Vertex Update、Topology Update。

## 4. 问题 B：Marker 怎样实现高质量高密度散点

### 4.1 真实场景

- 普通 scatter：1万到100万点，圆、方块、三角、十字、星形。
- 数学控制点：数量少，强调边框、选中态、Hover 和精确位置。
- 每帧坐标、大小、颜色发生独立或批量变化。

### 4.2 关键研究问题

1. Instanced Quad + Fragment SDF、几何网格实例化、MSAA 几何覆盖、纹理/距离场 Atlas 的画质和成本如何比较？
2. 支持哪些标准形状？任意 Matplotlib Path Marker 应如何降级或转换？
3. Face/Edge Color 独立、边框宽度、尺寸 pt² 与 DPI 的科学绘图语义怎样准确映射？
4. Analytic AA 输出连续 coverage，如何接入现有预乘颜色与 MSAA4？避免重复乘 Alpha、双重 AA 与透明叠加错误。
5. 透明点重叠时，允许哪些合批和排序？同一个 Collection 内部的重叠混合语义先实测 Agg，禁止套用描边自交去重。
6. 百万点同时上传的字节预算是什么？位置、样式、Transform 能否分开常驻？大坐标精度与点大小的屏幕空间不变性如何保证？
7. 大点密集重叠时的 Fragment Overdraw 如何诊断？LOD/聚合可以作为单独能力，但不得静默改变散点数据语义。

### 4.3 后续实验设计

1千/1万/10万/100万点，均匀与高度重叠分布，大小与覆盖率分开控制。覆盖透明叠加、独立边框、半像素位置、裁剪、大偏移、DPI、静态/坐标更新/颜色更新。报告 Point Count 与实际覆盖像素，区分 Vertex 和 Fill-rate 瓶颈。

## 5. 问题 C：Image / Heatmap 怎样共享显示管线

### 5.1 真实场景

- 普通 RGBA 图像，科学矩阵 `imshow`，连续更新的规则网格标量场。
- 相机仅平移缩放、局部图块变化、整张矩阵更新。
- 后续可能有超大纹理与分页；不把非规则网格 `pcolormesh` 当作普通 Image 首版已覆盖。

### 5.2 关键研究问题

1. 对规则图像，纹理采样 + Quad 是否已经足够？何时才需要 Tile、Virtual Texture 或 Compute？
2. 标量 Texture + GPU Colormap 与 CPU RGBA 转换相比，上传量、更新成本及颜色准确性怎样？
3. Nearest/Bilinear、缩小时的 Filtering/Mipmap 如何符合科研语义？Colormap 前后插值的结果不同，必须明确选择。
4. `origin`、`extent`、像素中心、上/下翻转、Aspect、NaN/Mask、Under/Over/Bad Color、Alpha 如何定义并与 Agg 对照？
5. 输入纹理属于 sRGB 还是线性？如何正确转换到 GX 当前 encoded-premultiplied 目标，防止双重编码或双重预乘？
6. 图片 quad 的多三角形接缝和透明混合是否需要深度去重？不同像素颜色不同，不能直接照搬线条同色假设。
7. 局部 Texture Upload 的 row pitch、对齐、脏矩形、Staging 与在途复用如何接入共享上传设施？图像和 Buffer 上传可能需要扩展同一 owner 的操作类型。
8. 纹理尺寸上限、内存预算、页淘汰和 BindGroup 变更怎样显式管理？避免每帧重建 Texture。

### 5.3 后续实验设计

256²/1024²/4096²，RGBA 与标量纹理；Static、Pan/Zoom、1%/10% Dirty Rect、Full Update。对照 Nearest/Bilinear、Mask、透明、上下原点、大坐标 Extent。报告解码/颜色映射/上传/Render 的独立耗时；磁盘读取和 PNG 编码排除在绘制端点外。

## 6. 给研究者的统一回传格式

每种候选请回答：

| 项 | 必须说明 |
|---|---|
| 来源 | 论文标题/作者/年份/链接，或官方仓库/commit/license |
| 算法 | 核心公式、数据流、复杂度、CPU/GPU 分工 |
| 支持边界 | 输入前提、退化输入、透明/AA/精度限制 |
| 接入方式 | 复用 GX 什么，新增什么；是否要求改目标/颜色/调度 |
| 成本 | Draw/Pass/Dispatch、上传量、临时内存、Overdraw |
| 增量更新 | Static/Transform/Style/Data/Topology 各做哪些工作 |
| 证据 | 成熟实现、测试、真实 GPU 数据；源码推断与实测分别标注 |
| 最小实验 | 最有区分度的 A/B、失败条件、预期瓶颈 |

不要只回答“某库很快”。说明哪段算法值得移植、依赖哪些外围机制、与 GX 契约有哪些冲突。无法获得稳定实测时保留未知项。

## 7. 收到研究结果后的三路安排

- A：Fill 算法验证与独立 Primitive Spike。
- B：Marker 算法验证与独立 Primitive Spike。
- C：Image/Heatmap 算法验证与独立 Primitive Spike。

本轮先收研究结果，再写三份可执行计划。各自只写所属 Primitive、实验目录和测试；共享 `core/`、Backend、Cargo 接线由唯一集成人负责。GPU 实验使用单一互斥锁，CPU 实现可以并行，GPU 测速必须串行且避开交互窗口占用。

每份后续计划必须包括：支持矩阵、算法来源、文件 owner、ABI/颜色/精度契约、测试命令、实验矩阵、预算、停止条件和交接清单。几何正确但无性能收益、性能好但语义不符，分别记录；不强制把无收益方案合入。

## 8. 后续执行计划的测试授权

用户 2026-11-16 明确要求：以后计划书必须允许测试。后续明确派发的开发/实验任务，默认授权其范围内单元测试、集成测试、GPU 实验、窗口验证、Agg 对照、资源/生命周期检查和 benchmark，无需逐阶段重复询问。

计划书仍要列明执行范围与命令；无关全仓长测、阈值自批、破坏性清理和部署不属于该授权。本文处于研究情境准备阶段，本轮没有运行上述实验。
