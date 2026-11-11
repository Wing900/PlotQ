# 2026-11-10 工作区骨架与工具链审计

## 问题

GX 改造开始前，需要确认工作区目录、Python 版本与 Rust 工具链是否满足 `Rust + wgpu + PyO3` 方案。

## 假设

Python 3.11+ 已具备；Rust 工具链尚未安装；Visual Studio 生成工具可提供 Windows MSVC 编译器。

## 方法

建立 `matplotlib-GX/python`、`matplotlib-GX/src-core`、`test-GX/unit`、`test-GX/perf`、`test-GX/baseline`、`output/2026-11-10/raw`、`output/2026-11-10/traces`；用 `py`、`rustc`、`cargo`、`rustup`、`where.exe`、Python `shutil.which` 与 `os.path` 检查工具链；用 `curl -I` 检查 rustup 下载端点。

## 环境

- 日期：2026-11-10
- OS：Windows
- Shell：Git Bash
- Python：3.12.1（`D:\python\python.exe`）
- Visual Studio 生成工具 2022：已安装
- Git：2.50.1.windows.1

## 命令

```bash
py --version
rustc --version
cargo --version
rustup --version
where.exe rustc
where.exe cargo
where.exe rustup
curl -I -L https://win.rustup.rs/x86_64
```

```python
import os, shutil
home = os.path.expanduser("~")
print(shutil.which("rustc"), shutil.which("cargo"), shutil.which("rustup"))
print(os.path.isdir(os.path.join(home, ".cargo", "bin")))
print(os.path.isdir(os.path.join(home, ".rustup")))
```

## 原始数据路径

- 工作区：`D:/project_2/matplotlib-GX-dev/`
- 目录骨架：`matplotlib-GX/`、`test-GX/`、`exp/`、`output/2026-11-10/`、`report/`
- 本报告：`report/2026-11-10-workspace-skeleton-toolchain.md`

## 结果

| 项目 | 结果 |
| --- | --- |
| Python | 3.12.1，可用 |
| `rustc` | 不存在 |
| `cargo` | 不存在 |
| `rustup` | 不存在 |
| `~/.cargo/bin` | 不存在 |
| `~/.rustup` | 不存在 |
| Visual Studio 生成工具 2022 | 已安装 |
| `ninja` | 1.13.0 |
| `pybind11` | 3.0.4 |
| `meson-python` | 未安装 |
| rustup 下载端点 | HTTP 200，`Content-Length: 12839424` |

## 结论

Python 版本满足要求；Rust 工具链完全缺失，当前无法编译 `wgpu` / `PyO3` 内核。工作区目录骨架已建立，README 已记录技术选型、目录边界、Exp 保护区、晋升机制、Zero-Pollution Output 与 `matplotlib/` 只读对照规则。

## 局限

- 尚未安装 Rust，未验证 `cargo build`。
- 尚未创建隔离虚拟环境，未构建 Matplotlib 源码。
- 尚未采集 GPU 型号、驱动版本与显存信息。
- `winget` 在 Git Bash 中不可用，Rust 安装需要走官方 `rustup-init.exe`。

## 下一步

1. 下载并运行官方 `rustup-init.exe`，安装 `stable-x86_64-pc-windows-msvc`（需要批准）。
2. 验证 `rustc --version`、`cargo --version`。
3. 创建隔离虚拟环境，安装 `meson-python`，构建 `matplotlib/` 并跑 smoke test。
4. 在 `exp/` 写第一个 `wgpu` 探针脚本。

## 修订 2026-11-10：Rust 安装完成

批准后安装官方 Rust 工具链。

### 命令

```bash
curl -L --fail --retry 3 -o output/2026-11-10/raw/rustup-init.exe https://win.rustup.rs/x86_64
output/2026-11-10/raw/rustup-init.exe -y --profile minimal --default-toolchain stable-x86_64-pc-windows-msvc
```

### 安装与验证结果

| 项目 | 结果 |
| --- | --- |
| 安装器 | `output/2026-11-10/raw/rustup-init.exe`，12,839,424 字节 |
| SHA-256 | `38027d51d69a5d05493627a0634dbea52d6cd793c8f072d2373d3f4163eec7db` |
| `rustc` | 1.99.1 (58cf8f9c3 2026-10-13) |
| `cargo` | 1.99.1 (5f94df478 2026-08-27) |
| 默认 host | `x86_64-pc-windows-msvc` |
| 已安装 target | `x86_64-pc-windows-msvc` |
| 链接 smoke test | `exp/2026-11-10-rust-smoke.rs` 编译并输出 `rust-smoke-ok 1.99.1` |

### GPU 审计

| 项目 | 结果 |
| --- | --- |
| GPU | Intel(R) Iris(R) Xe Graphics |
| 驱动 | 31.0.101.4502 |
| 类型 | 集成显卡，共享系统内存 |
| 其他显示适配器 | GameViewer Virtual Display Adapter |

### 影响

本机没有独立显卡。评估标准中的 120 fps、100 万点、独立 VRAM 假设需要按 Intel Iris Xe 的共享内存与带宽重新校准。先验证功能与正确性，再按本机实测调整性能目标。

### 下一步

1. 在 `exp/` 建立第一个 `wgpu` 探针工程，枚举 adapter 并离屏渲染一条线（需要批准下载 crates）。
2. 创建隔离虚拟环境并构建 `matplotlib/`。
3. 记录 CPU+Agg 基线。
