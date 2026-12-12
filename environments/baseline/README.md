# 官方 Baseline 独立环境

`requirements.in` 声明官方 Matplotlib 3.11.2；`requirements.lock` 记录全部解析版本与包哈希。当前环境使用 CPython 3.12.1 / Windows x64，安装官方 wheel，位置为项目根 `.venv-baseline/`。系统 Python 的 Matplotlib 3.10.8 保持独立。

从 PlotQ 根创建/恢复：

```powershell
uv venv --python D:\python\python.exe .venv-baseline
uv pip sync --python .venv-baseline\Scripts\python.exe environments\baseline\requirements.lock --require-hashes
```

Python 路径按本机修改；不要把本机绝对路径写进产品实现。依赖更新需要单独评审；普通环境恢复直接使用 lock，不重新解析版本。

`../matplotlib/` 是另行锁定的只读源码参考，wheel 并非此 checkout 的本地构建。做官方对照时分别记录 wheel 运行身份与源码参考 commit，禁止推定两者二进制内容相同。当前只核验 import 版本、路径与 Agg backend，尚未生成 Baseline 图片、字体 manifest 或冻结图集。

调用官方入口请直接使用 `.venv-baseline/Scripts/python.exe`，设 `MPLCONFIGDIR` 到被忽略的 output 子目录，显式使用 Agg；避免用户配置和系统包污染。正式图像验收还需锁定字体、rcParams、DPI、输入及其他 [质量协议](https://github.com/Wing900/PlotQ/blob/ce9bd32904f8079e054d79df638ab485ee41d98d/docx/05-validation-and-baselines.md) 中的环境条件。
