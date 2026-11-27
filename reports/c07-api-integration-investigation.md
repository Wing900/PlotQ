# C07 API 接入调查：图表结构先行，编辑交互后置

**状态：INVESTIGATED / PROPOSED_SEQUENCE，尚未冻结实施清单。** 本轮为静态源码与既有证据核查：未编译、未运行测试/GUI、未安装或下载依赖，未修改产品代码。下列原生能力描述不等于对应 Python API 已支持，也不替代当前版本运行验收。

## 1. 调查基线

- GX：`4712a53cfd0e6019c5c33ab0ccc3198537481af9`。
- 本地官方 Matplotlib：`v3.11.2`，commit `d3ca9172e392048ec242b90e8423e88d1a3000b2`；核查时 tracked 文件无修改。路径为仓库旁 `../matplotlib/`。
- [Cargo workspace](../Cargo.toml) 没有 `gx-python`；`src-core/` 当前只有 gx-engine，Cargo.lock 未检出 pyo3/numpy/maturin。架构文档里的 `frontend/`、`runtime/` 和 `matplotlib_gx._native` 为设计位置，不能算已实现的绑定。
- C07 原验收条目包含创建、set_data、样式、set_xlim/set_ylim、draw、Resize、关闭、Getter/错误/数组所有权，见 [原计划](../docx/08-one-month-delivery-plan.md)。C07 的范围超出编辑提案路由。
- C09/C10 的结项保持原声明域；Python 接入、多 Axes 产品能力和旧二维验证缺口单独记账。

## 2. 核心结论

1. **先接 Figure/Axes/Artist/Canvas、数据更新和多子图，再接导航、编辑及跨视图选择。** C10 的原生 Editor 作为后续依赖复用。
2. **保留 Matplotlib 对象和公开使用路径，按类型适配至 Rust。** `plt.subplots`、`GridSpec` 等已有官方构造语义，不应重新设计一套 GX 绘图 API。此建议不要求重开 Agg/Painter 全兼容。
3. **基础多子图和共享轴提前交付。** `sharex/sharey` 除范围外还共享 Locator/Formatter/scale，影响刻度可见性；它们属于图表状态语义。鼠标导航驱动共享轴、3D shareview 与跨视图选择另行分阶段验证。
4. **接入顺序沿依赖安排；支持范围按公开 API × Artist 类型 × 参数语义冻结。** 原生有 image/marker/fill，不代表 imshow/scatter/bar/legend 等入口自动完整支持。
5. **现有单场景入口需要多 Axes 组装。** 不能对每个 Axes 依次调用一次完整的 acquire/clear/present，把后一个视图覆盖前一个。

## 3. 官方源码确认的语义

本节来源均为上述本地 v3.11.2，行号供定位；未声称本轮执行了官方测试。

| 事实 | 源码与直接含义 |
|---|---|
| Figure.subplots 委托 GridSpec | `lib/matplotlib/figure.py:913–927` 将 ratios 合入 gridspec_kw，再调用 add_gridspec / gs.subplots。保留官方构造即可复用这些对象语义；实际布局/显示仍需 GX 验证。 |
| 返回形状是 API 契约 | `gridspec.py:250–301`：squeeze=True 时单格返回 Axes，单行/列降维；False 始终2D ndarray。不可统一返回自定义句柄列表。 |
| 共享模式有 none/all/row/col | 同上：选共享对象创建各 Axes，并隐藏冗余外部刻度标签。`tests/test_subplots.py:60` 的 test_shared 同时断言共享关系和标签可见性。 |
| sharex/sharey 超出范围复制 | `axes/_base.py:1303–1341`：关联共享组，复用 major/minor Ticker，继承 limits/autoscale/scale。不能只维护两份相等的 xlim。 |
| 范围更新包含修正和传播 | `axis.py:1275–1314`：相同上下界经 nonsingular 扩展，传播给共享轴并通知回调；跨 Figure 还请求 draw_idle。Rust AxesRequest 拒绝零 span，边界需消费官方解析后的范围或经验证的等价规则。 |
| add_axes 边界并非 Rust 当前准入 | `figure.py:620–650` 检查 rect 有限并创建 Axes；Rust AxesRequest 目前要求矩形处于画布内。越界 Axes 必须登记支持范围或补齐 clipping，不能静默移动。 |
| draw 有语义工作 | `backend_bases.py:1964–1997`：draw 包含延迟计算；draw_idle 承诺事件循环中的合并。`figure.py:3264–3290` 还执行布局、清 stale 并发送 DrawEvent。仅 present 已缓存图像不能替代这些契约。 |
| Matplotlib 的交互坐标为 logical pixels | `backend_bases.py:2000` 附近 device_pixel_ratio 文档明确说明。C10 使用 physical pixels；Python 事件边界应转换一次，不能把 C10 Trace 坐标直接作为公开 MouseEvent。 |
| Getter 必须保持官方接口 | `lines.py:1047–1070` 的 get_xdata/get_ydata 按 orig 返回原始或 processed 数据。内部 revision/只读快照可以私有化，不能替换标准 Getter 返回值。 |
| set_data 输入与内部缓存分开 | `lines.py:1323–1359` 的 set_xdata/set_ydata 使用 copy.copy、设置 invalid 和 stale。旧 ADR 已探测 ndarray 复制及原地修改缓存行为，绑定仍未实现。 |
| add_callback 无法包办所有 Setter | `artist.py:404–456` 订阅 pchanged；但 `lines.py:1097` set_color、1323 set_xdata 只置 stale，没有调用 pchanged。仅订阅 add_callback 会漏更新。 |
| stale 也需要谨慎使用 | `artist.py:317–341` 有 stale_callback 传播，animated Artist 跳过普通传播。它没有原生数据/样式 revision 的区分，不能凭一个 stale=True 判断必须重传百万点数组。 |

