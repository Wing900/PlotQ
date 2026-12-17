# 第三方资源

PlotQ 的双许可适用于项目原创代码。第三方代码、字体及其他材料保留各自的许可与声明。

下表列出仓库内随源码保留的主要第三方材料和来源说明。依赖版本分别见 [Cargo.lock](Cargo.lock)、[示例锁文件](playground/Cargo.lock) 和 [独立 Agg 对照环境](environments/baseline/requirements.lock)。

| 内容 | 来源和说明 |
|---|---|
| 默认字体和测试字体 DejaVu Sans | [内嵌字体许可](src-core/plotq/assets/LICENSE_DEJAVU.txt) · [测试字体许可](tests/fixtures/gx-t1-text/LICENSE_DEJAVU.txt) |
| 折线着色器和连接算法 | [pygfx 来源和修改说明](src-core/plotq-core/src/render/primitives/stroke/NOTICE.md) · [BSD-2-Clause](src-core/plotq-core/src/render/primitives/stroke/LICENSE-pygfx.txt) |
| 填充与标记 | [三角剖分依赖](src-core/plotq-core/src/render/primitives/fill/NOTICE.md) · [标记实现说明](src-core/plotq-core/src/render/primitives/marker/NOTICE.md) |
| Matplotlib 接口和算法参考 | [上游项目](https://github.com/matplotlib/matplotlib) · [相机矩阵实现中的来源说明](src-core/plotq-core/src/solve/camera3d/matrix.rs) |
| 可选视频导出 | [OpenH264](https://github.com/cisco/openh264) 通过 Rust 依赖编译。源码包不含预编译编码器或视频程序。 |

SimHei 是历史实验的本地输入。仓库中的[字体清单](tests/fixtures/gx-t1-text/manifest.json)记录所需版本的摘要，源码快照不含该字体文件。
