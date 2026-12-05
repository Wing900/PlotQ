# PlotQ：Rust 保留式绘制 API 开发记录

使用当前接口请先读 [PlotQ Rust API 使用手册](plotq-api.md)；本页保留实现与开发历史。

后续开发设想见 [按需编译与多平台分发](plotq-distribution-plan.md)：按需编译的核心目标是
尽可能缩小作品分发体积；多平台复用实验逻辑，各系统分别构建、打包和验证。
这两个方向当前先记录，不表示已实现或立即启动开发。

用户另行明确 [持续优化绘制性能与算法](plotq-performance-plan.md)：当前速度仍不满足预期，
要继续提高绘制吞吐、降低交互延迟，优化算法、增量更新与 CPU/GPU 协作。
该目标与按需编译、多平台并列推进；具体收益需测量，本轮仅记录方向。

**强制设计依据：[PlotQ API Specification v0.1](plotq-api-spec-v0.1.md)。胶水层总量最多
7000 行，禁止通过搬移职责规避统计。** 本页描述实际实现和验证状态；目标能力清单
包含 10 类基础对象，当前已接入 7 类 2D 和 3 类 3D 对象的外壳接口。
新增路径、矩形与 3D 已完成本机像素、上传量、生命周期及窗口验收，
详见 [验收报告](../reports/gx-app-primitives-acceptance.md)。未进行性能基准或跨设备验收。

新增 [无窗口 Canvas 与被动视频输出](plotq-video.md) 已接入，启用 `video` feature 可
使用内嵌 H.264/MP4。用户追加“测试”授权后，720p/60 FPS 样片完成解码、时间戳、
轨迹/颜色与防覆盖检查；共享回读重构后的 42 项相关回归全部通过。
实测和未覆盖范围见 [视频验收](../reports/gx-video-acceptance.md)。

## 按规范推进的代码预算

| 模块 | 预计代码量 |
| --- | --- |
| Session、ID、Handle 管理 | 200～350 行 |
| InitCtx / FrameCtx | 200～350 行 |
| 对象存储与生命周期 | 200～350 行 |
| z_index、Space、Clip、排序 | 250～400 行 |
| 二维 7 类图元适配 | 700～1000 行 |
| 三维 3 类图元适配 | 350～550 行 |
| Style、Builder、错误处理 | 200～300 行 |
| FigureFrame 组装与 Renderer 对接 | 200～300 行 |
| **合计** | **2300～3600 行** |

此表是设计预算，不能作为实际进度或已实现能力的证明。各模块职责可以拆分文件，
统计时同一行只计一次；不要求为了接近预算下限而增加代码。
窗口、输入、字体装载、示例、测试、构建脚本等辅助 Rust 代码同样计入硬上限，
不能因未在表中单列而漏算。预算上沿距离 7000 行尚有 3400 行空间，
这些辅助职责使用该空间或纳入上述模块预算，最终总量绝不超过 7000 行。

## 本轮实现范围

创建接口改为内容优先，z_index、Space、clip 使用对象默认属性：

```rust
let line = ctx.add_line([[0., 0.], [1., 2.]], LineStyle::new().width(2.))?;
let scatter = ctx.add_scatter([[1., 2.]], ScatterStyle::new().size(24.).color(Color::BLUE))?;
let fill = ctx.add_fill([[0., 0.], [2., 0.], [1., 1.]], FillStyle { color: Color::RED })?;
let text = ctx.add_text("A", [1., 2.], TextStyle::default())?;
let image = ctx.add_image(1, 1, &[255, 0, 0, 255])?;
ctx.set_z_index(line, 10)?;
ctx.set_space(text, Space::Screen)?;
ctx.set_clip(line, Some(ClipRect::new(20., 20., 500., 400.)?))?;
```

以上是初始化闭包中的示例片段，句柄需要保存在用户 State 中。Space 默认 World，
z_index 默认 0，clip 默认 None；同层按创建顺序绘制。无父子场景树或 Layer 系统。

FrameCtx 提供 `set_line`、`set_scatter`、`set_fill`、`set_text`、`set_image` 和图片局部
更新；还提供 `set_line_style`、`set_color`、`set_visible`、`set_position(TextId, ...)`、
`set_image_extent`。InitCtx 与 FrameCtx 都可设置 z_index、Space、clip 和图片范围。
FrameCtx 不提供 add；remove / clear 仅在 FrameCtx 开放，clear 后本次会话无法再创建对象。

## 状态与资源边界

- `Line2D` 为原始数据的唯一来源。set_line 调用已有 commit，改颜色或线宽只更新
  样式版本；修改 z_index、Space、clip 不替换 Model。LineStyle 同时封装宽度、颜色、
  cap、join、miter limit 和虚线；外壳自动生成 LineRenderRequest。
