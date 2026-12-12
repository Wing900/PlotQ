# PlotQ Rust 内核导航

## 从哪里看

| 目的 | 入口 |
| --- | --- |
| 用 Rust 创建图形/导出视频 | [PlotQ API 使用手册](../docs/plotq-api.md) |
| 核对设计边界、7000 行约束 | [API 总纲](../docs/plotq-api-spec-v0.1.md) |
| 看实现与验证状态 | [开发记录](../docs/plotq-app.md)、[原语验收](../reports/gx-app-primitives-acceptance.md)、[视频验收](../reports/gx-video-acceptance.md) |
| 从 Matplotlib 使用 PlotQ | [仓库入口](../README.md) |

## 三个 crate

```text
Rust 应用 ------ plotq -----------+
                                  |
Matplotlib ---- plotq-python --------+---> plotq-core ---> wgpu/GPU
```

- `plotq`：面向 Rust 应用的保留式外壳，场景、类型化 Handle、窗口和离屏 Canvas。
  可选 video 模块读取 Canvas 当前画面，内嵌 OpenH264 编码与 MP4 封装。
- `plotq-core`：底层数据模型、变更追踪、几何、文字、渲染和 GPU 资源。
- `plotq-python`：Python/Rust 绑定，连接 Matplotlib 绘制入口。

普通绘图应用使用 plotq；渲染能力和 GPU 缓冲的通用实现放入 plotq-core。
Matplotlib 继续负责范围、刻度与布局计算，已有 solve 模块按现有使用边界复用。

## plotq 文件职责

| 文件 | 职责 |
| --- | --- |
| `src/lib.rs` | 公共导出与 feature 门控 |
| `src/types.rs` | Handle、样式、坐标、颜色、错误类别 |
| `src/init.rs` | 初始化阶段创建二维对象 |
| `src/context.rs` | 已有对象更新、生命周期和输入 |
| `src/geometry.rs` | 路径与矩形适配 |
| `src/native3d.rs` | 对接引擎 Scene3d、相机及三类 3D 对象，传递网格的统一透明度 |
| `src/scene.rs` | 保留对象、排序、裁剪与绘制组织 |
| `src/runtime.rs` | App 配置、窗口事件循环 |
| `src/canvas.rs` | 无窗口绘制，显式 update/render |
| `src/fonts.rs` | 字体服务配置 |
| `src/video.rs` | 视频参数、H.264 编码、MP4 封装 |
| `src/video/pipeline.rs` | 有界回读槽、后台顺序编码、错误传递及排空 |
| `src/acceptance.rs` | 既有离屏验收用例 |

## plotq-core 目录职责

| 目录 | 阅读方向 |
| --- | --- |
| `src/model/` | 源数据、模型标识、Revision |
| `src/render/` | Figure/Composition、原语、后端、GPU 提交与回读 |
| `src/text/` | 字体、文本处理服务 |
| `src/geometry/` | 几何处理 |
| `src/solve/` | 现有坐标变换、相机等求解模块 |
| `src/interaction/`、`src/draw/` | 现有交互与绘制辅助入口，按调用方追踪 |

## 演示、实验与产物归属

通用外壳留在 plotq，通用渲染留在 plotq-core；场景物理、玩法和控制面板属于
`playground/` 或独立实验。`output/`、`tmp/` 为本地产物，排查目录状态时与源码区分。
`experiments/` 中有现存工作区成员，整理前须核对 Cargo 与复现脚本引用。

胶水层上限 **7000 个正常格式 Rust 物理行**，包含同职责的跨目录适配、示例和测试。
当前计数 5198，剩余 1802；使用 `tools/check-plotq-glue-budget.ps1` 更新逐文件清单。
测试仅在用户明确要求时启动。目录整理不隐式运行测试，也不改变原语支持承诺。
