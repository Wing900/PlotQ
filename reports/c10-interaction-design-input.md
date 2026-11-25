# 交互模块：参考资料与讨论（临时）

博士可在下方粘贴参考资料、链接和需求。本文件仅作讨论入口，不替代正式计划。

## 参考资料


## 已验证的原型

- 两点一线：拖动端点时预览，另一端不动，线随之变化。
- 模拟数据拥有者接受、拒绝及过期提案；拖动期间权威数据保持原样。
- 原型尚未接 Python，尚未成为正式内核交互模块。

## 待共同确定

- 数据对象身份与共享端点关系。
- Picking 候选、重叠选择及深度语义。
- 预览、提交、确认、拒绝、取消和版本冲突。
- 交互模块与窗口输入、渲染、Python 数据拥有者的边界。
- 首版范围和验收情景。


# **Matplotlib-GX 原生交互机制技术调研与选型建议**

## **1. 调研目标与设计边界**

GX 定位为兼容 Matplotlib 的高性能底层绘图与交互引擎，由 Rust 管理场景、数据映射和交互状态，wgpu/WGSL 负责 GPU 渲染，Python 负责上层计算和业务逻辑。

本次重点调研 Matplotlib、pygfx、Three.js、deck.gl、VTK 的实际实现，选择性参考 Blender 的编辑方式。

主要优化目标：

- 避免高频交互反复调用 Python。
- 避免重复拾取、投影和坐标计算。
- 避免大规模数据复制及 GPU 缓冲区重建。
- 避免 GPU 与 CPU 之间的同步等待。
- 保留 Matplotlib 的事件、数据索引和 Painter 绘制语义。

以下建议基于公开源码与技术文档，尚未在 GX 的 Windows/DX12 环境中进行性能实测。

## **2. 其他引擎的技术实现**

| 引擎         | 核心机制               | GX 借鉴价值 |
| ---------- | ------------------ | ------- |
| Matplotlib | 投影命中、事件回调、Blitting | 兼容基准    |
| Three.js   | 射线检测、固定拖动平面        | 很高      |
| pygfx      | GPU 拾取、脏块上传、事件捕获   | 很高      |
| deck.gl    | 局部拾取、按需多层拾取        | 很高      |
| VTK        | 分级拾取、空间索引          | 高       |
| Blender    | 点边面选择、变换约束         | 编辑行为参考  |

### **2.1 Matplotlib：绘制顺序与数据顺序分离**

检查 Matplotlib 3.11.2 的 `Path3DCollection` 源码发现，其三维散点维护原始坐标、深度排序索引和排序后的投影坐标。

绘制时临时使用排序后的坐标，随后恢复原有坐标顺序。

