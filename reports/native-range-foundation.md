# C3 原生范围与可逆 scale 基础

状态：独立原生组件完成定向验证，尚未接入产品 Figure 求解；C3 全项未完成。

`solve/range` 接收共享 owner 合并后的 `DataBounds` 与 `RangeRequest`，输出
`RangeSolution`。源数据 owner 在数据替换/relim 时扫描有限值和 minpos；视图变化
仅消费摘要。删除源后的 relim 从空摘要合并幸存来源，避免错误保留已删除极值。
共享 owner、revision、隐藏更新及接受版本由 Figure 输入事务管理，本模块无第二套
身份注册或缓存。Python adapter 尚未替换，当前产品仍会使用旧 autoscale。

现有线性 locator 的 nonsingular 公式提取至 `solve/axis/interval.rs`，供 tick
与 autoscale 共用。`solve/scale` 支持 Linear/Log 的 forward/inverse，以及保持
data/display 各自方向的 `AxisTransform`。log base 接受正有限且不等于 1 的值。
原生范围包含空数据默认值、固定范围、显式空视图保持、反向轴、退化展开、负 margin、
sticky 边界、共享 minpos、非正 log 数据默认值诊断。数值溢出返回类型化错误。

## 固定参考与验证

参考本地 Matplotlib 3.11.2，许可证沿用 `reports/2026-11-11-linear-axis-ticks.md`
记录的 Matplotlib License。直接核对函数位置：

- `axes/_base.py`: `autoscale_view` / `handle_single_axis`、`set_xbound`。
- `ticker.py`: `Locator.nonsingular`、`LogLocator.nonsingular`、decade helpers。
- `transforms.py`: `_nonsingular`。
- `scale.py`: `LogTransform`、`InvertedLogTransform`、`LogScale.limit_range_for_scale`。

`reports/native-range-reference.json` 固定四个参考源文件 SHA-256、版本、fixture
SHA-256。`tools/native_range_reference.py` 仅在独立 baseline 进程运行，不进入产品。
生成 440 个参考场景：linear 与 log base 2/10/17/0.5，11 类数据、4 种 margin、
有无 sticky。包含大偏移、小数、跨 400 数量级、退化和非正 log 数据。
测试容差预设为 `2e-13 * max(abs(expected), 1e-300)`；数据范围结果支持正反向。
对照发现 base 小于 1 的退化 locator 可返回降序范围，已按 Matplotlib set_bound
的现有轴方向恢复规则修复，未变更容差。

执行命令与结果（2026-12-02，专用 worktree）：

| 命令 | 退出码 | 证据 |
| --- | --- | --- |
| `../matplotlib-GX/.venv-baseline/Scripts/python.exe tools/native_range_reference.py` | 0 | 440 个冻结官方数值场景 |
| `cargo test --locked -p matplotlib-gx-core --lib solve::range` | 0 | 7 项通过，其中一项遍历 440 场景 |
| `cargo test --locked -p matplotlib-gx-core --test axis_ticks_contract --test line2d_contract` | 0 | 24 + 8 项通过 |
| `rustfmt --edition 2024 src-core/gx-engine/src/solve/range/mod.rs src-core/gx-engine/src/solve/scale.rs src-core/gx-engine/src/solve/axis/interval.rs src-core/gx-engine/src/solve/axis/locator.rs` | 0 | 定向格式化 |

## 尚待完成

该接口实现默认 data autolimit policy 的范围阶段。`round_numbers`、自定义内置
locator 的 view_limits 阶段、完整 subplot/GridSpec/mosaic/aspect、共享 owner 产品
接线、单位转换输入声明、各 Artist 的边界归约与 query/callback 同步仍属 C3/C7。
非正 log 几何的 mask/clip 策略由几何模块负责；当前 scalar scale API 对非法数据
返回显式错误。产品已有支持域不得据此收缩。
