# 2026-11-10 Matplotlib 基线拉取

## 问题

GX 改造需要一个可复现、可 diff 的官方 Matplotlib 基线。需要确认“最新版”的具体版本，并把源码放到 `matplotlib/`。

## 假设

GitHub Releases 的 `latest` 指向当前最新稳定版；改造基线应使用稳定 tag，不使用 `main` 开发分支。

## 方法

用 GitHub Releases API 查询最新稳定 tag；用浅克隆拉取该 tag 的源码，保留 git 元数据以便后续 `git diff`。

## 环境

- 日期：2026-11-10
- OS：Windows
- Git：2.50.1.windows.1
- 系统 Python：3.12.1
- 系统 Python 已安装 Matplotlib：3.10.8（`D:\python\Lib\site-packages\matplotlib`）

## 命令

```powershell
curl -L -s https://api.github.com/repos/matplotlib/matplotlib/releases/latest
cd D:\project_2\matplotlib-GX-dev
git clone --depth 1 --branch v3.11.2 --single-branch https://github.com/matplotlib/matplotlib.git matplotlib
```

## 原始数据路径

- 源码：`D:/project_2/matplotlib-GX-dev/matplotlib`
- 克隆大小：101 MB
- HEAD：`d3ca9172e392048ec242b90e8423e88d1a3000b2`
- 提交时间：2026-09-10 19:17:28 -0400
- 提交标题：`REL: v3.11.2`

## 结果

| 项目 | 结果 |
| --- | --- |
| 最新稳定 release | `v3.11.2`，发布于 2026-09-11 |
| 克隆 tag | `v3.11.2`（`git describe --tags --exact-match` 精确匹配） |
| 克隆方式 | `--depth 1 --single-branch`，无完整历史 |
| 源码布局 | 仓库根为构建系统；可导入包位于 `lib/matplotlib/` |
| 导入隔离 | 从 `matplotlib-GX-dev/` 执行 `import matplotlib`，解析到系统已安装包，未被源码目录遮蔽 |

## 结论

官方稳定基线已就位，版本为 Matplotlib v3.11.2。后续 GX 修改可以直接在该 clone 上建分支，或用 `git diff v3.11.2` 生成补丁。

## 局限

- 浅克隆只有 1 个提交，无法直接查看完整演进历史；需要时执行 `git fetch --unshallow`。
- 系统 Python 的 Matplotlib 版本为 3.10.8，与源码 tag 3.11.2 不一致。尚未建立与源码对应的隔离构建环境。
- 尚未编译 C 扩展，尚未跑任何基线测试或性能测试。

## 下一步

1. 在 `matplotlib-GX-dev/` 下建立独立虚拟环境，构建并以 editable 方式安装 `matplotlib/`；安装依赖前先确认。
2. 跑一个最小 smoke test，确认导入的是源码版本。
3. 记录 CPU+Agg 的 M0 基线，再开始 Line2D GPU 路径改造。
