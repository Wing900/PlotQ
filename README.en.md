<p align="center">
  <a href="playground/examples/brand.rs"><img src="docs/assets/plotq.png" width="100%" alt="PlotQ · Fast. Interactive. Beautiful. Colorful Bézier curves trace a cat whose tail forms the letter Q."></a>
</p>

<p align="center"><a href="README.md">简体中文</a>　·　<strong>English</strong></p>

<h1 align="center">Build interactive experiments and animate math in Rust</h1>

<p align="center">
  PlotQ is a native GPU drawing engine. Use the same 2D and 3D primitives to explore a scene in a window or render it frame by frame for video.
</p>

<p align="center">
  <a href="#quick-start"><strong>Quick start</strong></a>　 /　 <a href="playground/README.md">Examples</a>　 /　 <a href="docs/plotq-api.md">Rust API (中文)</a>　 /　 <a href="#export-video">Video export</a>　 /　 <a href="docs/README.md">Docs (中文)</a>
</p>

---

### One plane, four curves

<p align="center">
  <a href="playground/examples/conics/main.rs"><img src="docs/assets/conics.gif" width="100%" alt="A plane tilts through a double cone. The left view shows the intersection in space. The right view shows a circle, an ellipse, a parabola and a hyperbola."></a>
</p>

Follow the red dot. On the left it traces the intersection of a plane and a double cone. On the right you see the same point looking straight at the plane. Tilt the plane and the circle becomes an ellipse, then a parabola, then the two branches of a hyperbola.

<p align="center">
  <a href="playground/examples/conics/main.rs">Section equations</a>　·　<a href="playground/examples/conics/solid.rs">Transparent meshes</a>　·　<a href="docs/assets/conics.png">Still image</a>　·　<a href="#export-video">Render the MP4</a>
</p>

## Quick start

The repository pins Rust 1.99.1. Install the build tools for your platform and a compatible GPU driver. Windows requires the MSVC build tools. From the repository root, run the following command.

```sh
cargo run --locked --release --manifest-path playground/Cargo.toml --example figure_eight
```

A red dot follows a blue figure eight. **Create the path once, then move just the dot each frame.** Try changing `2.0` to `3.0` in `curve`. Both the path and the dot follow the new equation.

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
<summary><strong>Use PlotQ in your own Rust project</strong></summary>

If your project sits next to the PlotQ checkout, add a local dependency to your project's `Cargo.toml`.

```toml
[dependencies]
plotq = { path = "../PlotQ/src-core/plotq" }
```

Copy the code above into `src/main.rs` and run `cargo run --release`. The compiled window application runs without a Rust toolchain, Python or a browser.

</details>

## Pick an example to change

Replace `figure_eight` at the end of the command with any example name below.

| Window example | Try this |
| --- | --- |
| [`pendulum`](playground/examples/pendulum.rs) | Change the initial angle and watch the bob swing |
| [`projectile`](playground/examples/projectile.rs) | Vary the launch speed and compare peak height and range |
| [`collision`](playground/examples/collision.rs) | Drag the slider to explore how elasticity affects a collision |
| [`optics`](playground/examples/optics.rs) | Drag the focal point and watch the rays change direction |
| [`primitives`](playground/examples/primitives.rs) | Combine the drawing primitives into your own scene |

## Updating a scene

Your code controls the simulation, coordinates and clock. PlotQ keeps the objects you create. Use their handles to change data, styles and camera settings. Windows and offscreen canvases share ten drawing primitives.

| Task | API guide (中文) |
| --- | --- |
| Respond to input and elapsed time | [`App` and window events](docs/plotq-api.md#对象生命周期与交互) |
| Pick a time step and render frames offscreen | [`Canvas`](docs/plotq-api.md#不开窗口自己控制循环) |
| Stream Y values at evenly spaced X coordinates | [`add_sampled_line` and `swap_line_y`](docs/plotq-api.md#交换折线数据) |
| Edit a short section of a long curve | [`set_line_range` and partial uploads](docs/plotq-api.md#局部上传的边界) |
| Rotate a 3D scene or change the viewpoint | [Camera controls](docs/plotq-api.md#三维相机) |

The [Rust API guide](docs/plotq-api.md) covers [sample reuse for long curves](docs/plotq-api.md#自动复用长实线的采样结果) and the [experimental stroke filter](docs/plotq-api.md#实验性拐角筛选), which is disabled by default.

## Export video

Enable the `video` feature to capture frames with `VideoWriter` and write a silent H.264 MP4. The original [conic sections animation](playground/examples/conics/main.rs) runs for **26 seconds at 1080p and 60 fps**. The preview above plays at twice the original speed.

<details>
<summary><strong>Render the conic sections video on Windows x64</strong></summary>

The build script requires Python, C++ build tools and NASM. Choose an output file that does not already exist.

```powershell
python tools/build_plotq_video.py --example conics
.\output\build\video-nasm\release\examples\conics.exe .\output\conics.mp4
```

[Build and encoding settings (中文)](docs/plotq-video.md) · [Draw the PlotQ cat banner](playground/examples/brand.rs)

</details>

## Platforms and status

**Developer preview** · PlotQ selects a GPU backend for both window and offscreen drawing at compile time. Build separately for each target.

| Platform | Backend | Verification |
| --- | --- | --- |
| Windows x64 | DX12 | Native windows previously verified on hardware |
| macOS arm64 | Metal | Window app built and offscreen drawing verified. Window interaction pending |
| Linux x64 | Vulkan | Cross-compilation checks passed. Runtime verification pending |

[Platform requirements](docs/plotq-api.md#gpu-平台与窗口) · [Engine structure](src-core/README.md) · [PlotQ Live design proposal](docs/plotq-live-plan.md)

---

**From Matplotlib-GX to PlotQ**　I started Matplotlib-GX to make interactive figures more responsive. The Rust drawing layer grew into PlotQ, an independent engine. My thanks to John Hunter and the Matplotlib contributors. The original backend is [available in the project history](docs/native-transition.md).

**License**　Choose [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) for original code. Third-party code and fonts retain [their own licenses](THIRD_PARTY.md).
