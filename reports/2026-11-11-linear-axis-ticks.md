# 线性坐标轴刻度模块：算法、依赖与交接

日期：2026-11-11。状态：experimental / validation evidence present; not accepted。本文同时作为算法说明与交接记录。正式测试 24/24、核心测试 43/43 通过，官方对照 15/15 MATCH，微基准已测量；性能阈值未冻结。

## 1. 参考版本与许可证

| 项目 | 值 |
|---|---|
| 官方源码 | `../matplotlib/` |
| 版本 | Matplotlib 3.11.2 |
| commit | `d3ca9172e392048ec242b90e8423e88d1a3000b2` |
| 运行时对照环境 | `.venv-baseline/Scripts/python.exe`，CPython 3.12.1，Matplotlib 3.11.2 wheel，Agg |
| 许可证 | `../matplotlib/LICENSE/LICENSE`（Matplotlib License，非 BSD 三句版） |

参考符号：

- `lib/matplotlib/ticker.py`：`ScalarFormatter`（457）、`__call__`（668）、`format_data`（752）、`get_offset`（768）、`_compute_offset`（804）、`_set_order_of_magnitude`（843）、`_set_format`（877）；`Locator`（1717）、`scale_range`（2052）、`_Edge_integer`（2063）、`MaxNLocator`（2111）、`_staircase`（2180）、`_raw_ticks`（2228）、`AutoLocator`（3028）。
- `lib/matplotlib/transforms.py`：`_nonsingular`（2876）。
- `lib/matplotlib/axis.py`：`Axis._update_ticks`（1335）先定位再 `format_ticks`，`XAxis.get_tick_space`（2747）与 `YAxis.get_tick_space`（2977），`offsetText` 使用 `formatter.get_offset()`。
- `lib/matplotlib/rcsetup.py`：`axes.formatter.limits=(-5,6)`、`axes.formatter.useoffset=True`、`axes.formatter.offset_threshold=4`、`axes.unicode_minus=True`。

许可证处理：本模块是按官方算法重写的 Rust 实现，没有复制官方源码文件。改写摘要：Python 类改为 Rust 值类型与显式参数；移除 Axis 对象、rcParams、字体/布局和 Python 依赖；只保留线性 data 模式与 ScalarFormatter 的 plain-text 子集。公开源码头与本文保留来源、版本和改写摘要。Matplotlib License 要求衍生版本保留许可证与版权声明；若将来分发包或二进制，应随附 `LICENSE/LICENSE` 全文。当前仓库未新增许可证副本，属于发布前待办，不宣称已完成法律审查。

## 2. 算法与依赖

### 2.1 定位：AutoLocator / MaxNLocator

1. `MaxNLocator` 对 view interval 调用 `_nonsingular(vmin, vmax, expander=1e-13, tiny=1e-14)`：交换反向范围；非有限端点回退到 `±expander`；零退化范围扩为 `±expander`；非零退化范围按绝对值的 `1e-13` 扩张。
2. `symmetric=True` 先把范围变为关于零对称。
3. `scale_range(vmin, vmax, nbins)` 给出十进制尺度与可选的大偏移：当 `|mean| / span >= 100` 时，offset 取均值绝对值的十进制量级并带符号；scale 取 `10^floor(log10(span / nbins))`。
4. 默认 steps 为 `[1,1.5,2,2.5,3,4,5,6,8,10]`；`AutoLocator` 使用 `[1,2,2.5,5,10]`。扩展阶梯为 `0.1*steps[:-1] + steps + [10*steps[1]]`，乘 scale。
5. 从 `raw_step=(vmax-vmin)/nbins` 找到最小的“足够大”step，再向前回退，直到 view 内可见刻度数不少于 `min_n_ticks`（默认 2）。
6. `_Edge_integer` 用带容差的向下/向上取整生成包含 view 边界的刻度；大 offset 时按 offset/step 放宽容差。最终刻度为 `n*step + best_vmin + offset`。
7. Python 浮点 `//`/`divmod` 在商接近整数时会避免直接除法舍入跨整数。GX 用 `floor_div_mod` 复现 fmod、余数符号修正和 floor 调整。
8. `integer=True` 过滤非整数 step，并在整数点足够时把 step 抬到至少 1。
9. `prune` 去掉下/上/两端恰好落在轴边界的刻度。`AutoLocator` 的 `nbins='auto'` 在官方实现中来自 `Axis.get_tick_space()`，再夹到 `[max(1,min_n_ticks-1),9]`。

