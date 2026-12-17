# PlotQ Rust API 使用手册

示例使用 `use plotq::*;`。设计原则见 [API 总纲](plotq-api-spec-v0.1.md)。

本手册面向 Rust `plotq`。2026-12-17 起，Matplotlib 后端、Python 绑定和旧内核自动刻度、布局接口已归档。应用显式提供坐标、刻度与标签。旧项目的恢复方式和移除的底层接口见[迁移记录](native-transition.md)。

## GPU 平台与窗口

原生窗口和离屏画布共用内核的 GPU 初始化逻辑。使用默认的 `plotq` 依赖即可，应用无需指定后端或开启实验性折线筛选。同一份源代码需要为各目标分别构建。

| 编译目标 | 默认后端 | 截至 2026-12-17 的验证范围 |
|---|---|---|
| Windows x64 | DX12 | 既有窗口验收记录。本次通过 MSVC 目标交叉编译检查 |
| macOS arm64 | Metal | 默认和实验性折线筛选配置均通过编译检查。窗口应用完成 Release 构建并链接 Metal。已有离屏实验记录，窗口呈现、准星与缩放待实测 |
| Linux x64 | Vulkan | GNU 目标通过交叉编译检查，离屏和窗口均待实测 |

需要支持对应后端的集成或独立 GPU。窗口还要求设备能向目标表面呈现。Linux 需要 Vulkan 驱动，窗口需要可用的 X11 或 Wayland 会话。没有 OpenGL 或软件回退。其他系统尚未接入原生 GPU 后端。

## 原语写到哪了

**10 类绘图原语已接入创建与更新接口。视频是输出能力，单独列出。**
“已实现”表示接口和绘制路径存在；具体像素、性能和故障覆盖需要查验收记录。

| 原语 | 创建：InitCtx | 更新：FrameCtx | 当前支持边界 |
| --- | --- | --- | --- |
| 二维折线 | `add_line` → `LineId` | 等间距采样、缓冲区交换、整批替换、区间覆盖、追加、变换、`set_line_style`、`set_line_preview` | 连续折线、实线/虚线，线宽用逻辑像素 |
| 二维散点 | `add_scatter` → `ScatterId` | `set_scatter`、`set_scatter_style`、`set_color` | 实心圆，同一对象共享直径 |
| 多边形填充 | `add_fill` → `FillId` | `set_fill`、`set_color` | 简单多边形外环；无孔洞接口 |
| 文字 | `add_text` → `TextId` | `set_text`、`set_position`、`set_text_style`、`set_color` | 单行，位置为基线左端，字号可更新 |
| 图片 | `add_image` → `ImageId` | `set_image`、`set_image_pixels`、`set_image_extent` | 固定尺寸 RGBA8、最近邻采样 |
| 路径 | `add_path` → `PathId` | `set_path`、`set_path_style` | 直线、二次/三次 Bezier、闭合描边；暂不支持虚线和路径填充 |
| 矩形 | `add_rect` → `RectId` | `set_rect`、`set_color` | 轴对齐填充；反向角点归一化，零面积合法 |
| 三维折线 | `add_line3d` → `Line3dId` | `set_line3d`、`set_line3d_style` | World 坐标、不透明实线、前景绘制 |
| 三维散点 | `add_scatter3d` → `Scatter3dId` | `set_scatter3d`、`set_scatter3d_style` | World 坐标、圆点、前景绘制 |
| 三维网格 | `add_mesh3d` → `Mesh3dId` | `set_mesh3d`、`set_color` | 三角索引、统一 RGBA 色。同段透明面累积混色 |
| 视频输出 | `VideoWriter::new` | `capture`、`finish` | 可选 feature，固定尺寸，H.264/MP4，无音频 |

现有边界不等于完整 Agg 支持，也不提供自动刻度、布局或物理解算。

## 第一个窗口

默认启用 `image`、`fill`、`bundled-font`。视频由 `video` 单独启用。
交互作品可以关闭默认能力：

```toml
[dependencies]
plotq = { path = "../PlotQ/src-core/plotq", default-features = false }

[profile.dist]
inherits = "release"
opt-level = "s"
lto = "fat"
codegen-units = 1
strip = "symbols"
panic = "abort"
```

这个组合保留曲线、路径、矩形、散点、文字、3D 和窗口交互，移除图片、
多边形填充、完整内嵌字体及视频编码。文字排版和 GPU 公共基础仍会参与编译。
关闭内嵌字体后，用 `.fonts(FontManifest)` 提供文件，或将作品字体子集编入 EXE：

```rust
let app = App::new("Experiment", 1280, 800).font(EmbeddedFont {
    family: "DejaVu Sans",
    bytes: include_bytes!("../assets/subset.ttf"),
    sha256: "填写该文件的 SHA-256",
    license: "Bitstream Vera / DejaVu",
});
```