可选第三方 backend 入口的官方示例位于 `backends/backend_template.py:1–31`，使用 module://。这只证明公开 backend 机制存在，不证明任意 Artist 或完整 RendererBase 契约已被 GX 实现。接入是否采用该入口及类型化 Artist 降级路径，应在协议探针后形成 ADR。

## 4. 多视图的原生边界

| 已有基础 | 核查结果与待补工作 |
|---|---|
| 单 Axes 几何 | [AxesRequest](../src-core/gx-engine/src/solve/axes/request.rs) 接收 Canvas、AxesRect、线性范围与样式，可复用独立轴求解；没有据此宣称 Figure 级多 Axes registry 已完成。 |
| 二维混合帧 | [SceneFrame](../src-core/gx-engine/src/render/backends/scene/mod.rs) 持有一个 transform；prepare 对 fill/image/marker 使用 frame.transform。stroke 自有请求也需一起核对。多 Axes 需要各自变换/裁剪及统一组装，不能把单个 frame.transform 当成全图通用映射。 |
| 3D 窗口 | [SurfaceRenderer](../src-core/gx-engine/src/render/backends/surface/mod.rs) 持一个 Native3d；[Native3d](../src-core/gx-engine/src/render/backends/surface/scene3d.rs) 的 mesh/line/axes 各为单个 Option，draw_scene3d 接收一台相机并自行 acquire/clear/present。任意多条3D Artist、多个3D Axes均需资源注册与多视图帧组装。 |
| Chart 文字缓存 | [ChartTextAdapter](../src-core/gx-engine/src/render/chart/text.rs) 管理一个 ChartLayout 的 Tick/AxisName/Title 身份。多 Axes 需明确每个 adapter/registry 的归属和帧资源命名空间，验证两图同时显示及删除其中一图，不可只测顺序复用。 |
| 有序绘制与裁剪 | 当前渲染器已有 order/clip 能力，但 Axes 之间的排序与 Axes 内 Artist 排序需要分别保留。重叠 add_axes、透明背景和 figure 级文字是必要用例。 |

### 推荐对象边界（待设计，不代表现有类型）

```text
Figure / Canvas 会话
  +-- Axes A：bbox、范围/相机、图元资源、文字缓存
  +-- Axes B：bbox、范围/相机、图元资源、文字缓存
  +-- Figure 级标题/装饰
             |
       统一帧组装、clear/present
```

- 第一个可画线切片即预留 Figure/Axes/Artist 身份和归属；先显示单 Axes，随后验收2×2，避免后期从全局单例拆分。
- 各 Axes 在同一 surface 中消费各自映射与 clip；共享数据不等于共享范围，更不等于共享 GPU 槽位。
- Figure/GridSpec 布局结果与原生 C05/C06 的 available rectangle / plot rectangle 必须明确区分，避免重复扣除边距。高级布局还依赖文字测量，不因保留官方 GridSpec 就自动支持 tight/constrained_layout。
- 无须为每个 Axes 创建窗口/device；多 Figure 的会话隔离与设备共享策略另行验证。

## 5. API 接入矩阵（候选分组）

**全部行的 Python 接入状态均为未实现/未验收。** “原生基础”只描述可复用代码或历史证据。下面列的是候选范围，不能作为未讨论即冻结的完整 API 承诺。

