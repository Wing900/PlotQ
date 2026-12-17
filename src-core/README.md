# PlotQ Rust 内核导航

## 从哪里看

| 目的 | 入口 |
| --- | --- |
| 用 Rust 创建图形/导出视频 | [PlotQ API 使用手册](../docs/plotq-api.md) |
| 核对设计边界、7000 行约束 | [API 总纲](../docs/plotq-api-spec-v0.1.md) |
| 恢复历史 Matplotlib 后端 | [归档与迁移](../docs/native-transition.md) |

## 两个 crate

```text
Rust 应用 → plotq → plotq-core → wgpu → Metal / DX12 / Vulkan
             │         │
             │         └─ 场景合成、显存管理、渲染与回读
             ├─ App 窗口和输入
             ├─ Canvas 离屏画布
             └─ VideoWriter 可选视频输出
```

`plotq` 提供保留式场景、类型化句柄、窗口和画布。可选视频模块使用 OpenH264 编码并写入 MP4。
`plotq-core` 负责模型、变更追踪、几何、文字与 GPU 资源。应用提供坐标范围与标签，内核保留显式变换与相机。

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

## 示例与开发工具

场景示例位于 [playground](../playground/README.md)。内核不依赖示例或验收工具。
胶水层预算为 7000 行，统计范围见 [检查脚本](../tools/check-plotq-glue-budget.ps1)。
