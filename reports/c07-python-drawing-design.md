# C07 Python 绘图接入契约

**状态：历史接入设计；计算权威契约已于 2026-12-02 更新。** 当前执行依据为 [原生计算替换计划](gx-native-computation-replacement-plan.md) 与 [执行记录](native-migration-progress.md)。本文保留首轮接入的历史范围和证据要求；旧官方求解成本不再属于最终产品契约。

## 1. 用户目标与交付单位

使用标准Matplotlib对象和API，通过GX创建、绘制、更新、查询、删除和关闭图形。首个交付为真实GPU离屏绘图，随后多Axes/多Figure、共享轴、常用图元、必做3D、窗口及交互。GUI首次运行须提前说明桌面独占时段；无GUI阶段不启动窗口。

首个闭环必须运行下面的普通程序，并生成可检查的GPU像素；不要求用户显式调用内部sync/commit：

```python
import matplotlib
matplotlib.use("module://matplotlib_gx.frontend.backend")
import matplotlib.pyplot as plt

fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
line, = ax.plot([0, 1, 2], [0, 1, 0], color="red", linewidth=2)
ax.set_title("GX")
ax.set_xlabel("x")
ax.set_ylabel("y")
fig.canvas.draw()
before = fig.canvas.buffer_rgba()
line.set_data([0, 1, 2], [1, 0, 1])
line.set_color("blue")
fig.canvas.draw()
after = fig.canvas.buffer_rgba()
plt.close(fig)
```

验收比较必须在更新前复制before的值，不能误比同一可变视图。示例的普通Axes、spines、ticks、标题和轴名全部显示；axis_off只用于几何隔离测试，不能替代默认Axes验收。

### 首批明确支持的参数域

- 官方Figure、普通线性直角Axes、精确Line2D类型；实数数值列表／数组，经官方缓存转换为float64。原始Getter、单位入口和Setter验证均不替换；尚未验收的单位体系不能自动声明支持。
- default drawstyle、solid/no-line、无marker；颜色、alpha、linewidth、visible、zorder，现有原生cap/join映射，标准ax.transData与矩形Axes裁剪。空／单点及NaN/Inf断段必须正确。
- 默认线性Locator/Formatter、默认spines/ticks、plain-text标题/轴名，DejaVu Sans普通字重／正体，字号和72/144DPI；原生首轮支持0/90/180/270度文字。字号变化允许，MathText/TeX不隐式降级。
- 普通布局，无tight/constrained layout或自定义axes locator；首轮一个Axes位于画布内，auto aspect及已验收的数值aspect路径；线性正／反向有效范围。等界扩展先消费官方决议，不能把零span直接交给Rust。
- set_data不会自行等价于relim/autoscale_view；显式relim/autoscale_view及懒autoscale保持官方语义。Axes off、不可见Figure/Artist、animated过滤按冻结用例处理。
- 第一阶段离屏draw、显式buffer_rgba、set_size_inches/set_dpi后的draw、plt.close。show/block/pause、原生窗口Resize、print_figure/savefig和blit不能因此标为已支持。
- 未支持的Artist／效果／变换／布局在提交GPU绘制前显式报NotImplementedError，包含类型、属性、路径。不得忽略内容，不使用Agg替用户画。

第一阶段冻结域之外仍进入主线矩阵；这份首批清单不删去原项目必做内容。

## 2. 代码边界与依赖

```text
Matplotlib Figure/Axes/Artist（Python原始数据与公开语义）
    ↓ 标准backend入口、类型化描述和变更
python/matplotlib_gx/frontend + runtime
    ↓ PyO3；NumPy拥有型复制；类型和异常映射
src-core/gx-python
    ↓ 纯Rust类型，无Python回调
src-core/gx-engine/model + solve + render
    ↓ 一张Figure的一次有序GPU帧
GPU target ── 显式readback ── Python拥有的RGBA副本
```

Python保持用户数据权威；Rust模型持有用于绘制的拥有型快照。Renderer持自己的已消费revision和GPU资源，不把submit记为completion。每个Figure有独立runtime、LineSession、renderer及命名空间；第一版不引入进程级可变renderer单例或隐式device池。