- 外壳保存绘制属性，只有创建、删除或 z_index 变化时才重建全局顺序。
- 图元使用已有 MarkerScene、FillScene、ImageScene，GPU Buffer/Arena/纹理由引擎管理。
- 外壳 Handle 包含画布身份与单调递增编号，删除后从 CPU 容器移除，编号永不复用。
  对已删除句柄或其他画布句柄的更新返回 AppError。没有新增代数句柄池或 GPU 资源池。
- remove 立即删除 CPU 对象；GPU 清理在下一次处理绘制时进行，窗口最小化期间允许延后。
  折线调用原有 remove_line，散点/填色删除原生集合条目；图片原生缓存按源集合剔除
  已删除条目，文字利用已有空请求流程释放标签实例。字体图集与共享缓冲容量继续复用。
- clear 对所有当前对象执行相同删除语义，不重置 Arena、不重建 GPU device 或管线。

本轮对原引擎仅补接两处既有清理流程：图片集合已删除条目的纹理剔除，以及最后一个
文字标签消失时仍执行文字准备/提交；沿用原上传与回收机制。这些适配新增行也计入
本轮代码预算，不能借放在引擎内规避 7000 行上限。

## 坐标、裁剪与数据约定

- World 为 Y 向上的数学坐标，中心与可见高度决定等比例范围；Screen 为左上原点、
  Y 向下的逻辑像素。set_space 切换变换，保留原坐标值，不自动换算成相同屏幕位置。
- 线宽、散点直径和字号使用逻辑像素；DPI 变化由窗口 scale factor 转为物理像素。
- **ClipRect 始终使用左上原点的逻辑屏幕像素，与对象 Space 无关。** 外壳每帧转为
  引擎的物理像素裁剪矩形，再与画布求交。None 表示画布范围；空矩形跳过绘制。
- 图片输入为逐行、上到下的 straight RGBA8，入口转换为底层 premultiplied RGBA8。
  图片矩形严格检查越界；set_image 仅更新既有尺寸的完整像素，局部更新使用
  set_image_pixels。图片颜色通过像素修改，set_color 只接受线、点、面和文字。
- 多边形每次 set_fill 均重新校验并三角化；改颜色和视图复用三角化结果。GPU 仍有
  集合级重打包限制，不承诺大量动态多边形的独立增量上传。
- 数据切片复制到 Rust 所有存储中，不承诺零拷贝、零分配。散点缓冲扩容或布局移动、
  图片缓存淘汰、文字内容/DPI 改变，都可能触发更多准备和上传。

## 窗口与默认行为

App::run 的 setup 返回 Result<State, AppError>，update 返回 Result<(), AppError>；
错误返回调用者并停止运行。窗口、事件、GPU 提交由外壳内部处理。

默认内嵌带许可证的 DejaVu Sans（约 756 KB），独立程序无需 Python 或源码目录。
现有字体服务需要路径：启动时独占创建临时文件，加载到内存后删除。中文需要通过
App::fonts 提供有授权的 fallback。每个标签暂预留 256 个字形实例。

默认约 60 次/秒更新，Fifo 呈现。dt 为实际更新间隔，首帧为零；示例自行限制物理步长。
鼠标未知/离窗返回 None，失焦清空按键；最小化暂停更新，恢复时重置 dt。
拖动与滚轮由 default_pan_zoom 每帧至多应用一次，放大围绕鼠标位置进行。

## 初始五类 2D 对象的开发与验证记录（历史）

- 已写好：上述五类创建/更新、绘制属性、句柄失效、remove / clear、原生清理适配。
- 已编译：plotq 和单摆示例；编译通过不能替代图像或资源上传验证。
- 本轮单摆窗口演示：已正常显示并动态更新；通过窗口键盘消息操作 D，看到摆球消失且
  摆杆继续更新；再操作 C，看到画布清空，进程保持响应，stderr 无报错。
  这些只证明演示中的可见行为，不证明 GPU 上传量或资源释放时刻。
- 尚未验证：面、字、图的画面与删除；修改排序/Space/clip 后的完整画面和上传量；
  失焦、跨屏 DPI 等边界操作。
- 本轮后续已接入路径、矩形和三种 3D 对象，见下节；完整样式、统一错误枚举、多视图仍待设计。
- 未运行测试套件或性能基准。其他验证遵从 AGENTS.md 的运行授权规则。

单摆入口：[pendulum.rs](../playground/examples/pendulum.rs)。拖动/滚轮控制视图，
D 删除摆球，C 清空画面；删除后示例停止更新相应句柄。

```powershell
cargo check -p plotq --examples --locked --offline
cargo build --manifest-path playground/Cargo.toml --example pendulum --release --locked --offline
cargo run --manifest-path playground/Cargo.toml --example pendulum --release --locked --offline
```

