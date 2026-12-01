# C07 二维能力总表（当前状态）

**COMMON_2D_LINEAR_FAMILIES_PASS + CURVED_NONCROSSING_2D_PATH_FAMILIES_PASS + COMMON_2D_GRID_FAMILIES_PASS + COMMON_2D_ALPHA_STROKES_PASS；全部二维兼容与整体 C07 保持 OPEN。** 当前证据为 [二维综合交付](c07-2d-completion.md)、[曲线／复合孔洞交付](c07-curved-compound-paths.md)、[标准网格图交付](c07-grid-families.md) 与 [透明Stroke交付](c07-transparent-strokes.md)；历史报告保留其当时范围，不能覆盖此表。

入口保持 `matplotlib.use('module://matplotlib_gx.frontend.backend')`，使用官方 Figure/Axes/Artist/Setter。`render` 包含 Stroke/Text/Rect/Fill/Image/Marker；`scatter` 现为兼容别名。默认4×MSAA、离屏、显式独立 RGBA 读回；普通 draw 不读回或等待完成。

| 用户能力 | 当前可用范围与真实验收 | 尚未完成的范围 |
|---|---|---|
| plot / Line2D | 透明／不透明实线、--/:/-.、官方 custom dash pattern（展开后<=16 intervals的现有shader ABI）、官方step Path、NaN/Inf断段、standard setters；RGBA／set_alpha、自折返去重、style/view驻留，新增alpha6及旧目录 | gapcolor/effects、任意pattern长度与更广保真；alpha帧逐Stroke pass，合批性能开放 |
| Line2D markers | canonical o/s/^/_/\|、full/none fillstyle、marker alpha、原始顶点采样；integer/list与float markevery对照官方helper；style/data/hidden/remove/reverse/DPI/clip | 其他glyph、自定义MarkerStyle transform、half fill |
| scatter / PathCollection | scalar或逐点size/face/edge/linewidth、官方ScalarMappable cmap/clim；官方offset mask与非有限中心省略，同步筛选属性；1 instanced draw/collection，保持重叠顺序；稳定0上传、style/view不传坐标 | 任意glyph/marker transform、虚线edge、逐点AA、任意cycling长度（当前0/1/N） |
| bar / barh | 正负尺寸、堆叠、更新；居中实线miter边框、空心/透明矩形；原9项GPU通过 | rotation/hatch、过厚/退化边框 |
| imshow | nearest、有限scalar f32 + exact Normalize/标准LUT、uint8 RGB/RGBA、origin/extent/clim/cmap/alpha/set_data；原12产品+7ownedABI | mask/nonfinite像素、float RGB、其他插值/norm/customColorizer |
| fill_between / fill_betweenx | 官方where/step/interpolate输出的有限简单非退化线性区域、统一face/alpha；透明／不透明实线边框、empty facecolors仅边框；原8项+综合混排+alpha专项 | 自交/零面积面、holes/compound/curves、hatch、逐面映射色 |
| fill / Polygon / PathPatch | exact Polygon 简单线性域；PathPatch 新增 CURVE3/CURVE4、noncrossing compound/nonzero winding 孔洞／岛；face/solid boundary alpha、set_xy/set_path、hollow；CLOSEPOLY dummy忽略 | 相交／接触rings、自交面、一般旋转／剪切transform与退化曲线 |
| PolyCollection / LineCollection | 简单线性区域face/edge/width按官方path次序循环、set_verts/set_segments、减少path/removal/close；官方update_scalarmappable已接；复用原生owned Line/Fill | scalar-mapped 普通Poly/LineCollection专门验收、offset/per-path transforms、虚线collection |
| pie / Wedge / Ellipse / Circle | pie标准Wedge／标签返回；扇区／完整annulus；轴对齐Ellipse/Circle；官方setter、solid边框、孔洞与混排，曲线9项目录；Circle透明outline专项、Wedge透明图册 | rotated/sheared transform、阴影／hatch、退化曲线与全参数矩阵 |
| contour / contourf | exact QuadContourSet，官方paths与cmap/clim；noncrossing compound rings、holes/islands；实线描边 | dashed（含负层级默认dash）、相交／接触ring；逐Artist AA切换（filled默认False目前仍用target MSAA）；更广mask/extend矩阵 |
| pcolormesh / QuadMesh | flat/nearest/auto 官方边界；scalar/RGB(A)/cmap/clim/set_array/mask；default snap=True按官方top-left floor(v+.5)；颜色0geometry/source更新、clip/order/reverse/DPI/lifecycle，9项grid目录 | Gouraud、visible edges、snap=None、rotation/shear/offset、逐Artist AA；每cell一Fill draw，性能开放 |
| pcolor / PolyQuadMesh | 官方filtered Paths/facecolors；data／X/Y mask、set_array引起官方polys更新、opaque solid edges；非矩形／凹cell | hatch/effects、全参数／退化域、复杂 transforms、逐Artist AA与性能 |
| hist | 官方binning/返回tuple与BarContainer children，实际像素/数量测试；条形更新沿已验收Rectangle setter | 尚未覆盖全部histtype、weights/density/units矩阵 |
| stairs | exact StepPatch，有限单一线性path、baseline/fill、set_data与remove的GPU产品测试 | 多子路径/掩码断段及全部baseline组合 |
| errorbar | 官方ErrorbarContainer、LineCollection + Line2D marker，x/y error/capsize/capthick、segments/style更新与remove的GPU测试 | asymmetric/lolims/uplims等尚未专门验收 |
| stem / stackplot / boxplot | 官方容器children真实出图；stem marker更新、stackplot多区域；boxplot线条及例图patch_artist=True | 全参数矩阵、复杂统计样式、任意flier glyph |
| Axes / Text / 多Figure | linear rectilinear；16种share模式、GridSpec/mosaic/twins/reverse、普通DejaVu Sans Regular文字、DPI/resize/lifecycle，原目录回归 | nonlinear/custom投影、math/annotations、复杂legend/colorbar、layout engines/inset/subfigures |

