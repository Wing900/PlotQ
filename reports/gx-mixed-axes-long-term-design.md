# GX 异构子图支持缺口与长期多视图架构设计

日期：2026-12-02。研究基线：`17f96346357d577bc57df593fec332a7566dc56d`。
状态：**实施中：CPU 协议、统一 native Figure 协调层与旧入口迁移已进入内核候选工作树；sample1/sample4 native GPU 性能实验与失败 guards 已完成。Python 混排、真实窗口、旧路径配对性能、独立审查及跨设备验收待完成。** 第 2–12 节保留调查阶段的证据与原始设计边界；实施进度见第 13–14 节。

## 1. 结论与决策建议

当前GX具备二维多Axes绘制与单Axes3D绘制；缺少把不同视图统一组织成一个Figure帧的组合层。它已有可复用的GPU图元、相机、驻留资源、文字和窗口设施，尚未形成通用的异构多视图帧协议。

建议新增**统一Figure帧组合层（Figure Frame Composition）**：以稳定ViewId标识视图，以类型化2D/3D内容描述视图，以显式顺序编译整帧绘制计划，由唯一协调者管理target、上传、提交与输出。视图数量来自集合，不能写死“一左三维、一右二维”。

首批完整验收必须包含：多个二维视图、二维与三维混排、多个不同相机的三维视图、Axes重叠和顺序改变、动态增删、失效与失败恢复。圆锥实验只是一个验收应用。

**该方案属于帧协调层和语言桥的架构扩展。** 需要拆分既有完整draw入口，抽取可组合的prepare/encode职责；仅放宽校验无法交付。工作量与性能收益尚未经过实现测量，不提供无依据的工期或速度承诺。

## 2. 问题范围与本轮证据

### 2.1 实测支持矩阵

使用本地`output/git-consolidation/artifact`已解包window wheel，Matplotlib 3.11.2，分别创建Figure并调用一次真实GX draw：

| Figure内容 | 本轮结果 |
|---|---|
| 两个二维Axes | DRAW_PASS，frame_count=1 |
| 单个Axes3D | DRAW_PASS，frame_count=1 |
| Axes3D＋二维Axes | UnsupportedProfileError |
| 两个Axes3D | UnsupportedProfileError |

后两项的实际错误均为：`Figure/GX: GX 3D requires one official Axes3D per Figure`。

本轮只验证该最小支持矩阵；没有重新执行完整产品回归、性能或真实输入测试。此前二维GridSpec/mosaic、共享轴、重叠Axes测试已进入仓库，不能把这些既有范围扩写成混合3D支持。

### 2.2 代码证据索引

以下行号相对研究基线，后续修改以符号名为准。

| 编号 | 文件与位置 | 可核查事实 |
|---|---|---|
| E1 | `python/matplotlib_gx/frontend/backend.py:76–141`，`FigureCanvasGX.draw` | 对整个Figure执行is_3d二选一路由；成功二维提交后清空Python三维Scene |
| E2 | `python/matplotlib_gx/frontend/scene3d/scene.py:11–45`，`validate_figure` | 要求一个Axes且类型恰为Axes3D；拒绝Figure级可见文字等对象 |
| E3 | 同文件`Scene.prepare:45–129` | 从单Axes提取一套camera、bounds、clip与active对象；返回单场景description |
| E4 | `python/matplotlib_gx/frontend/semantics.py:215–246`，`describe` | 二维路径按Axes/Figure文字的zorder展开，并处理官方locator和aspect |
| E5 | `src-core/gx-python/src/rendering.rs:63–86, 620–687` | FigureRenderer保存一个Option<Scene3d>；二维整帧draw自行提交，随后把native scene3d置None |
| E6 | `src-core/gx-python/src/scene3d.rs:183–208` | 构建单Scene3dFrame，调用完整draw_managed_scene3d入口 |
| E7 | `src-core/gx-engine/src/render/backends/scene3d/mod.rs:77–84, 121–136` | Scene3d持有对象、projection pipeline和depth；Scene3dFrame有单camera/bounds/clip |
| E8 | `src-core/gx-engine/src/render/backends/scene3d/frame.rs:74–143` | mesh pass使用整附件颜色Clear及depth Clear；前景pass Load颜色；自行queue.submit与present |
| E9 | `src-core/gx-engine/src/render/backends/offscreen/figure.rs:70–104, 609–689` | 二维完整事务自行preflight、文字准备、上传、encode、submit、各资源commit/abort |
| E10 | `src-core/gx-engine/src/render/chart/figure/types.rs:11–46` | FigureFrame已有有序图元与独立clip；尚无三维视图节点和独立相机集合 |
| E11 | `src-core/gx-engine/src/render/backends/figure_surface.rs:25–69, 107–131` | FigureSurface已有共享device、acquire、临时不可用与present边界，可复用 |
| E12 | `src-core/gx-engine/src/render/backends/scene3d/residency.rs:149–177` | 场景替换具有stage/previous状态；不能仅凭此推导跨视图全事务已实现 |
| E13 | `src-core/gx-engine/src/render/primitives/mesh3d/mod.rs:140–183` | mesh prepare写camera uniform；多相机使用同buffer需要检查在途覆盖与绑定隔离 |
| E14 | `src-core/gx-engine/src/render/mod.rs:88`；`backends/offscreen/resize.rs:30–36` | 当前Figure目标使用Rgba8UnormSrgb，并声明Rgba8Unorm兼容view |
| E15 | `src-core/gx-engine/src/render/core/target/contract.rs:1–24` | 另一ordered路线文档定义Rgba8Unorm、encoded-premultiplied；名称相似不保证与Figure路线契约相同 |