新crate必须继承workspace unsafe_code=forbid。PyO3宏适配若失败，先报告证据与调整方案，不能弱化lint。构建环境、官方基线和源码保持隔离；PyO3=0.30.1、rust-numpy=0.30.0、maturin=1.16.0，首轮Windows x64 CPython3.12.1 / Matplotlib3.11.2 / NumPy2.5.4。

## 3. draw 职责：原生求解与统一事务

最终产品的范围、scale/transform、内置 locator/formatter、文字度量与布局、派生
几何、3D 投影及帧求解均由 Rust/GPU 持有。Python 保留标准 API、对象身份、原始
输入声明、变更通知、事件及用户 callback。旧版本曾委托官方 Axis/Text 决议；这项
历史实现正被替换，不能作为 C7 的 fallback 或能力豁免。

1. 首次接入已有 Figure 可批量采集原始声明；后续 Setter/结构变更提交显式批次。
   每帧仅遍历有限元数据，不扫描 N 点发现变化，不调用 processed Path 隐式生成几何。
2. 原生输入模型维护 data/style/range/camera/layout/font/structure/target 的独立
   revision。范围求解比较 native bounds 后按需传播；颜色变化不失效文字度量。
3. 同一不可变 snapshot 完成范围、刻度、文字、布局、几何和 FramePlan。隐藏视图
   保留未消费 dirty；原生全量求解与增量求解共用算法，实现数值等价对照。
4. GPU submit 前完成可失败的验证和准备；成功后无失败地发布接受版本。
   普通 draw 异步返回，无 GPU completion 等待；失败保留旧帧及未消费输入。
5. get_xlim/get_window_extent/get_proj、ax.M/invM、导航事件和 DrawEvent.renderer
   使用同一原生权威。写回派生状态不递归触发 callback；不能仅替换 draw 热路径。
6. 产品删除 `_update_ticks` 动态覆写、官方 Axis/Text/MathText/projection/quiver
   求解入口与旧 fallback。官方 3.11.2 仅在隔离 oracle 进程运行。

已有标准对象的构造器、Setter 和 query 可能直接执行官方算法。冻结清单将这些调用
单独列为迁移边界；后端 draw 接线通过不能证明这些边界已被替换。完整接入必须显式
解决原始语义声明、查询同步及上游调用权威，保留现有 API/身份/支持域。禁止用隐藏
monkeypatch、收缩能力域或静态搜索未命中作为该项完成证据。

当前中间实现仍有官方求解调用。逐入口冷启动、失效更新、热帧和同步 query 的动态
拒绝 guard，以及独立数值/画面对照，全部通过后才允许宣告 C7 完成。

## 4. 识别更新、ID与错误

- Line2D.get_path在受支持的default drawstyle下作为processed数据缓存入口。保留旧Path强引用并比较对象identity；官方Setter和recache行为先由定向测试证明，禁止用add_callback/stale单独替代数据失效协议。
- 样式、appearance、clip、zorder和view分别取小型signature；样式变化不得转成全量坐标复制。所有权复制在GIL内完成，接收float64 (N,2)只读／strided／负stride视图；拒绝非native endian、错误dtype/rank/列数。借用不跨detach，不保留NumPy地址。
- 任意Path.vertices原地改写缺少通知，本阶段不承诺自动检测；原始Getter修改继续服从官方recache语义，不增加每帧全数组hash。
- Figure/Axes/Artist身份独立，删除后不复用session内ID。装饰线／背景／文字使用同一allocator或带类型的独立命名空间，禁止和用户线ID碰撞。每次draw比较对象集合处理remove/clear/delaxes；以后多视图复用同一归属模型。
- **不设置绑定层默认数量硬上限。** max_lines/max_points默认None，显式非负预算可选且允许0。校验usize/u64/byte数溢出、真实内存分配和实际device/native约束，返回明确错误并记录来源。测试规模不能充当产品上限，不能取消已有原生安全约束。
- 单线提交保持核心事务语义。全图预检先于数据同步；不承诺GPU失败时回滚Python Setter或所有内部CPU缓存。提交前失败不发布成功frame／DrawEvent，Figure保留dirty以便修正重试；同一target generation、健康device下最后成功像素不被失败帧覆盖。显式成功更换尺寸target后，旧target失效；新target首次提交成功前buffer_rgba报RuntimeError，不能读未初始化像素或冒充新尺寸输出。device-lost显式错误，不伪造旧target有效。