![单摆实际窗口截图](plotq-app-pendulum.png)

## 后续开发顺序

1. 已完成本轮单摆的创建、动态更新、删除与清空演示并记录结果。
2. 在获得对应运行授权后验证其余图元及绘制属性，检查画面与实际上传行为。
3. 路径、矩形与 3D 已完成外壳接入及本机验收，当前证据见新增五类原语报告。

## 当前代码量（本轮统计）

所有临时演示已移到独立的 `playground/`，内核不包含实验模型和界面。
`src-core/plotq` 源码及已有验收测试 3141 行，独立演示 1854 行，既有跨目录适配
45+44=89 行，共享回读与诊断适配 114 行，合计 **5198 行**，剩余 **1802 行**。
包含用户授权视频性能测量新增的可选诊断入口；改名时统计为 4998 行。
旧记录中的历史副本 260 行在当前项目树中不存在，本次按实际文件清单核算；此前
保守计数保留于历史验收报告。明细与命令见 [视频预算说明](plotq-video.md#预算)。
迁移不改变示例的预算归属；统计包含全部空行、注释和跨目录代码。

跨目录计数位置：`render/backends/composition/transaction.rs` 的文字清理条件与图片
清理调用（7 行新增）；`render/primitives/image/prepare.rs` 的 retain_scene（8 行）；
`render/primitives/text/resident/overlay.rs` 的 has_labels（5 行）。
显示同步开关位于 `render/backends/figure_surface.rs`，复用已有 Surface 配置。

## 路径、矩形与 3D 接入

实现分别位于 `src-core/plotq/src/geometry.rs`、`native3d.rs`；通用对象管理继续
使用 Scene，未新增 GPU Buffer 池或场景树。路径经 FigureResources::paths 进入
同一个 Figure 事务，Line/Path 使用独立请求索引与连续帧槽位，保持混合绘制顺序。

| 对象 | 创建 / 数据更新 | 样式 |
| --- | --- | --- |
| 路径 | `add_path(commands, style)` / `set_path(id, commands)` | LineStyle；`set_path_style` |
| 矩形 | `add_rect([[x0,y0],[x1,y1]], style)` / `set_rect(id, corners)` | FillStyle；`set_rect_style` |
| 3D 折线 | `add_line3d(points, style)` / `set_line3d(id, points)` | LineStyle；`set_line3d_style` |
| 3D 散点 | `add_scatter3d(points, style)` / `set_scatter3d(id, points)` | ScatterStyle；`set_scatter3d_style` |
| 3D 网格 | `add_mesh3d(points, indices, style)` / `set_mesh3d(id, points, indices)` | FillStyle；`set_mesh3d_style` |

所有对象复用稳定强类型句柄、z_index、clip、显隐及 remove/clear；路径与矩形支持
World/Screen。矩形边界归一化，零面积合法。路径接收公开的 PathCommand，支持
多子路径、二次/三次 Bezier 与闭合描边；虚线在 API 边界拒绝，填色仍由 Fill 负责。
PathUpdate 保留既有 Revision，颜色更新不修改路径数据版本。

3D 绘制前须在 InitCtx 或 FrameCtx 调用 `set_camera3d(Camera3dRequest { ... })`。
相机参数来自用户，沿用已有求解器；无自动范围或自动相机。对象只接受 World，
设置 Screen 返回错误。折线仅支持不透明实线，网格仅支持不透明统一色；散点
使用固定逻辑像素直径。无穷或 NaN 坐标、非法索引与不支持的样式会返回错误。
空线/空散点/顶点和索引同时为空的网格合法，不产生绘制。

全局顺序中连续且 clip 相同的 3D 对象组成原生 Scene3d 段；二维对象或不同裁剪
分隔深度段，各段按 painter order 合成。段内沿用现有引擎的 mesh 深度绘制与
line/scatter 前景绘制：线与散点暂不参加 mesh 遮挡，跨段不共享深度。

未改变的对象不提交几何变化；相机变化复用 XYZ。折线仅改样式时提交 points=None，
复用源缓冲；scatter/mesh 样式变化沿用原生资源替换路径。数据或样式的 dirty 状态
在提交成功后清除；窗口暂不可用或事务失败会保留状态。对象移入另一深度段时向
该段提交其源数据；删除、隐藏或清空通过现有 active 清单与 Scene3d drop 释放资源。
本机硬件验收已核对稳定帧、相机与样式更新的上传计数，具体边界见验收报告。

示例：[primitives.rs](../playground/examples/primitives.rs)，组合全部五类新增对象。
五类对象均有样式更新接口；AppError::kind() 可区分参数无效、句柄失效、不支持的能力、
后端失败和用户应用错误。FillStyle 提供 `new().color(...)`，仍支持原有字段构造。

已运行四个外壳验收用例及原有 Figure/Curve/Scene3d 回归，共 42 个测试通过。
原生窗口已确认动画、D 隐藏网格与 C 清空；1440×1080 客户区截图见下图。
窗口退出码 0，stderr 为空。没有性能基准或普遍速度结论。

![新增五类原语实际窗口](plotq-app-primitives.png)

用户明确要求的 PlotQ / Agg 交互性能对比和瓶颈诊断见
[实测报告](../reports/agg-interactive-comparison.md)。旧 FIFO/DwmFlush 结果单独保留；
重测采用 Immediate 且不调用 DwmFlush，完成吞吐与物理屏幕扫描帧率分别解释。

## 光学实验台示例

源码：[optics.rs](../playground/examples/optics.rs)。用户选择的第二个场景，使用
折线、虚线、散点、简单多边形填色和文字组合约 75 个保留对象。全部数学与交互代码
都在示例中，没有向引擎加入透镜、箭头等专用图元。

- 拖动物体顶端改变物距与物高；拖动透镜改变透镜位置；拖动右侧焦点改变焦距绝对值。
- C 切换会聚/发散透镜；按住 +/- 改变焦距；V 显隐虚像反向延长线；R 恢复默认状态。
- 空白处拖动平移，滚轮缩放。顶部/底部读数固定在 Screen 空间，实验对象使用 World，
  视图区统一裁剪。窗口大小变化时调整面板与文字位置。
- 输出像距、放大率、实像/虚像与正倒立状态。像位于无穷远时隐藏有限位置的像箭头，
  极远虚像的延长线限制在示意区域内，避免向渲染器提交极大坐标。

物理模型采用薄透镜近轴近似：`1/f = 1/u + 1/v`，放大率 `m = -v/u`；
每条光线在透镜处按 `slope_out = slope_in - hit_height/f` 改变斜率。
透镜轮廓用于示意，不计算曲面逐次折射、色散、像差或多透镜系统。

场景参数未改变时不重复提交几何；平移缩放由已有变换处理。透镜形状仅在位置或类型
改变时重新三角化。示例为布局与虚像引入三个通用接口：`viewport_size()`、
`App::background(Color)`、`LineStyle::dashed(pattern)`，虚线直接复用原生 LineDash。

已完成 Release 构建，用户已明确授权并打开光学窗口。已实际看到实像和反向虚线的
光学画面；用户要求改为马卡龙配色和中文后，已再次打开并确认中文标题、参数读数、
提示和浅色图形正常显示。完整交互边界和上传量仍未逐项验证，没有运行测试套件或
性能基准。

当前配色为奶油底、淡紫面板、粉色物体、薄荷色透镜及浅金光线；文字使用较深的
灰紫色。中文示例通过现有 FontManifest / TextService 读取本机 Windows 的
`Fonts/msyh.ttc`（微软雅黑），启动时计算字体 SHA-256；sha2 仅作为示例依赖。
字体文件不打包进仓库。这个中文示例需要本机安装微软雅黑，字体缺失时返回明确错误。

![马卡龙配色的中文光学实验台](plotq-optics-macaron.png)

```powershell
cargo run --manifest-path playground/Cargo.toml --example optics --release --locked --offline
```

## 临时碰撞场景

用户要求替换斜抛演示，减少文字，移除坐标轴与预计轨迹。当前场景位于
[collision.rs](../playground/examples/collision.rs)，按钮、物理运动和绘图组合全部在
独立实验工程内，未新增绘图原语或物理求解 API。
白底黑灰滑块、青绿色小球，播放/暂停、重置、弹性滑条，暂停时可重新放置小球。
轨迹来自实际位置，附带阴影、球面高光与碰撞扩散环。
Release 构建与打开窗口属于演示交付，未运行测试套件。
独立 EXE 保存到 `D:\project_2\exports\gx-collision\GX-Collision.exe`。

## 浏览器运行边界（2026-12-05）

Web入口继续复用原有Scene与Figure渲染器。资源构造的GPU校验统一经过ValidationScope：原生路径同步读取错误，Web初始化在异步错误域中等待，后续GPU错误由device回调记录并交给WebRuntimeControl的failure通道。渲染计时统一采用平台时钟，浏览器使用web-time，原生仍使用std::time；浏览器主线程不进行同步GPU等待。

原生与wasm目标构建检查通过；PlotCat可信模板已在独立origin的Preview中实际显示线条与运动点，首帧由引擎present计数报告，resize后持续成帧，dispose回报已观察。生成代码的隔离编译服务与模型闭环另行验收；本轮未运行测试。
