# Standard axis composition: C4 increment

2026-12-03。此增量实现标准 Axis label、offset text、Spine extent 和三标题位置的原生纯函数，以及 CPU session 声明查询。完整 C4 / C7 尚未完成。

`solve::axes::layout::standard` 接收既有 Text/transform 产品的 display-space extents。label 使用 aligned siblings，offset 使用本轴 tick labels；保留负 pad、colorbar outline、top spine 非对称 padding、title offset collision 覆盖 top、负 top 早退以及两次 title raise。

`NativeFigureSession.query_axis_layout` 为无副作用查询。未带 FigureInputs domain stamps 的调用直接 solve；查询不确认 render dirty。现有 `ChartProductCache` 增加泛型 key/product 参数，默认类型保持原 ChartLayout contract；`StandardLayoutKey` 使用 FigureInputs 的 Range/Layout/Font/Structure/Target revision。当前桥接未安装 resident standard layout cache，不伪造 cache hit，也未新增字体或布局缓存。

静态 source recipes 位于 `tools/matplotlib_facade_patches/axis_layout.json`、`axis_spines.json`、`axis_titles.json`。provider 保留 Artist/sibling/measurement 回调编排，数值位置计算进入 Rust。source inventory 已补齐对应 upstream 3.11.2 文件和符号。`_get_ticklabel_bboxes` 仍由标准源码筛选 visible/in-layout labels；其测量走当前 renderer 接口。

验证证据：

- 独立官方 oracle：432 label/offset、2304 spine、768 title cases。源文件与 fixture SHA256 位于两个 fixture 目录的 manifest.json。
- 原生 standard 聚合 tests：3 passed、0 failed，覆盖上述 3504 cases。
- CPU extension 实际桥接：上述 3504 cases 全部通过；额外 72 个真实 Agg Artist 场景覆盖双侧、linear/log、三种 tick direction、三种旋转、两种 DPI。详见 `native-axis-layout-bridge.json`。
- 默认 CPU text feature 与 `--no-default-features` 均通过 `cargo check --locked --offline`；CPU `cargo clippy --locked --offline -p matplotlib-gx-python -- -D warnings` 通过。
- Python provider 使用明确 current source overlay；报告分别记录 native binary 和 provider SHA256。该证据不等同于发布 wheel 身份。

待完成：静态 patched Matplotlib wheel 的真实 draw 验证；与标准 tick facade 一起删除 frontend `axis_layout.py` 的动态 `_update_ticks` 覆写；CPU TextService 转入 NativeFigureSession 并复用 renderer 资源；带显式 domain stamps 的声明布局产品接线；public Text query、自动 wrap、科学 glyph 任意旋转及其余 C7 热路径。Spine path/transform 和 `_adjust_location` 仍由原有 owner 提供，当前增量只迁移 extent padding。未提供全面 MathText fallback。
