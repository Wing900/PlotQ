# C0：原生计算迁移的冻结清单

日期：2026-12-02。基线 HEAD：`17f96346357d577bc57df593fec332a7566dc56d` 加原工作树变更。本文记录迁移前事实，**不构成 C3–C9 验收通过**。执行授权已由用户提供。

## 1. 源码身份与可重放清单

- 迁移前原工作区：`D:/project_2/matplotlib-GX-dev/matplotlib-GX`。
- 候选 worktree：`D:/project_2/matplotlib-GX-dev/matplotlib-GX-native`，分支 `native-computation-replacement`。
- 本地完整备份：`../native-migration-baseline/source.zip`、`manifest.json`。ZIP 保存 2239 个清单条目中的实际文件；已删除路径由 manifest 标记。原脏树实测 49 个 porcelain 条目展开为 90 个变更文件路径（计划调查时记录 48 项，冻结时以 manifest 为准）。主代理创建快照后复制到候选 worktree；后续实现不会改写冻结快照。
- [机器清单](native-migration-inventory.json) 嵌入原 manifest：路径、原字节 SHA-256、大小、删除状态、原 HEAD 与完整 porcelain。它同时记录 ZIP SHA-256、支持文档 SHA-256、28 个 frontend 模块的 148 个函数，以及 33 个 Python 测试文件的 242 个 `test_*` 函数。
- [生成工具](../tools/native_migration_inventory.py) 只用 Python AST，不导入产品或 Matplotlib，不运行测试。每个函数记录签名、起止行、直接调用、条件、循环/表达式操作位置；嵌套函数单列，不把嵌套函数调用误记到外层。

重放命令（仓库根目录）：

```powershell
python tools/native_migration_inventory.py --snapshot ../native-migration-baseline/source.zip --manifest ../native-migration-baseline/manifest.json --output reports/native-migration-inventory.json
```

本次执行退出码 0。清单的 `measured_call_count/measured_bytes/measured_ns` 均为 `null`；静态复杂度与触发条件有源码依据，实际时间、调用次数和数据流量仍需独立诊断。AST 直接调用列表无法解析动态派发、继承实现、用户 callback，不能充当完整运行时调用图。ZIP 为本地备份；独立检出可读取已提交 JSON 中的源码哈希和函数清单，但复建冻结字节仍需该备份或对应基线源码。

## 2. 入口与事务边界

当前调用链：

```text
FigureCanvasGX.draw
  Composition.validate -> semantics.validate_support / scene3d.validate_axes
  _configure -> MetricsRenderer.begin_frame
  Composition.prepare
    AxesRegistry.capture
    Figure._get_draw_artists -> locator/aspect
    each Axes: _unstale_viewLim
      2D: describe_axes -> range/aspect/axis/title -> adapters/decorations
      3D: Scene.prepare_axes -> range/aspect/camera/labels -> adapters
    retire_adapters
  native.draw_composition
  submitted -> Composition.commit -> Scene.commit / registry.commit
  stale publication -> DrawEvent(callback)
```

失败帧不发布 Figure stale；但各二维 adapter 在 prepare 内已更新自己的原生源 session，部分 official 求解也会修改 Python Artist。C2/C7 需要明确“接收源变更”和“接受整帧版本”的区别，逐个故障点验证恢复。`retire_adapters` 在 submit 前删除源对象，必须与已编码/在途 GPU 资源退休契约共同检查。

`semantics.describe`、`Scene.prepare/validate_figure` 仍保留旧单 Figure 兼容入口；主 draw 已使用 `Composition`。删除前查外部引用与旧 ABI：旧 ABI 只允许转发新协议。`Scene.validate_figure` 的“单 3D Axes”约束不能误当新 composition 能力边界。

N 表示源数据点/像素数，P 表示 Path 数，T 表示 tick 数，L 表示文本长度，A/V 表示 Artist/视图数，B 表示 LUT bins。以下路径均相对于 `python/matplotlib_gx/frontend`。所有行的实际耗时、调用次数、复制字节为 **待测**。

## 3. 逐模块计算迁移与删除证据