`EmbeddedFont` 用于单个常规字重 TTF；多字重、TTC 或多字体回退继续使用
`FontManifest`。字体仍经过 SHA-256 和现有字族校验。字体子集须包含作品实际字符，
分发时附带原字体许可证。未提供字体来源时初始化返回错误。
`font` 与 `fonts` 最后一次设置生效。`panic = "abort"` 使 panic 终止进程，
正常的 `Result` 错误返回保持有效。此配置优先体积，性能尚未重新测量。

在项目内依赖 `plotq`，导入 `use plotq::*;`。以下为完整 `main.rs`：

```rust
use plotq::*;

fn main() -> Result<(), AppError> {
    App::new("PlotQ", 800, 600)
        .view_world([0., 0.], 6.)
        .run(
            |ctx| {
                let point = ctx.add_scatter(
                    [[1., 0.]],
                    ScatterStyle::new().size(12.).color(Color::RED),
                )?;
                Ok((point, 0_f64))
            },
            |(point, time), ctx| {
                *time += f64::from(ctx.dt());
                ctx.set_scatter(*point, &[[time.cos(), time.sin()]])?;
                Ok(())
            },
        )
}
```

`run(setup, update)` 在主线程运行窗口事件循环。setup 调用一次，返回用户状态；
每帧 update 更新已有对象，随后引擎绘制。错误通过 `Result` 返回，窗口循环退出。
对象只在 `InitCtx` 创建；`FrameCtx` 提供更新、隐藏和删除，没有 add 接口。

## 不开窗口，自己控制循环

```rust
use plotq::*;

fn main() -> Result<(), AppError> {
    let (mut canvas, point) = App::new("offscreen", 800, 600)
        .offscreen(|ctx| ctx.add_scatter([[0., 0.]], ScatterStyle::new()))?;
    for frame in 0..120 {
        let t = f64::from(frame) / 60.;
        canvas.update(1. / 60., |ctx| {
            ctx.set_scatter(point, &[[t.cos(), t.sin()]])
        })?;
        canvas.render()?;
    }
    Ok(())
}
```

`offscreen(setup)` 返回 `(Canvas, 用户状态)`，无需 video feature。
`update(dt, callback)` 仅执行更新；dt 必须有限且非负，并原样提供给 `ctx.dt()`。
`render()` 提交绘制，时间、帧序号和物理步进均由调用者决定。
Canvas 尺寸固定，单位为物理像素；无键鼠事件输入。窗口尺寸参数为逻辑像素。

### 多个 Canvas 共用 GPU

同一张画布连续出帧时，复用已有 Canvas 即可。批量生成不同尺寸或不同场景时，用 `GpuRuntime::new() -> Result<GpuRuntime, AppError>` 初始化一次设备，再把同一个引用传给每次 `App::offscreen_with(&gpu, setup)`。回调、返回值和错误类型与 `offscreen(setup)` 一致。

```rust
use plotq::*;

fn main() -> Result<(), AppError> {
    let gpu = GpuRuntime::new()?;
    let setup = |ctx: &mut InitCtx<'_>| {
        ctx.add_line([[-3., -1.], [0., 2.], [3., -1.]], LineStyle::new())
    };
    let (mut preview, _) = App::new("preview", 640, 360).offscreen_with(&gpu, setup)?;
    let (mut full, _) = App::new("full", 1920, 1080).offscreen_with(&gpu, setup)?;
    preview.render()?;
    full.render()?;
    Ok(())
}
```

- 设备与队列由运行时共享。实线管线首次使用时按采样数创建，同一运行时后续复用。共享队列上的工作可能相互等待。
- 每张画布独立持有绘制目标、场景、对象句柄、字体服务、上传和回读状态。禁止跨画布使用对象句柄。释放运行时后，已有画布仍可使用。
- `offscreen(setup)` 保留独立设备路径。窗口 `run` 未接入共享运行时。设备丢失时需要重建运行时及受影响的画布。
- 该接口用于减少重复初始化工作。首张画布仍有设备和管线开销。

## 坐标、样式与顺序

| 项目 | 约定 |
| --- | --- |
| 默认坐标 | `Space::World`，等比例、Y 向上；默认视图中心 `[0,0]`，高度 10 |
| 屏幕坐标 | `Space::Screen`，左上为原点、Y 向下；单位为逻辑像素 |
| 线宽/散点直径/字号 | 逻辑像素，独立于 World 缩放 |
| 颜色 | `Color::rgba(r,g,b,a)`，straight sRGB8；内核按各绘制路径处理 |
| 背景 | `App::background(color)`，要求 alpha=255 |
| 绘制顺序 | `z_index` 从小到大；相同 z 按创建顺序 |
| 裁剪 | `ClipRect` 始终使用左上原点的逻辑屏幕像素，独立于对象坐标 |
| 3D | 只接受 World；由显式共享相机投影 |

创建后，setup 内可设置 `set_space`、`set_z_index` 和 `set_clip`，update 内也可修改。

