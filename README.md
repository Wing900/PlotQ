# PlotQ

**Fast. Interactive. Beautiful.**

**高速、交互、美观**

PlotQ 是一个使用 Rust 和 GPU 构建的交互式可视化引擎。我们希望用简洁、可组合的
绘图原语，让函数、数据与图形持续运动，让人通过交互亲手探索其中的关系。

## 从 Matplotlib-GX 到 PlotQ

这个项目最初是为了适配 Matplotlib 而开发的，原名 **Matplotlib-GX**。

我非常钦佩 Matplotlib 的作者 John Hunter 和贡献者们所做的开源实践。我尤其喜爱
它的出版级画质，以及 Artist 对绘图对象的组织方式。为了让这些图形在交互式场景中
焕发新的生机，我花了大量时间编写这个库，探索 Rust/GPU 绘制与 Matplotlib 的连接。

随着实践深入，我逐渐发现，沿这条适配路线继续推进，难以突破我所遇到的 Python
层性能限制，也难以实现我期待的交互体验。因此，我决定将项目更名为 **PlotQ**，
以独立的绘制与交互引擎继续发展。

Matplotlib 是这个项目的起点，也始终是我尊重和感谢的开源实践。

## 当前实现

- 已接入 7 类二维原语和 3 类三维原语，支持创建、更新与保留对象身份。
- 提供原生窗口交互和无窗口 Canvas，实验逻辑与绘制引擎解耦。
- 视频输出按需启用，用户控制循环，通过 `capture` 抓拍、`finish` 封口。
- 当前为开发预览阶段；原生程序仅在本机 Windows / DX12 环境验证。
- 按需编译以尽可能缩小分发体积为目标；多平台、持续算法与性能优化见开发计划。

Fast、Interactive、Beautiful 是长期追求；已验证范围和性能证据分别记录，
不将它们解释为所有场景已经达成的性能或画质保证。

PlotQ 为引擎名称；**PlotCat** 为计划中的网站名称，网站尚未在本仓库交付。
Rust API 已统一为 `plotq`，内核为 `plotq-core`，Python 命名空间为 `plotq`；
迁移映射和保存点见 [改名记录](docs/plotq-rename-plan.md)。

## 文档与开发方向

- [PlotQ Rust API 使用手册](docs/plotq-api.md)：原语、坐标、样式、错误与视频输出。
- [Rust 内核导航](src-core/README.md) 与 [文档索引](docs/README.md)。
- [按需编译与多平台](docs/plotq-distribution-plan.md)。
- [持续优化绘制性能与算法](docs/plotq-performance-plan.md)。
- [运行时 TeX 公式与文字混排计划](docs/plotq-math-text-plan.md)：可选能力、统一 Text 对象与模块解耦，尚未实施。
- [项目改名计划与保存点](docs/plotq-rename-plan.md)。

## Matplotlib 兼容路径与历史证据

仓库保留原有 Matplotlib 接入，入口为
`matplotlib.use("module://plotq.frontend.backend")`。
这条路径由 Matplotlib 负责范围、刻度、布局等计算；既有全面原生计算迁移仍处于
停止和归档状态。接入支持范围有限，项目不等于完整替代 Agg，也尚未证明普遍更快。

- [二维支持范围](reports/c07-2d-capability-map.md)
- [常用二维图形交付结论](reports/c07-2d-completion.md)
- [对标 Agg 的绘制缺口](reports/agg-rendering-gaps.md)
- [保留的结果与性能记录](reports/README.md)
- [架构和模块](docx/02-architecture-and-modules.md)
- [PlotQ API Specification v0.1](docs/plotq-api-spec-v0.1.md)：胶水层强制设计依据，总代码量最多 7000 行。
- [被动视频输出](docs/plotq-video.md)：用户显式循环、抓拍和封口，内嵌 OpenH264；基础样片验收通过，故障与压力覆盖仍有缺口。
- [plotq 开发记录](docs/plotq-app.md)：保留式 2D/3D 外壳的实现、预算和演示记录。

## 构建与验证入口

Rust 工作区和依赖版本由 `Cargo.toml`、`Cargo.lock`、`rust-toolchain.toml` 定义。
原生 Rust 示例可从项目根目录构建和运行：

```powershell
cargo run --manifest-path playground/Cargo.toml --example primitives --release --locked
```

视频示例额外启用 `--features video --example video`，完整命令见 [视频说明](docs/plotq-video.md)。
Matplotlib 兼容包的 Python 构建由 `pyproject.toml` 定义，GPU wheel 需显式启用 `render` 功能。
默认 CPU 构建不能当作完整 GPU 后端。构建示例：

```powershell
.venv-gx-build/Scripts/maturin.exe build --release --locked --features render --interpreter .venv-baseline/Scripts/python.exe
```

- `examples/c07_offscreen_plot.py`：标准 API 离屏绘图。
- `examples/c07_2d_gallery.py`：常用二维图形示例。
- `examples/c07_multiaxes.py`：多坐标轴示例。
- `tests/python/`、`tests/unit/`：现有产品和底层验证入口。
- `tests/fixtures/`：验证入口依赖的数据；当前仍保留。
- [绘制验证标准](acceptance/standards/README.md) 与 [验收工具使用说明](docx/10-unified-acceptance.md)。
- [独立官方 Matplotlib/Agg 环境](environments/baseline/README.md)。

是否运行测试和基准测量遵从 `AGENTS.md`，本次品牌与文档改名没有运行测试。
以后做性能对比，必须对齐画面、数据、尺寸与绘制完成端点，不能用 GPU 提交返回
时间比较 Agg 绘制完成时间。历史局部通过记录不代表当前全部能力或性能通过。

## 目录

- `src-core/`：plotq-core 绘制内核、plotq Rust 外壳、plotq-python 绑定，详见模块导航。
- `python/`：Matplotlib 绘图接入。
- `tools/`、`acceptance/`、`tests/`：可复现验证工具、标准与输入。
- `examples/`：使用示例。
- `playground/`：独立 Rust 演示与场景代码。
- `docs/`：Rust API 手册、总纲与开发记录。
- `experiments/`：仍被工作区或复现实验引用的代码，保留。
- `reports/`：精选结果、能力边界、性能问题及必要证据。
- `docx/`：架构、开发和验证约定。
- `output/`、`tmp/`：忽略的本机构建/运行产物，不属于核心源码。

过时计划和中间记录已从当前文件树移除，历史可从
`archive/before-original-cleanup-20261203` 分支恢复。
整理方式和保留原则见 [清理说明](reports/repository-cleanup.md)。