[image](https://www.google.com/s2/favicons?domain=https://raw.githubusercontent.com\&sz=32)

GitHub+1



这说明 GX 应当明确区分：

```
原始数据索引
    ↓
稳定数据标识
    ↓
GPU 存储位置
    ↓
Painter 绘制顺序
```

相机旋转后，Painter 顺序可以改变，但数据身份不能改变。

建议优先排序索引，而不是反复重排坐标、颜色、尺寸等全部属性。

对于能够直接从排序索引读取数据的 GPU 管线，只需更新顺序缓冲区；但应实测间接读取对 GPU 缓存局部性的影响。

源码：[Matplotlib art3d.py](https://github.com/matplotlib/matplotlib/blob/v3.11.2/lib/mpl_toolkits/mplot3d/art3d.py?utm_source=chatgpt.com)

### **2.2 Three.js：一次拾取，持续拖动**

Three.js 的 `Raycaster` 将求交操作交给不同类型的对象，能够返回对象、交点、实例索引等信息。

其 `Points.raycast()` 首先通过包围球排除不可能命中的对象，然后遍历候选点。普通实现仍存在 O(N) 扫描成本。

[image](https://www.google.com/s2/favicons?domain=https://threejs.org\&sz=32)

Three.js Docs+1



更值得借鉴的是 `DragControls`：

按下鼠标时确定目标、拖动平面、初始偏移和坐标变换；后续移动只计算射线与平面的交点。

[image](https://www.google.com/s2/favicons?domain=https://raw.githubusercontent.com\&sz=32)

GitHub+1



这非常适合 GX。

即使场景包含一百万个点，选中其中一个之后，后续拖动的目标定位仍然只需要常数级几何计算。

注意：这里的 O(1) 仅指拖动坐标求解，不代表整个场景的排序和渲染都是 O(1)。

源码：[Three.js DragControls](https://github.com/mrdoob/three.js/blob/dev/examples/jsm/controls/DragControls.js?utm_source=chatgpt.com)

### **2.3 pygfx：GPU 拾取与脏块管理**

pygfx 与 GX 同样基于 WebGPU 技术体系，具有较高参考价值。

其渲染器维护拾取纹理，将对象及图元相关信息编码进像素。拾取时读取鼠标位置对应的数据，再解析命中对象。

但目前查阅的主分支源码使用 `map_sync()` 获取拾取结果，并且带坐标的事件会进入拾取流程，可能造成 GPU 同步等待。GX 不应直接照搬这条路径。

[image](https://www.google.com/s2/favicons?domain=https://raw.githubusercontent.com\&sz=32)

GitHub



pygfx 更值得借鉴的是 Buffer 更新机制：

- `update_range()` 标记变化区间。
- `update_indices()` 标记变化元素。
- 使用分块掩码记录待上传区域。
- 合并相邻脏块后执行上传。
- 支持没有完整 CPU 镜像的 GPU Buffer。

这使得数据更新不必每次重新生成完整缓冲区。

[image](https://www.google.com/s2/favicons?domain=https://docs.pygfx.org\&sz=32)

pygfx documentation+1



源码：[pygfx Buffer](https://github.com/pygfx/pygfx/blob/main/pygfx/resources/_buffer.py?utm_source=chatgpt.com)

### **2.4 deck.gl：按需获取重叠候选**

deck.gl 使用独立的拾取 Pass，允许限制参与拾取的图层、查询区域和重叠深度。

最巧妙的是其多层拾取机制：

```
拾取最上层对象 A
        ↓
临时排除 A
        ↓
再次拾取获得对象 C
        ↓
恢复拾取状态
```

只有需要更多重叠候选时才继续执行，不必永久保存每个像素对应的全部对象。

[image](https://www.google.com/s2/favicons?domain=https://raw.githubusercontent.com\&sz=32)

GitHub+1



GX 可以利用类似机制解决重叠点换选问题，但不应每次鼠标移动都进行多层拾取。

源码：[deck.gl deck-picker.ts](https://github.com/visgl/deck.gl/blob/master/modules/core/src/lib/deck-picker.ts?utm_source=chatgpt.com)

### **2.5 VTK：不同图元采用不同拾取算法**

VTK 并未要求所有对象使用统一的拾取算法，而是区分对象、点、单元和世界坐标拾取。

其中 `vtkCellPicker` 支持通过空间定位结构加速几何查询，`vtkHardwareSelector` 使用 GPU 识别点或单元。

[image](https://www.google.com/s2/favicons?domain=https://vtk.org\&sz=32)

vtk.org+2



这给 GX 的启示是：**统一拾取结果接口，但不必统一拾取算法。**

## **3. GX 推荐方案：混合拾取**

不建议首版完全依赖 CPU 或完全依赖 GPU。

| 对象      | 推荐算法            |
| ------- | --------------- |
| 按钮、滑块   | 矩形或简单几何命中       |
| 少量散点    | CPU 屏幕距离检测      |
| 少量折线    | 点到线段距离          |
| 大规模散点   | GPU 拾取或空间分块     |
| 大规模三角网格 | GPU 拾取，必要时 BVH  |
| 重叠候选    | CPU 候选查询或按需重复拾取 |
| 区域选择    | 分块查询或 GPU 并行筛选  |

### **3.1 复用已有投影结果**

如果 Painter 排序阶段已经计算了屏幕投影或深度，应尽可能复用，而不是拾取时再执行一次完整投影。

对于静止相机，可以按需建立二维 Tile Grid。

例如将屏幕划分为 32×32 像素的网格，每个网格记录覆盖该区域的数据点索引。

查询时只检查与鼠标容差区域相交的网格。

推荐采用连续索引数组加网格偏移表，而不是每个格子独立分配一个 `Vec`，减少堆分配和内存碎片。

但相机持续旋转时，不应强制每帧重建网格。可以等相机稳定或出现拾取请求时再构建。

### **3.2 GPU 拾取按需启用**

建议验证 `R32Uint` 整数拾取纹理，使用紧凑的图元标识，避免颜色编码与解码误差。

全屏拾取附件有明确的内存成本：

### **拾取纹理理论显存占用**

不含深度附件、MSAA、行对齐及驱动额外开销

1080P · R32Uint

7.91 MiB

1080P · RG32Uint

15.82 MiB

4K · R32Uint

31.64 MiB

4K · RG32Uint

63.28 MiB

首版建议比较两种方案：

- 常驻全屏 ID 纹理，拾取时读取少量像素。
- 按需渲染小尺寸拾取目标，使用对应的子投影矩阵。

仅设置 Scissor 可以减少片元处理，但不会自动消除顶点计算，也不会减少全屏附件的分配。

GPU 回读采用异步映射与复用 staging buffer，不应在每次鼠标移动时阻塞渲染线程。

[image](https://www.google.com/s2/favicons?domain=https://docs.rs\&sz=32)

Rust+1



兼容模式下，拾取 Pass 必须遵循 Painter 顺序，不能擅自改用真实三维深度遮挡规则。

## **4. 数据编辑与共享引用**

### **4.1 数据身份与渲染资源分离**

不建议为每个点创建独立 Rust 对象。

可以使用连续数组、稳定索引、版本号和显式引用关系。

数据共享关系由胶水层明确注册

一种更节省内存的方式是让不同图元通过索引引用共享坐标 Buffer。

修改 A 时，只更新 A 对应的坐标，不必分别复制给散点和折线。

对于必须维护展开顶点的渲染路径，则使用稀疏反向依赖关系，定位需要更新的局部区间。

没有共享关系的数据，不必为每个元素额外建立依赖节点。

### **4.2 拖动预览不复制完整场景**

拖动期间只保存：

```
struct EditPreview {
    target: DataId,
    base_version: u64,
    original: [f64; 3],
    proposed: [f64; 3],
}
```

这是示意结构，并非最终 API。

预览期间，渲染器读取临时坐标；松手后将编辑提案提交给 Python。接受、修正或拒绝后，再更新确认状态。

这样不需要为了支持取消编辑而复制整份数据。

### **4.3 单点移动的局部更新**

以一百万个 f32 三维坐标为例：

| 更新方式       | 理论坐标上传量      |
| ---------- | ------------ |
| 全量上传       | 12,000,000 B |
| 更新 1024 个点 | 12,288 B     |
| 更新单个点      | 12 B         |

单点有效坐标载荷相差一百万倍，实际 GPU 上传还有对齐、暂存和命令开销。

建议使用脏区间合并，必要时复用 `StagingBelt`，减少大量小型上传产生的临时分配。

[image](https://www.google.com/s2/favicons?domain=https://docs.rs\&sz=32)

Rust



需要特别注意：单点改变后，Painter 深度顺序也可能变化。可以验证局部排序更新，但若自动缩放、坐标变换等影响全部数据，则必须重新计算。

## **5. 其他交互的低成本实现**

### **5.1 按钮、滑块**

Matplotlib 的 Slider 通过回调修改数据并触发 `draw_idle()`，本质上不要求底层实现完整 GUI 框架。

[image](https://www.google.com/s2/favicons?domain=https://matplotlib.org\&sz=32)

Matplotlib 3.11.2 documentation



GX 可采用简单事件路由和现有图元绘制。

对于已注册的颜色、透明度、大小、可见性等操作，直接修改对应状态。

对于任意 Python 回调，保留原有事件语义。不能为了提高性能，未经授权把所有连续回调改成松手时触发。

### **5.2 悬停与高亮**

不建议修改整个散点颜色数组。

只维护 `hovered_id`、`selected_id` 等少量状态，由 Shader 根据标识决定高亮颜色。

多选时可使用位图。一百万个对象的选择状态理论上仅需约 122 KiB，而不是为每个对象分配独立选择结构。

### **5.3 多视图联动**

pygfx 的 Controller 可以同时关联多个相机，并选择同步哪些状态；Matplotlib 也提供共享坐标轴和 `shareview`。

[image](https://www.google.com/s2/favicons?domain=https://docs.pygfx.org\&sz=32)

pygfx documentation+1



GX 可以让多个视图引用同一个逻辑视角或坐标范围状态，每个视图再计算自己的投影矩阵。

不需要通过 Python 反复广播相机变化，也不需要建立通用响应式框架。

### **5.4 事件合并与按需重绘**

鼠标输入频率可能高于显示刷新率。对于原生预览，可以累计相对位移，或者只处理最新的绝对位置，避免重复渲染中间状态。

但按下、释放、取消以及必要的 Python 回调不能随意丢弃。

如果窗口层使用 winit，可以利用其 `request_redraw()` 和重复重绘请求合并机制。

[image](https://www.google.com/s2/favicons?domain=https://docs.rs\&sz=32)

Rust



Matplotlib 的 Blitting 同样体现了复用静态背景的思想。GX 可在测量后考虑缓存不变的坐标轴、文字和静态图层，但必须保证绘制顺序正确。

[image](https://www.google.com/s2/favicons?domain=https://matplotlib.org\&sz=32)

Matplotlib 3.11.2 documentation



## **6. 建议验证的优化技术**

| 技术             | 主要收益      | 建议    |
| -------------- | --------- | ----- |
| 拖动目标锁定         | 消除重复拾取    | 首选    |
| 投影结果复用         | 减少重复数学计算  | 首选    |
| 脏区间上传          | 减少数据传输    | 首选    |
| 事件合并           | 减少重复渲染    | 首选    |
| 稀疏预览状态         | 避免完整数据备份  | 首选    |
| 共享坐标 Buffer    | 减少重复存储和更新 | 优先验证  |
| 屏幕 Tile Grid   | 加速局部拾取    | 按规模启用 |
| 异步 GPU 拾取      | 避免阻塞渲染线程  | 优先验证  |
| 局部 Painter 排序  | 减少排序计算    | 实验性   |
| BVH            | 加速大型网格查询  | 后续引入  |
| GPU Compute 筛选 | 加速海量数据框选  | 后续引入  |

不建议首版引入完整 ECS、通用依赖计算图、数学表达式解释器或全量撤销快照。这些机制会扩大底层职责，并带来额外内存和维护成本。

## **7. 最小实验与性能验收**

建议先建立独立 Rust 交互实验，不依赖完整 Python 接入。

| 实验        | 验证内容            |
| --------- | --------------- |
| T1：两点一线   | 共享数据、局部编辑、取消    |
| T2：重叠散点   | 默认命中、候选切换、稳定 ID |
| T3：百万散点   | CPU/GPU 拾取性能对比  |
| T4：百万散点拖动 | 上传量、排序成本、帧延迟    |
| T5：按钮与滑块  | 原生状态修改及事件路由     |
| T6：双视图    | 共享视角与独立投影       |
| T7：版本冲突   | 提案接受、拒绝、过期处理    |

重点记录 CPU/GPU 耗时、P95 交互延迟、内存与显存增量、每帧上传字节数、临时分配次数、拾取次数和 Python 调用次数。

同时验证透明、重叠、裁剪、不同 DPI、相机旋转及数据替换后的正确性。

## **8. 最终技术建议**

本轮调研中，最值得 GX 吸收的并不是某一个复杂算法，而是以下五种工程思想：

1. **Three.js：一次确定目标，后续只做必要的几何计算。**
2. **Matplotlib：将数据身份与绘制顺序分离。**
3. **pygfx：只上传变化的数据区间。**
4. **deck.gl：只在真正需要时获取更多拾取信息。**
5. **VTK：根据对象类型和数据规模选择不同算法。**

GX 应优先消除不必要的计算，再考虑加速剩余计算。尤其是重复投影、重复拾取、全量上传、同步回读和跨语言调用，这些问题的优化收益可能比直接引入复杂空间索引更大。

本轮仅提出技术选型建议，未修改计划书或代码，也未将尚未实测的优化收益视为已实现成果。
