# PlotQ 文档导航

| 我想了解 | 阅读入口 |
| --- | --- |
| 构建首页的圆锥曲线视频 | [透明双锥和切面](plotq-video.md#圆锥曲线示例) |
| 原生路径和 TkAgg 的速度对照 | [密集折线交互重绘](../reports/agg-interactive-comparison.md) |
| 原语完成情况、如何使用 Rust API | [PlotQ Rust API 使用手册](plotq-api.md) |
| crate、模块和源文件放在哪里 | [Rust 内核导航](../src-core/README.md) |
| 设计原则、职责边界、代码预算 | [API 总纲](plotq-api-spec-v0.1.md) |
| 项目改名与技术标识迁移 | [PlotQ 改名计划](plotq-rename-plan.md) |
| 实现过程、历史计划和演示 | [plotq 开发记录](plotq-app.md) |
| 后续按需编译与多平台分发设想 | [分发开发设想](plotq-distribution-plan.md) |
| 持续提速、底层算法与性能衡量 | [绘制性能开发方向](plotq-performance-plan.md) |
| 对照 Agg，后续要补哪些能力 | [产品功能缺口与验收场景](plotq-agg-backlog.md) |
| 与 Web 怎么比，五项加速要投入多少 | [性能目标、工期与决策条件](plotq-acceleration.md) |
| 折线、画布复用、局部更新和背景缓存实际快多少 | [2026-12-12 离屏对照与复现](../reports/plotq-acceleration-20261212.md) |
| 如何逐帧导出视频、编码参数 | [视频使用与构建说明](plotq-video.md) |
| 视频最初的实施约定 | [视频计划](plotq-video-plan.md) |
| 运行时 TeX 公式、文字混排与解耦设计 | [公式与混排计划](plotq-math-text-plan.md) |
| 新增五类原语验证了什么 | [原语验收](../reports/gx-app-primitives-acceptance.md) |
| 视频样片、耗时与未覆盖项 | [视频验收](../reports/gx-video-acceptance.md) |
| 视频导出三轮测量与耗时分解 | [视频性能测量](../reports/plotq-video-performance.md) |
| 同步、双槽与三槽的耗时及画面核对 | [视频流水线对照](../reports/plotq-video-pipeline.md) |
| 回读准备/等待/取数、GPU 时间戳与忙轮询对照 | [回读细分测量](../reports/plotq-readback-performance.md) |
| Matplotlib/Agg 兼容程度 | [二维能力表](../reports/c07-2d-capability-map.md)、[Agg 缺口](../reports/agg-rendering-gaps.md) |

使用手册描述当前公开接口；总纲约束设计；开发记录保存实现过程；验收报告保存
当时证据。历史报告中的预算和验证结论按报告时间阅读，当前预算上限为 7000 行。
