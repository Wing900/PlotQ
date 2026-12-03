# GX API Specification v0.1

## 设计原则与强制约束

**GX 胶水层必须遵循本规范的思想和职责边界，绝对不能脱离本规范另起一套设计。**
本规范是 `gx-app` 及相关 API 胶水代码的设计依据。现有原型与本规范不一致的地方，
属于待调整项，不能反过来以原型实现为由改变规范。发现设计需要调整时，先在本规范
中明确变更及理由，再修改实现；不能在代码里悄悄扩大职责。

六条设计铁律：

1. **不重复造轮子。** 直接复用 gx-engine 的 Model、Revision、Renderer 和 Arena。
2. **不暴露 GPU 细节。** 用户不接触 Buffer、Lease、Uniform、Pipeline。
3. **不引入复杂场景系统。** 不搞 ECS、Scene Graph、自动数学依赖图。
4. **对象身份稳定。** Session 分配 ID，更新不换 ID，删除后不复用 ID。
5. **更新必须增量。** 数据、样式、变换、排序分别处理，不能无差别重建。
6. **复杂图形由用户组合。** 圆、箭头、函数曲线、曲面、几何图形由基础原语构造。

**胶水层代码硬上限：5000 行以内，最多 5000 行，绝不允许超过。**

- 统计胶水层全部手写 Rust 源码的物理行，包括空行、注释、示例、测试和构建脚本。
  以 `src-core/gx-app/**/*.rs` 为主要统计范围；其他目录新增的同职责胶水代码一并计入。
- 拆文件、拆 crate、移动目录，都不改变计数归属。禁止把胶水逻辑转移到 gx-engine
  或其他模块以规避上限；禁止把手写实现放入生成模板或其他扩展名以规避统计。
- 第三方依赖、已有 gx-engine 实现、字体等二进制资源、许可证和说明文档不计入。
- 保持正常格式与可读性，禁止压成超长行、滥用宏或生成代码掩盖实现规模。
- 修改胶水层时检查总行数；达到上限时停止增加代码，通过复用、删减或简化职责解决。
  不能以“后续再整理”为由突破上限。

我们要做一个非常薄的、保留式的绘图 API，让少量稳定操作调用已有 Rust/wgpu 引擎。
GX 不承担替用户推导数学关系的职责。用户可以用 5 个对象画简单图形，也可以用
500 个对象组合复杂的数学可视化。

**API 的价值在于让每一个操作足够简单、明确、可组合。**

## 一、最终架构：三种状态，互不混淆

### 对象数据（Model）

`Line2D`、`LineData`、`LineStyle` 保存用户真正想绘制的几何数据和基础样式，
通过 Revision 判断变化。

### 绘制属性（Draw Metadata）

`z_index`、`Space`、`clip`、绘制顺序由 GX 外壳管理，不修改底层 Model。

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
- GX 自动生成绘制请求。
- z_index、Space、clip 由外壳管理。
- 必须遵循本规范，胶水层代码总量最多 5000 行。

### 尚未冻结的细节

- 各类 Handle 的最终类型和 ID 分配。
- 各类 Style 的完整字段。
- 多坐标视图的表达方式。
- 各 Primitive 的增量更新和清理适配。
- 统一错误类型及具体错误枚举。

本轮已明确：InitCtx 负责创建和初始绘制属性；FrameCtx 负责更新、绘制属性与
remove / clear，不允许创建。无效或已删除句柄返回错误。ClipRect 使用左上原点的
逻辑屏幕像素，不随对象 Space 改变。set_space 保留原坐标值，只切换变换。

## 七、当前实现与规范的差异

本规范记录设计方向，不作为实现完成或画面验证通过的证明。代码状态与单摆截图
继续记录在 [gx-app 开发与验证记录](gx-app.md)。

现有原型有 5 类 2D 对象，已按规范修改为创建时接收内容与样式，z_index、Space、
clip 使用默认值并可按需设置；FrameCtx 已接入统一 remove / clear。
二维路径、矩形、三种 3D 外壳接口尚未接入，完整样式与错误枚举等仍需继续设计。
具体已编译、已运行和未验证的范围见开发记录，不能把接口存在当作验证通过。

5000 行限制按正常格式的实际源码统计，不以“几十行薄壳”等口头估计代替。
文档示例表达目标接口，当前原型尚未全部支持这些签名。

2026-12-03 保存本规范时，`src-core/gx-app` 共 7 个 Rust 文件、1459 个物理行
（包含空行和注释），距离 5000 行上限剩余 3541 行。此为当时统计，后续修改须重算。
仅统计该 crate 的命令如下；其他目录同职责的胶水代码仍须另外纳入总数：

```powershell
$glueLines = 0
Get-ChildItem -LiteralPath src-core/gx-app -Recurse -File -Filter '*.rs' |
    ForEach-Object {
        $glueLines += [System.IO.File]::ReadAllLines($_.FullName).Length
    }
$glueLines
```