GX 支持上述主路径，`round_numbers` 自动范围模式、3D 特例、minor locator、自动 view limits 不支持。GX 不计算字体布局，`AutoLocator` 的目标 `tick_space` 由调用方提供；这是官方 `Axis.get_tick_space()` 的显式化输入，不声称与官方文字度量一致。

### 2.2 格式化：ScalarFormatter 子集

1. `set_locs` 等价的 `format()` 先按 visible locs 计算 offset：只在至少两个刻度、全部同号、且能省下 `offset_threshold` 位有效数字时启用；跨零或单刻度不启用。
2. order of magnitude：`scientific` 开启时，若存在 offset，按 view span 的十进制量级；否则按最大可见刻度绝对值。量级落在 `power_limits` 外时拆出 `1eN`，`power_limits[0]==power_limits[1]!=0` 时固定该量级。
3. 小数位：将 locs 减去 offset、除以 `10^oom`，从 `3-loc_range_oom` 开始逐位尝试，直到所有值在阈值内等于对应小数位的舍入值；最终 `sigfigs+1` 作为定点小数位。可表示范围内（小数位不超过 308）使用 f64 缩放、`round_ties_even`、再缩放，与 NumPy `round` 的高精度行为一致；超过 308 位时用定点格式化后回读。该路径不再把“小数位 ≥15”直接当作无需舍入。
4. 标签为 `(x-offset)/10^oom` 的定点格式化；绝对值小于 `1e-8` 归零。
5. 轴级结果返回 `offset` 文本、`offset_value`、`order_of_magnitude` 和 `decimals`。`offset` 文本按官方 plain-text 规则组合 `1eN` 与带符号 offset；Mathtext/TeX 不实现。
6. Unicode minus 开关默认开启（与官方 rcParam 一致）；比较脚本会关闭它以做 ASCII 字符串比对。

## 3. Axis 状态与 GX 显式接口

官方依赖的 Axis 状态与 GX 对应：

| 官方状态 | GX 显式输入 |
|---|---|
| `axis.get_view_interval()` | `AxisRange`（有限端点，可反向/退化） |
| `axis.get_tick_space()` | `AutoLocator::with_tick_space(usize)` |
| `axis.get_data_interval()` | 本模块不用于定位；调用方先求 view |
| `rcParams['axes.formatter.*']` | `ScalarFormatter` 的显式配置 |
| `rcParams['axes.unicode_minus']` | `ScalarFormatter::set_unicode_minus` |
| locator 的 `axis` 引用 | 不保存；每次 `tick_values(range)` 传参 |
| formatter 的 axis/view | 每次 `format(locs, view)` 传参 |
| 字体/DPI/标签尺寸 | 不进入本模块；调用方给出 tick_space |

因此本模块不创建 Axis、不保存跨调用可变状态、不读取全局 rcParams。`ScalarFormatter` 每次格式化重新计算状态，可复用且可并发只读调用。

## 4. 支持范围、限制与兼容差异

支持：

- 线性 view interval；反向范围内部排序后返回升序刻度。
- 零跨度、极小非零跨度、大偏移、负数、跨零。
- `MaxNLocator` 的 `nbins`、`steps`、`integer`、`symmetric`、`prune`、`min_n_ticks`。
- `AutoLocator` 的调用方 tick_space。
- `ScalarFormatter` 的 auto/disabled/fixed offset、scientific、power limits、offset threshold、ASCII/Unicode minus。
- 非有限输入、非法 steps、零 nbins、刻度上限、格式化精度上限返回 `AxisError`。

暂缓/差异：

