# PlotQ Rust API 使用手册

项目和 Rust API crate 已更名为 PlotQ / `plotq`，按 2026-12-04 源码核对。
旧名映射见 [改名记录](plotq-rename-plan.md)，以下示例使用 `use plotq::*;`。
设计原则见 [API 总纲](plotq-api-spec-v0.1.md)，实现历史见 [开发记录](plotq-app.md)。

## 原语写到哪了

**10 类绘图原语已接入创建与更新接口。视频是输出能力，单独列出。**
“已实现”表示接口和绘制路径存在；具体像素、性能和故障覆盖需要查验收记录。

| 原语 | 创建：InitCtx | 更新：FrameCtx | 当前支持边界 |
| --- | --- | --- | --- |
| 二维折线 | `add_line` → `LineId` | `set_line`、`set_line_style` | 连续折线、实线/虚线；线宽用逻辑像素 |
| 二维散点 | `add_scatter` → `ScatterId` | `set_scatter`、`set_color` | 实心圆、统一尺寸；尚无运行时尺寸 setter |
| 多边形填充 | `add_fill` → `FillId` | `set_fill`、`set_color` | 简单多边形外环；无孔洞接口 |
| 文字 | `add_text` → `TextId` | `set_text`、`set_position`、`set_color` | 单行，位置为基线左端；尚无运行时字号 setter |
| 图片 | `add_image` → `ImageId` | `set_image`、`set_image_pixels`、`set_image_extent` | 固定尺寸 RGBA8、最近邻采样 |
| 路径 | `add_path` → `PathId` | `set_path`、`set_path_style` | 直线、二次/三次 Bezier、闭合描边；暂不支持虚线和路径填充 |
| 矩形 | `add_rect` → `RectId` | `set_rect`、`set_rect_style` | 轴对齐填充；反向角点归一化，零面积合法 |
| 三维折线 | `add_line3d` → `Line3dId` | `set_line3d`、`set_line3d_style` | World 坐标、不透明实线、前景绘制 |
| 三维散点 | `add_scatter3d` → `Scatter3dId` | `set_scatter3d`、`set_scatter3d_style` | World 坐标、圆点、前景绘制 |
| 三维网格 | `add_mesh3d` → `Mesh3dId` | `set_mesh3d`、`set_mesh3d_style` | 三角索引、不透明统一色；同段共享深度 |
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
    FillStyle::new().color(Color::BLUE),
)?;
```

透视投影使用 `Projection3d::Perspective { focal_length: f64 }`。
limits 各轴跨度非零，aspect/zoom 为正；其他有效域由现有相机求解器验证。
网格索引按三个一组构成三角形，索引必须在顶点范围内。
同一连续 3D 段的网格共享深度；二维对象或裁剪变化可能分段。
3D 折线和散点属于前景绘制，不能假设它们与网格执行完整的共同深度遮挡。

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

```rust
// canvas 已完成当前帧 render() 后
video.capture(&canvas)?;
// 循环结束后，消费 writer 并封口
let summary = video.finish()?;
```

| 接口/参数 | 约定 |
| --- | --- |
| `VideoWriter::new(path, VideoOptions)` | 创建新文件，拒绝覆盖；返回 `Result<VideoWriter, AppError>` |
| `capture(&Canvas)` | 同步读取最后已提交画面并写一帧，不推进模拟；允许重复抓拍 |
| `finish(self)` | 封口、flush、sync，返回 `Result<VideoSummary, AppError>` |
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
同步压力通过阻塞体现，不自动丢帧；帧缓冲复用，MP4 索引元数据仍随帧数增长。
详细色彩、构建、NASM 和运行证据见 [视频说明](plotq-video.md)。

性能诊断可选启用 `video-diagnostics`，通过 `capture_timed(&canvas)` 获取回读等待、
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
