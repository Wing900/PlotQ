# 线性坐标轴刻度模块

状态：experimental / validation evidence present; not accepted。验证记录：axis 正式测试 24/24、官方数值对照 15/15 MATCH；这些用例已随 2026-11-11 统一运行在核心 45/45 中再次通过，workspace 全 feature 测试 62/62。微基准已测量，性能阈值未冻结。轴尚未接入完整图表或文字布局，能力保持 experimental。算法来源、兼容差异和交接见 [线性轴刻度报告](../reports/2026-11-11-linear-axis-ticks.md)。

## 1. 职责与边界

`src-core/gx-engine/src/solve/axis/` 提供独立的线性坐标轴刻度求解：

```text
AxisRange + locator config + caller tick_space
                  ↓
          MaxNLocator / AutoLocator
                  ↓  f64 升序刻度
ScalarFormatter + 同一 AxisRange
                  ↓
labels + offset + order of magnitude + decimals
```

- Locator 不依赖 formatter；formatter 不保存 locator 或 Axis 状态。
- 所有数据值、view 和中间计算使用 f64。
- 不使用全局可变状态，不读取 rcParams，不访问字体、DPI、wgpu、窗口或 Python。
- 本模块不生成刻度线、不排版文字、不自动计算 view limits。

## 2. 公开接口

```rust
use matplotlib_gx_core::solve::{
    AutoLocator, AxisRange, MaxNLocator, ScalarFormatter,
};

fn ticks() -> Result<(), matplotlib_gx_core::solve::AxisError> {
    let view = AxisRange::new(1_000_000.0, 1_000_010.0)?;
    let locator = MaxNLocator::new(5)?;
    let locations = locator.tick_values(view)?;
    let formatter = ScalarFormatter::new();
    let formatted = formatter.format(&locations, view)?;
    assert_eq!(formatted.offset(), "+1e6");
    Ok(())
}
```

- `AxisRange::new`：有限端点、有限差；允许反向和零跨度。
- `MaxNLocator::new(nbins)`：默认 Matplotlib steps；另提供 `with_steps`、`set_integer`、`set_symmetric`、`set_prune`、`set_min_n_ticks`。
- `AutoLocator::with_tick_space(n)`：`n` 是调用方提供的最大刻度容量，夹到 `1..=9`；本模块不从像素或字体推导容量。
- `ScalarFormatter`：auto/disabled/fixed offset、scientific、power limits、offset threshold、ASCII/Unicode minus。
- `FormattedTicks`：`labels()`、`offset()`、`offset_value()`、`order_of_magnitude()`、`decimals()`。

## 3. 数值策略

- 反向 view 内部排序，locator 输出升序数据值。
- 零跨度按官方 `MaxNLocator` 参数 `expander=1e-13, tiny=1e-14` 扩张。
- 大偏移使用 `scale_range` 的十进制 offset，刻度基于 `vmin-offset` 计算，减少大数相减损失。
- 非有限端点、非有限刻度、非法 steps、零 nbins、超量刻度、超出 f64 十进制能力均返回 `AxisError`，不 panic、不返回 NaN/Inf 文本。
- 刻度上限 `MAX_TICKS=1000`，在分配前拒绝；官方在达到 1000 时仅 warning。
- 小数位选择与标签使用同一舍入路径：小数位不超过 308 时使用 f64 缩放舍入，超过 308 时用定点格式化后回读；不再把“小数位 ≥15”当作无需舍入。
- 刻度原点与边缘使用 Python 浮点 `//`/`divmod` 兼容的 `floor_div_mod`，避免直接除法跨整数造成 1 ULP 差。
- 标签归一化后的绝对值小于 `1e-8` 时归零，与官方 `ScalarFormatter.__call__` 一致；高精度测试需避开该阈值。
- 最终标签小数位上限 100；超出返回 `NumericLimit`。
- 极端 f64/subnormal 情形可能保守地不启用 offset 或返回 `NumericLimit`；未纳入本轮 15 例官方对照。

## 4. 与官方实现的差异

- 只实现 `axes.autolimit_mode="data"` 主路径，不实现 `round_numbers`、3D 特例、minor ticks、autoscale/view_limits。
- 不实现完整 ScalarFormatter、MathText、TeX、locale、`axes.formatter.min_exponent`。
- 官方非有限 view 会回退到 `_nonsingular` 默认范围；GX 返回 `NonFiniteRange`。
- `AutoLocator` 的目标刻度容量由调用方显式给出；官方 `Axis.get_tick_space()` 的字体/像素启发式未实现。
- 官方 locator 达到 1000 刻度时 warning；GX 返回错误。
- 固定 15 例官方对照与 24 个正式回归已通过；其他范围、极端 f64 和完整 Axis 集成仍待验证。

## 5. 验证结果与入口

本次证据：`output/2026-11-11/110516-axis-ticks/`

- 正式用例：`tests/unit/axis_ticks.rs`，通过 `axis_ticks_contract` 注册，24/24 通过；统一验收 runner 当前不会自动执行该 target。
- 官方对照：15 个固定 case 全部 `MATCH`，tick 数量、数值、标签、offset、order、decimals 均相等，最大刻度绝对误差 0。比较器启用 `serde_json` `float_roundtrip`。
- 独立测速：Release，128 与 4096 ranges，各 5 个进程 × 200 次正式重复，预热 20 次。p50 为 0.370 / 12.107 ms，p95 为 0.427 / 13.301 ms，p99 为 0.584 / 14.069 ms；约 2.89–2.96 µs/range。
- 性能状态：`MEASURED_NOT_EVALUATED`。阈值未冻结，不输出性能 PASS；测量仅覆盖 CPU locator+formatter，不含文字布局、完整帧或 GPU。

完整命令、逐项比较和基准数据见实验目录的 `README.md` 与 `output/2026-11-11/110516-axis-ticks/`。
