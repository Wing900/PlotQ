<p align="center">
  <a href="playground/examples/brand.rs"><img src="docs/assets/plotq.png" width="100%" alt="PlotQ · Fast. Interactive. Beautiful. Layered Bézier curves form a cat with a tail that turns it into the letter Q."></a>
</p>

<p align="center">
  <a href="README.md">简体中文</a>　·　<strong>English</strong>
</p>

<h1 align="center">Draw math in a native Rust window</h1>

<p align="center">
  <a href="#quick-start">Quick start</a>　·　<a href="docs/plotq-api.md">Rust API (中文)</a>　·　<a href="playground/README.md">Examples</a>　·　<a href="#export">Video export</a>
</p>

PlotQ is a GPU drawing library for Rust. Build a scene from ten 2D and 3D primitives, keep the handles, then update the data, styles, or camera as things move. Explore the scene in a native window or render it offscreen, frame by frame. Native apps run without a browser or Python.

For uniformly sampled curves, create a line with `add_sampled_line` and exchange Y buffers with `swap_line_y`. Use `swap_line` to reuse ordinary XY buffers. See [buffer exchange and precision](docs/plotq-api.md#交换折线数据) (中文).

The optional [experimental stroke filter](docs/plotq-api.md#实验性拐角筛选) is disabled by default. It currently targets eligible long polylines in offscreen Metal rendering on Apple M3. It filters joins and selected segment blocks. Densely retraced lines with evenly spaced X values can also use two projections to identify and skip locally redundant segments. Hardware 4× MSAA determines final coverage.

Use `set_line_range` for local edits. With a fixed view, PlotQ can reuse samples from an eligible long solid line drawn first. See [conditions and memory cost](docs/plotq-api.md#自动复用长实线的采样结果) (中文).

## From a circle to a hyperbola

Tilt a plane through a double cone. On the left, the red curve traces the intersection in space. On the right, you see the same curve face-on. Follow the red dot to see how the two views correspond.

<p align="center">
  <a href="playground/examples/conics/main.rs"><img src="docs/assets/conics.gif" width="100%" alt="As the plane tilts, the cross section changes from a circle to an ellipse, a parabola, and finally a hyperbola."></a>
</p>

<p align="center">
  <a href="playground/examples/conics/main.rs">Section equations</a>　·　<a href="playground/examples/conics/solid.rs">Transparent meshes</a>　·　<a href="docs/assets/conics.png">Still image</a>
</p>

## Quick start

This developer preview has been verified on Windows x64 with DirectX 12. Windows and offscreen canvases use Metal on macOS and Vulkan on Linux. Window interaction on both platforms still awaits hardware verification.

On Windows, install Rust 1.99.1 and the MSVC build tools, then run this command from the repository root to open a window with a dot tracing a figure eight.

```powershell
cargo run --locked --release --manifest-path playground/Cargo.toml --example figure_eight
```

The [complete example](playground/examples/figure_eight.rs) creates the path once. The path and the dot share one function, so each frame only needs to update the dot’s position.

```rust
fn curve(t: f64) -> [f64; 2] {
    [t.cos(), 0.55 * (2.0 * t).sin()]
}
```

<details>
<summary>Use PlotQ in your own Rust project</summary>

If your project sits next to the PlotQ checkout, add a path dependency to your project’s `Cargo.toml`.

```toml
[dependencies]
plotq = { path = "../PlotQ/src-core/plotq" }
```

Copy the [example](playground/examples/figure_eight.rs) into `src/main.rs`. Windows and offscreen canvases share the same drawing API. Enable the optional `video` feature to write MP4 files.

</details>

## Pick an example to change

| Example | Try this | Source |
| --- | --- | --- |
| Pendulum | Change the starting angle and watch the bob swing | [pendulum.rs](playground/examples/pendulum.rs) |
| Projectile | Explore how launch speed changes the trajectory | [projectile.rs](playground/examples/projectile.rs) |
| Conic sections | Tilt the plane and export a silent MP4 | [conics](playground/examples/conics/main.rs) |
| PlotQ banner | Change the number and colors of the cat’s contours | [brand.rs](playground/examples/brand.rs) |

<a id="export"></a>
<details>
<summary>Export the conic sections animation</summary>

The build needs Python, C++ build tools, and NASM. The commands below produce a 26-second, 1080p MP4 at 60 fps. Choose a new output path if the file already exists. The preview above plays at double speed.

```powershell
python tools/build_plotq_video.py --example conics
.\output\build\video-nasm\release\examples\conics.exe .\output\conics.mp4
```

[Video build and encoding settings (中文)](docs/plotq-video.md)

</details>

<details>
<summary>From Matplotlib-GX to PlotQ</summary>

I’ve always admired Matplotlib’s publication-quality graphics and the way it organizes a figure through Artists. I started Matplotlib-GX to make existing figures more responsive to interaction. Eventually I took the Rust drawing layer in its own direction and called it PlotQ. My thanks to John Hunter and the Matplotlib contributors.

The main project now exposes the native Rust API. See the [migration notes](docs/native-transition.md) to recover the archived Matplotlib backend.

</details>

## License

Original code is available under your choice of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). Third-party code and fonts retain [their own licenses](THIRD_PARTY.md).
