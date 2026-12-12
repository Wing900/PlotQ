# PlotQ Rust API 使用手册

项目和 Rust API crate 已更名为 PlotQ / `plotq`。2026-12-12 更新三维网格透明度、折线增量编辑、对象变换、密集折线预览、离屏 GPU 复用、二维背景缓存和流水线视频输出接口。
旧名映射见 [改名记录](plotq-rename-plan.md)，以下示例使用 `use plotq::*;`。
设计原则见 [API 总纲](plotq-api-spec-v0.1.md)，实现历史见 [开发记录](plotq-app.md)。

## 原语写到哪了

**10 类绘图原语已接入创建与更新接口。视频是输出能力，单独列出。**
“已实现”表示接口和绘制路径存在；具体像素、性能和故障覆盖需要查验收记录。

| 原语 | 创建：InitCtx | 更新：FrameCtx | 当前支持边界 |
| --- | --- | --- | --- |
| 二维折线 | `add_line` → `LineId` | 整批替换、区间覆盖、追加、变换、`set_line_style`、`set_line_preview` | 连续折线、实线/虚线，线宽用逻辑像素 |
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

新增五类原语的详细证据见 [原语验收](../reports/gx-app-primitives-acceptance.md)。
视频正常样片和相关回归见 [视频验收](../reports/gx-video-acceptance.md)：42 项既有
绘制回归通过；视频故障路径、复杂文字/细线、4K 和长期压力尚未专项运行验证。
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
- 该接口用于减少重复初始化工作。首张画布仍有设备和管线开销。[本机离屏测量](../reports/plotq-acceleration-20261212.md)中，复用后创建画布到首帧可读的中位耗时为 7.75 ms。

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

本次改动覆盖 Rust `plotq` 的窗口、离屏和视频共用绘制路径。直接构造 `plotq_core::render::backends::scene3d::Scene3dChange::Mesh` 时新增必填 `alpha: u8`，旧的不透明调用填 `255`。Matplotlib 适配层仍提交不透明网格。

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

- 首帧绘制并保留背景，命中后按 MSAA 采样点恢复，再绘制前景。没有额外 CPU 像素回读。调用 `ctx.cache_background(None)` 后，下次绘制恢复全量路径并释放缓存。
- 修改背景对象、改变绘制顺序、删除对象、调整视图、尺寸或 DPI 会触发重建。重复给背景对象设置相同值也可能失效。缓存阈值不限制对象更新。
- 窗口和离屏 Canvas 共用该接口。当前仅支持纯二维 MSAA4。包含三维对象、没有可缓存内容或背景颜色附件估算超过 128 MiB 时使用全量绘制。附件按每物理像素 16 字节估算，1200 × 800 约 14.65 MiB，另有驱动和管线开销。
- 适合前景频繁变化、背景复杂且稳定的场景。简单背景可能抵消收益。见[离屏数据与适用边界](../reports/plotq-acceleration-20261212.md)。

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

### 局部上传的边界

精确模式下，已驻留且存储稳定的折线仅做变换可复用点缓冲。预览模式下横向映射变化可能重新采样。一次绘制间隔内仅覆盖一次连续区间，且未修改首点、前后均无点压缩、驻留版本与缓冲区代次匹配时，共享 Arena 实线仅打包并提交该区间的点。多次覆盖、追加、整批替换、虚线或存储变化走全量路径。合并写入时实际传输还可能包含相邻范围。

等长覆盖会在模型内原位写入。绘制准备仍扫描整条折线，以核对精度、去重和连续段。局部上传节省的字节数不能直接换算成帧时间。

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
构成整体事务。文档整理未执行新增测试，示例按当前源码核对，尚未单独编译文档片段。

继续阅读：[内核模块导航](../src-core/README.md) · [文档索引](README.md) ·
[原语验收](../reports/gx-app-primitives-acceptance.md) · [视频验收](../reports/gx-video-acceptance.md)。