```rust
// setup 回调中的片段
let panel = ctx.add_rect(
    [[20., 20.], [240., 80.]],
    FillStyle::new().color(Color::rgba(235, 240, 250, 255)),
)?;
ctx.set_space(panel, Space::Screen)?;
ctx.set_z_index(panel, 10)?;
ctx.set_clip(panel, Some(ClipRect::new(0., 0., 800., 600.)?))?;
```

| 样式 | 构造与设置 |
| --- | --- |
| `LineStyle` | `new()`、`width(f64)`、`color(Color)`、`cap(LineCap)`、`join(LineJoin)`、`miter_limit(f32)` |
| 虚线 | `LineStyle::dashed(&[f64]) -> Result<LineStyle, AppError>`，交替实/空长度；仅二维折线接入 |
| `ScatterStyle` | `new()`、`size(f64)`、`color(Color)`；默认黑色、直径 6 |
| `FillStyle` | `new()`、`color(Color)`；默认黑色 |
| `TextStyle` | `TextStyle { size: 16., color: Color::BLACK }`；也支持 `Default` |

样式 Builder 的多数参数在 add/set 时验证，创建 Builder 成功不代表输入已被接受。
`set_color(id, color)` 适用于除图片之外的十类对象中的九类；图片通过像素更新变色。
二维散点和文字目前只能通过已有 setter 更新颜色/内容等，不能假设存在完整样式 setter。

## 创建与更新参数

以下参数列表省略 `&mut self`，所有 add/set 均返回 `Result<..., AppError>`。
add 成功返回上表对应 Id，set 成功返回 `()`；二维/三维点均使用 f64。

| 接口 | 参数 |
| --- | --- |
| `add_line` / `add_scatter` | `points: impl AsRef<[[f64; 2]]>, style: LineStyle / ScatterStyle` |
| `set_line` / `set_scatter` | `id: 对应Id, points: &[[f64; 2]]` |
| `add_sampled_line` | InitCtx，`origin: f64, step: f64, y: Vec<f64>, style: LineStyle`，返回 `Result<LineId, AppError>` |
| `swap_line` | FrameCtx，`id: LineId, points: &mut Vec<[f64; 2]>`，返回 `Result<(), AppError>` |
| `swap_line_y` | FrameCtx，`id: LineId, y: &mut Vec<f64>`，返回 `Result<(), AppError>` |
| `set_line_owned` | `id: LineId, points: Vec<[f64; 2]>`，移交整批点，空数组清空 |
| `set_line_range` | `id: LineId, start: usize, points: &[[f64; 2]]`，从零起算，等长覆盖 |
| `append_line` | `id: LineId, points: &[[f64; 2]]`，追加到尾部 |
| `set_line_transform` | `id: LineId, scale: [f64; 2], offset: [f64; 2]`，先分轴缩放再平移 |
| `set_line_preview` | `id: LineId, enabled: bool`，InitCtx 与 FrameCtx 均可调用，返回 `Result<(), AppError>` |
| `add_fill` | `exterior: impl AsRef<[[f64; 2]]>, style: FillStyle` |
| `set_fill` | `id: FillId, exterior: &[[f64; 2]]` |
| `add_text` | `content: &str, position: [f64; 2], style: TextStyle` |
| `set_text` / `set_position` | `id: TextId, text: &str` / `id: TextId, position: [f64; 2]` |
| `add_image` | `width: u32, height: u32, pixels: &[u8]` |
| `set_image` | `id: ImageId, pixels: &[u8]` |
| `set_image_pixels` | `id: ImageId, rect: PixelRect, bytes: &[u8]` |
| `set_image_extent` | `id: ImageId, extent: [f64; 4]`；setup/update 均可调用 |
| `add_path` / `set_path` | `commands: impl AsRef<[PathCommand]>, style: LineStyle` / `id: PathId, commands: &[PathCommand]` |
| `add_rect` / `set_rect` | `corners: [[f64; 2]; 2], style: FillStyle` / `id: RectId, corners: [[f64; 2]; 2]` |
| `add_line3d` / `add_scatter3d` | `points: impl AsRef<[[f64; 3]]>, style: LineStyle / ScatterStyle` |
| `set_line3d` / `set_scatter3d` | `id: 对应Id, points: &[[f64; 3]]` |
| `add_mesh3d` | `points: impl AsRef<[[f64; 3]]>, indices: &[u32], style: FillStyle` |
| `set_mesh3d` | `id: Mesh3dId, points: &[[f64; 3]], indices: &[u32]` |

二维样式更新保留对象 ID。散点直径须非负、有限且平方有限，点坐标保持不变。字号须为正有限值，变化时重新排版，单独改色复用排版。两种样式都整体替换。原矩形和三维网格样式更新改用 `ctx.set_color(id, color)?`，三维网格可通过颜色的 alpha 在隐藏、半透明和不透明之间切换。