| 路径 / 函数 | 输入、触发与规模 | 当前计算与风险 | 原生落点 / 删除验收 |
|---|---|---|---|
| `composition.py:Composition.prepare` | Figure membership、order、viewport；每次尝试帧 O(V+A) | `_get_draw_artists` 隐含 locator/aspect；逐 Axes `_unstale_viewLim`；显示 Y 翻转、viewport | Figure 输入/结构 owner + native subplot/aspect；guard 两个官方入口 |
| `registry.py:AxesRegistry.capture/commit/_release/close` | Python 对象身份、slot/generation；每帧 O(V) | capture 即增长 revision，accepted 与 live 分离；失败后的 pending 保留 | 复用 composition ViewId/owner；Python 只保留对象身份映射，structure revision 由真实变化驱动 |
| `axis_layout.py:prepare_axis` | axis/renderer；每次可见轴 O(T) | `_update_ticks`、tick bbox、label/offset positioning、formatter.get_offset | 复用 `solve/axis`、`solve/axes/layout`；首帧/范围/尺寸/字体更新 guard |
| `axis_layout.py:log_layout_frame/_default_linear` | 默认 linear/log eligibility；每次轴布局 | 临时动态覆写 `_update_ticks`；线性共享轴排除仅属于该缓存的 eligibility | 删除整个补丁和 eligibility 分支；共享轴能力完整迁移 |
| `semantics.py:describe_axes/_axis/_decoration_line/_stroke` | axes、ticks、spines、line paths；每帧 O(A+T) | 再次 `_unstale_viewLim/apply_aspect`，title/spine 求解，tick/grid/marker 显示坐标和数组转换；普通 line 视口逆变换，dash width 反缩放 | 原生 axes decoration/transform/frame plan；guard title、spine、transform；保持 painter order、top/right/minor/grid |
| `semantics.py:_text` | Text/Annotation、font、DPI、位置；每段每帧 | `_get_layout`、unitless position transform、multiline offsets、numeric glyph 旋转与逐 glyph descriptor | 原生 TextService/文字放置与数字布局；guard Text layout 和坐标变换；比较 bbox/基线/画面 |
| `semantics.py:validate_support` | 所有可见非 animated 类型；每帧 | 调用 profile/ranges 可能重复 O(N) 扫描、ScalarMappable 和 display geometry；type 检查与数值求解混合 | 薄能力/元数据校验与 native admission 分开；保留拒绝域，更新错误后旧帧有效 |
| `semantics.py:_drawn/_clip/_color/validate_background/authorities/retire_adapters/describe` | 可见性/clip/RGBA/session/membership | 元数据/生命周期为主；`describe` 仍能触发旧整图路径；retire 枚举 O(A) | identity/callback 可留 Python；clip/color 的内置数值规范归 native；移除旧可执行路径 |
| `metrics.py:MetricsRenderer.*` | 字体、文字、size、DPI；每次布局 query | plain metrics 已调用 native；font-manager 匹配、SFNT 表读取与高度缩放仍在 Python；每帧字体验证 set | 复用 `text/service/metrics`；字体身份可提取，字体高度/行距统一归 native；删除第二套高度布局缓存 |
| `numeric_math.py:layout` | 限定 scientific grammar，font/DPI；每次请求/缓存失效 | `_parse_cached` 官方 MathText；glyph 字体同一性扫描 O(L) | 扩展 `text/numeric`；保留 grammar、minus、times、上标和字体指标，删除 parser/import |
| `scales.py:validate_axes/validate_line/line_affine` | linear/log、Path/transform；每次校验，Path/log dimension 变化时 O(N) | `get_path` 可 recache，正有限扫描；后续消费官方非仿射结果 | native log scale/transform + admission；禁止 log 二次投影；data/xaxis/yaxis transforms 全覆盖 |
| `artists/line2d.py:_LineAdapter._processed_path/sync` | raw data/processed Path、drawstyle、style；更新或每帧 metadata | `get_path` 触发 recache/step；AxLine `get_transform` 解视口交点；log TransformedPath 解算 | native line inputs、step、AxLine、scale；公开 Getter/Setter 对照，不能只替换 Path 上传 |
| `artists/linemarker.py:profile/_LineMarkerAdapter._input` | marker、原 xy、markevery、view；更新/float 采样视图失效 | canonical Path transform 检查；非仿射 TransformedPath；markevery array `.tobytes()`，`_mark_every_path`、finite filter | native marker selection/scale；integer/slice/list/bool/float/tuple 依实际官方支持保持；float 随 display 距离更新 |
| `artists/pathcollection.py:profile/ranges` | offsets 以外的 sizes/RGBA/width、marker；每次 validate+sync | docstring “constant-size” 与 vector=True 不一致：扫描 N 样式；视口 inverse | native typed admission + transform；稳定帧禁止重新扫描源数组 |
| `artists/pathcollection.py:_ScatterAdapter.sync/_CollectionAdapter.sync` | offsets/mask、0/1/N 属性、ScalarMappable | mask `any` 与 finite 检查可能每帧 O(N)；stale 颜色映射；offset identity 改变才选点，属性改变复制/筛选 | native mask/normalize/LUT/attribute selection；稳定/颜色/几何分测，顺序与非有限过滤对照 |
| `artists/axesimage.py:profile/ranges/_ImageAdapter.sync` | scalar 或 uint8 RGB(A)，norm/cmap/extent/origin | profile 每次构造 B-bin LUT 和 bytes；B=2..4096；数组 identity 改变时 mask->NaN/f32/Inf 扫描 O(N) | 复用 image normalize；native LUT/掩码和类型 admission；区分每帧 O(B) 与更新 O(N) |
| `artists/quadmesh.py:profile/_GridAdapter.sync` | coordinates、scalar/RGBA、snap、view | 每帧 coordinate mask/profile；stale 时 ScalarMappable+colors.tobytes；top-left snap transform | 复用 RenderGrid，迁移 normalize/LUT 和 snap 参数推导；颜色更新零 geometry/source admission |
| `artists/paths.py:profile/_linear/_rgba` | patch/collection Paths/codes/styles | profile 调用 ScalarMappable；codes 扫描；宽度/颜色数值校验 | native bulk path/style admission；保留 exact types/循环颜色语义 |
| `artists/paths.py:_OwnedPath.sync` | 简单 closed Path；Path identity 改变 | 去 CLOSEPOLY dummy、np.diff 去重复、闭合 seam midpoint+concat；O(N) 顶点派生 | 复用原生 coded/closed path，删除 Python seam/dedup；joins/alpha 对照 |
| `artists/paths.py:_CodedPath.sync/_PathsAdapter.sync/_sync_geometry` | Path/codes、scale、faces/edges/width；每帧 | coded Path 主处理已 native；每 Path 重扫 codes 判断分派；Python face/edge cycling 与对象列表 | 复用 RenderPath，native batch path collection，data/style/view revisions；保留 holes/curves/alpha |
| `artists/fillbetween.py:profile/_FillAdapter.sync` | official FillBetween Paths、face/styles；每次 draw | 每帧扫描全部 codes；changed 时列表提取；上游 where/step/interpolate 已在 official Setter 求解 | native fill-between 源语义与 admission；首帧/Setter guards 包括上游派生；collapsed 空面与 border 对照 |
| `artists/rectangle.py:describe_rectangle` | Rectangle 单位角点、transform、DPI、边框 | 每帧两角转换、bounds、4 strip 描边；O(1)/rect | native rect/border；miter alpha 每样本只 blend 一次；反向/负尺寸/过厚拒绝 |
| `artists/annotation.py:profile/prepare` | data xy、data/offset points/offset pixels | `_check_xy` 和 `update_positions` 每帧解算 | native annotation clip/offset；无 arrow/bbox 的已支持域完整保持 |
| `artists/arrow.py:_ArrowAdapter.sync` | FancyArrowPatch styles/patchA/B、DPI/view/stale | `_get_path_in_displaycoord`；有 patchA/B 每帧求解；fillable 分量保留 | native connector/arrow geometry，保留 shafts/head fill flags、shrink/clip；不能用合并 get_path 丢语义 |
| `artists/quiver.py:_key/_closed_arrow_path/_QuiverAdapter.sync` | U/V/C/mask/offset/angles/units/head/view/DPI | `_init/_make_verts` 后 set_verts，masked fill、批量 display transform/finite，逐箭头 Path；短向量六角 dot 去重复；O(N) 失效求解 | native vector field + style mapping；覆盖 scale autoscale、angles xy/uv/array、short vectors、mask、pivot、DPI/view |
| `scene3d/scene.py:Scene.prepare_axes/commit` | linear XYZ/aspect/zoom/elev/azim/dist、view、labels | `_unstale_viewLim/apply_aspect`，norm(aspect)，display inverse，`get_proj/proj_transform`，label clamp；三轴 segment 构造；commit `np.linalg.inv` | `solve/camera3d` + native labels/triad/query；输出 M/invM；独立视图相机，保持原固定角 triad 语义 |
| `scene3d/lines.py:_coordinates/prepare_line` | XYZ 一维 numeric、stale、source refs | dirty 时 mask/finite、column_stack owned copy、array_equal；非 stale identity 稳定复用 | native XYZ admission/compare/revision；更新复制字节实测，有限域与 empty/singleton 保持 |
| `scene3d/collections.py:_common/_color/prepare_scatter` | circular marker、size/uniform color、_offsets3d | 每次 canonical marker 构造；dirty XYZ admission/equality；sqrt(size)+border | native scatter input/style derivation；opaque、same-color border、depthshade=False |
| `scene3d/collections.py:prepare_surface` | official _faces、_invalid_vertices、style | dirty 时 valid mask/count，ragged padding，fan indices，连续化/equality；O(F*K) | native mesh topology admission；复用官方已选 stride 周界，避免重复采样；源语义捕获另列 |
| `backend.py:_gx_scroll3d` | event.step 与三轴 limits；每滚轮 | clamp/exponent、中心/半宽、3次 setter | native navigation/range batch；一次共享依赖传播与 callback 顺序 |
| `events.py:_gx_window_event/_gx_window_size` | OS 物理像素、modifiers/buttons、DPR | Y flip；MouseEvent/LocationEvent 隐式 inverse/data lookup；官方 3D motion callback；resize inches | native coordinate/navigation query；Python 保留事件对象/用户 callback，禁止内置 navigation 重入旧 transform |
| `windowing.py`、backend event-loop/manager、各 adapter close | timers、window、对象生命周期 | timer arithmetic、queue/pump、引用清理；无数据几何主求解 | 保留必要 Python API/callback 生命周期；native resources retirement 统一管理 |

