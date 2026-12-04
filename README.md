# Matplotlib-GX

**千万不要做超过 Agg 以外的事情。** 全面重写 Matplotlib 计算的迁移已经停止并归档。
当前范围是使用 Rust/GPU 替代 Agg 绘制；范围、刻度、布局等继续由 Matplotlib 负责。

## 当前代码与边界

标准入口：`matplotlib.use("module://matplotlib_gx.frontend.backend")`。
已有折线、部分路径与填充、散点、图片、网格和文字的 GPU 绘制。
支持范围有限，项目仍为 experimental，不等于完整替代 Agg，也尚未证明普遍更快。

- [二维支持范围](reports/c07-2d-capability-map.md)
- [常用二维图形交付结论](reports/c07-2d-completion.md)
- [对标 Agg 的绘制缺口](reports/agg-rendering-gaps.md)
- [保留的结果与性能记录](reports/README.md)
- [架构和模块](docx/02-architecture-and-modules.md)
- [GX API Specification v0.1](docs/gx-api-spec-v0.1.md)：胶水层强制设计依据，总代码量最多 7000 行。
- [GX Rust API 使用手册](docs/gx-api.md)：10 类 2D/3D 原语、创建/更新、样式、错误和视频输出。
- [Rust 内核导航](src-core/README.md)：三个 crate 的职责与源码阅读入口。
- [文档索引](docs/README.md)：区分使用手册、总纲、开发记录和验收证据。
- [被动视频输出](docs/gx-video.md)：用户显式循环、抓拍和封口，内嵌 OpenH264；基础样片验收通过，故障与压力覆盖仍有缺口。
- [gx-app 开发记录](docs/gx-app.md)：保留式 2D/3D 外壳的实现、预算和演示记录。

## 构建与验证入口

Rust 工作区和依赖版本由 `Cargo.toml`、`Cargo.lock`、`rust-toolchain.toml` 定义。
Python 构建由 `pyproject.toml` 定义，GPU wheel 需显式启用 `render` 功能。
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

是否运行测试和基准测量遵从 `AGENTS.md`，本次整理没有运行测试。
以后做性能对比，必须对齐画面、数据、尺寸与绘制完成端点，不能用 GPU 提交返回
时间比较 Agg 绘制完成时间。历史局部通过记录不代表当前全部能力或性能通过。

## 目录

- `src-core/`：gx-engine 绘制内核、gx-app Rust 外壳、gx-python 绑定，详见模块导航。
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