```rust
ctx.set_scatter_style(points, ScatterStyle::new().size(10.).color(Color::RED))?;
ctx.set_text_style(label, TextStyle { size: 20., color: Color::BLACK })?;
```

样式更新接口接收 `(id: 对应Id, style: 对应Style)`，支持范围见第一张表。

### 路径

`PathCommand` 支持：

```rust
PathCommand::MoveTo([x, y]);
PathCommand::LineTo([x, y]);
PathCommand::QuadTo { control: [cx, cy], to: [x, y] };
PathCommand::CubicTo {
    control1: [c1x, c1y], control2: [c2x, c2y], to: [x, y],
};
PathCommand::ClosePath;
```

上面是命令形状示意，变量需由调用者定义。空路径合法；坐标必须有限。
路径描边支持 cap/join，填充使用独立的简单多边形接口 `add_fill`。

### 图片与字体

图片输入为紧密排列的 straight RGBA8，row 0 在顶部，长度为 `width*height*4`。
初始 extent 为 `[0,width,0,height]`；自定义 extent 的顺序为
`[left,right,lower_y,upper_y]`。`set_image` 保持原图尺寸。
`PixelRect { x, y, width, height }` 为 texel 子区域，必须非空且完全在图内，
bytes 长度为该区域 `width*height*4`。

文字默认使用随库字体；中文需要通过 `App::fonts(FontManifest)` 显式配置字体。
字体对象沿用引擎 `TextService`，示例配置见 [光学示例](../playground/examples/optics.rs)。

### 三维相机

setup/update 均可调用 `set_camera3d(Camera3dRequest)`；绘制 3D 前应显式设置相机。
以下为 setup 回调中的片段：

```rust
ctx.set_camera3d(Camera3dRequest {
    limits: [[-2., 2.]; 3],
    box_aspect: [1.; 3],
    zoom: 1.,
    elev_deg: 25.,
    azim_deg: -60.,
    roll_deg: 0.,
    distance: 10.,
    projection: Projection3d::Orthographic,
})?;
let mesh = ctx.add_mesh3d(
    [[-1., -1., 0.], [1., -1., 0.], [0., 1., 0.]],
    &[0, 1, 2],
    FillStyle::new().color(Color::rgba(110, 202, 193, 96)),
)?;
// 在 update 回调中用保留的 mesh 句柄调节透明度
// ctx.set_color(mesh, Color::rgba(110, 202, 193, 160))?;
```

透视投影使用 `Projection3d::Perspective { focal_length: f64 }`。
limits 各轴跨度非零，aspect/zoom 为正；其他有效域由现有相机求解器验证。
网格索引按三个一组构成三角形，索引必须在顶点范围内。
同一连续 3D 段的网格共享深度。二维对象或裁剪变化可能分段。3D 折线和散点仍在网格之上绘制。

### 三维网格透明度

`add_mesh3d` 的 `FillStyle` 和 `set_color` 都接收 straight RGBA8。无需预乘 RGB。修改颜色保留句柄，会替换网格派生资源。单独移动相机可复用几何。

| alpha | 绘制方式 |
|---|---|
| 0 | 跳过网格，不遮挡其他对象 |
| 1–254 | 双面绘制，接受同段不透明网格的深度测试，不写深度 |
| 255 | 不透明，读写深度 |

透明面按采样点累积光学厚度。令 `a = alpha / 255`，各片元的权重为 `d = -ln(1-a)`，混合色为编码 sRGB 的 `Σ(d·RGB)/Σd`，总不透明度为 `1-exp(-Σd)`。单层与同色多层遵循普通透明度叠加关系。双面闭合体会同时累积前后表面，例如两个 50% 的面合计约 75%。避免提交重复三角形。

不同颜色的透明面采用与提交次序无关的近似混色，近处透明面不会优先盖住远处透明面。`set_z_index` 在同段内不能改变这种混色关系。此模式不计算折射、光照或精确的逐层遮挡。

首次绘制可见半透明网格时，渲染器按画布尺寸分配一张共享 RGBA16Float 纹理，各段依次清空复用。每个透明段增加一次累积绘制，前景绘制时完成合成。额外纹理约占 `宽 × 高 × 采样数 × 8` 字节（1080p、4× MSAA 约 63.3 MiB）。窗口尺寸变化或渲染器释放时回收。纯不透明场景不创建此纹理。

本次改动覆盖 Rust `plotq` 的窗口、离屏和视频共用绘制路径。直接构造 `plotq_core::render::backends::scene3d::Scene3dChange::Mesh` 时新增必填 `alpha: u8`，旧的不透明调用填 `255`。

## 缓存静态二维背景

`InitCtx` 和 `FrameCtx` 均提供 `cache_background(&mut self, through_z: Option<i32>)`，返回 `()`。默认关闭。传入 `Some(0)` 后，所有 z ≤ 0 的对象组成单个背景层。把移动对象放到更高的 z，避免每次移动都重建背景。