空 `__init__` 与 `errors.py` 仅含模块出口/异常声明，保留。所有 `__init__/close` 与嵌套 helper 已在 JSON 逐函数登记；表内合并描述不会从机器分母移除它们。

## 4. 支持域冻结：实现与既有验收同时约束

依据优先级：当前 exact-type validator / 已验收用例 / 当前能力总表 / 历史报告。出现矛盾时保留两个来源，继续核对，禁止用较窄的旧文档减少能力。尤其 README 的 imshow mask 和 compound Path 描述落后于 `c07-2d-capability-map.md` 与当前实现；能力总表又仍把一些已新增 marker 能力列为开放，应以实际 frontend canonical 限制和对应新版路径入口区分。

| 能力族 | 迁移必须保留 | 现有边界（不能以此抹除已支持子域） | 验证入口 |
|---|---|---|---|
| Figure/Axes | rectilinear linear、positive-finite log、share 16模式、GridSpec/mosaic/twin、reverse、重排/overlap、DPI/resize；mixed 2D/3D、动态增删隐藏；可见非 animated 筛选 | automatic layout engines、inset/child axes/subfigures、custom scales/projection 已拒绝；最大 live/slot 预算由 native identity 返回 | `test_product_c07_multiaxes.py`、`test_c07_multiaxes_reference.py`、`test_math_log_product.py`、mixed-axes workload |
| Line2D/AxLine | solid/dashed/custom dash<=16 intervals、steps、NaN/Inf breaks 在线性轴；butt/projecting/round、miter/bevel/round；RGBA/alpha；AxLine 水平/垂直/两点 | effects/sketch/gapcolor、unsupported transforms；log 源非正/非有限拒绝；AxLine markers 拒绝 | drawing/semantics/updates、`test_math_engine_product.py`、log product |
| Line markers/scatter | canonical o/s/^/_/|；line full/none、markevery；scatter 0/1/N style、mask/nonfinite offsets、ScalarMappable、顺序 | frontend 任意 glyph/half fill/custom MarkerStyle transform、dashed edge、per-point AA 不在当前 canonical 接线域；原生自定义 marker path 另有 ABI 测试 | `test_scatter_c07_product.py`、`test_collection_c07_boundary.py`、marker reference/path product/boundary |
| Bars/Rectangles | bar/barh、负尺寸/堆叠、空心、透明 centered miter border | rotation/hatch、过厚/退化 border | bar product、rectangle border reference、alpha product |
| Image | nearest；scalar f32、mask/NaN bad-color、exact Normalize + standard Listed/LinearSegmented cmap；uint8 RGB/A；origin/extent/alpha/clim/set_data | Inf/非f32可表示 scalar、masked/float RGB、custom Colorizer/norm、其他插值；LUT 2..4096 | imshow product、image boundary、math engine product |
| FillBetween/Paths | where/step/interpolate，collapsed 空面，alpha/solid border；Polygon/StepPatch；PathPatch 曲线/非交复合孔洞；Wedge/Ellipse/Circle；Line/PolyCollection styles cycling | fill-between scalar mapping/holes/curves 拒绝；一般自交/接触 ring、hatch、shear/rotation；不同类能力不可混同 | fill_between、curves product/boundary、2d product、alpha product |
| Grids/Contour | QuadMesh flat（nearest/auto 由官方准备为 flat），scalar/RGBA/cmap/clim/mask、snap True/False；PolyQuadMesh filtered Paths/opaque edges；exact QuadContourSet compound/holes | Gouraud/visible QuadMesh edges/snap=None、offset/per-path transforms；contour dashed 拒绝；AA 子域须保持记录 | grid product/boundary、curves、math engine product |
| Statistical/container | hist bin/weights/density/right endpoint；ecdf weights/compress/complementary/horizontal；stairs/errorbar/stem/stackplot/boxplot 的已验收 children/返回对象 | 不外推所有 histtype/units/flier/custom 子域；统计计算目前官方 | `test_2d_c07_product.py`、`test_math_engine_product.py`、math M3 卡 |
| Vector field/arrow | Quiver U/V/C/mask/offset/angles uv/xy/数组、units/pivot/head/autoscale、set_UVC；FancyArrow/FancyArrowPatch、streamplot official children | QuiverKey、非线性投影、effects；streamplot 积分目前官方 | math engine product、M4 API 卡、`tools/math_pixel_oracle.py` |
| Text/Annotation | plain DejaVu Sans Regular、multiline、quarter turns、alignment/baseline、titles/offset；限定科学计数 MathText；Annotation data + data/offset points/pixels | arbitrary MathText/TeX、bbox/effects、任意旋转/字体、自定义 coordinate callback；Annotation arrows 尚拒绝 | axes/text/reference、math/log product、font height guards |
| 3D | exact Axes3D linear XYZ、roll=0/vertical z、default persp focal=1 或 ortho；opaque finite solid Line3D、circular Path3DCollection、uniform unshaded mesh；固定角 triad + labels、独立相机 | transparent sorting、跨图元精确遮挡、custom transforms、3D titles/free text、nonlinear、depthshade、edge surface 当前拒绝 | `test_math_3d_product.py`、`c09_camera3d.rs`、`m6_scene3d.rs`、projection/scatter3d tests |
| Window/query/lifecycle | standard show/close、timers、鼠标键盘/modifiers、3D rotation/scroll、draw_idle 合并、focus cancel；draw 异步、显式 RGBA、错误后重试、多 Figure | savefig 明确 NotImplemented；窗口需 window wheel | lifecycle、math window drivers、surface/resource native contracts |

