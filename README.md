# PlotQ

**用 Rust 在原生窗口里画数学。**

PlotQ 提供十种可组合的二维和三维绘图原语。程序保存图形句柄，按需更新数据、样式和相机。你可以用鼠标探索一个场景，也可以在无窗口画布上逐帧绘制，导出图片数据或无声 MP4。

![薄荷色和淡紫色的双圆锥被斜平面切开，左侧空间交线和右侧平面椭圆上的红点相互对应](docs/assets/conics.png)

[圆锥曲线示例](playground/examples/conics/main.rs)让一个平面穿过双圆锥。左边的[透明网格](playground/examples/conics/solid.rs)和右边的平面图使用同一组交点。转动切面，圆逐渐变成椭圆、抛物线和双曲线。

## 从这里开始

开发预览版，目前在 Windows x64、DX12 上验证。使用 Rust 1.99.1 和 MSVC 工具链。以下命令均从仓库根目录执行。原生窗口示例无需 Python 或浏览器。

```powershell
cargo run --locked --release --manifest-path playground/Cargo.toml --example primitives
```

要把 PlotQ 嵌入已有 Rust 项目，可以在相邻目录的 `Cargo.toml` 中使用本地依赖。

```toml
[dependencies]
plotq = { path = "../PlotQ/src-core/plotq" }
```

| 想做什么 | 入口 |
|---|---|
| 创建图形、更新数据、处理输入 | [Rust API 手册](docs/plotq-api.md) · [原语示例](playground/examples/primitives.rs) |
| 写一个交互实验 | [单摆](playground/examples/pendulum.rs) · [斜抛](playground/examples/projectile.rs) · [碰撞](playground/examples/collision.rs) |
| 省去每帧重复的绘制 | [折线更新、预览与背景缓存](reports/plotq-acceleration-20261212.md) |
| 查找底层实现 | [内核导航](src-core/README.md) · [设计约定](docs/plotq-api-spec-v0.1.md) · [文档索引](docs/README.md) |

### 导出圆锥曲线动画

启用可选的 `video` 功能。以下构建脚本需要 Python、C++ 构建工具和 NASM。运行时由程序内嵌的 OpenH264 编码，无需外部 FFmpeg。输出路径须尚未存在。

```powershell
python tools/build_plotq_video.py --example conics
.\output\build\video-nasm\release\examples\conics.exe .\output\conics.mp4
```

示例生成 26 秒、1080p、60 FPS 的视频。也可以从更短的[圆周运动示例](playground/examples/video.rs)入手。详见[视频构建与限制](docs/plotq-video.md)。

## 性能证据

在一次历史对照中，原生 Rust 工作进程保留了五条折线的数据，连续平移和缩放视图。下面是每次重绘的平均完成时间，包含进程通信。

| 总点数 | PlotQ 原生路径（当时名为 GX） | Matplotlib 3.11.2 TkAgg |
|---|---:|---:|
| 10 万 | 6.86 ms | 28.53 ms |
| 100 万 | 35.73 ms | 87.21 ms |

这组结果来自 Windows、Intel Iris Xe、1200 × 800 窗口。画面没有坐标轴、文字或布局，抗锯齿算法不同。原生路径绕过了 Python 绑定。它说明保留密集折线对这个交互场景有帮助，不能用来推断静态出图、完整 Matplotlib 后端或其他设备的速度。

[对照方法与限制](reports/agg-interactive-comparison.md) · [原始计时](reports/agg-interactive-comparison-data/uncapped/frames.csv) · [视频导出测量](reports/plotq-video-pipeline.md) · [其他报告](reports/README.md)

## Matplotlib 接入

仓库保留实验性后端 `module://plotq.frontend.backend`。Matplotlib 负责刻度和布局，PlotQ 接收受支持的图形。GPU 版本需要显式启用 `render`，当前可读回 RGBA，尚未实现 `savefig`。使用 Python 3.12 和 [pyproject.toml](pyproject.toml) 指定的依赖，在安装 maturin 的环境里构建。

```powershell
python -m maturin build --release --locked --features render --interpreter python
```

[离屏示例](examples/c07_offscreen_plot.py) · [二维支持范围](reports/c07-2d-capability-map.md) · [Agg 绘制缺口](reports/agg-rendering-gaps.md) · [交互瓶颈记录](reports/interactive-performance-perf-experiment.md)

## 从 Matplotlib-GX 到 PlotQ

这个项目最初是为了适配 Matplotlib 而开发的，原名 **Matplotlib-GX**。

我非常钦佩 Matplotlib 的作者 John Hunter 和贡献者们所做的开源实践。我尤其喜爱
它的出版级画质，以及 Artist 对绘图对象的组织方式。为了让这些图形在交互式场景中
焕发新的生机，我花了大量时间编写这个库，探索 Rust/GPU 绘制与 Matplotlib 的连接。

随着实践深入，我逐渐发现，沿这条适配路线继续推进，难以突破我所遇到的 Python
层性能限制，也难以实现我期待的交互体验。因此，我决定将项目更名为 **PlotQ**，
以独立的绘制与交互引擎继续发展。

Matplotlib 是这个项目的起点，也始终是我尊重和感谢的开源实践。

## 许可证

PlotQ 的原创代码采用 `MIT OR Apache-2.0` 双许可。使用者可任选 [MIT](LICENSE-MIT) 或 [Apache License 2.0](LICENSE-APACHE) 中的一种。

第三方内容见[来源和许可声明](THIRD_PARTY.md)。部分历史实验需要[本地中文字体](tests/fixtures/gx-t1-text/README.md)，源码包不附带该字体。