## 验收分母

同一delivery wheel：**16综合2D /36原drawing /9scatter /8fill_between /9bar /12imshow+7owned image ABI /15collection ABI /36binding PASS**。部分目录复用已有测试并按新支持域调整拒绝fixture，独立总覆盖数不能简单相加当作无重复功能数。单独render wheel运行16综合方法，零skip、无缺失marker子场景。

grid历史批次：同release wheel grid9＋曲线9与上列旧目录全通过；独立render wheel grid9和原综合16通过。其原生29 GPU及其他CPU历史证据见grid报告。

最新alpha批次：同scatter wheel alpha6、grid9、曲线9及上列旧目录全通过；独立render wheel alpha6＋原综合16通过，0 skip。原生Figure14＋Image7＋Fill4＋Marker6＝31 GPU PASS，旧depth capability1＋显式ignored硬件6 PASS，coded Path CPU10 PASS。workspace全feature／target及minimal opaque编译、scoped fmt／bridge严格lint通过。core strict仍FAIL34；同feature clean HEAD control 的34项message/path multiset完全一致，不报全库lint绿。图册stable/style source delta均0，但alpha帧实测186 passes，合批性能开放。source/artifact/inventory/raw logs见透明Stroke报告；旧Marker/dash CPU历史成绩未冒充本批重跑。

## 二维总体仍未交付的内容

**通用相交／自交Path、一般旋转／剪切transform、任意marker／half fill、Gouraud及grid边框等剩余参数域**仍开放。曲线Patch、noncrossing复合孔洞、contour和pcolor/pcolormesh在上表限定域内已交付，未外推完整参数兼容。复杂Legend/Colorbar及非线性/自定义投影在原设计中分开登记。没有把这些项目移入“已完成”，也没有宣称全Matplotlib二维、全保真或性能达标。必做3D与输出/窗口/交互继续作为另外两部分，不能拿本轮二维目录通过替代。

历史来源：[原始绘图设计](c07-python-drawing-design.md)、[多Axes](c07-multiaxes.md)、[scatter首版](c07-standard-scatter.md)、[imshow首版](c07-standard-imshow.md)、[fill_between首版](c07-standard-fill-between.md)。