每个支持项都需要 cold / stable / data / style / range / camera / text / size-DPI / hidden-reveal / remove-recreate 中适用的更新类型；检查首帧和冷失效，禁止仅稳定缓存验证。已有测试名的 JSON 全目录冻结只是原始用例集合，测试本身可能不足以覆盖新契约，C7 需增加 guards 与全量/增量对照。

## 5. 绘制之外的懒查询与上游内置计算

迁移契约要求 query 和事件也走原生求解。以下官方继承入口没有在 frontend 自定义实现，无法靠删除 adapter 内几行调用完成：

| 同步点 | 必需结果/风险 | 原生协议要求 |
|---|---|---|
| `Axes.get_xlim/get_ylim/get_zlim`、`viewLim` | `_unstale_viewLim` 可触发 shared autoscale | native range owner query；更新派生状态不递归 callback |
| `Artist.get_window_extent/get_tightbbox`、`Text._get_layout` 相关公开查询 | text/tick/annotation 与 transforms 可懒求解 | native bounds/text layout 查询与 dirty consumption；隐藏 query 不能丢更新 |
| `Axes3D.get_proj`、`ax.M/ax.invM` | 外部读矩阵与官方互动依赖 | 原生 camera query；M/invM 对应同一接受/查询版本，失败发布规则明确 |
| `MouseEvent.xdata/ydata/inaxes`、`transData.inverted` | event 构造中进入官方 inverse；hit-test 顺序 | native transform/inverse/hit query，保持 overlap 和 callback 顺序 |
| `DrawEvent.renderer`、`canvas.get_renderer` | 第三方 callback 查询布局/metrics | renderer API 转发 native query，不能恢复 Python 求解 |
| `relim/autoscale_view/margins/set_aspect` 与 shared/twin propagation | 返回/事件可能立即观察范围 | native range intent + data bounds + owner dependency；callback 批次顺序冻结 |

