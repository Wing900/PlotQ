# PlotQ API Specification v0.1

## 设计原则与强制约束

**PlotQ 胶水层必须遵循本规范的思想和职责边界，绝对不能脱离本规范另起一套设计。**
本规范是 `plotq` 及相关 API 胶水代码的设计依据。现有原型与本规范不一致的地方，
属于待调整项，不能反过来以原型实现为由改变规范。发现设计需要调整时，先在本规范
中明确变更及理由，再修改实现；不能在代码里悄悄扩大职责。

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

### 被动视频输出扩展

用户已授权按 [视频实施计划](plotq-video-plan.md) 开发 Canvas 与 VideoWriter。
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
  f64 顶点、三角形索引和统一 FillStyle，仅不透明。尺寸按 DPI 转为物理像素。
- 3D 数据、样式分别标记变化，仅提交成功后发布已消费状态；相机变化保持几何。
  原生 scatter/mesh 的样式修改仍需替换其派生资源，不承诺零顶点上传。
  对象进入另一个深度段时，须向该段提交数据；外壳不另建 GPU 资源池。
- 五类对象均提供 `set_*_style`，保持原句柄与源数据；矩形/网格复用 FillStyle。
  AppError 提供稳定的 `kind()`：InvalidInput、InvalidHandle、Unsupported、Backend、
  Application。调用方不需要解析错误文本；Display 保留具体诊断。

### 浏览器嵌入扩展（Web）

用户已授权在隔离工作树实现最小浏览器端口。契约文件为
`src-core/plotq/src/web_api.rs`，由协调者提供，公开符号如下，签名不得改动：

```rust
pub trait WebRuntimeControl {
    fn on_frame(&mut self, now_ms: f64) -> Result<(), AppError>;
    fn resize(&mut self, width: u32, height: u32, dpr: f64) -> Result<(), AppError>;
    fn frame_presented(&self) -> u64;
    fn failure(&self) -> Option<&str>;
    fn dispose(&mut self);
}

pub trait WebAppExt: Sized {
    fn run_on_canvas<S: 'static, I, U>(
        self,
        canvas: web_sys::HtmlCanvasElement,
        setup: I,
        update: U,
    ) -> impl Future<Output = Result<Box<dyn WebRuntimeControl>, AppError>>
    where
        I: FnOnce(&mut InitCtx<'_>) -> Result<S, AppError> + 'static,
        U: FnMut(&mut S, &mut FrameCtx<'_>) -> Result<(), AppError> + 'static;
}
```

职责边界：

- 只在 `target_arch = "wasm32"` 且显式 feature `web` 下导出；原生构建不引入任何
  Web 类型，原生 `App::run`、离屏与视频入口签名保持不变。
- `run_on_canvas` 只做异步 GPU 初始化（`request_adapter` / `request_device`，
  WebGPU 后端），完成后返回拥有所有权的控制对象；不 `block_on`、不轮询等待。
- 浏览器实现复用已有 `Scene`、`InitCtx`、`FrameCtx`、`OffscreenRenderer` 与
  `FigureSurface`，不新增几何、场景语言或 GPU 资源池。
- `on_frame(now_ms)` 用毫秒时间戳推进既有用户 update 回调（换算为秒的 dt，首帧为 0），
  呈现真实 surface 结果；`frame_presented` 只在真实成功呈现后自增，初始化成功不计。
- `resize` 接收物理像素宽高与 DPR，逻辑尺寸用于输入映射；设备与表面错误通过
  `failure()` 与 `on_frame` 返回，不伪装成成功。
- 字体走既有内嵌字节与 manifest 机制：Web 路径不调用 `std::fs`、不扫描系统字体，
  不建立第二套文本栈；manifest 记录 `path` 只作为稳定身份，不读取文件。
- 输入监听器与帧资源归该运行时所有；`dispose` 幂等，移除监听器并释放资源，
  其后调用不再渲染。

本规范记录设计方向，不作为实现完成或画面验证通过的证明。代码状态与单摆截图
继续记录在 [plotq 开发与验证记录](plotq-app.md)。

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
