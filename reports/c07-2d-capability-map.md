# C07 二维能力总表（当前状态）

**COMMON_2D_LINEAR_FAMILIES_PASS；全部二维兼容与整体 C07 保持 OPEN。** 当前证据以 [二维综合交付](c07-2d-completion.md) 为准；历史报告保留其当时范围，不能覆盖此表。

入口保持 `matplotlib.use('module://matplotlib_gx.frontend.backend')`，使用官方 Figure/Axes/Artist/Setter。`render` 包含 Stroke/Text/Rect/Fill/Image/Marker；`scatter` 现为兼容别名。默认4×MSAA、离屏、显式独立 RGBA 读回；普通 draw 不读回或等待完成。

| 用户能力 | 当前可用范围与真实验收 | 尚未完成的范围 |
|---|---|---|
| plot / Line2D | 不透明实线、--/:/-.、官方 custom dash pattern（展开后<=16 intervals的现有shader ABI）、官方step Path、NaN/Inf断段、standard setters；原36项及新增综合16项 | 可见线条alpha<1、gapcolor/effects、任意pattern长度与更广保真 |
| Line2D markers | canonical o/s/^/_/\|、full/none fillstyle、marker-only alpha、原始顶点采样；integer/list与float markevery对照官方helper；style/data/hidden/remove/reverse/DPI/clip | 其他glyph、自定义MarkerStyle transform、half fill |
| scatter / PathCollection | scalar或逐点size/face/edge/linewidth、官方ScalarMappable cmap/clim；官方offset mask与非有限中心省略，同步筛选属性；1 instanced draw/collection，保持重叠顺序；稳定0上传、style/view不传坐标 | 任意glyph/marker transform、虚线edge、逐点AA、任意cycling长度（当前0/1/N） |
| bar / barh | 正负尺寸、堆叠、更新；居中实线miter边框、空心/透明矩形；原9项GPU通过 | rotation/hatch、过厚/退化边框 |
| imshow | nearest、有限scalar f32 + exact Normalize/标准LUT、uint8 RGB/RGBA、origin/extent/clim/cmap/alpha/set_data；原12产品+7ownedABI | mask/nonfinite像素、float RGB、其他插值/norm/customColorizer |
| fill_between / fill_betweenx | 官方where/step/interpolate输出的有限简单非退化线性区域、统一face/alpha；新增不透明实线边框；原8项+综合混排 | 自交/零面积面、holes/compound/curves、hatch、逐面映射色 |
| fill / Polygon / PathPatch | exact Polygon、单一简单线性PathPatch；face/opaque solid boundary、set_xy/set_path、hollow；CLOSEPOLY dummy忽略；首角miter修复有GPU红绿证据 | 曲线、复合/孔洞/自交面、alpha边框、其他Patch subclasses（StepPatch另列） |
| PolyCollection / LineCollection | 简单线性区域face/edge/width按官方path次序循环、set_verts/set_segments、减少path/removal/close；原生owned Line/Fill复用 | scalar-mapped Poly/LineCollection、offset/per-path transforms、虚线collection |
| hist | 官方binning/返回tuple与BarContainer children，实际像素/数量测试；条形更新沿已验收Rectangle setter | 尚未覆盖全部histtype、weights/density/units矩阵 |
| stairs | exact StepPatch，有限单一线性path、baseline/fill、set_data与remove的GPU产品测试 | 多子路径/掩码断段及全部baseline组合 |
| errorbar | 官方ErrorbarContainer、LineCollection + Line2D marker，x/y error/capsize/capthick、segments/style更新与remove的GPU测试 | asymmetric/lolims/uplims等尚未专门验收 |
| stem / stackplot / boxplot | 官方容器children真实出图；stem marker更新、stackplot多区域；boxplot线条及例图patch_artist=True | 全参数矩阵、复杂统计样式、任意flier glyph |
| Axes / Text / 多Figure | linear rectilinear；16种share模式、GridSpec/mosaic/twins/reverse、普通DejaVu Sans Regular文字、DPI/resize/lifecycle，原目录回归 | nonlinear/custom投影、math/annotations、复杂legend/colorbar、layout engines/inset/subfigures |

## 验收分母

同一delivery wheel：**16综合2D /36原drawing /9scatter /8fill_between /9bar /12imshow+7owned image ABI /15collection ABI /36binding PASS**。部分目录复用已有测试并按新支持域调整拒绝fixture，独立总覆盖数不能简单相加当作无重复功能数。单独render wheel运行16综合方法，零skip、无缺失marker子场景。

原生：Figure12、Image7、Fill4、Marker6真实GPU；Marker CPU48+2ignored（ignored未作为CPU或硬件通过数），dash CPU12。完整core lint仍FAIL34，诊断位于未修改文件；bridge scoped严格lint通过。source/artifact/inventory/log证据见综合报告。

## 二维总体仍未交付的内容

**contour/contourf、pcolor/pcolormesh、pie/Wedge/Ellipse等曲线Patch、复合孔洞与通用Path、任意marker、透明用户线条**仍开放。复杂Legend/Colorbar及非线性/自定义投影在原设计中分开登记。没有把这些项目移入“已完成”，也没有宣称全Matplotlib二维、全保真或性能达标。必做3D与输出/窗口/交互继续作为另外两部分，不能拿本轮二维目录通过替代。

历史来源：[原始绘图设计](c07-python-drawing-design.md)、[多Axes](c07-multiaxes.md)、[scatter首版](c07-standard-scatter.md)、[imshow首版](c07-standard-imshow.md)、[fill_between首版](c07-standard-fill-between.md)。
