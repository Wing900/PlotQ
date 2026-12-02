# 上层与底层交界｜模块、顺序和 API 范围

[返回总纲](2026-12-04-interactive-math-charter-draft.md)。以官方 3.11.2 `doc/api/axes_api.rst` 的 Plotting 章节为 71 项分母。以下为本期排程；已有产品状态看[能力总表](../../../reports/c07-2d-capability-map.md)。承诺表中的教学用法，不承诺一个方法的所有参数。每批先写通过用法、拒绝用法和更新序列，再实施。

## 模块交接：自上而下打通场景

| 批次 | 代码责任、实现顺序 | 完成证据／下一站 |
|---|---|---|
| M0 基准 | 在 examples 与独立 runner 固定相同的折线、散点、轴、文字与输入数据；记录当前标准离屏与历史原生窗口的不同端点，不把两者拼成基线。冻结场景卡。 | 当前旧快路可重放；M1 有真实窗口后补标准窗口基线。进 M1。 |
| M1 标准窗口与交互桥 | `python/matplotlib_gx/frontend/backend.py` 的 Canvas/Manager 对接真实 Surface；PyO3 做宿主事件路由；复用 C10 捕获、物理像素转换、所有者确认和 C01 revision。先 show/close/resize，再 press/move/release、`mpl_connect`/`mpl_disconnect`、Setter 与 `draw_idle`。用户回调与原生编辑选一条写入权威路径。 | 普通脚本中圆点可拖、线与 `Text.set_position/set_text` 联动；最后位置正确、关闭释放、空闲无持续提交、多个 idle 请求可合并；无产品 Agg 回退。进 M2。 |
| M2 几何与微积分 | 在 `frontend/semantics.py` 与 `artists/` 消费官方 Path、clip、混合坐标与 Patch 参数；`solve` 仅补缺失变换。支持圆心＋半径、顶点多边形、区间和无限线；注释先做数据点与显示偏移。简单构造用普通 Python 回调维护关系。 | 拖 a∈[0,2]，更新 y=x² 的 [0,a] 阴影和解析积分 a³/3；a=0/1/2、反向轴、resize、取消/松手通过。进 M3。 |
| M3 统计 | 老师传样本／概率，沿官方 NumPy/Matplotlib 求值；用已有 BarContainer、线、面和集合。补 `ecdf` 并核对 hist 的计数、边界、返回对象，保护已有误差线/箱线更新行为。 | 同一份样本重算与仅缩放分测，离散概率柱、直方图、经验分布、箱线与误差教学图可复现。进 M4。 |
| M4 微分方程与物理场 | 先标量图与等值线，再 `arrow/quiver`（位置、U/V、颜色、`set_UVC`），再 `streamplot`（官方积分→曲线与箭头）。在桥与集合层接入 offset、角度、缩放与 mask 的声明域；Render 补丁限性能停线流程。 | 一个动态标量场和一个方向场／流线场；检查方向、数据更新、色标映射、遮罩和求解/绘制各自用时。进 M5。 |
| M5 低优先级轴与发布 | 对数轴先限正实数数据及明确的无效值策略，对照官方刻度、缩放、拾取逆变换。更新支持表、示例和端到端报告。 | 阶段范围、拒绝边界、实际速度及未测项清楚；进入产品评审，不自动扩到表外接口。 |

## API 决策账本（每个官方入口只在下表出现一次）

| 决策／用途 | Axes 方法名 |
|---|---|
| 做：函数、区间、离散数列、几何与标注 | `plot` `scatter` `step` `stairs` `stem` `fill` `fill_between` `fill_betweenx` `axline` `axhline` `axvline` `hlines` `vlines` `axhspan` `axvspan` `text` `annotate` |
| 做：概率统计，含复用既有实现 | `bar` `barh` `hist` `ecdf` `boxplot` `errorbar` |
| 做：微分与物理场 | `arrow` `quiver` `streamplot` `contour` `contourf` `imshow` `pcolormesh` |
| 后置但做：基本对数轴 | `semilogx` `semilogy` `loglog` |
| 保留已验收用法，不扩面 | `pie` `stackplot` `pcolor` |
| 本期不做专项接入：频谱分析 | `acorr` `angle_spectrum` `cohere` `csd` `magnitude_spectrum` `phase_spectrum` `psd` `specgram` `xcorr` |
| 本期不做专项接入：统计／办公变体 | `bar_label` `grouped_bar` `pie_label` `broken_barh` `eventplot` `violinplot` `bxp` `violin` `hexbin` `hist2d` `table` |
| 本期不做专项接入：次要场图、数组显示与非结构网格 | `barbs` `quiverkey` `matshow` `spy` `pcolorfast` `tripcolor` `triplot` `tricontour` `tricontourf` |
| 本期不做专项接入：复杂排版 | `clabel` `inset_axes` `indicate_inset` `indicate_inset_zoom` `secondary_xaxis` `secondary_yaxis` |

合计：做 30，后置 3，保留 3，本期不做专项接入 35。排除独立入口不禁止官方内部复用，也不故意破坏已能工作的组合（如 `boxplot` 内部调用 `bxp`）。不承诺永久排除。表外仍有首要职责：标准 `plt.subplots/show/close`、Canvas 事件、轴／标签、Setter、Circle/Polygon 等；71 项不能替代这些契约。GUI 导出全矩阵、复杂 MathText/TeX、全套 Marker 保真、通用约束求解器不作本期退出条件。新通用 Marker 的原生提交保留，标准端按批准场景接入，不以菱形专项卡住 M1。
