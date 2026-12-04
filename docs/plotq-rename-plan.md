# PlotQ 改名计划

日期：2026-12-04。引擎采用 **PlotQ**，网站计划采用 **PlotCat**。
标语：**Fast. Interactive. Beautiful. / 高速、交互、美观**。

## 改名前保存点

本地 Git annotated tag：`before-plotq-rename-20261204`。
指向 `5cd6e1149b0c17681ab64c47841811a570f2b2f4`，保存 Matplotlib-GX 阶段的代码和文档。
该保存点未推送到远端；历史名称、报告和当时证据可据此追溯。

## 一、品牌与文档：本轮完成

- README 改为 PlotQ，加入中英文标语、创作愿景、来历和对 Matplotlib 的致谢。
- 以作者实践说明原适配路线中遇到的 Python 层性能限制，不据此推断所有 Python
  程序或所有 Matplotlib 场景的性能。
- 当前开发文档使用 PlotQ 品牌；旧文件路径、真实接口、命令和报告维持可追溯关系。
- 明确当前 Windows/DX12 验证、按需编译、多平台与算法优化的实际状态。

## 二、Rust 技术标识：待实施

建议目标命名映射如下；它们是迁移目标，尚未成为当前可用的导入名，发布前核对包名。

| 当前 | 建议目标 | 职责 |
| --- | --- | --- |
| `matplotlib-gx-core` / `matplotlib_gx_core` | `plotq-core` / `plotq_core` | 绘制内核 |
| `gx-app` / `gx_app` | `plotq` | 面向 Rust 用户的 API |
| `matplotlib-gx-python` | `plotq-python` | 保留的 Python/Matplotlib 绑定 |

先核对依赖和引用，再同步 Cargo manifests、源码 use、feature 路径、示例、构建工具
与 lockfiles。对仍有使用者的旧入口评估依赖 alias 或兼容层；不并存两份引擎实现。
正常格式、模块边界和 7000 行胶水预算继续有效。

## 三、Python 与目录：分别迁移

- Python 发行名、import 名、maturin module-name 与 PyO3 扩展入口需要一起核对。
  保留 Matplotlib backend 的兼容迁移策略，不能只替换 pyproject 项目名称。
- 内核/文档/工具目录需要新名称时，同步相对依赖、脚本、链接与统计工具。
- 根工作区路径最后处理，提前检查正在使用它的终端、构建工具和本地实验。
- tmp 中已生成 EXE、视频和历史截图按原产物保存；独立实验按需要迁移其源码依赖。
- 历史报告保留当时名称与命令，增加导航说明，避免将历史证据伪装成新版本验证。

## 四、检查与发布边界

技术迁移后核对默认/可选 feature 构建、示例、Python 兼容导入和全部有效路径；
专项测试按用户明确授权执行。每个阶段独立提交，记录旧名到新名的对应关系。
PlotCat 网站、远端仓库重命名、域名和包发布分别处理；本轮没有执行这些外部操作。
未完成技术迁移前，README 明示当前真实 crate 和目录名称。
