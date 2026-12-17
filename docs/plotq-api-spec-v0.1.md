# PlotQ API Specification v0.1

## 设计原则与强制约束

**PlotQ 胶水层必须遵循本规范的思想和职责边界，绝对不能脱离本规范另起一套设计。**
本规范是 `plotq` 及相关 API 胶水代码的设计依据。现有原型与本规范不一致的地方，
属于待调整项，不能反过来以原型实现为由改变规范。发现设计需要调整时，先在本规范
中明确变更及理由，再修改实现；不能在代码里悄悄扩大职责。

主项目以 Rust 原语为应用入口。2026-12-17 归档 Matplotlib 兼容层及旧自动布局实验，保留显式坐标变换、字体测量、文字绘制和原生场景合成。独立 Agg 参照仅用于对照研究，见[迁移记录](native-transition.md)。

六条设计铁律：

1. **不重复造轮子。** 直接复用 plotq-core 的 Model、Revision、Renderer 和 Arena。
2. **不暴露 GPU 细节。** 用户不接触 Buffer、Lease、Uniform、Pipeline。
3. **不引入复杂场景系统。** 不搞 ECS、Scene Graph、自动数学依赖图。
4. **对象身份稳定。** Session 分配 ID，更新不换 ID，删除后不复用 ID。
5. **更新必须增量。** 数据、样式、变换、排序分别处理，不能无差别重建。
6. **复杂图形由用户组合。** 圆、箭头、函数曲线、曲面、几何图形由基础原语构造。

**胶水层代码硬上限：7000 行以内，最多 7000 行，绝不允许超过。**

2026-12-04 用户将旧上限 5000 行调整为 7000 行；统计范围不变。
必要的错误处理、专项测试与接口契约不得为行数让步。

用户后续澄清：`tmp/` 中独立实验的物理模型、场景组合与交互独立计数，不属于内核
胶水层。下述示例计数适用于通用胶水示例；不得把通用胶水职责移到实验目录规避上限。

- 统计胶水层全部手写 Rust 源码的物理行，包括空行、注释、示例、测试和构建脚本。
  以 `src-core/plotq/**/*.rs` 为主要统计范围；其他目录新增的同职责胶水代码一并计入。
- 拆文件、拆 crate、移动目录，都不改变计数归属。禁止把胶水逻辑转移到 plotq-core
  或其他模块以规避上限；禁止把手写实现放入生成模板或其他扩展名以规避统计。
- 第三方依赖、已有 plotq-core 实现、字体等二进制资源、许可证和说明文档不计入。
- 保持正常格式与可读性，禁止压成超长行、滥用宏或生成代码掩盖实现规模。
- 修改胶水层时检查总行数；达到上限时停止增加代码，通过复用、删减或简化职责解决。
  不能以“后续再整理”为由突破上限。

我们要做一个非常薄的、保留式的绘图 API，让少量稳定操作调用已有 Rust/wgpu 引擎。
PlotQ 不承担替用户推导数学关系的职责。用户可以用 5 个对象画简单图形，也可以用
500 个对象组合复杂的数学可视化。

**API 的价值在于让每一个操作足够简单、明确、可组合。**

## 一、最终架构：三种状态，互不混淆

### 对象数据（Model）

`Line2D`、`LineData`、`LineStyle` 保存用户真正想绘制的几何数据和基础样式，
通过 Revision 判断变化。

### 绘制属性（Draw Metadata）

`z_index`、`Space`、`clip`、绘制顺序由 PlotQ 外壳管理，不修改底层 Model。

### GPU 资源（Renderer Resources）

Buffer、Arena Lease、Uniform、Texture、Pipeline 完全交给现有 Renderer 管理。

这三个层次必须分开。改变一条线的 `z_index`，不应该导致顶点数据重新上传；
改变 `Space`，不应该重新创建 GPU Buffer。这是增量更新的设计目标。

## 二、确定对外 API

### 分发能力边界（2026-12-04）

按需编译保持同一套 Model、Scene 与 Renderer。`plotq` 的 `image`、`fill`、
`bundled-font` 为默认启用的可选 feature；关闭时相应 API/资源不参与作品构建。
视频继续由 `video` 显式启用。文字、散点与原生窗口暂为公共基础能力，尚未全面拆分。
Cargo feature 是能力声明，不根据用户循环中的实际绘制自动推断。