本次将复现结果与上述关键源码hash保存为[调查证据](mixed-axes-investigation-evidence.json)。原始本地输出：`output/mixed-axes-design/reproduction.json`。wheel来源身份另见[归档清单](git-consolidation-source-inventory.json)。

### 2.3 官方实现与API依据

本轮直接检查已安装/缓存的固定版本官方源码，无网络下载：

- Matplotlib 3.11.2 `matplotlib/figure.py:156`，`Figure._get_draw_artists`：Figure children稳定按zorder排序，并调用locator/apply_aspect。
- Matplotlib `backend_bases.py:1901`，`FigureCanvasBase.inaxes`：命中最上层可见Axes；`grab_mouse/release_mouse`定义Axes级capture。
- Matplotlib `backend_bases.py:1964`，`draw`：即使没有输出，也需要触发limits/ticks等延迟工作。
- Matplotlib `mpl_toolkits/mplot3d/axes3d.py:1598,1777`：Axes3D通过event.inaxes与button_pressed确定交互对象。
- wgpu 30.0.1 `src/api/render_pass.rs:151–171`：scissor作用于后续draw产生的fragment；viewport用于NDC到viewport映射。
- wgpu-types 30.0.1 `src/render.rs:703–798`：LoadOp定义pass开始时的附件加载/清空；StoreOp::Discard使后续内容无效。
- 官方在线入口供后续核对：[Figure.add_subplot](https://matplotlib.org/stable/api/_as_gen/matplotlib.figure.Figure.add_subplot.html)、[事件系统](https://matplotlib.org/stable/users/explain/figure/event_handling.html)、[WebGPU render pass](https://gpuweb.github.io/gpuweb/#render-passes)。在线内容未在本轮重新抓取；固定本地版本是本报告直接依据。

因此，设置scissor后再开始一个颜色Clear pass，不能把附件Clear变成子图局部清屏。

## 3. 根因：组织单位与所有权分裂

当前的二维draw与三维draw各自把自己当作完整Figure的所有者。两条路径都能独立完成绘制，组合时出现五类冲突：

1. **描述冲突**：整Figure走一个模式，缺少有序异构视图集合。
2. **输出冲突**：各自Clear、resolve、submit、present，后画路径覆盖先画路径。
3. **身份冲突**：一个Scene与全局文字槽位不足以表示多个Axes局部身份和生命周期。
4. **资源冲突**：camera uniform、投影scratch和文字draw-order等按单场景准备；多次prepare后复用同一buffer，最终draw能读取错误版本。
5. **提交冲突**：二维成功就清空三维状态；跨视图失败、backpressure与retry缺少统一结果。

二维现有“独立transform＋clip”是可复用基础；单纯扩大一个if条件无法解决以上所有权问题。

## 4. 设计目标与明确边界

### 必须成为底层能力

- 同一Figure任意**受支持视图类型**与数量组合；数量受真实设备资源与显式预算约束，禁止隐藏固定两个视图上限。
- 多视图独立camera/transform、资源身份、clip、深度域、装饰和失效版本。
- Figure级绘制顺序、背景、文字、上传与提交统一协调。
- 窗口与离屏使用同一内容计划；正常draw无强制GPU等待和CPU readback。
- 至少支持已声明的rectilinear 2D与标准Axes3D；保留官方Artist/Setter/Canvas编程方式。
- 旧二维、多二维、单三维入口迁到同一实现，避免形成第三条长期分叉路线。

### 本次设计不自动授予的能力

polar、地理投影、SubFigure、嵌套Axes、自动布局引擎、任意字体/公式、透明三维排序等各自已有支持域仍需专项适配。统一协议必须有扩展位置，不宣称新增类型无需任何适配。

现有三维线/点前景叠层契约暂保留。多视图深度隔离与同一3D视图内部精确线面遮挡是两个独立问题。

## 5. 推荐架构：保留场景＋编译帧计划

```text
官方 Figure / Axes / Artist / Setter / Canvas callbacks
                          |
Frontend FigureSnapshot（统一布局、稳定Axes身份、绘制顺序）
                 +--------+---------+
                 |                  |
           Cartesian2D adapter   Scene3D adapter
                 +--------+---------+
                          |
             typed FigureComposition（native）
                          |
          validate → stage all → compile FramePlan
                          |
               GPU upload / prepare compute
                          |
      clear Figure → ordered View/Decoration passes → resolve
                          |
             one frame submit → optional present
                          |
       publish accepted revisions / completion retirement
```

组合层属于backend/frame orchestration。底层primitives只准备资源并编码命令，不拥有窗口、Figure遍历或present；core/target只描述通用目标约束，不反向依赖Axes。

不引入可执行Python callback的native节点、不引入面向整个Matplotlib Painter的万能绘制接口，也不为这项能力建设任意依赖的通用render-graph框架。先用可验证的线性有序pass计划表达实际需求。

### 5.1 概念类型（提议，仓库尚无同名API）

```text
FigureComposition {
  schema_version, target_generation, scene_revision,
  background, views: ViewSnapshot[], painter_order: FigureNode[]
}
ViewSnapshot {
  id: ViewId(slot, generation), revisions,
  viewport: PhysicalRectF, content_clip: ClipRegion,
  background: Optional<Color>, content: ViewContent
}
ViewContent = Cartesian2D(TransformSet, DrawItems)
            | Scene3D(Camera, DepthPolicy, DrawItems)
FigureNode = View(ViewId) | FigureDecoration(DecorationId)
ObjectKey = (ViewId, ObjectId, Generation)
PreparedFigureFrame = validated references + staged resources + ordered PassPlan
```

viewport使用未裁剪的浮点物理像素矩形；scissor使用裁到target后的整数矩形。不能先裁viewport再求投影，否则离屏一部分的Axes会改变缩放。

View内使用自己有序的DrawItems；Figure节点严格保持官方Axes与Figure级Artist顺序。禁止把所有2D/3D/text跨节点按图元类型全局归组。优化只能合并相邻且语义等价的批次。

### 5.2 资源身份与版本

- Python侧Axes对象通过Figure-owned registry映射到稳定ViewId，不把裸内存地址直接当持久ID。
- 隐藏/animated导致本帧不绘制，不等于从Figure移除；active draw list与live registry分开。移除Axes才退休对应资源。
- generation阻止删除/重新创建后误用旧plan；view reorder不重建几何。
- 数据、样式、camera、viewport/clip、layout/text与target generation分离失效。原地数组修改没有Setter通知的既有边界继续公开。
- 原生源几何可共享，camera-dependent投影结果、uniform offset、scatter排序与screen index必须按view实例隔离；不能共享可写scratch然后让后一个相机覆盖前一个。
- Figure/device可共享字体atlas、pipeline和不可变几何；cache key必须含真实格式、sample count、深度状态和实例变换依赖。

## 6. 颜色、深度、MSAA与绘制顺序

### 6.1 默认颜色路径

一个Figure拥有一个工作颜色附件；MSAA=4时配一个单采样resolved结果。整帧背景Clear一次，后续内容pass使用Load。

Axes背景通过有序矩形绘制，只影响该区域；隐藏/透明Axes patch保持下层可见。装饰位于官方绘制顺序对应位置，其clip可超出Axes内容区但始终受Figure target约束。

**颜色契约需先统一命名与路由。** 当前Figure实际使用Rgba8UnormSrgb；ordered路线另有encoded-premultiplied契约。本方案初始沿用Figure已验证的format、blend、resolve和Surface encoded-view路径，不把两份契约直接拼接，也不顺带更改色彩空间。新增CompositionTargetSpec明确format/transfer/alpha/sample count，适配差异必须显式声明并做像素验证。

### 6.2 三维视图之间的深度隔离

推荐每个3D视图开始时开启独立depth epoch：

1. 加载共享颜色附件。
2. 对**专用可复用depth附件**执行整附件depth Clear。
3. 在该view的scissor内画不透明mesh，随后按既有契约画该view的线/点前景。
4. 结束该view后无需保留它的depth；下一个3D view重新开始depth epoch。

这里整附件**深度**清空是有意的：之前视图颜色已经完成，下一视图不应与先前视图比较Z。颜色必须Load。包括重叠Axes在内，视图之间按Figure painter order组合；不使用一个跨Axes的世界深度排序。

初始depth scratch可按target尺寸复用，避免每个view分配一张全尺寸depth纹理。若某个view将来需要多个depth-tested子pass，该epoch内必须Store/Load，只有最后消费者结束才能Discard。不能把Clear仅依赖scissor，也不能让depth跨epoch泄漏。

二维透明描边现有coverage/scratch所需深度域单独管理，与3D scene depth解耦；pass切换显式恢复相关状态。

### 6.3 一帧统一resolve

MSAA工作颜色需跨pass Store，直到最后绘制完成。resolve由帧协调者决定，在最终颜色写入之后执行；子视图编码器不能提前resolve/present。必要时有专门最终resolve pass，需在wgpu 30.0.1实机验证。

“一次submit”不要求“一次render pass”。视图深度隔离、透明coverage和文字顺序都能合理产生多个pass；不能为减少pass数牺牲绘制语义。

### 6.4 独立图层目标的角色

默认直绘共享target。未来若支持滤镜、组透明度或必须离屏隔离的语义，可显式声明GPU layer节点：生命周期、颜色契约、预算与合成顺序均纳入计划。禁止无条件把所有Axes各自渲成图片再贴回作为混排实现，更禁止CPU readback→imshow或Agg图像替代native内容。

## 7. 帧事务、在途资源与调度

### 7.1 明确可保证的事务边界

```text
capture immutable CPU snapshot
  → validate every view/reference/feature/target
  → acquire optional Surface / check text and upload capacity
  → stage all replacements + per-view bindings
  → encode all compute and graphics passes
  → one Queue::submit
  → publish accepted frame/revisions
  → present once / retire after confirmed GPU completion
```

prepare期间不得执行用户回调。pre-submit失败不能present半张新图；同一target generation、健康device下保留上一成功颜色结果及已发布scene版本。成功resize产生新target generation后旧readback失效，不能以旧尺寸纹理冒充新帧。

这个保证不能夸大为GPU/设备故障下可回滚。提交后的device loss、present failure单独报告，重建device/target后重新准入资源。

### 7.2 队列写入的关键陷阱

`queue.write_buffer`与scene staging可能已经安排写入。丢弃CommandEncoder并不能撤销对旧resident buffer的改写。真正的pre-submit可恢复要求：

- 数据替换写新generation/暂存槽，旧在途资源继续有效；或使用已有FrameUploads协议，把copy与提交绑定。
- 相机uniform为每view、每在途epoch分配独立binding/ring offset；不能对同一地址连续写A/B相机，再录两次draw并期待读取各自历史值。
- prepare compute的输出同样按view/generation隔离；计划先验证所有句柄，发布步骤收敛为已验证、不可失败的状态交换。
- text atlas pins、draw-order、label identity统一在Figure帧内准备；多view重复TextLabelId不得碰撞或被后一次prepare清空。
- rollback资源、上传recovery前缀、retirement都进入统一帧账本。复用既有实现前必须证明参与者契约一致。

### 7.3 Backpressure与失效调度

Surface临时不可用、文字在途满或上传容量不足时返回typed Deferred/FrameBusy；不提交、不发布新视图版本，通过既有事件循环重试。pending保留最新完整Figure snapshot，同时合并draw_idle；输入release的最终公开状态必须最终进入已提交帧。

即使只改一个view，正确性基线仍重画整Figure但复用静态几何与布局版本；增量上传不等于局部屏幕重画。dirty rectangle和静态layer缓存可以后续优化，不能偷偷依赖保留下来的旧像素处理重叠、删图或resize。

隐藏/离屏Axes仍需按官方契约处理必要的limits/ticks等延迟工作，裁剪为空仅跳过GPU编码。共享轴变化先形成全Figure一致布局快照，禁止一个共享轴组中混合新旧limits。

## 8. 输入、交互与度量

- 保留一个原生窗口、一个Canvas事件入口；Matplotlib负责event.inaxes和Axes capture，backend负责物理像素/逻辑像素转换。
- ViewId用于把Axes与native camera、pick资源关联；不按左右屏幕位置硬编码路由。
- 三维旋转只更新命中Axes3D的相机；二维拖点/缩放只更新对应二维Axes。共享轴和应用callbacks通过官方对象显式传播。
- 重叠Axes采用官方最上层可见Axes规则；从绘制顺序和capture语义验证输入。视图销毁、失焦、指针越界、late release必须有测试。
- 失焦合成Escape属于取消拖拽信号；应用代码不能无条件把它当作用户关闭指令。圆锥双窗口实验曾触发这一真实问题，多视图设计应避免再次混淆。
- FrameReceipt记录整帧submit/clear/resolve/present、每view prepare/encode/上传计数与FrameBusy原因。CPU阶段、GPU完成和屏幕显示延迟分开；提交FPS包含输入节奏，不能代表吞吐上限或scanout。

## 9. 模块落点与迁移路线

以下为设计分层与实施依赖，未创建实现任务书或修改代码。

| 落点 | 预期职责 |
|---|---|
| `frontend/backend.py` | 删除整Figure二选一路由，改为统一snapshot→composition→submit→publish |
| 新`frontend/composition.py`及Axes registry | 官方布局事务、稳定ViewId、Figure级顺序；不复制绘图算法 |
| `frontend/semantics.py`、`scene3d/scene.py` | 抽取单Axes适配入口，保留现有Artist支持域；返回typed view内容 |
| `gx-python/src/rendering.rs`、`scene3d.rs`及新composition桥 | 解析versioned协议、验证owner/identity，统一call；view map替代单Option<Scene3d> |
| 新`render/chart/composition/` | 纯Rust描述、typed refs、顺序与target validation；不依赖Python |
| 新`render/backends/composition/` | stage ledger、pass编译、附件/上传/提交/输出所有权 |
| `backends/offscreen/figure.rs`、`backends/scene3d/frame.rs` | 抽出prepare/encode participant；旧API转为单view wrapper |
| `primitives/`、`core/memory/upload/` | 只补必要的frame-token与per-view binding契约，不增加present所有权 |
| `FigureSurface`与readback | 同一composition结果的两种消费者 |

建议按依赖推进：先冻结契约与建立CPU计划验证，再实现native多视图帧，再迁旧入口并做像素/资源回归，最后接Python全Figure与真实单窗口输入。每阶段交付都走同一组合协议；不得以长期存在的“一套旧draw＋一套混排draw”结束迁移。

旧API若已有外部使用者，保持兼容wrapper；其内部委托CompositionCoordinator，不保留第二份clear/submit实现。最终删除迁移期重复路径与维度切换时清空另一模式的行为。

## 10. 验收矩阵与退出标准

### CPU协议与计划验证

- 0、1、2、4及可变数量view；2D/3D排列置换，重复/过期ViewId、foreign owner、非法引用均先拒绝。
- 重叠、透明/隐藏Axes patch、Figure文字穿插、相同zorder稳定顺序；不能跨view按图元全局排序。
- 空clip、部分越界、全越界、零尺寸、DPI 100%/150%/200%；非法巨大target提前typed error。
- 同一几何双相机实例：binding offset与投影scratch不相互覆盖。

### 必须真实GPU验证

- sample1与sample4：2D×4、3D×2、2D+3D、3D+2D+3D至少四种组合。
- 两个3D使用不同投影/视角与相同深度区间，第二个不得受第一个depth污染；互换Axes顺序验证重叠颜色语义。
- 各view背景、文字、边缘clip与越界装饰；空场景恢复背景；最终resolve保持此前已验证颜色/alpha契约。
- 静态frame零源几何上传；只转动A相机，B的源几何/相机/排序不更新；只改二维线不重建3D mesh。
- 在最后一个view注入prepare/encode失败，上一同target成功帧像素和已发布revision保持；恢复后结果与cold构建一致。
- text压力、上传池压力、Surface unavailable、target resize、device loss与关闭分别验证；不把所有情况统一吞成重试。

### Python与真实窗口验收

- 普通`fig.add_subplot(..., projection='3d')`和二维subplot同一Figure，不增加专用教案API。
- GridSpec/mosaic在声明支持域内组合；动态隐藏/删除/重加、Axes类型替换、共享二维轴与独立三维相机。
- 一个窗口：拖动3D相机、二维更新回调、scroll、resize、DPI变化、release末态、空闲零提交、close一次。
- 双圆锥＋二维正交截线是强制应用验收；还需双3D相机和重叠Axes测试，防止对单一示例过拟合。
- 按既有隔离入口回归；Python全目录混合Agg/GX发现入口与Rust历史路径失败另有账本，不能把旧入口失败隐藏在新能力总通过中。

### 长期能力成立的退出标准

1. 组合数量和类型变化仅改变描述集合，无业务组合特判。
2. 旧二维/单三维与新混合场景共享一个协调者。
3. native层已有独立于Matplotlib的混合视图验收。
4. 完整失败/恢复、资源在途、颜色/深度、官方事件语义有证据。
5. 无CPU readback/Agg贴图、无强制等待、无多窗口替代。
6. 性能按固定场景分别报告CPU/GPU阶段；独立代码审查和跨设备结果完成前不标稳定发布。

## 11. 待验证风险与下一步决策

- **借用与所有权**：多资源prepare结果需跨pass有效；Rust参与者拆分是否可以借用既有renderer字段，要在native原型中验证，不能提前声称只需包装。
- **共享文字与上传**：目前不同路径各自prepare/finish；统一后的FrameToken、label namespace和abort覆盖范围需逐项审计。
- **颜色协议**：Figure和legacy ordered路线有实际差异，须防止double-decode或alpha二次乘算。初始迁移不合并色彩数学。
- **深度scratch和MSAA带宽**：全target深度多次Clear具备清晰语义，性能尚未测量；后续可在同一协议下优化scratch或layer，不能以未测收益选型。
- **任意重叠与布局引擎**：当前理论计划支持有序重叠；复杂自动布局和嵌套关系需独立profile，不能从GridSpec静态布局外推。
- **事务强度**：queue写入、submit后错误与同target失败恢复要分别定义；现有SceneDelta无法独自证明整Figure原子发布。

建议评审先确认三项：统一有序视图协议、共享颜色＋独立depth epoch、单帧提交与revision发布边界。确认后再编写实施计划与失败测试；本报告本身不表示功能已完成。

## 12. 调查阶段修改与未做事项

本轮新增本报告和最小复现证据。未修改Python frontend、Rust bridge、GPU renderer或圆锥实验；未安装/下载工具；未执行远程推送或创建Git提交。报告中的新类型、模块与流程均明确为提议。

## 13. 实施账本：CPU 协议基础

已实现 `src-core/gx-engine/src/render/chart/composition/`，通过现有 chart 模块导出。它借用类型化二维/三维 payload，验证 schema、owner、slot generation、live registry、绘制节点、target generation、sample count、显式预算及背景颜色。隐藏视图保留在 live registry；active view 必须在 painter order 中恰好出现一次。编译结果只读，无资源发布权限。

`types.rs` 管请求、身份、目标契约与错误；`plan.rs` 管完整快照校验、连续空间裁剪、整数 scissor 和有序 depth epoch；`mod.rs` 只声明与导出。依赖方向为 adapter payload → composition → 后续 backend。最大产品文件为 `types.rs`，低于 300 行。模块不依赖 Python、wgpu 或实验目录；沿用现有 `render/chart` 的 GPU/text 可见性条件。正常帧新增工作为 O(live views + nodes) 元数据校验与有界临时分配，源几何扫描、上传、GPU 分配、提交、等待和读回均为零。

迁入前在独立 Rust 实验运行 Release workload；随后移动同一实现进入内核，实验直接编译产品源码，重新测量。最终测量入口：

```powershell
cargo run --release --offline --manifest-path experiments/mixed-axes-plan/Cargo.toml
```

完整记录见 [源码与程序身份清单](mixed-axes-data/cpu-plan-manifest.json) 和 [逐样本结果](mixed-axes-data/cpu-plan-raw.jsonl)。0、1、2、4、16、256、4096 个视图，sample1/sample4 元数据，静态、顺序交换、viewport 更新、全裁剪四种负载，共 168 个 case；每个 case 50 次预热、300 次测量，三轮交替升降规模。端点只含 `compile`；输入构造、变更、析构和正确性 guards 在计时之外。sample count 在这里是目标元数据，未调用 GPU。

| 静态、sample1 | 三轮 p50（µs） | 三轮 p95（µs） |
| --- | --- | --- |
| 4 views | 0.8 / 0.6 / 0.5 | 1.5 / 0.7 / 0.5 |
| 256 views | 38.9 / 23.6 / 23.0 | 46.0 / 25.3 / 24.2 |
| 4096 views | 478.4 / 388.9 / 418.0 | 785.1 / 548.3 / 619.9 |

这组数据刻画 CPU 元数据成本，存在轮间波动；没有旧路径的等价 mixed-view baseline，未宣称加速，也未用此替代整帧性能闸门。性能驱动在计时外校验了顺序、共享源 payload 的独立 depth epoch、viewport 保持、空/越界/零面积裁剪、隐藏 registry，以及 foreign/stale/duplicate identity、missing node、非法 target/background、预算超限的拒绝行为。这些校验覆盖 CPU 协议，不能证明相机 GPU binding 或实际 depth 附件已经隔离。

CPU 阶段已通过 `cargo check --offline --locked -p matplotlib-gx-core --features gpu,text`、性能驱动 `cargo clippy ... -- -D warnings`。未启动通用测试套件。该阶段结束时旧入口仍分别提交二维与三维帧；后续迁移见第 14 节。

退出项仍待完成：native prepare/encode participant 拆分、单一 CompositionCoordinator、共享颜色与独立 depth scratch、事务化上传与文字命名空间、旧入口 wrapper 迁移、Python Axes registry 与标准 API、强制 GPU/失败恢复/真实窗口矩阵、双圆锥应用、整帧 CPU/GPU 性能、独立审查和跨设备结果。目标保持 active，尚未形成完整功能合入提交。

## 14. 实施账本：统一 native 帧候选

新增 `backends/composition/`。原二维 Figure draw、Figure Surface 和 managed 单三维入口均委托同一 transaction，清屏、上传、submit 及 publication 逻辑集中；Surface acquire/present 也只有一个 Figure 实现。原 `offscreen/figure.rs` 的 graphics 编码迁到 `composition/encode.rs`，资源 preflight/coverage 辅助文件随职责迁移。单三维 `scene3d/frame.rs` 现在只构造一个 scene 节点及全局 text 节点。

`FigurePrimitive::Scene3d(index)` 在普通图元之间保持 painter order。每个 native scene 的 camera uniform、投影输出和 scatter 排序独立；Figure 只保留一张可复用 depth scratch。各 scene Load 颜色并开启新的 depth epoch。末尾普通 chunk 可直接 resolve；末尾为 scene 时补一个最终 resolve pass。整张 Figure 颜色 Clear 一次、Queue submit 一次。普通 draw 无 wait、readback 或 timestamp。

相机与排序数据复用现有 FrameUploads pool 和 token，新增 frame-local span 的取消契约：它们不执行即时 queue write，失败时从 recovery 中丢弃；原驻留 source 数据的 recovery 行为保留。超过共享单 staging slot 预算显式拒绝；临时 staging 准入失败返回 FrameBusy。`Scene3dBatch` 保留替换/退休对象及 resize adapter，失败时统一恢复，成功 submit 后才发布 camera stamp。scatter 在取消后使索引缓存失效，保证相同相机重试仍补传必要索引。

文件职责与边界见 [native 模块说明](../src-core/gx-engine/src/render/backends/composition/README.md)。新增最大协调文件 `transaction.rs` 为 501 物理行，保持所有参与者共同的 prepare/commit/abort 账本；graphics 编码 373 行、scene participant 约 280 行，已分离独立变化的职责。没有新增通用上传池或图元算法副本。

### 实测范围

Intel Iris Xe，DX12，driver 31.0.101.4502，256×256，sample1/sample4：2D×4、3D×2、2D+3D、3D+2D+3D、3D×4。每个三维视图包含 32×32 cell mesh、1024 点线、128 circles；每个视图有独立全局 label。静态、仅转动 A 相机、仅更新二维线样式三个模式，三轮交替顺序。90 个 case，每个 10 次预热及 100 个无探针 CPU/completion 样本；另取 20 个 GPU timestamp 样本，query resolve/map 与正常 draw 隔离。

固定 `3D+2D+3D` 场景的三轮 p50 如下，全部逐轮 p95 与原始样本保留在附件。CPU 端点包含 native 请求构造和 draw/submit，completion wait 单列；GPU 区间包含上传/compute/graphics/resolve。GPU 区间不能与包含它的 completion wait 相加。

| samples / 模式 | 三轮 CPU p50（ms） | 三轮 GPU p50（ms） |
| --- | --- | --- |
| 1 / static | 1.722 / 1.642 / 1.276 | 0.220 / 0.262 / 0.179 |
| 1 / camera A | 2.026 / 2.100 / 1.334 | 0.424 / 0.296 / 0.320 |
| 4 / static | 1.802 / 1.436 / 2.391 | 0.216 / 0.270 / 0.369 |
| 4 / camera A | 1.784 / 1.067 / 2.592 | 0.296 / 0.298 / 0.308 |

性能运行 exit 0，矩阵完整。计时外 guards 已验证中心像素、不同投影/视角、重叠 Axes 顺序交换、三维静态零 source/camera/sort 上传、仅 A 相机更新不触及 B、二维样式更新不重建三维 mesh、最后一 view 的 prepare 失败、空 Figure 恢复背景、重复 view 引用拒绝，以及单三维兼容入口与统一入口逐字节相同。

独立 hooks build（不进入无探针性能样本）在末 scene 完成 graphics encode 后拒绝，以及在共享 staging 准入处模拟拒绝。两种 sample count 均保持旧帧像素，恢复后与 cold 构建逐字节一致。该准入注入覆盖 Parked 分支，尚未证明自然显存耗尽或 text atlas 压力。

证据：[源码/程序/命令清单](mixed-axes-data/native-frame-manifest.json)、[全部原始样本](mixed-axes-data/native-frame-raw.jsonl)、[逐轮摘要](mixed-axes-data/native-frame-summary.json)、[实际运行日志](mixed-axes-data/native-frame-run.log)、[拒绝与恢复日志](mixed-axes-data/native-frame-refusals.log)、[sample4 像素产物](mixed-axes-data/sample4-3d-2d-3d.png)。复现入口与端点定义见 [实验说明](../experiments/mixed-axes-gpu/README.md)。

### 检查与剩余闸门

core 的 gpu+text、完整图元 feature 组合和 Python window bridge 均编译通过。性能驱动 Clippy `-D warnings` 通过；core library Clippy 完成，保留 34 条既有警告，日志已归档。本次改动文件的定向 rustfmt 通过；仓库级 `cargo fmt --all -- --check` 仍报告其他已有文件格式差异，未扩散修改。未启动通用测试套件。

这组数据属于 native 候选筛查，有明显 CPU 及轮间波动；没有旧单视图路径的配对 baseline，不声明加速或完整性能验收通过。CPU FramePlan 尚未与 frontend registry/native owner generation 接通。Python 仍保留原整 Figure 二选一路由，用户标准 API 的混排限制尚未解除。

后续必须完成 Python snapshot/registry 与 native bridge、真实单窗口/双圆锥应用、DPI/resize/动态增删与官方事件矩阵、自然资源压力/Surface/device-loss 覆盖、旧路径配对性能和最终整体性能。独立审查与跨设备结果完成前不标稳定发布；当前未创建功能合入提交，目标保持 active。

## 15. Python 接通与 5 ms 闸门进展（2026-12-02）

第 14 节末尾描述的是当时的 native 阶段。当前工作树已接通 Figure-owned
AxesRegistry、逐视图 Python snapshot、Rust composition decode 和统一事务。
二维、三维混排共用一次提交；隐藏视图保留身份与几何，删除后的 slot 递增
generation。Python 性能 workload 已覆盖动态增删、隐藏后修改几何、共享二维
范围、DPI 改变、旧 generation 拒绝、末 scene 失败保留旧画面和旧单视图 clip。
这些 guards 不能替代真实窗口、资源压力和跨设备验收，当前仍未合入。

用户追加的性能要求是观察到的稳态帧在 5 ms 内，必须同时报告 p50/p95/max
和超时帧数。当前结果未达标。Python 字体、刻度布局重复计算和底层调用尖峰
同时存在，底层调用时间包含 bridge/driver CPU 工作，不能解释成 GPU 时间。

### 字体高度的复用

Matplotlib 3.11.2 的 Text._get_layout 提供字体高度 hook，GX 此前未实现。
官方 fallback 在每段文字布局时查找字体并读取 SFNT 表。MetricsRenderer 现按
绑定字体保存 OS/2 或 hhea 的原始高度单位，逐次应用字号和 DPI，文字行距、
对齐和旋转仍由官方布局计算。缓存随 renderer 生命周期释放，无全局状态或
跨 Artist stale 状态猜测。108 组 DPI/字号/行距/旋转画面与官方 fallback
逐像素相同；字号和 DPI 改变使用同一组可变对象验证。

独立三轮交替 A/B 使用相同 native 二进制，Python 包仅 metrics.py 有差异。
每轮每例 5 次热身、10 个普通 draw 样本；每个进程另执行生命周期 guards。
15 组 A/B 最终画面均逐像素相同。四个二维子图的三轮 p50：

| 版本 | 第 1 轮（ms） | 第 2 轮（ms） | 第 3 轮（ms） | 超过 5 ms |
| --- | --- | --- | --- | --- |
| A：原字体高度查询 | 15.753 | 16.269 | 14.769 | 30 / 30 |
| B：复用字体高度单位 | 11.703 | 11.268 | 10.994 | 30 / 30 |

该例三轮 p50 分别降低约 25.7%、30.7%、25.6%。B 的 p95 为
12.822 / 11.452 / 12.115 ms，max 为 13.054 / 11.480 / 12.178 ms。
因此这项优化有效，但距离 5 ms 仍有缺口，且混排与纯三维的尾延迟仍波动。
例如 B 的同一混排帧：17.0931 ms Python 准备 +18.7243 ms 底层调用
+0.1181 ms 其他 =35.9355 ms。此批旧计时字段的底层调用还包含短暂的
Python commit；当前源码已将 commit 独立计时，后续运行需使用新构建。

证据：[原始逐帧 A/B](mixed-axes-data/font-height-paired-raw.json)、
[每轮 p50/p95/max 与超时帧数](mixed-axes-data/font-height-summary.json)、
[包与 native 哈希](mixed-axes-data/font-height-manifest.json)、
[108 组像素对比](mixed-axes-data/font-height-pixel-guards.log)、
[执行日志](mixed-axes-data/font-height-paired.log)。最初一批配对运行与诊断进程
发生重叠，已排除其性能数据；上述附件全部取后续顺序执行的独立配对。

剩余工作包含按依赖失效的刻度/布局复用、底层 poll/prepare/encode/submit
分项归因、完整范围的性能复验，以及第 14 节所列窗口和资源生命周期闸门。
本节的字体优化结果只证明对应组件收益，不代表整体性能通过。