| 顺序 | API/语义族 | 原生基础与缺口 | 交付门槛 |
|---|---|---|---|
| P0 | Backend/Canvas/Manager、NumPy边界、错误 | 尚无绑定 crate/runtime | 安装来源、所有权、线程/GIL、异常、关闭责任形成 ADR；任何依赖下载先征同意 |
| P1 | figure、单 Axes、plot、draw、close | Line2D、surface/offscreen 存在；绑定缺失 | 原公开对象身份与返回值；Python 创建→显示/离屏→更新→关闭，初始无编辑 |
| P1 | set_data/get_data/get_xdata/get_ydata | LineData/commit/revision可用 | orig语义、空数据、长度/shape、NaN/Inf、dtype/stride、错误前后状态；不得改 Getter 签名 |
| P1 | 线样式及可见性 | 原生stroke/状态基础 | 属性更新不隐式复制整份数据；alpha/zorder/clip 明确；未知特性显式失败 |
| P2 | subplots/add_subplot/add_axes | 官方构造可保留，原生多视图组装待补 | 1×1/1×N/N×1/2×2、squeeze、ratios、subplot索引、重叠、删除/重建、resize |
| P2 | 多 Figure、clear/delaxes/remove | 原生资源与C10换场为参考，Python registry缺失 | 两图隔离，关一图另一图持续更新；ID/资源失效和释放可追溯 |
| P2 | 线性sharex/sharey | 官方共享组/范围/刻度语义现成；帧快照缺失 | none/all/row/col、范围传播、标签隐藏、删除后状态，程序化更新先通过 |
| P3a | set_xlim/ylim、autoscale/relim、反向轴、aspect | C02/C05有子集；autoscale/Locator/Formatter全覆盖未证明 | 明确是官方决议还是验证过的原生等价计算；等界扩展、懒计算、Getter一致 |
| P3a | title/xlabel/ylabel/ticks/text | C05/C06有产品与历史验证，ink仍有复核项 | 文字测量、DPI、旋转/对齐/clip/字体支持清单；禁止宣称像素全等 |
| P3b | scatter / PathCollection / Line2D marker | 二维marker原生存在；旧验证有待复核 | set_offsets、size/color、edge/face、mask、标记形状和单位；二维marker与3Dscatter分开 |
| P3c | imshow / AxesImage | image原生与多项正向历史对照 | dtype、origin、extent、nearest、alpha、norm/LUT、set_data/set_clim；插值种类列白名单 |
| P3c | Patch/Path/fill_between/bar等 | 原生fill/path存在；各容器未适配，覆盖率验证有待复核 | 从公开构造到具体叶子Artist，更新/删除/clip/顺序；单个fill可画不等于所有容器可用 |
| P3d | legend/colorbar、复杂刻度/布局 | 需要组合Artist、文字/布局，未见C07接入证据 | 单列范围及依赖；不可因图元足够就默认全支持 |
| P4 | Axes3D、plot/scatter、view_init/set_proj_type、3D ranges | C09有原生基础；资源多实例/绑定待补 | 多Artist共存、相机语义、颜色/尺寸、更新、两3D子图与2D/3D混排；绕开重复Python投影的路径须验证 |
| P4 | plot_surface 等冻结曲面子集 | 原生mesh基础存在 | 网格/stride/颜色/透明度/排序能力逐项冻结；不宣称任意透明相交面物理正确 |
| P5 | savefig / print_figure / 输出尺寸与DPI | 显式离屏读回存在；输出格式适配缺失 | 首先冻结PNG，保存与屏幕状态关系、透明背景、DPI；PDF/SVG/bbox_inches='tight'另列 |
| P6 | mpl_connect、导航、平移缩放、回调生命周期 | C10/窗口适配可复用，公开事件坐标/事件循环待接 | logical/physical换算一次，draw_event、close/resize、回调顺序/重入/清理 |
| P6 | 拖点与Python拥有者接受/修正/拒绝 | C10 Editor/提案完成，真实Python路由缺失 | 数据权威、取消/迟到/版本、写回Artist，连续回调语义不擅自改变 |
| P7 | 3D shareview、跨视图选择、框选/多选/控件 | 原生首版外扩展 | 在独立视图与基础事件稳定后单列，不占基础subplots/sharex名额 |

顺序是依赖优先级，不要求一项长尾特性阻塞其他已具备条件的 API。P2 必须有最小线/范围/文字以验证各视图，P3a 指扩充和完善，不能据此把 P2 所需的基本轴状态留空。3D 保持既定必做；P3d 的复杂 legend/布局与 P4 无依赖的部分可以并行，不能以长尾工作为由无限推迟3D。P5 初始离屏图像校验能力在 P1 即使用，用户级 savefig 格式契约单独交付。