```rust
use plotq::*;

fn main() -> Result<(), AppError> {
    let (mut canvas, point) = App::new("plot", 1200, 800).offscreen(|ctx| {
        ctx.add_line([[-4., 0.], [4., 0.]], LineStyle::new())?;
        let point = ctx.add_scatter([[0., 0.]], ScatterStyle::new().color(Color::RED))?;
        ctx.set_z_index(point, 1)?;
        ctx.cache_background(Some(0));
        Ok(point)
    })?;
    canvas.render()?;
    canvas.update(1. / 60., |ctx| ctx.set_scatter(point, &[[1., 0.]]))?;
    canvas.render()?;
    Ok(())
}
```

- 首帧绘制并保留背景，命中后按 MSAA 采样点恢复，再绘制前景。没有额外 CPU 像素回读。调用 `ctx.cache_background(None)` 后，下次绘制释放这层显式背景。长实线的自动复用条件见下文。
- 修改背景对象、改变绘制顺序、删除对象、调整视图、尺寸或 DPI 会触发重建。重复给背景对象设置相同值也可能失效。缓存阈值不限制对象更新。
- 窗口和离屏 Canvas 共用该接口。当前仅支持纯二维 MSAA4。包含三维对象、没有可缓存内容或背景颜色附件估算超过 128 MiB 时使用全量绘制。附件按每物理像素 16 字节估算，1200 × 800 约 14.65 MiB，另有驱动和管线开销。
- 适合前景频繁变化、背景复杂且稳定的场景。简单背景可能抵消收益。

## 如何更新二维折线

以下四个方法均由 `FrameCtx` 调用，返回 `Result<(), AppError>`。所有坐标和变换参数必须有限。假设 `id` 属于当前 Canvas，且已有至少三个点。

```rust
canvas.update(1.0 / 60.0, |ctx| {
    ctx.set_line_range(id, 1, &[[0., 2.]])?;
    ctx.append_line(id, &[[4., 1.]])?;
    ctx.set_line_transform(id, [1., 0.5], [2., 0.])
})?;
canvas.render()?;
```

- **仅移动或缩放**时使用 `set_line_transform`。按对象所在的 World 或 Screen 空间分别计算 `x' = sx * x + dx` 和 `y' = sy * y + dy`。以原点为中心，负比例表示镜像，零比例报错。每次覆盖上次变换，传入 `[1., 1.], [0., 0.]` 可复位。线宽、裁剪框与其他对象保持原设置。变换在换点后继续生效。极端参数造成映射溢出时，绘制可能返回错误。
- **已有整批新点**时使用 `ctx.set_line_owned(id, points)?`。模型直接接收 Vec 的所有权，仍会检查有限性并准备 GPU 数据。若调用者需要保留数组，继续使用 `set_line`。
- **修改局部**时使用 `set_line_range`，区间为 `[start, start + points.len())`。越界或索引溢出返回 InvalidInput，保留原数据。空区间允许从末尾开始。
- **持续增长**时使用 `append_line`。空切片无操作，容量不足时可能重新分配。没有自动截断，长时间采集请自行控制保留点数。

### 交换折线数据

普通 XY 每帧整体变化时，`ctx.swap_line(id, &mut points)?` 可取回上一帧的 Vec 再填充。长度可以变化，空数组清空内容。只需移交一次所有权时仍可用 `set_line_owned`。两种交换都会同步检查新数据的有限性，耗时随点数增加。检查通过后交换所有权，不等待 GPU。句柄、类型、长度或数值检查失败时，双方缓冲区保持不变。

固定间隔采样用 `add_sampled_line` 创建，随后每帧只交换 Y。以下代码在创建画布后更新一次。

```rust
use plotq::{App, AppError, LineStyle};

fn sampled_frame() -> Result<(), AppError> {
    let (mut canvas, id) = App::new("Samples", 1200, 800)
        .view_world([0., 0.], 2.)
        .offscreen(|ctx| ctx.add_sampled_line(
            -1., 2. / 99_999., vec![0.; 100_000], LineStyle::new(),
        ))?;
    let mut y = vec![0.; 100_000];
    for (i, value) in y.iter_mut().enumerate() {
        *value = 0.6 * (i as f64 * 0.001).sin();
    }
    canvas.update(1. / 60., |ctx| ctx.swap_line_y(id, &mut y))?;
    canvas.render()?;
    // y 现在持有上一批数据，可供下一帧复用。
    Ok(())
}
```