字体来源沿用显式配置：`App::fonts(FontManifest)` 读取可核验的字体文件；
新增 `App::font(EmbeddedFont)` 接受程序内嵌的单个常规字重 TTF，包含 family、bytes、
sha256、license 四项元数据，复用现有字体校验和排版服务。两种设置最后调用者生效。
关闭 `bundled-font` 且未配置字体时返回明确错误；不偷偷读取系统字体或下载资源。
字体子集由作品构建方准备，内核不分析场景文本、不自行删减字形。

### 原生 GPU 后端（2026-12-17）

窗口和离屏入口共享平台选择。macOS 使用 Metal，Windows 使用 DX12，Linux 使用 Vulkan。实验性折线筛选独立开关，应用无需为选择 Metal 启用筛选。后端选择和设备枚举由内核负责，调用方接口保持不变。验证范围见 [GPU 平台与窗口](plotq-api.md#gpu-平台与窗口)。

### 1. 初始化：创建对象

保留 `InitCtx`。

```rust
let line = ctx.add_line(
    points,
    LineStyle::new()
        .width(2.0)
        .color(Color::BLUE),
)?;

let scatter = ctx.add_scatter(
    points,
    ScatterStyle::new()
        .size(8.0)
        .color(Color::RED),
)?;

let text = ctx.add_text(
    "A",
    [1.0, 2.0],
    TextStyle::default(),
)?;
```

原则：

- 内容优先，样式其次。
- 样式使用链式默认值。
- 返回强类型 Copy Handle。
- ID 由 Session 分配。
- 不要求用户提供 GPU 资源信息。
- 不要求用户填写生命周期参数。

### 2. 绘制属性：默认值 + 按需修改

第一版直接采用对象级属性，不引入 Layer 系统。

```rust
ctx.set_z_index(line, 10)?;
ctx.set_space(line, Space::World)?;
ctx.set_clip(line, Some(clip))?;
```

| 属性 | 默认值 |
| --- | --- |
| z_index | 0 |
| Space | World |
| clip | None |
| 创建顺序 | 自动记录 |

同一个 z_index 下保持创建顺序，保证结果确定。

Layer 本质上是批量管理一组对象的共同绘制属性。现在每个对象保存属性已经足够。
未来确实需要批量修改时，可以增加轻量 Layer，不需要父子场景树。

### 3. 每帧更新：修改原对象

```rust
ctx.set_line(line, &new_points)?;
ctx.set_scatter(scatter, &new_points)?;
ctx.set_text(text, "B")?;
```

**更新必须修改原有 Model，不能重新创建同 ID 的 Model。**

内部直接使用现有 `commit()`，维护原有 Revision。

以下是折线在存储有效、容量充足时应遵守的更新目标：

| 操作 | 数据 Revision | GPU 顶点上传 |
| --- | --- | --- |
| 修改顶点 | 增加 | 需要 |
| 修改颜色 | 不增加 | 不需要 |
| 修改线宽 | 不增加 | 不需要 |
| 修改 z_index | 不增加 | 不需要 |
| 修改 Space | 不增加 | 不需要 |
| 修改 clip | 不增加 | 不需要 |

后面几项是否需要更新 Uniform 或帧结构，由现有渲染缓存机制决定。
共享缓冲扩容、缓存淘汰和失效恢复可能触发重新上传；这张表不构成对所有图元、
所有底层路径的无条件零上传承诺。各 Primitive 的具体适配须保持已知差异可见。

### 4. 删除：统一用户语义，保留底层差异

```rust
ctx.remove(line)?;
ctx.remove(scatter)?;
```

外壳负责：

1. 删除 CPU 对象。
2. 使对应 Handle 失效。
3. 调用对应 Renderer 的缓存清理接口；对缺少独立删除入口的图元，适配其现有清理机制。

不同对象仍使用各自的清理实现，不新增第二套 GPU 对象管理系统。
`clear()` 保留共享缓冲容量；彻底重置 Arena 属于高级资源管理，不放进普通用户 API。

## 三、FrameCtx 如何组织每一帧

用户不需要每帧手动构造以下底层请求：

```rust
LineRenderRequest {
    line,
    view,
    appearance,
    dash,
}
```

这些请求全部由外壳生成。

```text
FrameCtx：用户更新对象数据和绘制属性
    ↓
绘制请求组装
    ├─ 收集当前可见对象
    ├─ 根据 z_index 稳定排序，同层保持创建顺序
    ├─ 根据 Space 生成坐标变换
    ├─ 生成 LineView、Appearance 等请求
    └─ 生成 FigureItem 和 ClipRect
    ↓
现有 render/chart：接收 FigureFrame
    ↓
现有 Renderer → wgpu
```

三个要求：

- 排序是全局的，不能由各个 Primitive Renderer 分别排序。
- `Space` 只决定使用哪个变换，不负责计算数学关系。
- `LineView`、`LineAppearance`、`FigureItem` 都是内部组装结果，不能强迫用户每帧填写。

Line 的 `LineAppearance` 和 `LineDash` 作为对象的持久绘制属性保存在外壳中。
用户设置一次，后续自动生成请求。

外层 `LineStyle` 可以整合底层的 `LineStyle`、`LineAppearance` 和 `LineDash`，
让用户只面对一套链式样式 API，内部再拆分传给现有引擎。
避免同一条线出现两三个样式参数对象；具体完整字段仍待设计。

## 四、第一版 API 的完整分类

冻结的核心动词方向：

| 动词 | 用途 |
| --- | --- |
| `add_*` | 创建绘图对象 |
| `set_*` | 更新对象数据或样式 |
| `set_z_index` | 修改绘制顺序 |
| `set_space` | 修改坐标空间 |
| `set_clip` | 修改裁剪区域 |
| `remove` | 删除对象 |
| `clear` | 清空当前绘图对象 |

基础对象维持已有引擎能力，不增加数学专用图元：

| 对象 | API |
| --- | --- |
| 二维折线 | `add_line / set_line` |
| 二维路径 | `add_path / set_path` |
| 填色 | `add_fill / set_fill` |
| 散点 | `add_scatter / set_scatter` |
| 图片/热力图 | `add_image / set_image` |
| 文字 | `add_text / set_text` |
| 矩形 | `add_rect / set_rect` |
| 三维折线 | `add_line3d / set_line3d` |
| 三维散点 | `add_scatter3d / set_scatter3d` |
| 三维网格 | `add_mesh3d / set_mesh3d` |

这张表是对外能力设计清单，不意味着当前外壳已经全部实现，也不意味着内部要
统一成一个巨型对象结构。各能力只接入已有引擎，不借此扩展成数学框架。

## 五、身份和已有资源系统的复用

现有 `LineId(u64)` 可以继续使用。外壳负责唯一 ID 分配，并保证在对应 Renderer
的使用期间不重复使用。暂时不引入 SlotMap 或 ECS 式句柄系统。

CPU Model 是用户数据的唯一来源；Renderer 中的 DenseLineStore 和 LineResources
保存派生资源。外壳可以组织 CPU 对象与绘制属性，不能再建立一套独立 GPU Buffer 池。

## 六、冻结状态

### 已确定的 API 设计方向

- 扁平化保留句柄。
- 基础原语组合。
- InitCtx / FrameCtx。
- Rust 自由组合数学对象。
- 显式更新。
- PlotQ 自动生成绘制请求。
- z_index、Space、clip 由外壳管理。
- 必须遵循本规范，胶水层代码总量最多 7000 行。

### 尚未冻结的细节

交互原语可能需要开发，但目前尚未得到充分关注，具体需求和职责边界仍待梳理。

- 各类 Handle 的最终类型和 ID 分配。
- 各类 Style 的完整字段。
- 多坐标视图的表达方式。
- 各 Primitive 的增量更新和清理适配。
- 后端错误的更细分类与多视图错误协议。

本轮已明确：InitCtx 负责创建和初始绘制属性；FrameCtx 负责更新、绘制属性与
remove / clear，不允许创建。无效或已删除句柄返回错误。ClipRect 使用左上原点的
逻辑屏幕像素，不随对象 Space 改变。set_space 保留原坐标值，只切换变换。

## 七、当前实现与规范的差异

### 运行时公式与文字混排设计扩展

运行时 TeX 数学排版属于设计计划，排版模块应可独立替换。
对外沿用 TextId、add_text/set_text 与原有绘制属性；普通字符串、公式和混排作为内容形态。
数学解析与排版放入可选底层模块，输出 PlotQ 自有布局结果；胶水只接入创建、更新和绘制组织。
复用既有文字与几何渲染资源，不新增独立资源池、自动变量依赖或公式动画系统。
内部分式/上下标布局属于文字内容处理，不扩展为窗口布局或数学求解。
首版缓存不变公式，变化的内容允许整对象重排；不宣称已支持高频数字的局部排版。
7000 行约束继续按真实职责核算，其他目录的同职责适配与专项测试不得漏算。

### 加速接口的职责边界（2026-12-12）

InitCtx 与 FrameCtx 的 `cache_background(through_z: Option<i32>)` 只声明背景范围。Scene 根据绘制顺序、对象修改、尺寸、缩放和视图判断是否复用，仅在提交成功后发布缓存状态。Composition 管理单个 MSAA4 背景附件与逐样本恢复，沿用同一次提交。运行时标识约束回读缓冲、窗口表面和三维资源的跨设备复用。

InitCtx 的 `add_sampled_line(origin, step, y, style)` 复用 LineId 和 Line2D。X 为 f64 的起点加下标乘步长，允许负步长。FrameCtx 的 `swap_line` 和 `swap_line_y` 分别交换普通 XY 和固定采样轴下的等长 Y。输入校验失败时不交换、不推进修订。普通 XY 编辑会终止固定采样模式。模型持有坐标轴与样本，渲染器选择可验证的下标重建、缓存 X 或完整 XY，负责并行编码、上传和资源失效。胶水不管理工作线程、管线布局或缓存。具体签名和成本见 [API 手册](plotq-api.md#交换折线数据)。

可选的 [实验性拐角筛选](plotq-api.md#实验性拐角筛选) 由离屏合成层判断适用条件，Stroke 管理线身分块、拐角筛选、等间距折线的双投影局部覆盖去重、候选记录和间接绘制，硬件完成采样覆盖。模型、胶水层及绘制循环不管理筛选结果。默认关闭。

FrameCtx 的 `set_line_owned`、`set_line_range`、`append_line` 由同一 Line2D 维护数据和修订。连续区间覆盖只记录最近一次修改及前驱版本，渲染器必须核对驻留版本、索引映射和存储代次后才能局部上传。修改首点或无法证明一致时全量更新。内核可在同一视图下复用未变实线点的编码，须保持精度检查、断点和去重语义，虚线使用完整长度。胶水层不维护第二份几何缓存。内核可保守缩减可见绘制区间，须保留跨界线段、拐角和原始端帽语义，不改变完整数据、坐标范围和精度错误时序。合成器可以按绘制顺序、对象身份、修订、视图和样式复用首条不透明长实线的稳定采样，只在成功提交后发布。缓存受尺寸预算约束，显式背景优先，胶水层不复制模型或管理纹理。

`set_line_transform` 用绝对分轴缩放和平移组合到对应对象的线性映射，保持原始点及数据修订不变。预览和实际绘制共用同一映射。其作用域限于二维折线。

二维折线通过 InitCtx / FrameCtx 的 `set_line_preview` 显式选择有损预览。原始 Model 保持权威数据，内核按数据修订和横向映射派生预览，使用独立资源身份。导出沿用当前画布设置。

`GpuRuntime` 显式管理设备、队列及可共享管线。`App::offscreen_with` 只在创建 Canvas 时借用运行时。场景、可变资源与对象身份归各自画布，禁止跨画布复用句柄。原有 `offscreen` 保留独立设备路径。

### 被动视频输出扩展

2026-12-12 更新。InitCtx 和 FrameCtx 保留两阶段权限，共用排序、坐标空间、裁剪、背景缓存、折线预览、图片范围及三维相机的实现。二维散点与文字分别通过 set_scatter_style 和 set_text_style 更新样式，矩形和三维网格改色统一使用 set_color。

唯一视频构造入口为 `VideoWriter::new`，`VideoOptions.slots` 默认 2，可指定 2 或 3。普通 capture 在调用者线程提交快照，PendingReadback 持有设备与回读缓冲，后台线程按序消费快照并返还槽位。满时阻塞。capture 成功代表帧已入队，最终写入结果由 finish 确认。诊断接口按帧等待同一个编码线程返回计时。

Canvas 与 VideoWriter 的使用方式见 [视频输出](plotq-video.md)。
Canvas 允许显式更新和绘制，复用已有对象/上下文；VideoWriter 仅抓取已提交画面，
不控制主循环或时间，不成为 SceneItem，不增加数学与物理职责。固定尺寸、固定
播放 FPS、显式 capture/finish；可选编码依赖，通用胶水代码仍全部计入 7000 行。

### 剩余原语的接入约定

- Path 使用已有 Path2D / PathUpdate 和 GPU 曲线管线，公开 PathCommand；第一版
  表示描边路径，复用 LineStyle，虚线路径沿用底层限制并在 API 边界拒绝。
- Rect 是有稳定句柄的轴对齐填色矩形，使用对象 Space 的两个对角点，复用
  FigureRect；边界归一化，零面积合法，样式复用 FillStyle。
- 3D 数据由外壳持有，资源复用 Scene3d。相机由用户显式提供 Camera3dRequest，
  复用已有相机求解；不增加自动范围、自动相机或数学依赖推导。
- 3D 对象仅接受 World。全局稳定排序后，相邻且 clip 相同的 3D 对象组成一个
  Scene3d 深度段；二维对象或不同裁剪会分隔深度段。各段按全局顺序合成。
  段内沿用现有引擎语义：网格共享深度，线和散点作为前景，不能承诺它们被网格遮挡。
- 3D 折线复用 LineStyle，仅实线、不透明；散点复用 ScatterStyle；网格接收
  f64 顶点、三角形索引和统一 FillStyle。alpha 为 0 时跳过，255 时写深度，其余值通过深度测试后按光学厚度累积，异色透明面近似混色。尺寸按 DPI 转为物理像素。
- 3D 数据、样式分别标记变化，仅提交成功后发布已消费状态；相机变化保持几何。
  原生 scatter/mesh 的样式修改仍需替换其派生资源，不承诺零顶点上传。
  对象进入另一个深度段时，须向该段提交数据；外壳不另建 GPU 资源池。
- 五类对象均提供 `set_*_style`，保持原句柄与源数据；矩形/网格复用 FillStyle。
  AppError 提供稳定的 `kind()`：InvalidInput、InvalidHandle、Unsupported、Backend、
  Application。调用方不需要解析错误文本；Display 保留具体诊断。

本规范记录设计方向，不作为实现完成或画面验证通过的证明。当前接口见 [API 手册](plotq-api.md)。

现有外壳已接入 7 类 2D 和 3 类 3D 对象，创建时接收内容与样式，z_index、Space、
clip 使用默认值并可按需设置；FrameCtx 提供更新与统一 remove / clear。
3D 需显式相机且只接受 World，限制见上面的接入约定；五类样式和公共错误分类已接入。
具体已编译、已运行和未验证的范围见开发记录，不能把接口存在当作验证通过。

7000 行限制按正常格式的实际源码统计，不以“几十行薄壳”等口头估计代替。
文档示例表达目标接口，当前原型尚未全部支持这些签名。

2026-12-03 保存本规范时，`src-core/plotq` 共 7 个 Rust 文件、1459 个物理行
（包含空行和注释），距离当时 5000 行上限剩余 3541 行。此为当时统计，后续修改须重算。
仅统计该 crate 的命令如下；其他目录同职责的胶水代码仍须另外纳入总数：

```powershell
$glueLines = 0
Get-ChildItem -LiteralPath src-core/plotq -Recurse -File -Filter '*.rs' |
    ForEach-Object {
        $glueLines += [System.IO.File]::ReadAllLines($_.FullName).Length
    }
$glueLines
```
