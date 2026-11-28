# C07 薄绑定准备与首个内部边界契约

**状态：BUILD_TOOL_READY / DRAWING_PLAN_FOR_REVIEW。** 博士已批准必要的官方资料查询、下载、隔离工具安装，以及补齐详细绘图接入计划；Native执行方式保持。此记录不声明扩展模块已编译或Python绘图API已接通。

## 已核实和完成

| 项目 | 固定版本与依据 | 当前状态 |
|---|---|---|
| PyO3 | **0.30.1**；[官方索引](https://index.crates.io/py/o3/pyo3)、[版本化API](https://docs.rs/pyo3/0.30.1/pyo3/) | 版本审核完成；尚未解析Cargo传递依赖 |
| rust-numpy | **0.30.0**；[官方索引](https://index.crates.io/nu/mp/numpy)、[版本化API](https://docs.rs/numpy/0.30.0/numpy/) | normal依赖PyO3 `^0.30.0`，可与精确0.30.1配套；运行尚待编译验证 |
| maturin | **1.16.0**；[PyPI官方元数据](https://pypi.org/pypi/maturin/json) | 以指定win_amd64 wheel、`uv --require-hashes --no-deps`装入`.venv-gx-build`；实际`maturin --version`为1.16.0 |
| 官方参考环境 | CPython3.12.1 / Matplotlib3.11.2 / NumPy2.5.4 | `.venv-baseline`安装前后uv freeze逐字节一致，未向其中安装构建工具或GX |

[可审计依赖清单](c07-data/binding-dependencies.json) 包含官方索引公布的两份crate SHA256与wheel SHA256/URL。工具wheel SHA256为`9d43a2adf51a2794e907a8f7dbad06eb114d5edb0909c73c1fa9040f15e584e9`；校验由uv要求的hash完成，未使用超时留下的curl部分文件。

官方API声明：PyO3要求Rust>=1.85、支持CPython>=3.9；rust-numpy索引的MSRV同为1.85。它们低于项目Rust1.99要求，但MSRV/版本约束满足不等于本项目编译已通过。

rust-numpy文档还明确：NumPy按需加载，缺少Python NumPy时存在panic路径。因此B1扩展初始化必须先显式导入numpy，以ImportError拒绝缺失依赖，不能直接进入该惰性C-API路径。NumPy只读借用提供安全as_array视图；B1在GIL内把数据复制到拥有型Rust Vec，不保留Python数组地址，也不宣称零复制或支持外部线程并发修改同一输入。

网络过程：crates.io API HEAD返回403，改用官方index.crates.io；未压缩PyPI历史JSON和curl wheel传输曾超时。压缩元数据成功，uv下载校验指定wheel成功。没有启用第三方镜像或更改系统设置。

## 绘图接入的内部绑定步骤

本节原称B1。现纳入[完整绘图接入计划](../docs/superpowers/plans/2026-11-27-c07-python-drawing-integration.md)的Task1，独立完成不作为用户可见的绘图交付。原提议的数量硬上限撤回。

目的：建立真实的 **NumPy → Rust Line2D → 更新/错误/释放** 内部边界，并用标准Matplotlib Line2D验证适配。先独立证明ABI、拥有权、失效与生命周期，避免把失败混入GPU/布局/GUI。

- Rust新crate为`src-core/gx-python`，依赖既有`matplotlib-gx-core`，核心仍无Python依赖；继承workspace `unsafe_code=forbid`，不为宏展开放宽lint。
- 私有扩展`matplotlib_gx._native`和私有Line2D adapter，不新增公开绘图API，不替换标准Setter/Getter。
- 首轮wheel只验证Windows x64 / CPython3.12，非abi3；运行对照仍使用既有3.12.1环境。此为初始构建profile，不作为产品永久Python版本承诺。
- 内部LineSession的max_lines/max_points默认None，不另加绑定层线条数／点数硬上限。调用方可显式设置非负预算（零也有效）；检查整数和字节溢出、实际内存分配及原生／device约束，超限返回明确错误。测试中的线数、点数只作为fixture。空线允许，NaN/Inf保留为断段。
- 坐标输入为native-endian float64、shape(N,2) ndarray；接收只读、strided及负stride视图并按逻辑行复制。错误dtype/rank/列数、超预算先拒绝。Python输入及返回快照均不与Rust存储共享可写内存。
- 每session分配u64 ID，会话内不复用。revision以核心模型为准；数据、样式分开更新，冲突/非法更新保留已提交状态。累计accepted_data_bytes只计成功提交的16N坐标payload，不等同所有内存复制或GPU传输。
- 内部snapshot返回独立NumPy副本；标准Matplotlib Getter完全保留原行为。remove幂等；close幂等，清live resources；closed后除stats/close外拒绝操作。
- 异常映射：shape/样式/预算/版本冲突为ValueError，错误dtype/rank为TypeError，未知ID查询/更新为KeyError，closed为RuntimeError，超出u64的Python整数为OverflowError，缺失NumPy为ImportError；内存预留失败为MemoryError。
- adapter仅同步精确Line2D类型的default drawstyle/solid或no-line、无marker的主样式子集。绑定前验证`get_path()`缓存对象能区分set_data/样式与recache；旧Path保持强引用，避免Python对象ID复用误判。未经这些定向测试不能采用该机制。
- 任意Path.vertices原地写入不具备版本通知，本切片不承诺自动识别。Getter原始数据修改仍遵循官方缓存行为；不改成每帧全数组hash。数据遍历/复制O(N)，同步已登记对象O(Artist数)，均明确计数。

## 明确未完成的部分

B1没有Canvas.draw、GPU绘制、多Axes合成、轴/文字布局、窗口show/Resize/close、导航或编辑。它是C07 P0/P1的内部基础，不能作为P1完整绘图闭环或C07结项。后续Canvas计划必须复用其身份、拥有型快照与错误契约，并补齐这些必做路径。

本轮只创建隔离工具环境、版本证据和实施计划；Cargo.toml/Cargo.lock、Rust/Python产品代码未修改。Cargo首次依赖解析将仅增加必要包，审核锁文件差异后固定；不执行广泛cargo update。新增传递依赖属于已授权的必要绑定依赖下载，无须重复为同一批下载报批。

主计划：[Python绘图接入](../docs/superpowers/plans/2026-11-27-c07-python-drawing-integration.md)。内部细则：[原生线边界](../docs/superpowers/plans/2026-11-27-c07-native-line-boundary.md)。当前工具不具备子代理委派接口；后续Native自审不冒充独立评审。

## 隔离工具复现

锁文件：[Windows构建工具](../environments/gx-build/requirements.lock)。仅在新建隔离环境中安装；已有环境先核实身份，不覆盖用户环境。

```bash
# 首次创建时使用已有参考解释器，不向参考环境安装。
uv venv --python .venv-baseline/Scripts/python.exe .venv-gx-build
uv pip install --python .venv-gx-build/Scripts/python.exe --no-deps --require-hashes \n  -r environments/gx-build/requirements.lock
.venv-gx-build/Scripts/maturin.exe --version
```