- X 按 `origin + step * i` 以 f64 计算。起点、步长、末点和 Y 必须有限，步长可负且不能为零，Y 不能为空。`swap_line_y` 只接受等长的 Y。创建及交换同步拒绝非法输入。绘制时仍可能出现点数、精度或资源错误，默认点数上限 100 万。
- 两种交换不能混用。对采样线调用 `set_line`、`set_line_owned` 或非空的 `set_line_range`、`append_line` 会转为普通 XY，后两者先展开原坐标，首次转换需要全量准备。样式、变换和预览开关不改变存储类型。
- 创建时检查每个锚点局部 X 的编码。可精确还原时由 GPU 使用下标和步长恢复，否则首次上传并缓存 f32 的 X，存储重建后重传。小端平台、共享 Arena、关闭合并上传、至少 32768 点且编码后 X 严格单调的实线可用该路径。其余情况按需展开 XY，包括虚线、短线和编码后 X 重合的情况。预览可额外展开 XY。
- 典型百万点采样线有两份 f64 的 Y，各约 8 MB。缓存 X 时另需约 4 MB CPU 存储。符合条件的稳态 Y 全量更新上传约 4 MB 坐标，Arena 仍按 XY 容量预留。需要完整 XY 的消费者可能额外产生约 16 MB 的坐标副本。
- 普通连续实线至少 131072 点时，完整编码可使用至多四路 CPU 并行，包含调用线程。操作同步完成，跨分片重复点、精度异常或线程创建失败时回到通用流程。交换不会缩减实际绘制的点数。

### 实验性拐角筛选

Cargo 依赖可写为 `plotq = { path = "src-core/plotq", features = ["experimental-join-filter"] }`。默认关闭。该特性只控制实验性筛选，GPU 后端由编译目标决定。此选项不会增加绘图方法，也不改变 `Canvas::render` 的提交语义。

目前仅 Apple M3 的 Metal 离屏 Figure 合成可启用筛选。画面只含一条 262144 到 1000000 点的连续不透明 Butt/Miter 实线，使用共享 Arena、4× MSAA，像素数不超过 2097152，无显式裁剪、背景缓存或局部缓存恢复。普通 XY 与等间距 Y 均支持。其余情况沿用原绘制路径。该范围来自当前实验，未证明所有输入逐像素等价。

开关名沿用 `experimental-join-filter`。每次命中时筛选拐角，线身按 8192 段分块。CPU 每块抽取四段估计投影面积，只决定该块直接绘制还是交给 GPU 进一步筛选。抽样不会删点。GPU 对窄三角形可直接检查单行采样位置，最终覆盖均由硬件 4× MSAA 计算。不同线宽和数据分布下可能没有提速。

对于等间距 X 的采样折线，Apple M3 离屏设备若支持 SUBGROUP，启用该特性时会一并请求它。CPU 在原直接绘制块内再抽取连续 32 段，以纵向总行程减去极差估计重复量。预计有利时，GPU 在每个 32 线程组内比较同色线身的覆盖。仅当一个线身的可能采样全部已由前序线身确定覆盖时，才跳过该线身。这里包含可能采样为空的情况。GPU 用两个方向的投影估计采样覆盖上下界，余量包含端点截面形变。非凸或退化线身也使用这套判定，内界为空时不能作为删除其他线身的依据。接触视口边界、超出局部窗口、视口任一轴超过 8192 像素或子组大小不符时，原直接绘制段保留。普通 XY 和不支持 SUBGROUP 的设备不进入这一步。无需更改调用方式。

局部判定采用 M3 的四采样布局与每轴 1/256 像素误差余量。计算端与绘制端仍分别生成顶点。实测覆盖了部分尺寸和输入，尚无全域硬件误差保证。需要禁用此实验路径时请关闭 Cargo 特性。

首次命中时创建一个基础计算管线、两个绘制管线，支持 SUBGROUP 时另建一个局部去重计算管线。候选记录按每点 4 字节分配，筛选线身时增加到每点 8 字节，百万点分别为 4 MB 和 8 MB。渲染器保留已用最大容量，重置折线 Arena 时释放。另有 80 字节参数缓冲，包含每次更新的 16 字节分块掩码。上述容量不含输入、共享索引和驱动开销。没有新增 CPU 读回或等待。

启用该特性后，底层 `last_frame_stats()` 返回的统计中，`compute.join_filter_calls` 为 0 或 1。筛选时拐角发出两次间接绘制，线身若参与筛选再发出两次。即使候选数为零也按命令计数。这些调用计入 `line_draws` 和 `indirect_draws`，在 `draws_emitted` 中只计一次。

### 局部上传的边界

精确模式下，已驻留且存储稳定的折线仅做变换可复用点缓冲。预览模式下横向映射变化可能重新采样。一次绘制间隔内仅覆盖一次连续区间，且未修改首点、前后均无点压缩、驻留版本与缓冲区代次匹配时，共享 Arena 实线仅提交该区间的点。多次覆盖、追加、整批替换、虚线或存储变化时，按完整点集准备上传。合并写入时实际传输还可能包含相邻范围。

