# Standard tick facade: in progress

2026-12-03。`facade_ticker.py` 将 Axis 标准 tick callbacks 编排与原生 locator/formatter/query 分离。`axis_tick_protocol.rs` 接入 NativeFigureSession；纯核 `tick_selection.rs` 提供 transformed interval tolerance、minor overlap、raw major 去重计数以及 3D automargin。

已验证当前独立 CPU wheel：54 locator adapter cases；400 minor overlap、100 visible interval、3 unique-count cases；48 个 Axis 更新场景，覆盖 Scalar plain/mathtext/TeX/locale、Eng、Percent、Fixed、4 Log、Logit 的位置、标签和 offset。工具分别为 `tick_facade_locator_check.py`、`tick_selection_bridge_check.py`、`tick_facade_update_check.py`。最后一项通过 test-local hooks 接入 location providers，尚未作为静态发行 wheel 验收。

原生 overlap 不构造 minor×major 的布尔矩阵。NaN/Inf、倒序 interval、零长度 interval 的行为与独立 numpy/Matplotlib 谓词一致。query 不消费 render dirty，不以字符串或坐标 hash 建缓存。

当前 recipe 为 `.json.pending`，builder 不读取。需在 Formatter 全部声明能力与 get_offset 状态渲染完备后启用，再删除旧 `log_layout_frame` 动态覆写并验证真实静态组合 wheel。当前 frontend 未切换。

保留的扩展边界：自定义 Locator/Formatter subclass、实例回调及 FuncFormatter 使用用户 callback。`matplotlib.dates/category/units` 的自带 domain-specific locators/formatters 仍走原标准方法，属于未迁移的内置能力，不归类为已完成的用户扩展迁移。scale transform 调用及 tick-space 测量仍由原有 owner 执行，后续结合 CPU TextService / scale facade 接线。线性 locator 的历史 tick budget contract 仍待扩展，不能据此宣布 C4 / C7 完成。
