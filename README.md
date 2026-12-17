<p align="center">
  <a href="playground/examples/brand.rs"><img src="docs/assets/plotq.png" width="100%" alt="PlotQ · Fast. Interactive. Beautiful. 彩色贝塞尔曲线勾勒出一只猫，尾巴收成字母 Q。"></a>
</p>

<p align="center"><strong>简体中文</strong>　·　<a href="README.en.md">English</a></p>

<h1 align="center">用 Rust 做交互实验，画数学动画</h1>

<p align="center">
  PlotQ 是一个原生 GPU 绘图引擎。用同一套二维和三维原语，在窗口里实时探索，或逐帧渲染成视频。
</p>

<p align="center">
  <a href="#快速开始"><strong>快速开始</strong></a>　 /　 <a href="playground/README.md">示例集</a>　 /　 <a href="docs/plotq-api.md">Rust API</a>　 /　 <a href="docs/plotq-video.md">视频导出</a>　 /　 <a href="docs/README.md">文档</a>
</p>

---

### 一个平面，四种曲线

<p align="center">
  <a href="playground/examples/conics/main.rs"><img src="docs/assets/conics.gif" width="100%" alt="平面倾斜穿过双圆锥。左侧显示空间交线，右侧显示切面上的圆、椭圆、抛物线和双曲线。"></a>
</p>

跟着红点看。左边的点沿着圆锥与平面的交线运动，右边的点是它在切面上的位置。只改变切面的倾角，圆就变成了椭圆、抛物线，最后分成双曲线的两支。

<p align="center">
  <a href="playground/examples/conics/main.rs">切面方程</a>　·　<a href="playground/examples/conics/solid.rs">透明网格</a>　·　<a href="docs/assets/conics.png">静态图</a>　·　<a href="#导出视频">生成 MP4</a>
</p>

## 快速开始

仓库使用 Rust 1.99.1。准备好系统构建工具和 GPU 驱动，在仓库根目录运行下面的命令。Windows 需要 MSVC 构建工具。

```sh
cargo run --locked --release --manifest-path playground/Cargo.toml --example figure_eight
```

窗口里会出现一条蓝色的 8 字轨迹和一个沿轨迹运动的红点。**轨迹只创建一次，每帧只移动红点。** 试着把 `curve` 里的 `2.0` 改成 `3.0`，看看轨迹和红点怎样一起变化。

```rust
use plotq::*;
use std::f64::consts::TAU;

fn curve(t: f64) -> [f64; 2] {
    [t.cos(), 0.55 * (2.0 * t).sin()]
}

fn main() -> Result<(), AppError> {
    App::new("PlotQ", 800, 500).view_world([0., 0.], 1.6).run(
        |ctx| {
            let path: Vec<_> = (0..=360).map(|i| curve(TAU * i as f64 / 360.)).collect();
            ctx.add_line(path, LineStyle::new().width(3.).color(Color::BLUE))?;
            let dot =
                ctx.add_scatter([curve(0.)], ScatterStyle::new().size(16.).color(Color::RED))?;
            Ok((dot, 0_f64))
        },
        |(dot, time), ctx| {
            *time += f64::from(ctx.dt());
            ctx.set_scatter(*dot, &[curve(*time)])
        },
    )
}
```

<details>
<summary><strong>在自己的 Rust 项目里使用</strong></summary>

如果你的项目和 PlotQ 位于同一父目录，在项目的 `Cargo.toml` 中添加本地依赖。

```toml
[dependencies]
plotq = { path = "../PlotQ/src-core/plotq" }
```

将上面的代码放进 `src/main.rs`，运行 `cargo run --release`。编译好的原生窗口应用无需 Rust 工具链、Python 或浏览器即可运行。

</details>

## 从一个例子开始改

把命令末尾的 `figure_eight` 换成下表中的示例名。

| 窗口示例 | 试一试 |
| --- | --- |
| [`pendulum`](playground/examples/pendulum.rs) | 改变单摆的初始角度，观察摆球运动 |
| [`projectile`](playground/examples/projectile.rs) | 改变初速度，比较抛物线的高度和射程 |
| [`collision`](playground/examples/collision.rs) | 拖动滑块，观察弹性对碰撞结果的影响 |
| [`optics`](playground/examples/optics.rs) | 拖动焦点，观察穿过透镜的光线怎样改变方向 |
| [`primitives`](playground/examples/primitives.rs) | 从绘图原语开始，组合自己的场景 |

## 场景怎样更新

你负责计算运动、安排坐标和时间。PlotQ 保存图形对象，通过句柄更新数据、样式和相机。窗口与离屏画布共用十种绘图原语。

| 想做的事 | 使用的接口 |
| --- | --- |
| 响应鼠标、键盘和每帧时间 | [`App` 与窗口事件](docs/plotq-api.md#对象生命周期与交互) |
| 自己控制时间步长，在后台逐帧绘制 | [`Canvas` 离屏画布](docs/plotq-api.md#不开窗口自己控制循环) |
| 持续更新等间距采样的曲线 | [`add_sampled_line` 与 `swap_line_y`](docs/plotq-api.md#交换折线数据) |
| 只修改长曲线中的一段 | [`set_line_range` 与局部上传](docs/plotq-api.md#局部上传的边界) |
| 旋转三维场景，改变观察角度 | [显式相机](docs/plotq-api.md#三维相机) |

更多细节见 [Rust API 手册](docs/plotq-api.md)、[长曲线采样复用](docs/plotq-api.md#自动复用长实线的采样结果)和[实验性拐角筛选](docs/plotq-api.md#实验性拐角筛选)。实验性筛选默认关闭。

## 导出视频

启用 `video` 后，用 `VideoWriter` 采集画布并输出无声 H.264 MP4。页首的[圆锥曲线动画](playground/examples/conics/main.rs)原片为 **26 秒 · 1080p · 60 FPS**，页面预览以两倍速播放。

<details>
<summary><strong>在 Windows x64 上生成圆锥曲线视频</strong></summary>

构建脚本使用 Python、C++ 构建工具和 NASM。请使用尚不存在的输出文件名。

```powershell
python tools/build_plotq_video.py --example conics
.\output\build\video-nasm\release\examples\conics.exe .\output\conics.mp4
```

[视频构建与编码设置](docs/plotq-video.md) · [用 PlotQ 绘制首页的猫形字标](playground/examples/brand.rs)

</details>

## 平台与进度

**开发预览版** · 窗口和离屏画布根据编译目标选择 GPU 后端。各平台需要分别构建。

| 平台 | 后端 | 验证范围 |
| --- | --- | --- |
| Windows x64 | DX12 | 已有原生窗口实测记录 |
| macOS arm64 | Metal | 已构建窗口程序并实测离屏绘制，窗口交互待验证 |
| Linux x64 | Vulkan | 已通过交叉编译检查，运行待验证 |

[平台要求](docs/plotq-api.md#gpu-平台与窗口) · [内核结构](src-core/README.md) · [PlotQ Live 设计计划](docs/plotq-live-plan.md)

---

**从 Matplotlib-GX 到 PlotQ**　最初，我想让 Matplotlib 图形在交互时更流畅。后来，Rust 绘制部分逐渐成为独立的 PlotQ。感谢 John Hunter 和所有 Matplotlib 贡献者。旧版后端已归档，见[恢复说明](docs/native-transition.md)。

**许可证**　原创代码可任选 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE)。第三方代码和字体保留[各自的许可](THIRD_PARTY.md)。
