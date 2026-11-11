# 交接：Rust workspace 与首个 Line2D 模块

日期：2026-11-10。状态：experimental / ready-to-validate。本轮已执行构建和开发探针；正式测试、图像验收、性能测量均未运行。没有 Git 初始化、提交或 push。

## 任务与结果

按用户指定顺序补齐 rustfmt/clippy、建立 Rust workspace、实现首个 Line2D 模块、提供 Rust 调用程序并逐步接入 wgpu、建立独立官方 Matplotlib 3.11.2 环境。Python 绑定、maturin、Vulkan SDK、CUDA 和 CMake 均未引入。

| 工作 | 实际结果 |
|---|---|
| 工具链 | 固定 Rust 1.99.1，rustfmt 和 clippy 可用 |
| workspace | 核心 crate 和两个实验 crate 构建成功；默认成员只有核心 |
| Line2D | 拥有 f64 数据、固定实线样式子集、原子更新、冲突/溢出/输入错误、分类 Revision |
| geometry | 只读 finite-run 迭代器，NaN/Inf 断段，无分段复制 |
| Rust 调用程序 | 实际创建 3 点输入；联合更新后 commit/data/style 均为 1，5 点新数据形成两段 |
| wgpu | 30.0.1，std/dx12；实际选择 Intel Iris Xe 硬件，4 字节 buffer clear 已提交并等待完成 |
| 官方环境 | `.venv-baseline/`，CPython 3.12.1，实际 import Matplotlib 3.11.2 / Agg |
| 正式回归 | 已写 8 个契约用例；未编译/启动测试目标 |
| 图像/性能 | NOT_RUN；没有 renderer、Baseline 图集或速度结论 |

代码契约见 [模块文档](../docx/07-line2d-first-module.md)，所有权决策见 [ADR-001](2026-11-10-adr-001-line-input-ownership.md)。核心无第三方依赖；wgpu 和 pollster 仅存在于实验 crate。核心不依赖实验、Python 或 wgpu。

## 实际执行与证据

单次原始记录：`output/2026-11-10/202232-rust-bootstrap/`。

已保存 18 份构建输入的源码/配置快照，source manifest SHA-256：`ca734997f1271719c00fd2301b0039d643556ed50b468c2de8f2083ae8b86d68`。该身份覆盖代码与依赖配置；手册和本交接报告随文档工作继续更新。

- `cargo build --workspace` 成功，含 MSVC 链接；首次完整 GPU 依赖构建成功。
- `cargo fmt --all -- --check` 成功。
- `cargo clippy --workspace --lib --bins --locked -- -D warnings` 成功；只检查产品库/实验二进制，未运行测试。
- 实际运行 `output/build/cargo/debug/gx-line2d-experiment.exe`，退出码 0，见 `raw/line2d.log`。
- 实际运行 `output/build/cargo/debug/gx-wgpu-probe.exe`，退出码 0，见 `raw/wgpu.log`。
- GPU 名称 Intel(R) Iris(R) Xe Graphics，driver 31.0.101.4502，backend Dx12；Microsoft Basic Render Driver 被枚举但未选用。
- 环境安装使用官方 wheel，11 个依赖的版本/哈希固定在 `environments/baseline/requirements.lock`；已执行 `uv pip sync --require-hashes`。
- `.venv-baseline/Scripts/python.exe -I` 实际 import 版本、路径、Agg 记录于 `raw/baseline-identity.json`。只读源码参考 commit 仍为 `d3ca9172e392048ec242b90e8423e88d1a3000b2`，源码工作树未修改。
- 运行目录内 `run.json` 记录完成状态、源码清单哈希、命令、未运行项；`raw/source/` 保存构建输入快照。当前无 GX Git 元数据，commit/dirty 留空并注明原因。
- README、docx 及官方环境说明的静态本地链接检查：10 份文档，失效链接 0。此检查未启动测试。

工具链安装过程中，两个命令同时触发固定版本工具链下载，导致一次下载竞争以及 Clippy 组件登记与文件不一致。后续串行移除并重新安装该版本 Clippy，严格 lint 已成功；首次失败日志保留为 `raw/clippy.log`，成功日志为 `raw/clippy-repaired.log`。后续工具链安装应串行执行。

## 限制与风险

1. 模型只有单对象逻辑提交，尚无 session 注册表、删除协议、多对象事务、异步帧快照和资源预算；LineId 唯一性由未来 owner 保证。
2. 当前样式支持有限子集；没有 GPU 线条、stroke 展开、坐标变换、clip、axis、text、完整 Matplotlib 兼容或 Python 入口。
3. GPU 探针没有 shader 或像素输出；队列成功仅证明本机 DX12 设备链路可用。探针目前限定 Windows DX12。
4. 语义回归源码未执行，其正确性未获测试确认；未做图像相似度、关键区域审核、资源长期运行或性能测量。模块继续标 experimental。
5. 官方 wheel 环境与只读源码 checkout 各有身份；当前未从源码构建官方包。字体、rcParams、图像 manifest 和阈值尚未冻结。
6. `output/` 和 `.venv-baseline/` 被忽略。分享证据时需显式打包运行目录；产品仓库保留 lock、源码、手册与报告。

## 下一次开工

先处理 `geometry/` 的显示空间折线：定义 f64 数据到显示坐标的精度契约、point/DPI 宽度换算、退化边、cap/join 与 clip 语义。随后把实线离屏输出接入产品 `render/`，实验继续只调用公开模块。首期 GPU 实验的依赖/设备设置可成为接口参考，禁止直接让产品 import 实验。

开始官方图像对照前，补齐固定场景、字体/rcParams、官方输出及关键区域规则。首次 Baseline 仍需审核。未经用户要求不得启动测试；构建、lint 和手工开发探针与正式测试执行保持清晰区分。