- 不实现完整 `ScalarFormatter`、MathText、TeX、locale、`axes.formatter.min_exponent`。
- 不实现 minor ticks、autoscale/view_limits、`round_numbers` 模式、3D 轴特例、`AutoMinorLocator`。
- 非有限 view：Matplotlib `_nonsingular` 会回退到默认范围；GX 选择显式 `AxisError::NonFiniteRange`，避免静默替换调用方数据。
- 返回刻度统一升序；Matplotlib 对反向 view 的 locator 内部也排序，但不同调用路径可能保留显示方向，GX 明确只返回数据值。
- 刻度上限 1000、最终小数位上限 100；官方只对 locator 的超量发 warning，GX 在分配前返回错误。上限是初始策略，待对照/负载校准。
- 自动 tick_space 不由字体或像素长度估算；没有 `XAxis/YAxis.get_tick_space` 的 3:1、2:1 启发式。
- 统一验收 runner 的 `--execute-tests` 仍只固定执行 `line2d_contract` 与 `stroke_contract`；新增 `axis_ticks_contract` 需单独授权运行。本任务未修改 runner、标准或阈值。
- 极端的 f64 量级（如 subnormal offset）可能触发 `NumericLimit` 或保守地不启用 offset；不会产生 NaN/Inf 标签。待验证边界见第 6 节。
- `scale_range` 的均值使用 `vmin/2 + vmax/2`，避免极端同号大值的中间和溢出；官方直接平均。
- 十进制幂使用 `f64::powi`，标签舍入使用 `round_ties_even`；官方 Python/NumPy 的幂和 `np.round` 实现路径不同，可能产生 ULP 级差异。实际差异必须由对照脚本测量，当前未验证。

## 5. 对照与比较协议

实验目录：`experiments/2026-11-11-linear-axis-ticks/`。

- `official_ticks.py`：锁定 `.venv-baseline` 的官方 Matplotlib 3.11.2 + Agg，固定 rcParams 并使用 `_DummyAxis` 显式给出 view 与 `tick_space=9`，不进入字体/画布布局；保存每个 case 的 `view`、locator/formatter 参数、`locs`、`labels`、`offset`。`order_of_magnitude` 与 `format` 取自版本锁定的私有属性，仅用于对照诊断。
- `src/bin/official_compare.rs`：读取官方 JSON，调用正式模块，输出 `comparison.json` 与 `comparison.md`。
- `src/bin/bench.rs`：独立测速入口；构造输入和 locator 在计时外，计时循环内只调用 `tick_values` + `format`，无文件 I/O。
- `src/main.rs`：最小调用示例。

数值比较规则：

```text
abs(rust - official) <= 32 * f64::EPSILON * max(|rust|, |official|, f64::MIN_POSITIVE)
```

- 刻度数量必须相同；逐项按上述绝对/相对混合容差比较。
- 标签和 offset 在 `axes.unicode_minus=False` 下做精确字符串比较。
- 报告每 case 的 `MATCH` / `DIFF`、最大绝对误差和差异类别；不把 `MATCH` 写成产品验收 PASS。
- 官方脚本输出与 Rust 比较输出都必须写入新的 `output/YYYY-MM-DD/HHMMSS-.../`，不能覆盖历史。

## 6. 实际检查与验证结果

已执行并通过：

