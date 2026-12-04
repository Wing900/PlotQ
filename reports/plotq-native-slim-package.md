# PlotQ 原生作品按需打包

日期：2026-12-04。作品为 `tmp/wave-lab` 多波交互实验，仍由 PlotQ 原生 DX12 绘制。
本轮完成编译、依赖图、字体文件和 PE 导入表核对；未启动运行测试、性能基准或跨机验收。

## 实测体积

| 产物 | 字节 | MiB |
| --- | ---: | ---: |
| 原视频版 EXE | 9,848,832 | 9.39 |
| 原无视频 EXE | 9,147,392 | 8.72 |
| 体积 profile、无视频、默认绘制能力和完整字体 | 5,502,976 | 5.25 |
| 再关闭 image/fill/bundled-font、使用字体子集 | 4,699,648 | 4.48 |
| 最终单 EXE，再静态链接 C Runtime | 4,915,200 | 4.69 |
| 完整文件夹，含说明与字体/描边来源许可证 | 4,921,961 | 4.69 |
| ZIP，含上述完整文件夹 | 2,273,600 | 2.17 |

最终 EXE 比原视频版减少约 50%，比原无视频版减少约 46%。ZIP 与原始 EXE 为不同口径。
静态链接增加 215,552 字节，同时消除对随包 `vcruntime140.dll` 的要求。
PE 直接导入仅剩 Windows 系统 DLL；GPU 后端仍依赖操作系统图形组件与兼容驱动。
这项静态审计不能证明任意同学的电脑均可运行。

## 改动与保留能力

`plotq` 新增默认启用的 `image`、`fill`、`bundled-font` feature。作品关闭默认功能，
同时在 API、场景对象、更新分支、帧资源和底层 feature 中移除图片与多边形填充。
`cargo tree -e normal` 确认此作品不包含 earcut、openh264、mp4。
关闭填充后，矩形仍沿用独立的矩形原语，不受影响。

字体沿用 DejaVu Sans，包含 `sin`、`cos`、`ω` 所需字符，从 756,072 字节变为 4,884 字节。
新增 `App::font(EmbeddedFont)`，复用既有 SHA-256 核验、字族核验和文字排版服务。
作品不依赖系统字体、外置字体文件或首次下载；运行时初始化会像既有默认字体路径一样，
短暂将内嵌字体写入临时文件，加载后清理。浏览器需要内存字体入口，另行适配。

作品保留曲线、路径、向量、散点、sin/cos 切换、多分量叠加和鼠标交互代码；轻量包关闭视频导出。
文字排版、GPU 窗口、通用 3D 分支仍为公共基础，本轮未声称全面完成能力拆分。
未使用 UPX，未将引擎移入独立 DLL；EXE 包含所需 PlotQ 实现。

## 可复现配置

作品依赖：

```toml
plotq = { path = "../../src-core/plotq", default-features = false }

[profile.dist]
inherits = "release"
opt-level = "s"
lto = "fat"
codegen-units = 1
strip = "symbols"
panic = "abort"
```

字体子集命令：

```text
python -m fontTools.subset src-core/plotq/assets/DejaVuSans.ttf --text=sincosω --output-file=tmp/wave-lab/assets/Waves-DejaVuSans.ttf
```

子集 SHA-256：`782d8a41f27fc242e988b20fd7e1a8af97b3e4e77d8c938066a9c8b966d98d8f`。

最终构建：

```text
cargo rustc --manifest-path tmp/wave-lab/Cargo.toml --profile dist --no-default-features --locked --offline -- -C target-feature=+crt-static
```

此作品关闭编码器，剩余依赖无自编译 C/C++ 库，最终链接选择静态 CRT。
对含 C/C++ 依赖的其他作品，应按目标平台统一传递 CRT 设置给所有相关构建，重新审计产物。
参见 [Rust 链接说明](https://doc.rust-lang.org/reference/linkage.html#static-and-dynamic-c-runtimes)。
`panic = "abort"` 改变 panic 的终止策略；`Result` 错误处理保留。
`s`/fat LTO 优先分发体积，尚无新配置的速度或启动时间对比证据。

## 编译核对与路径

- `plotq --all-features --lib` 编译检查通过，包含视频和诊断接口。
- 单独启用 image、fill、bundled-font 的三组 library 编译检查通过。
- 作品关闭全部默认功能的 dist 编译及静态 CRT 链接通过。
- 胶水预算 5268 / 7000 行，剩余 1732 行；本轮新增 70 行。

最终 EXE：`tmp/wave-lab/dist/PlotQ-Waves-slim/PlotQ-Waves.exe`。
完整包：`tmp/wave-lab/dist/PlotQ-Waves-slim-windows-x64.zip`。
原始体积与导入表：`tmp/wave-lab/dist/slim-sizes.json`。
原包保留，未覆盖旧基准样本。临时作品和产物继续放在忽略目录，通用能力留在内核 API 中。