构造器/Setter 的计算同样需要显式归属：`Line2D.recache`/step、`FillBetweenPolyCollection.set_data` 的 where/interpolate/regions、`pcolor` filtered polygons、`contour/contourf` 的 ContourPy 输出、`streamplot` 积分、`hist/ecdf/boxplot` 统计、`plot_surface` stride/perimeter、Wedge/Ellipse/Arrow 的 Path 生成。当前 adapter 多数只见到派生 Path，原始 source intent 不会自动出现在 Rust。这些项必须在原生输入协议中捕获其语义，或在迁移契约中逐项说明它们属于允许的公共 API 对象创建操作并取得与原计划一致的依据；**不能省略后宣称整个计算路径已替换**。目前这些项仍为待解决范围，不标完成。

## 6. 复用点、版本与验证缺口

已存在的 Rust 模块：`solve/axis/{locator,formatter}`、`solve/axes/layout/{dependencies,cache,product_cache,chart_convergence}`、`text/{service,metrics,numeric}`、`solve/camera3d`、`interaction`、`render/chart/composition`、`RenderGrid/RenderPath`、image/marker/fill owned stores。新增协议应连接这些 owner/缓存，避免第二套同职能缓存。C2 模型单测通过只能证明模型契约；C7 产品接线后才证明 Python 路径替换。