| 命令 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo build -p matplotlib-gx-core --locked` | PASS |
| `cargo build -p matplotlib-gx-core --features gpu --locked` | PASS（既有 renderer 未被破坏） |
| `cargo build -p gx-axis-ticks --locked` | PASS |
| `cargo clippy -p matplotlib-gx-core --lib --bins -- -D warnings` | PASS |
| `cargo clippy -p matplotlib-gx-core --features gpu --lib --bins -- -D warnings` | PASS |
| `cargo clippy -p matplotlib-gx-core --test axis_ticks_contract -- -D warnings` | PASS |
| `cargo clippy -p matplotlib-gx-core --all-targets -- -D warnings` | PASS |
| `cargo clippy -p gx-axis-ticks --all-targets -- -D warnings` | PASS |
| `cargo test -p matplotlib-gx-core --test axis_ticks_contract --locked` | **PASS，24/24** |
| `cargo test -p matplotlib-gx-core --tests --locked` | **PASS，43/43** |
| `cargo test -p gx-acceptance --test acceptance_contract --locked` | **PASS，8/8** |
| 官方 `official_ticks.py` + `official_compare` | **MATCH，15/15**；最大刻度绝对误差 0 |
| Release 微基准 128 / 4096 ranges × 200 reps × 5 processes | **MEASURED_NOT_EVALUATED** |
| `python -m py_compile`（两个脚本） | PASS |

测试目录中的既有 `tests/unit/stroke.rs` 严格 lint 已改为 `as_chunks::<3>()`，核心 `--all-targets` 检查现已通过。

### 6.1 官方对照

证据：`output/2026-11-11/110516-axis-ticks/`

- 官方 fixture：`official-ticks.json`，Matplotlib 3.11.2 / Agg / CPython 3.12.1。
- 最终比较：`rust-comparison-roundtrip/comparison.json` 与 `.md`。
- 结果：15/15 `MATCH`，tick 数量、数值、标签、offset、order、decimals 全部相等；最大绝对误差 0。
- 对照过程中发现并修复两点：
  1. 退化范围标签差异，根因是 `(x / step).floor()` 与 Python 浮点 `//` 在商接近整数时不同；已改为 `floor_div_mod`。
  2. 官方 fixture 的 f64 经默认 `serde_json` 解析会丢 1 ULP；实验 crate 启用 `float_roundtrip` 后消除误判。
- 中间失败对照目录保留，用于追溯修复过程；最终结论只引用 `rust-comparison-roundtrip`。

### 6.2 性能测量

计时区间只包含 `AutoLocator::tick_values` + `ScalarFormatter::format`。进程启动、range 构造、locator/formatter 构造、JSON 与文件 I/O 均在计时外。Release 构建，串行 5 个独立进程；每进程预热 20 次、正式 200 次。

| workload | ranges | p50 | p95 | p99 | ns/range | ranges/s |
|---|---:|---:|---:|---:|---:|---:|
| small | 128 | 0.370 ms | 0.427 ms | 0.584 ms | 2889 | 346086 |
| medium | 4096 | 12.107 ms | 13.301 ms | 14.069 ms | 2956 | 338312 |

表中 p50/p95/p99 为 5 个进程各自统计值的中位数。详细逐轮数据见 `benchmark-summary.json`。阈值未冻结，状态为 `MEASURED_NOT_EVALUATED`，没有性能 PASS/FAIL。该结果仅覆盖 CPU 刻度定位与格式化，不包含文字布局、完整帧或 GPU。

未运行：

- 图像、窗口、GPU、Python binding 验证。
- 完整图表的轴/文字布局与帧级性能。
- 产品验收与性能 PASS 判定。

## 7. 公共接口与文件

公共入口：`matplotlib_gx_core::solve::axis`，并从 `matplotlib_gx_core::solve` 重导出。

```rust
pub struct AxisRange;
pub struct MaxNLocator;
pub struct AutoLocator;
pub struct ScalarFormatter;
pub struct FormattedTicks;
pub enum AxisError;
pub enum OffsetMode;
pub enum Prune;
pub const MAX_TICKS: usize;
```

产品文件：

- `src-core/plotq-core/src/solve/axis/mod.rs`：范围、十进制幂、模块入口与重导出。
- `src-core/plotq-core/src/solve/axis/locator.rs`：`MaxNLocator`、`AutoLocator`、`_nonsingular`/`scale_range`/`_Edge_integer`/`floor_div_mod` 对应逻辑。
- `src-core/plotq-core/src/solve/axis/formatter.rs`：`ScalarFormatter`、`FormattedTicks`、offset/科学计数/精度逻辑。
- `src-core/plotq-core/src/solve/axis/error.rs`：`AxisError`。
- `src-core/plotq-core/src/solve/mod.rs`：模块与公开类型导出。
- `src-core/plotq-core/Cargo.toml`：注册 `axis_ticks_contract` 测试 target。
- `Cargo.toml` / `Cargo.lock`：加入实验 crate 与 serde 依赖解析。

实验与验证文件：

