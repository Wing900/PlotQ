<p align="center">
  <a href="playground/examples/brand.rs"><img src="docs/assets/plotq.png" width="100%" alt="PlotQ · Fast. Interactive. Beautiful. 猫尾巴勾成字母 Q，右侧是 128 条彩色椭圆组成的曲面。"></a>
</p>

<p align="center">
  <strong>简体中文</strong>　·　<a href="README.en.md">English</a>
</p>

<h1 align="center">用 Rust 在原生窗口里画数学</h1>

<p align="center">
  <a href="#快速开始">快速开始</a>　·　<a href="docs/plotq-api.md">Rust API</a>　·　<a href="playground/README.md">示例</a>　·　<a href="docs/plotq-video.md">视频导出</a>
</p>

PlotQ 是一个原生 Rust GPU 绘图库。用十种二维和三维原语搭出场景，保留图形句柄，按需更新数据、样式和相机。可以在窗口里拖动图形，也可以在后台逐帧渲染。原生程序无需浏览器或 Python。

## 从一个圆到两支双曲线

让平面缓缓穿过双圆锥。左边是空间里的交线，右边是把切面铺平后看到的形状。跟着红点看，两幅图展示的是同一个交点。

<p align="center">
  <a href="playground/examples/conics/main.rs"><img src="docs/assets/conics.gif" width="100%" alt="切面倾角逐渐增大，交线依次呈现圆、椭圆、抛物线和双曲线。"></a>
</p>

<p align="center">
  <a href="playground/examples/conics/main.rs">切面方程</a>　·　<a href="playground/examples/conics/solid.rs">透明网格</a>　·　<a href="docs/assets/conics.png">静态图</a>
</p>

## 快速开始

当前为开发预览版，已在 Windows x64 和 DX12 上验证。安装 Rust 1.99.1 和 MSVC 构建工具后，在仓库根目录运行即可看到一个沿着 8 字曲线运动的点。

```powershell
cargo run --locked --release --manifest-path playground/Cargo.toml --example figure_eight
```

[完整示例](playground/examples/figure_eight.rs)只在初始化时创建轨迹。轨迹和小球共用一个函数，每帧只更新小球的位置。

```rust
fn curve(t: f64) -> [f64; 2] {
    [t.cos(), 0.55 * (2.0 * t).sin()]
}
```

<details>
<summary>在自己的 Rust 项目里使用</summary>

如果项目和 PlotQ 位于同一父目录，在项目的 `Cargo.toml` 中加入本地依赖。

```toml
[dependencies]
plotq = { path = "../PlotQ/src-core/plotq" }
```

在 `src/main.rs` 中使用[示例源码](playground/examples/figure_eight.rs)。窗口和离屏画布共用绘制接口。需要导出 MP4 时，启用 `video` 功能。

</details>

## 选一个例子开始改

| 作品 | 可以尝试 | 源码 |
| --- | --- | --- |
| 单摆 | 修改初始角度，观察摆球的运动 | [pendulum.rs](playground/examples/pendulum.rs) |
| 斜抛 | 观察发射速度与轨迹的关系 | [projectile.rs](playground/examples/projectile.rs) |
| 圆锥曲线 | 改变切面倾角，导出无声 MP4 | [conics](playground/examples/conics/main.rs) |
| 首页字标 | 调节 128 条椭圆的相位和配色 | [brand.rs](playground/examples/brand.rs) |

<details>
<summary>导出上面的圆锥曲线动画</summary>

构建需要 Python、C++ 构建工具和 NASM。执行以下命令会生成 26 秒、1080p、60 FPS 的 MP4。输出文件须尚未存在。页面预览以两倍速播放。

```powershell
python tools/build_plotq_video.py --example conics
.\output\build\video-nasm\release\examples\conics.exe .\output\conics.mp4
```

[视频构建和编码设置](docs/plotq-video.md)

</details>

<details>
<summary>从 Matplotlib-GX 到 PlotQ</summary>

我喜欢 Matplotlib 的出版级画质，也喜欢它用 Artist 组织图形的方式。最初，我想让已有的 Matplotlib 图形在交互时更流畅，于是动手写了 Matplotlib-GX。后来我把 Rust 绘制部分独立出来，取名 PlotQ。感谢 John Hunter 和 Matplotlib 的贡献者们。

</details>

## 许可证

原创代码可任选 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE)。第三方代码和字体保留[各自的许可](THIRD_PARTY.md)。