等长覆盖在模型内原位写入。共享 Arena 实线在视图不变、准备缓存匹配上一次数据版本、仅覆盖一个连续区间且首点未变时，可只检查和编码修改区间，并核对两端相邻点。此前有点压缩、出现断点或相邻编码重复、精度无法确认时，按整条线重新准备。局部更新沿用保守的坐标范围上界，缩放触及精度限制时会重新核对全线。切换到虚线时重新计算准确总长。

普通 XY 共享 Arena 实线整批替换时仍上传全部编码坐标。只要存储区间和缓冲区代次不变，且去重后的所有连续段起止位置与已上传的编号一致，就可以复用分段编号。总点数相同但断点移动时仍须重传。小端平台直接从编码坐标读取上传字节，省去一次 CPU 打包。

完整准备至少 32768 个输入点的共享实线时，先尝试连续编码。遇到非有限坐标、相邻点编码后重合或精度检查失败，会重新走通用流程。这类输入可能多扫描一次。精度预算、断点和重复点处理规则保持不变。

普通二维实线的单个连续段去重后达到 32768 点且基址可表示时，渲染器自动分批索引绘制，每批最多 8192 个线段或拐角。每个渲染器首次使用时额外分配 192 KiB 索引缓冲并复用。此优化保留原始几何，不启用有损预览。长线绘制调用次数增加，实际收益随设备和场景变化。

共享 Arena 的普通二维实线若只有一个连续段、去重后至少 32768 点、端帽为 Butt 或 Square 且连接为 Miter 或 Bevel，内核可以自动跳过视口外的首尾部分。每 1024 条线段缓存一个包围盒，百万点约增加 15.3 KiB CPU 存储。绘制范围保留首末可能可见块之间的全部点及相邻点，不抽样。折返曲线、全图可见或反复扩大包围盒时收益可能很小。完全离开画面仍保留数据，重新进入后可继续使用。

局部准备、局部上传和可见范围各自判断。没有命中下述采样缓存时，修改一个点仍会重绘整个候选区间，整条替换还需重建包围盒。涉及圆端帽、圆连接、虚线或多个连续段时保留完整绘制。

### 自动复用长实线的采样结果

当画面中第一个绘制项是长实线时，固定视图并用 `set_line_range` 反复修改相近位置，内核可复用其余部分的 MSAA 采样。后续对象仍按原顺序绘制。不需要改动调用签名。

- 适用条件为 MSAA4、至少 262144 个点、单个完整连续段、点与原始索引一一对应、完全不透明、无显式裁剪、非圆端帽和非圆连接。显式背景层工作时优先使用该层。
- 首帧直接绘制。静止时第二帧可建缓存。连续局部编辑时先记录区间，再等一次兼容更新后建立缓存。修改区间不得包含首点，每帧最多一次连续覆盖，最多 16384 点。缓存预留两侧各 4096 点的活动范围，重画时额外保留接缝邻点。
- 移动视图、切换样式、变更背景色、整条替换或编辑越界会使旧采样失效。反复跳变时不保证提速。实线准备可省略虚线所需的总长计算，切换虚线或通过公开准备接口查询时恢复完整计算。
- 每个渲染器最多一层，按每像素 16 字节估算，超过 32 MiB 不启用。1200 × 800 约增加 14.65 MiB，另有驱动和管线开销。建立时多一次清屏和绘制通道，仍在同一次提交内完成。初始化或编码失败在绘制时报告。命中时仍需恢复全屏采样。关闭手动背景缓存不会禁用这项自动优化。

## 密集折线预览（可选，有损）

在创建折线的 `InitCtx` 或每帧更新的 `FrameCtx` 中调用 `ctx.set_line_preview(id, true)?`。每条线独立设置，默认关闭，开关持续生效。原始点始终保留。

仅当二维实线的横坐标单调且总点数超过画布物理宽度的 8 倍时启用。每列按原始顺序保留首点、最低点、最高点和尾点，去除重复索引。视口左右各保留一个额外分桶。横向平移、缩放、物理宽度或数据变化时重新采样，仅纵向平移或换色可复用几何。虚线、横坐标折返和点数较少的线使用全量数据。

预览会改变列内细节和透明叠加。窗口和离屏 Canvas 共用此设置。若要精确出图或录制视频，在目标帧绘制前关闭预览，并重新绘制后再抓取。

```rust
canvas.update(0.0, |ctx| ctx.set_line_preview(id, false))?;
canvas.render()?;
```

## 对象生命周期与交互