## 5. GPU帧组装与生命周期

已有OffscreenRenderer.draw_frame可单clear绘制多线；draw_frame_ordered有统一slot/clip。现有draw_frame_with_resident_text把文字放最后，SceneFrame只有单transform。必须补原生Figure frame coordinator，不能假设它们已满足任意Artist/文字zorder或多Axes。

- 原生Figure帧有有序的Rect／Stroke／Text项，分别持view和clip。figure/axes背景是真实矩形图元，避免用第二次整帧clear覆盖旧内容。
- 所有source、clip、target、文字atlas及设备约束先validate/prepare，再开始encode；一个外层encoder、一次target clear、一次帧submit。允许按有序项分段使用LoadOp::Load的pass；不得每Axes重新clear/present。
- resident文字增加按label序列选段编码能力，与Stroke／Rect保持嵌套Artist顺序；不将所有文字固定画在顶层。原生文本提交与abort回收仍遵守已有生命周期。
- configure/resize是显式调用；import、创建Figure和纯LineSession不得创建GPU设备。尺寸/DPI变更保留对象ID，重新配置target与view，清理旧target/plan generation；不能每次draw重建设备。目标附件实际替换时清除has_valid_frame状态，首次新帧提交成功再置位；已有Python读回副本不受影响。
- readback仅由buffer_rgba／证据工具显式请求，返回Python拥有的(H,W,4) uint8存储；标明独立副本的有效期，不把读回时间计成正常draw提交时间。
- plt.close经FigureManager.destroy关闭runtime、GPU和CPU资源；重复关闭幂等。DrawEvent重入draw显式拒绝递归提交；回调仅修改Artist时留给下一轮draw。CloseEvent最多一次，关后操作报错，不重新创建资源。

## 6. 验收与后续顺序

首个里程碑：普通默认Axes示例真实GPU输出；title/xlabel/ylabel/ticks可见；set_data、样式、limits、resize后正确；删除/关闭释放拥有资源；无Agg产品路径；错误恢复有证据。保留原20个unittest/56个官方观察作为参考；GX结果单独计数，不能复制参考PASS。

图像证据分项：几何位置、颜色主导区、裁剪外背景、非空文字mask、尺寸与DPI、zorder交叠。记录原始PNG/元数据/metrics；不在无评审阈值下声称像素级一致或速度优势。OR01/ink、marker/fill历史风险和全GPU strict Clippy旧诊断继续独立登记。

| 后续必做阶段 | 依赖及验收重点 | 代码归属 |
|---|---|---|
| 多Axes／多Figure／线性sharex/sharey | 返回形状、GridSpec ratios、各自view/clip、共享Ticker/scale/label可见性、删除及关闭隔离、2×2单帧 | frontend/axes.py、runtime/session.py、原生Figure coordinator |
| 常用二维图元和更多轴文字 | scatter/set_offsets、image/set_data/set_clim、Patch/Path及容器；明确dtype/norm/mask/单位和样式 | frontend/artists/{collections,image,patches,text}.py；已有原生图元 |
| 必做3D | plot/scatter/surface、相机/ranges/projection、更新、多Artist、多3D Axes及2D混排；防重复Python投影 | frontend/artists/axes3d.py；原生3D registry及多view frame |
| 输出／窗口生命周期 | PNG格式/DPI/透明语义；winit主线程、GIL、show/block/pause、多窗口、Resize及关闭 | frontend/backend.py、runtime/window.py；原生surface host |
| 交互API | logical/physical坐标、事件顺序、导航及C10编辑接受/拒绝；之后跨视图选择 | runtime/callbacks.py；既有interaction与新增owner桥 |

复杂Legend/Colorbar、非线性／自定义投影等按矩阵登记，不阻塞无依赖的必做3D。上述后续子系统进入实现前各自形成详细计划；本轮详细执行清单覆盖首个绘图闭环，后续行不可标作已具备文件级执行计划。

执行计划：[C07 Python绘图接入](../docs/superpowers/plans/2026-11-27-c07-python-drawing-integration.md)。参考：[API调查](c07-api-integration-investigation.md)、[语义闸门](c07-semantic-gates.md)、[依赖准备](c07-binding-readiness.md)。
