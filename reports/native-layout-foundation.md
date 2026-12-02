# C3 locator、aspect 与 subplot 数值模块

状态：原生组件及独立数值对照完成；产品 frontend 尚待接线。

## 单一计算路径

- `axis/locator/view_limits.rs` 扩展既有 MaxNLocator/AutoLocator，所有 tick 与
  view-limit 方法调用同一 `raw_ticks`。显式 `round_numbers` 在初始步长选择时检查
  `floor(origin / step) * step + nbins * step` 能否覆盖上界；prune 仅裁剪 ticks。
- `range/limits.rs::autoscale_with_locator` 在现有 margin/sticky 阶段后应用 locator
  view limits。tight 模式直接返回 margin 结果；固定/显式空范围保持不变；最终保留
  原轴方向。log base 小于 1 可能经 rounding 得到重合边界，按官方 set_bound 再展开。
- `aspect.rs` 在 scale 坐标中求解 box/datalim、anchor、box_aspect。共享 x/y 约束
  决定可修改的范围，双共享 datalim 和 twin adjustable=box 返回能力错误，与官方
  限制对应。返回 fixed-limit 覆盖诊断，由 host 负责用户日志与 callback。
- `subplot.rs` 以 row/column ratios 与 gap fraction 生成 GridSpec 区间，再解析
  半开 span。mosaic 的矩形单元和嵌套 GridSpec 可复用该函数；身份/顺序归 Figure。

各模块均无全局缓存、Python 调用或 render 提交。aspect 消费已变换范围，输出由
同一原生 scale inverse 恢复数据坐标。当前 GridSpec API 对非有限/负 ratio、零总和、
非正 spacing 分母返回显式错误；接受零 ratio、负 gap 与重叠 span。产品接线前须对
原支持域中可能出现的退化/负 ratio 布局补齐映射策略，不能通过新增拒绝缩减支持。

## 固定对照

`tools/native_layout_reference.py` 在独立 Matplotlib 3.11.2 baseline 进程生成：

| 数值域 | 场景数 | 覆盖 |
| --- | ---: | --- |
| locator | 50 | Auto/MaxN、data/round、integer、symmetric、prune、退化/反向/大偏移 |
| 完整 rounded autoscale | 96 | linear、log base 2/10/0.5、margin、sticky、退化 |
| aspect | 72 | box/datalim、auto/0.5/1/2、box ratio、3 anchors、2 figure ratios |
| GridSpec | 24 | 加权/零比率、1/2/3 行列、正/零/负 spacing |

fixture 为 `solve/layout_reference.rs`，源哈希及 fixture 哈希在
`reports/native-layout-reference.json`。参考位置为固定版本 `ticker.py` 的
`MaxNLocator._raw_ticks/view_limits`、`LogLocator.view_limits`，`axes/_base.py`
的 `apply_aspect`，`gridspec.py` 的 `get_grid_positions`，`transforms.py` 的
`shrunk_to_aspect/anchored`。许可证沿用线性 tick 参考记录的 Matplotlib License。

数值容差在执行前设为 `2e-13 * max(abs(expected), 1)`；tick 个数精确一致。
共享/twin 约束和嵌套 span 另有契约断言。所有 fixture 显式写 LF，并由
`.gitattributes -text` 保存哈希字节，避免 Windows 干净检出换行漂移。

执行记录（2026-12-02，默认 native worktree target-dir）：

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `../matplotlib-GX/.venv-baseline/Scripts/python.exe tools/native_layout_reference.py` | 0 | 242 场景 |
| `cargo test --locked -p matplotlib-gx-core --lib solve::layout_tests` | 0 | 5 passed |
| `cargo test --locked -p matplotlib-gx-core --lib solve::` | 0 | 21 passed，含其他代理已落地 log/camera 测试 |
| `cargo test --locked -p matplotlib-gx-core --test axis_ticks_contract --test c05_axes_contract` | 0 | 24 + 24 passed |

以上证据证明数值组件，无产品首帧/更新路径替换或整帧性能结论。C3/C7 剩余包括
原生 Figure range/group 查询接线、GridSpec/mosaic 声明提取及所有退化布局、scale
坐标下 data bounds 协议、其他内置 locator、实际用户事件与 callback 同步。