- `experiments/2026-11-11-linear-axis-ticks/`：调用示例、官方脚本、比较器、测速入口、聚合脚本、命令说明。
- `tests/unit/axis_ticks.rs`：24 个正式回归用例，已执行通过；包含相邻 f64 与小跨度精度回归。
- `tmp/linear-axis-ticks/`：任务草稿与命令。
- `docx/11-linear-axis-ticks.md`、README/docx 入口：模块说明与当前状态。
- `output/2026-11-11/110516-axis-ticks/`：本次测试、对照、基准与 run.json/summary.md。

## 8. 冲突记录

1. 用户要求阅读 `AGENTS.md`，但工作区从根到产品目录均没有该文件。处理依据：以 `README.md`、`docx/README.md`、架构/流程/规范/验收文档和用户最新指令为准。
2. 官方许可证实际位于 `../matplotlib/LICENSE/LICENSE`，不是 `LICENSE` 文件本身。处理依据：按实际路径读取，发布前仍需随附全文。
3. 仓库已有 `git status` 显示大量已暂存文件和少量未提交改动；本任务未执行 `git add`、commit、push。`docx/10` 只更新了回归数量文字，保留其既有未提交段；未改写 `reports/2026-11-11-surface-present.md`。
4. 官方 `AutoLocator` 的自动刻度容量来自 `Axis.get_tick_space()` 的字体/像素启发式；用户明确允许依赖调用方目标数量。GX 选择显式 `tick_space`，把这一差异列为兼容限制，不宣称与官方字体布局一致。

## 9. 复审与验证修复记录

1. **高精度舍入**：`round_decimal` 不再把“小数位 ≥15”直接视为无需舍入。小数位 ≤308 时使用 f64 缩放舍入，>308 时使用定点格式化回读。新增相邻 f64（`1.0` 与 `1.0+EPSILON`）和 `1e-5 + 1e-16` 小跨度回归，要求标签可区分且小数位达到 16。
2. **Unicode minus 测试**：科学计数测试显式关闭 Unicode minus 验证 ASCII offset，并另验默认配置生成 `1e−9`；组合 offset 使用 ASCII 配置。
3. **断言容差**：测试容差从固定 `1e-12` 绝对值改为 `64 * f64::EPSILON * max(|actual|, |expected|, |tick_step|)`。
4. **归零阈值验证**：首轮小跨度测试使用 `1e-9`，触发官方 `|xp| < 1e-8` 归零规则，标签全为零；测试改用 `1e-5` 级数值并保留科学计数小值测试。
5. **浮点 floor division**：官方对照发现退化范围标签差 1 ULP；根因是直接除法跨整数。已加入 Python 兼容 `floor_div_mod`，官方对照从 14/15 提升到 15/15；退化范围测试同时锁定官方 9 个刻度值。
6. **JSON 浮点解析**：实验比较器启用 `serde_json` 的 `float_roundtrip`，避免官方 f64 fixture 解析丢 1 ULP。
7. **测试目录整理**：`axis_ticks.rs` 拆成 24 个单一行为用例，增加 locator/formatter/error 分区与标签提取 helper；`stroke.rs` 的既有 strict lint 修复。核心 43/43、验收入口 8/8 测试与两个 crate 的 `--all-targets` lint 均通过。
8. 最终结果：axis 24/24、核心测试 43/43、官方对照 15/15，性能微基准已测但无阈值、无性能通过声明。

## 10. 交接

当前状态：`REVIEW_REQUIRED`。语义测试与官方数值对照有证据；性能只完成微基准测量，阈值与完整帧验收未完成。

下一步：

1. 审核 `output/2026-11-11/110516-axis-ticks/` 的正式测试、官方对照和基准结果。
2. 如需要性能验收，先冻结场景、阈值和完整帧端点；当前数据仅覆盖 CPU locator+formatter。
3. 若扩大兼容范围，再补 minor ticks、完整 ScalarFormatter/MathText、轴/文字布局和固定 locator 对照。
4. 核心 43/43、验收入口 8/8 已运行；图像、窗口、GPU、Python binding 与完整图表仍未运行，不得据此声称全项目验收通过。
