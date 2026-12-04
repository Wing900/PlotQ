# PlotQ 改名记录

日期：2026-12-04。引擎 **PlotQ**，网站计划名 **PlotCat**。
标语：**Fast. Interactive. Beautiful. / 高速、交互、美观**。

## 保存点

- 改名前 annotated tag：`before-plotq-rename-20261204`，指向 `5cd6e11`。
- 品牌与来历文档提交：`0b5c2d0`。
- 上述保存点均在本地；当前没有配置 Git remote。

## 技术名称迁移

| 原名称 | 当前名称 | 职责 |
| --- | --- | --- |
| `matplotlib-gx-core` / `matplotlib_gx_core` | `plotq-core` / `plotq_core` | Rust 绘制内核 |
| `gx-app` / `gx_app` | `plotq` | 面向 Rust 用户的 API |
| `matplotlib-gx-python` | `plotq-python` | Rust Python 绑定 crate |
| Python distribution `matplotlib-gx` | `plotq` | Python 发行名 |
| `import matplotlib_gx` | `import plotq` | Python 命名空间 |
| `module://matplotlib_gx.frontend.backend` | `module://plotq.frontend.backend` | Matplotlib 接入路径 |
| `gx-acceptance` | `plotq-acceptance` | 验收工具 |
| `gx-playground` | `plotq-playground` | 独立 Rust 示例工程 |

目录同步迁移为 `src-core/plotq-core`、`src-core/plotq`、`src-core/plotq-python`、
`python/plotq`、`tools/plotq-acceptance`。当前开发文档和主要用户工具采用 plotq 前缀。
相关 Cargo manifests、lockfiles、源码 import、构建脚本、示例和有效路径同步更新。

这是技术命名迁移：旧 Python import 与 Rust crate 名需要按表修改，不承诺隐式兼容。
独立实验源码更新其依赖；已生成视频、EXE、截图仍保留原始产物身份。
历史报告保留当时的项目名称、数据和命令，只同步迁移后仍需要访问的文件链接。
历史实验/fixture 名、数据格式键、测试环境开关等内部标识按现有协议保留。

## 仓库与发布

本地仓库目录已改为 `D:/project_2/matplotlib-GX-dev/PlotQ`。经用户授权关闭占用目录的
编辑器后完成移动，上层工作区目录维持原状。用户 API 保持 `plotq`，未采用 `q_app`。
当前无 Git remote，因此未操作 GitHub/GitLab 远端名称。尚未发布包、注册域名或交付
PlotCat 网站；名称迁移不代表这些外部资源已占用或已发布。

## 验证

已通过：全部有效 Cargo 相对依赖路径、当前文档链接、胶水预算 4998/7000 行；
`plotq`（video）、`plotq-python`（render）、`plotq-acceptance` 编译检查；
整个 Rust 工作区编译检查；playground 全部示例（video）编译检查。
编译检查在根目录移动前、技术标识迁移后执行；移动后再次静态核对路径。
Python 发行名、命名空间、maturin module-name 与绑定声明已同步为 plotq；
尚未构建/安装新名称 wheel，未执行 Python 原生扩展导入和运行验收。
最初并行编译遇到工具链元数据错误和内存不足，改为单任务编译后通过；原始日志在
`output/plotq-*-check.log` 和 `output/plotq-check-single.log`，没有据此修改产品逻辑。
绘制算法、输出协议与功能范围保持原约定。原有 42 项回归对应改名前基线，不自动
冒充改名后测试通过。用户另行授权的视频性能测量按新标识继续执行。