## 6. 进入实现前的三个协议探针

本轮未执行。冻结范围与授权后，先做无GUI探针；需要新依赖时另行确认。

### A. 保留标准 Setter/Getter 的变更识别

核对最小支持族：set_data、set_color、linewidth、visible、limits。区分结构/数据/样式/变换更新，覆盖重复Setter、draw后清stale、多Figure、animated边界。候选机制应比较兼容性和成本；不能把“订阅 add_callback”当作已有完备方案，也不能为省事要求用户放弃现有Setter改调commit。

允许用于基线的显式遍历或比较必须注明 O(Artist数)/O(数据量) 成本，不得冒称常数复杂度；不得悄悄每帧哈希所有数组。无法在受支持入口准确识别时，应先形成接入ADR，再讨论受控适配或明确兼容入口。

### B. 多 Axes 语义快照

官方构造1×1、2×2及重叠Axes，记录返回类型、bbox、有效范围、共享组、标签可见性、Artist归属/排序；比较转换后的原生请求。包含resize、一个Axes删除、超出figure的rect及等界范围。先解决矩形/单位/ID命名空间，再接GUI。

### C. draw/布局/文字的权威边界

分别验证draw前后懒计算、Axes范围、tick、文字测量、Figure布局及DrawEvent。普通 backend 模板不等于可绕过官方 draw 的所有工作；直接调用 Figure.draw 又会触发各 Artist 的 Python 绘制/3D投影。类型化适配要明确消费哪些官方结果、哪些交给现有Rust数值模块，避免双重布局、双重投影或丢回调。原生text metrics、官方文本语义与tight/constrained布局的兼容结论分开报告。

旧 [ADR-002](2026-11-10-adr-002-python-update-boundary.md) 的公开 commit/只读快照 Getter 只是未实现建议，不能据此改变 Matplotlib Getter；内部快照/revision仍可复用。旧 [ADR-001](2026-11-10-adr-001-line-input-ownership.md) 的 Rust拥有输入也不决定 Python 公共对象必须移交所有权。

## 7. 独立保留的历史验收风险

- [C05/C06报告](2026-11-17-c05-c06-closure.md) 为 CORRECTION_COMPLETE，仍有 OR01/ink 的 REVIEW_REQUIRED；没有声明像素级一致。接入文字/布局时应精确引用已覆盖断言。
- [二维图元r02](2026-11-18-native-primitives-validation-r02.md) 为 REVIEW_REQUIRED / NOT_COMPARABLE，marker边缘、fill覆盖率/大偏移有待复核；Image的旧LUT故障已撤回，多个image用例有正向证据。不得继续引用已撤回的10–49×速度结论。
- r02记载的K01/K02仅是历史状态。本轮已见Scene模块FrameToken为无条件import，不能照抄“当前该feature必然编译失败”；当前单feature及旧测试路径情况需要另行验证。
- 全GPU严格Clippy35条旧诊断保留，C10的69项测试不覆盖全部C05/C06/二维图元，也不构成Python API语义证据。
- 对 masked arrays、单位转换、datetime/category、log/symlog、polar、自定义投影、MathText/TeX、任意自定义Artist、动画/blit及notebook backend，不做自动全支持推定。使用项目现有扩展声明/显式不支持策略，后续按需求排入矩阵。

## 8. 建议下一步与待博士确认项

先冻结首批：**标准Figure/Axes/Line2D闭环 + 基础多子图/多Figure + 线性共享轴 + 对应更新/查询/生命周期**。然后逐项接入有原生基础的图元、轴/文字、必做3D，再交付公开交互。

需要确定：

1. 接入入口以标准Matplotlib backend/现有Figure-Axes-Artist对象为默认，避免新绘图API；实际frontend降级路径先经上述探针验证。
2. 首批高级布局与坐标系的支持分母：建议规则GridSpec/线性直角轴先行，复杂自动布局/非线性/自定义投影单列；这些尚属提议，未经确认不变更已有必做范围。
3. 当前阶段GUI宿主与线程生命周期：winit原生窗口、多Figure show/block/pause、Python主线程/GIL责任需要独立设计，不把最终C10脚本当作Python backend事件循环。

调查报告提交后保持产品代码不变；不会立即开始交互API或依赖安装。下一份实施计划应消费这张矩阵，并为每个已冻结行注册具体用例、错误行为和性能端点。