官方参考版本在现有报告中固定为 Matplotlib 3.11.2、NumPy 2.5.4、CPython 3.12.1；本审计只静态读取仓库与快照，没有导入解释器确认运行时版本，也没有冻结 external main URL 的 commit。实际语义对照运行必须记录 interpreter/package 实际版本、locator/formatter/text/transforms/quiver/art3d 源文件 SHA-256 与许可证。论文/参考代码来源冻结仍属于后续实施项。

验收缺口保持显式：

1. 本次没有运行任何测试或 benchmark；所有历史 PASS 保留其原报告和原制品哈希。
2. runtime calls/bytes/timing 全部待测。需在固定 workload 记录每节点 count/source bytes/copied bytes/native upload bytes，独立计量 cold/data/style/view/stable；避免诊断并发污染性能。
3. 旧函数 guard 要覆盖 draw、query、events 和 source Setter；静态没有命中不证明运行时安全。
4. 能力矩阵覆盖集合需从上述 242 测试函数与 mixed-axes/真实窗口脚本展开具体参数；当前 JSON 未把参数化组合当作已独立执行样本。
5. 性能矩阵仍按主计划：2D×4、3D×2、2D+3D、3D+2D+3D、3D×4、双圆锥+截面，真实尺寸/数据量与600×400、小 native场景并列；三轮交替，每稳态轮至少1000帧；更新开始到 GPU completion，p50/p95/p99/max、>5ms、失败/延后计数完整。
6. 完整 snapshot/源码哈希已冻结；C0 的逐路径实测次数/字节/时间尚未齐备。因此 C0 可用于实现派发与差异审计，不能据此关闭全计划或性能闸门。
