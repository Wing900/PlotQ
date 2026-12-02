# C4 基础：原生 logarithmic tick locator / formatter

2026-12-02。状态：纯 Rust 数值与字符串组件完成本机独立 oracle 检查；C4 整体文字/轴布局与 C7 frontend 切换仍待完成。

## 实现

- `solve::axis::LogLocator`：显式 base/subs/numticks/tick_space/classic；支持 `Auto`、`All`、显式 multipliers，保留输入顺序、重复、空 subs、零/负 multiplier 的官方行为；返回视域外 guard decades。新版 n_avail/n_request/stride/offset 算法与本地 3.11.2 一致。
- `LogFormatterSciNotation`：base、labelOnlyBase、minor_thresholds、min_exponent 均显式输入；按 view 决定 minor 子集，支持 formatter 初始无过滤状态、负值符号/零、Python `%g` 六位有效数字、科学计数 MathText 字符串。该字符串交给后续原生 numeric text，组件内没有 MathTextParser/Python 调用。
- base 支持有限正数且不等于 1，包括原实现能够处理的 `base < 1`。Matplotlib 在部分 base<1 范围发生 ZeroDivisionError/AssertionError/ValueError；本组件返回可恢复 AxisError。避免用“所有 base<1 拒绝”缩小有定义的行为。
- locator 的 `nonsingular` 与 `view_limits` 转调 `axis::interval`，与 native autoscale 共用同一份实现；没有新建第二套范围缓存。
- `numticks=None` 表示自动容量 2..9；经典模式 stride 单独配置。传入官方解析后的 numticks（classic 构造器默认值为 15），不读取全局 rcParams。
- `LogTickBudget` 默认 `max_ticks=None`，无隐式 1000 上限；显式预算返回 `TickLimitExceeded`，地址空间/字节计数不可表示返回 `CapacityOverflow`，`try_reserve_exact` 失败返回 `Allocation`。subs、numticks、minor formatter 子集同样移除 1000 限制。线性 locator 既有契约保持。非有限参数/输出、无可用正范围和异常 stride 仍返回 typed error。

## 固定参考身份

官方独立解释器：`../matplotlib-GX/.venv-baseline/Scripts/python.exe`；实际版本 CPython 3.12.1 / Matplotlib 3.11.2 / NumPy 2.5.4。

[Oracle manifest](../tests/fixtures/log-axis-oracle/manifest.json) 固定 ticker.py、scale.py、transforms.py、许可证和 fixture SHA-256。源码出处、版权与改写摘要见 [NOTICE](../src-core/gx-engine/src/solve/axis/NOTICE.md)，完整安装包许可证随模块保留。

生成器 [log_axis_oracle.py](../tools/log_axis_oracle.py) 只导入官方 Matplotlib，生成 [cases.rs](../tests/fixtures/log-axis-oracle/cases.rs)。Rust 测试直接 include 固定输入/输出，不调用 Python，不从待测实现生成期望值。

## 验证

```powershell
& ../matplotlib-GX/.venv-baseline/Scripts/python.exe tools/log_axis_oracle.py
$env:CARGO_TARGET_DIR='D:\project_2\matplotlib-GX-dev\matplotlib-GX-native\output\build\log-axis'
cargo test --locked -p matplotlib-gx-core --lib solve::axis::log -- --nocapture
cargo clippy --locked -p matplotlib-gx-core --lib
rustfmt --edition 2024 --config skip_children=true --check src-core/gx-engine/src/solve/axis/log_budget.rs src-core/gx-engine/src/solve/axis/log.rs src-core/gx-engine/src/solve/axis/log_locator.rs src-core/gx-engine/src/solve/axis/log_formatter.rs src-core/gx-engine/src/solve/axis/log_tests.rs src-core/gx-engine/src/solve/axis/mod.rs
```

覆盖：base 0.1/0.5/0.9/2/2.5/3/10/e，反向/退化/窄视域/宽视域/整数幂边界；auto/all/空/显式/零负 subs；自动容量0/5与显式1/4/9、classic显式与默认请求；默认、禁用、子集及全开 minor thresholds；labelOnlyBase 和 min_exponent=0/3。

- 2,151 组有效 locator 数值，输入/输出数量和顺序一致，相对容差 `4e-14`（冻结用于不同 libm/NumPy power 的浮点误差）。
- 540 组上游异常样本完整保留，并验证原生返回错误；没有从分母静默移除。
- 1,024 组 formatter 配置，17,408 个字符串逐字相等。
- 共 6 个 Rust 测试方法；包含资源上限、参数错误、minimum-positive 恢复、unfiltered 格式和显式 subs 顺序/重复检查。
- 新增超过官方 warning 阈值的 19,998 / 2,306 / 3,600 ticks 对照，均完整返回；显式预算拒绝后恢复、容量 overflow、1,001 个 formatter labels 验证通过。
- 定向 Clippy 完成，log 模块无告警；共享工作区其他并行模块告警另行处理；定向 rustfmt 检查。执行日志位于 `output/log-axis-{tests,clippy}.log`。本报告仅记录该组件检查，不外推 GPU、像素或性能通过。

初次扩展 base<1 对照暴露 `-0` exponent 字符串差异，已规范为整数零；上游 empty minor concatenation 错误已映射为 typed error。最终 oracle 分母包含这两类边界。

## 集成边界

尚未替换 axis_layout.py、Text 布局、numeric_math.py、frontend log transforms 或公开 query。locator 只能接收已声明输入，tick-space 的实际计算仍须 C4 native layout 提供。字体、minor 重叠删除、title/offset/label placement、shared formatter owner、全量/增量 cache 及 cold/update guard 均需后续连接。

不得据此关闭主计划 C4/C7 或 5 ms 闸门。C0 清单中统计/ContourPy/streamplot 等上游求解的范围问题同样保持开放。
