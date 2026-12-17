# 2026-12-17 · PlotQ 原生项目迁移记录

主项目交付 Rust 原生绘图 API，支持交互窗口、离屏绘制和可选视频输出。现有 Rust 应用继续依赖 `plotq`，参考[运行示例](../playground/README.md)与[接口手册](plotq-api.md)。本次未改动 `src-core/plotq` 的源码或 Cargo 配置。

## 保留和移除的能力

| 原入口 | 当前状态 |
|---|---|
| `plotq::App`、`Canvas`、`VideoWriter` | 保留。窗口与离屏共用场景合成和通用 GPU 资源 |
| `module://plotq.frontend.backend`、`plotq._native` | 归档。主项目不再构建 Python wheel。已有 pyplot 代码请在归档版本使用，或选择 Matplotlib 自带后端 |
| `plotq_core::solve::axis`、`solve::axes` 及其重导出 | 移除了实验性的刻度定位、格式化、坐标轴求解与自动布局，包括 `solve_axes`、`AxesRequest`、`AxisRange`、`MaxNLocator` 和 `ScalarFormatter` 等 |
| `plotq_core::render::chart::{ChartTextAdapter, ChartTextError, ChartTextStyle, ChartTextStyles}` | 随自动布局移除。应用自行计算标签和位置，用折线和文字原语绘制。没有自动迁移接口 |
| `LinearTransform`、`LinePreview`、3D 相机、文字与 Figure 合成 | 保留，原生路径仍可用 |
| 独立 Agg 基准与历史证据 | 保留[参照环境](../environments/baseline/README.md)、[窗口对照工具](../tools/interactive_agg_compare.py)、像素参照、归属及许可。Python 仍用于部分开发工具 |

删除了专属的 Python 示例、绑定测试、API 探针与打包配置。旧刻度与布局模块在仓库内只有相互调用和专项测试，已连同 5 个相关 Rust 测试目标归档。直接依赖这些底层公开接口的外部代码会中断。验收工具的语义检查清单和日志校验同步用现有的 `c04_clip_contract` 替换 `axis_ticks_contract`。历史回执记录旧清单，不作为新版验收证据。

## 恢复原项目

主分支历史中的 `7930c779ff55af421f2c678e53fdeef75f0a376c` 是移除前的完整项目源码。使用包含该提交的仓库，在项目根目录执行以下命令可在相邻目录检出旧版，当前工作区保持不变。

```sh
git worktree add --detach ../PlotQ-matplotlib 7930c779ff55af421f2c678e53fdeef75f0a376c
```

维护者另存了本地标签 `before-matplotlib-removal-20261217` 和完整历史包。该快照比主分支的恢复点多出本地实验源码，未随主分支发布。恢复后端无需这个标签。

在恢复目录中按旧版 `pyproject.toml` 安装 CPython 3.12 和依赖。构建原离屏后端时使用 `maturin build --release --locked --features render`，安装生成的 wheel 后再运行旧脚本。归档包含源码，需自行提供相应构建环境。

## 检查范围

- 已从完整历史包恢复并检出归档提交，核对 Python 后端、Rust 桥接、打包配置和布局模块。已核对主工作区 Cargo 目标文件存在，依赖树不含 PyO3、Rust numpy 或 plotq-python。
- macOS arm64 上通过 Cargo 编译检查，覆盖工作区库和命令行程序、无默认特性的两个库、全特性的 plotq、全特性的内核示例、带视频的 playground 示例以及 fractal_eye。
- x86_64 Windows MSVC 和 Linux GNU 的 plotq 库通过交叉编译检查。
- 本次未执行测试、基准、窗口或视频验收。代码量变化按 crate 目录全部 .rs 文件的物理行计，包含注释、空行及内嵌测试。plotq-core 从 75,969 行减至 68,425 行。没有测量可执行文件体积或性能变化。