| FrameCtx 接口 | 作用 |
| --- | --- |
| `set_visible(id, bool)` | 隐藏/恢复，保留对象和数据 |
| `remove(id)` | 删除对象，旧 Handle 后续访问返回错误 |
| `clear()` | 删除所有对象，旧 Handle 失效；FrameCtx 不提供重新创建接口 |
| `set_z_index(id, i32)` | 修改排序 |
| `set_space(id, Space)` | 修改坐标解释，3D 拒绝 Screen |
| `set_clip(id, Option<ClipRect>)` | 设置/清除独立屏幕裁剪 |
| `set_color(id, Color)` | 修改统一颜色，图片不接受此接口 |
| `dt() -> f32` | 窗口帧间隔，或 Canvas 显式提供的 dt |
| `viewport_size() -> [f64; 2]` | 逻辑视口尺寸 |
| `mouse_pos(Space) -> Option<[f64; 2]>` | 当前鼠标位置 |
| `mouse_down(MouseButton) -> bool` | 当前鼠标按键状态 |
| `key_down(KeyCode) -> bool` | 当前键盘状态 |
| `set_view([f64; 2], f64)` | 修改二维视图中心与高度 |
| `default_pan_zoom()` | 执行默认二维平移/缩放处理 |

Handle 属于创建它的场景；禁止跨 Canvas/窗口复用，删除后也不能继续使用。
输入接口主要用于窗口；离屏 Canvas 不接收键鼠事件。

## 被动视频输出

启用 `plotq` 的 `video` feature；最小完整循环见 [video.rs](../playground/examples/video.rs)。

视频统一用 `VideoWriter::new(path, options)?`。原三槽调用改为 `VideoWriter::new(path, VideoOptions { slots: 3, ..options })?`。旧代码若逐字段构造 `VideoOptions`，需补 `slots: 2`。`capture` 返回时编码可能尚未完成，必须检查 `finish()` 的结果。正式构建见[视频构建说明](plotq-video.md#构建)。

```rust
// canvas 已完成当前帧 render() 后
video.capture(&canvas)?;
// 循环结束后，消费 writer 并封口
let summary = video.finish()?;
```

| 接口/参数 | 约定 |
| --- | --- |
| `VideoWriter::new(path, VideoOptions)` | 创建新文件和流水线，默认双槽，拒绝覆盖，返回 `Result<VideoWriter, AppError>` |
| `slots: usize` | 只接受 2 或 3，默认 2，创建文件前校验 |
| `capture(&mut self, &Canvas) -> Result<(), AppError>` | 提交快照并入队后返回，槽满时等待。允许重复抓拍 |
| `finish(self)` | 排空队列、封口、flush、sync，返回 `Result<VideoSummary, AppError>` |
| `VideoOptions::size` | `[u32;2]`，正偶数；长边 ≤3840，短边 ≤2160；默认 1920×1080 |
| `fps` | 整数 1..=240，默认 60；播放时长为帧数/fps |
| `quantizer` | 0..=51，默认 20；数值小通常质量更高、文件更大，无无损承诺 |
| `complexity` | `VideoComplexity::{Low,Medium,High}`，默认 Medium |
| `VideoSummary` | `frames: u32`、`options: VideoOptions` |

编码链路为 GPU RGBA 回读 → YUV420 → OpenH264 → MP4。`openh264` 是 Rust 封装，
底层编码器为随构建编入的 C/C++ 库；`mp4` 负责容器封装。运行无需外部 FFmpeg。
不开 video feature 时不引入这两个可选编码/封装依赖。

尺寸不匹配和未绘制画布不能抓拍；空流不能成功 finish。
编码/写入阶段失败会使 writer 失效；Drop 不替代 finish，可能留下未封口文件。
流水线的后台读取、编码或写入错误可能在后续 `capture` 或 `finish` 才返回。队列不自动丢帧。帧缓冲复用，MP4 索引元数据仍随帧数增长。
详细色彩、构建、NASM 和运行证据见 [视频说明](plotq-video.md)。

可选启用 `video-diagnostics`，通过 `capture_timed(&canvas)` 等待本帧完成，获取回读等待、
颜色转换、编码和 sample 写入四项墙钟时长；时序边界见 [分项计时](plotq-video.md#可选分项计时)。
其中 `readback_profile.cpu` 进一步提供 prepare/wait/copy 三段。独立 GPU 探针使用
`canvas.render_profiled()` 与 `video.capture_profiled(&mut canvas, VideoCaptureProbe)`；
正常绘图与导出无需使用诊断接口。

## 错误与验证状态

公共操作使用 `Result`，通过 `error.kind()` 读取 `AppErrorKind`，通过 Display 查看细节。

| 类别 | 含义 |
| --- | --- |
| `InvalidInput` | 非法几何、尺寸、索引、相机或输出参数 |
| `InvalidHandle` | 外场景、已删除或错误类型的 Handle |
| `Unsupported` | 当前原语不支持的请求，如路径虚线、3D Screen |
| `Backend` | 窗口、字体、GPU、编码或文件操作失败；部分底层输入拒绝也沿用此类别 |
| `Application` | 应用通过 `AppError::new(message)` 自建错误 |

该枚举为 `#[non_exhaustive]`，应用 match 时保留通配分支。
单次 setter 的验证和渲染提交回滚有既有用例；不承诺一次 update 回调内多条 setter
构成整体事务。

[内核模块导航](../src-core/README.md) · [文档索引](README.md) · [视频导出](plotq-video.md)
