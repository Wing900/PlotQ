# 渲染调度实验计划：深度去重直绘、共享资源与独立验证

日期：2026-11-13。状态：PLANNED，尚未执行。本文件是下一轮工作的权威设计与实验步骤；临时任务书位于 `tmp/render-scheduling-experiments/`。用户自行安排工兵，主代理负责最终审查，不自动派发。

## 1. 当前基线、目标与范围

代码基线：`be8e23574f258230c84a8d76033fe5fa893d27a4`。该提交保存现有实验性产品，未宣称全部验收通过。准备好的源码归档、文件清单与哈希在 `output/2026-11-13/scheduling-experiment-baseline/`。所有工兵使用此版本的独立副本，禁止实验过程中指向持续变化的产品目录。

已知规模证据见 [规模报告](../reports/2026-11-13-artist-scaling-a.md) 与 [主代理复核](../reports/2026-11-13-artist-scaling-review.md)：

- 2000条不透明短线：GX约5.46 ms，Agg约38.90 ms，单render pass。
- 2000条透明短线：GX约2066 ms，Agg约39.34 ms；实际顺序回退约4001个render pass。
- 5000条不透明线峰值RSS约1.26 GiB；透明帧触发4096 Artist上限。
- 全Artist AABB紧凑tile对短线可能有效，横跨画布的长曲线仍可能占全屏；全幅纵向Atlas没有解决大规模情形。

本轮先通过隔离实验决定下一条可扩展路线。用户补充授权：满足第13节条件后，可直接进入产品代码并做必要集成验证，无须重新派一轮实现任务；实验阶段产品只读，正式依赖、Baseline和验收标准不在自动修改范围内。保留现有线段/join/cap、Dash与Curve数学，不重新实现整套描边。

成功标准是同一支持语义下的正确性、规模增长、整帧时间和资源上界。减少pass、减少draw或单kernel更快都只是手段；不预设5000条线必须1 ms，也不把任何固定毫秒值当作数学极限。

## 2. 三个并行职责与最终决策权

| 工兵 | 独占目录 | 问题 | 不负责 |
|---|---|---|---|
| A：深度去重 | `tmp/render-scheduling-experiments/depth-a/` | MSAA逐采样深度去重能否直接完成有序透明绘制 | arena重构、跨Artist单draw、正式阈值 |
| B：共享资源 | `tmp/render-scheduling-experiments/arena-b/` | 独立buffer/bind group与逐对象上传能否改为共享arena和明确描述符 | 新透明算法、修改A副本 |
| C：独立验证 | `tmp/render-scheduling-experiments/validation-c/` | 独立数值oracle、相同输入、Agg对照、图像与规模结果是否可信 | 修改候选算法、批准正式Baseline |

先用多draw验证深度算法，再单独验证arena，最后才组合。实验阶段不修改产品或他人的副本；达到第13节条件后按独占边界产品化。C先冻结最小schema/场景，A/B确认字段后消费；若候选接口不一致，通过各自driver适配，避免互相修改。

## 3. 核心假设与判定

| ID | 假设 | 直接证据 | 否定或暂停条件 |
|---|---|---|---|
| H1 | 恒定Artist颜色/alpha、MSAA二值覆盖下，同深度LESS可去除同Artist重复覆盖 | 独立sample-mask oracle、自交/连接/多run图像 | 自交变深、丢色、顺序错误或要求改变几何公式 |
| H2 | 逐采样混合可接受，且相对旧resolve-before-blend的差异可解释 | 解析反例、旧路径/新路径/Agg三方图像 | 全覆盖内部错误、非边缘异常或颜色域改变 |
| H3 | 深度路线消除逐Artist全幅coverage的规模成本 | 500/2000/5000短线与长线，实际pass/资源计数 | 隐藏逐Artistclear/resolve或相同规模仍频繁退路 |
| H4 | 共享arena可降低对象资源数、复制调用和RSS | 同一个绘制算法下独立buffer对arena的A/B | 只移动成本、在途覆写、RSS无改善或更多同步 |
| H5 | 命令合批还有进一步价值 | 后续同算法、同资源布局的有序批次对照 | 为合批重排透明层或无法隔离变量 |

H1–H4先做；H5作为条件后续，不要求首轮做到单draw。任何未测假设保持未验证，失败实验同样交付。

## 4. 路线A：深度去重透明直绘

### 4.1 支持边界

首版仅二维屏幕线条/路径：同一Artist所有primitive使用相同颜色和alpha、相同合成规则；AA来自MSAA4二值sample覆盖。当前coverage shader符合这个前提。

不纳入首轮：连续fragment coverage alpha、alpha-to-coverage、逐点颜色/alpha、渐变、纹理透明度、效果滤镜、混用真实三维深度或未知自定义coverage实现。保持显式能力边界，未支持的整帧走既有路径或明确拒绝；首轮不任意拼接新旧路径以免打乱顺序。

### 4.2 最小执行结构

```text
现有prepare与必要的Dash/Curve compute
    ↓
一个render pass：
  clear颜色到原背景，clear depth到1
  按确定画家顺序绘制Artist
  该Artist所有segment/join/cap连续完成，再处理下一Artist
    ↓
MSAA4颜色一次resolve，得到scene
```

颜色目标：多采样 `Rgba8Unorm`，存储预乘的编码域颜色，维持现有C04颜色约定；resolve到同格式单采样scene。深度目标：同尺寸、同MSAA4的 `Depth32Float`，DepthCompare=Less、DepthWrite=true，depth bias为0。不将目标替换成sRGB混合，也不把线条uniform的颜色未经核对直接视为最终LayerPaint颜色。

深度存储固定随画布大小增长：640×480×4×4 B约4.69 MiB；MSAA RGBA8颜色与其单采样resolve合计约5.86 MiB，合计约10.55 MiB，另计几何/上传资源。数字仅为逻辑预算估算，真实RSS/显存需观测；不称其零开销。

### 4.3 排序与深度编码

- 使用按zorder和稳定插入顺序排序后的rank，稳定Artist ID不直接充当深度。
- 建议实验深度槽上界65536：`z = 1 - (rank + 1) / 65536`，rank有效范围0..65535；用f32明确实现并检查唯一性。所有顶点w=1，同一Artist所有primitive深度相同。
- 深度clear=1，第一层必须严格通过；相同rank再次覆盖同一sample严格失败；后层深度更小并继续Source-over。
- 不重用rank、不在同一帧中途清depth；超上界必须明确处理。
- 严格保持每Artist完整primitive顺序。禁止“所有Artist的segment先画、所有join后画”；这种重排会使后层深度挡住前层迟到的join。
- 不写frag_depth，不改变已有x/y、三角形、cap/join公式；仅通过窄接口传递rank、已解析颜色和alpha。

旧CompositePlan的4096上限属于旧合成路径。实验可建立独立的有界调度入口覆盖5000，不修改产品全局上限，不删除输入合法性/数量/容量检查；报告所有路径的真实拒绝边界。

### 4.4 第一阶段刻意保留多draw

先用现有per-Artist资源和有序draw，只添加深度/颜色执行目标。这会保留CPU与独立buffer成本，便于单独测量透明执行路线。一个render pass不等于一个draw，更不等于整帧只有一个compute/render阶段。

如现有vertex uniform或ABI需要扩展，只在副本内实现，列出每个pipeline的layout一致性。不要悄悄把arena/instancing混入H1验证。

## 5. 路线B：共享GPU arena与描述符

先对opaque路径独立验证资源结构，避免与透明混合语义同时变化。

候选：共享point storage、run-id storage、per-Artist描述符/样式表；每Artist保存offset/count、anchor/view、样式与有效range。稳定ID映射到租约，公开模型语义保持原样。

步骤：

1. 记录当前N对应的buffer、bind group、GPU逻辑字节、CPU持有结构和RSS；不要把巨大RSS直接等同于全幅coverage。
2. 在副本建立明确allocator/range租约，实际占用与容量分开，增长有界；映射/写入由既有共享上传机制负责，不新建平行staging pool。
3. 首先保持draw数与顺序，仅把资源改为arena，隔离H4；点、run和样式通过offset正确寻址。
4. 数据不变时零无效上传；更新时合并合法的相邻dirty范围，记录upload调用、copy命令和真实字节，避免从N个小buffer变成同一大buffer的N次小上传而宣称已批量化。
5. 租约带身份/generation；在途frame仍引用的range不得覆写、释放或移作他用。准备、提交、取消、扩容和renderer关闭都有确定规则，不靠每帧全队列等待实现安全。
6. 同口径对照独立buffer与arena。若后续做instancing或间接批次，单独建立第二个A/B，且连续透明顺序不可重排。

优先利用现有描边数学。共享数据寻址与批次解码可以变化，segment/join/cap公式不复制改写。单draw和固定最少draw数都不作为本轮硬指标。

## 6. 独立oracle：明确新的透明语义

三类参考分开：

- 数学oracle：每sample的binary coverage union + 有序预乘Source-over + 最后平均。
- 当前GX：resolve coverage后按像素合成，用于量化语义差异和检查几何/裁剪。
- 官方Matplotlib 3.11.2/Agg：行为与画面参考，用于最终图表效果和性能对照。

新方案与旧GX/Agg不要求盲目逐字节相同，但每项差异必须区分几何错误、颜色域错误、采样/混合顺序差异。不得把现有单像素容差推广到所有图。

### 6.1 可手算的sample-mask用例

用独立微场景控制4个sample的mask；可以用独立诊断shader输出sample_mask，避免硬编码具体GPU采样位置。该shader只服务oracle，候选正常pipeline不依赖它。

- 同Artist的重复primitive，多次覆盖1111：只混一次。
- 同Artist先0011再0110：union=0111，交叠sample只混一次。
- 两个Artist均1111：按Source-over顺序混合两次。
- 两Artist分别0011和1100，alpha都0.5，红/蓝配白背景：理想逐sample结果RGB=(0.75,0.5,0.75)；旧coverage平均后混合为(0.75,0.5625,0.8125)。这是预期语义分歧，约16/255量级，并非自动判错。
- 相同sample上的红→蓝与蓝→红，结果必须分别匹配相应有序oracle。
- alpha=0、1、重复run、部分mask、空mask。

数值oracle先用精确可表示的二进制alpha验证；若采用RGBA16Float诊断目标隔离量化，必须明确它不参与正式性能比较。实际RGBA8目标存在每次存储/resolve的量化，分别解释其误差，不用高精度理想值冒充逐字节硬件结果。

负例至少包括：depth write关闭、LessEqual导致同层重复混合、跨Artist的segment/join重排、rank冲突或顺序反转。oracle必须能识别这些错误，避免比较器对所有候选都报通过。

### 6.2 几何与动态序列

验证self-cross、hairpin、重复点、多run、NaN断段、Butt/Square/Round、Miter/Bevel/Round、Dash、Curve和闭合接缝。先分项再混合；所有primitive使用同一个正确rank。

动态序列：static、数据更新、alpha更新、顺序变化、平移/缩放、resize、删除/重建、编码取消/重试；检查中间帧、非空和无旧帧。

边缘差异定位基于逐Artist的覆盖mask与边界，不能只取整张最终前景的外轮廓。全覆盖内部和空白/裁剪外的错误不能被全图平均指标掩盖。

## 7. 规模场景：短线与全跨度长线同等重要

主规模N=500/2000/5000，可加50作参照。所有场景预生成、固定随机种子/公式、同一输入文件；双方每帧实际处理相同数量和更新。禁止按N改变线宽、隐藏对象或减少效果。

| 场景 | 几何 | 要暴露的问题 |
|---|---|---|
| Short | 每Artist 2点，固定长度短线 | 对象、资源、命令固定成本 |
| LongSin | 每Artist 128点，横跨整个画布的sin/折线，固定幅度与相位规则 | 全Artist AABB接近全屏、长线扩展 |
| Cross | 横线/斜线/曲线相互交叉，含亚像素偏移 | 多Artist边缘与顺序 |
| Self | 单Artist多次折返/自交 | union、深度去重 |
| DenseOverlap | 多Artist同区域高交叠，alpha固定 | fill/overdraw的必要工作与混合语义 |

首轮Short与LongSin都测static/data-update，透明alpha=0.5；opaque作资源实验控制。640×480、100 DPI、2 pt、MSAA4、原颜色/背景域。最小正确性场景可用小尺寸；额外分辨率/alpha扫参先列待测，避免范围膨胀。

GPU支持色彩深度目标的格式/MSAA能力必须实际核对。不以GPU名称推断全部feature可用。

## 8. 计时、资源与可视化协议

- 基准Agg锁定3.11.2，屏幕点使用正确IdentityTransform；先出图确认参考侧有效，防止再次出现空图快基线。
- 主端点：update（若有）→本次render-target submission完成；Agg canvas.draw返回；双方计时内无像素读回、PNG、文件I/O、输入生成或进程启动。
- 输入状态A/B真正交替，两个状态内容不同；不要重复设置同一alt数组却称为几何动画。setter/commit、必要复制与上传计入update。
- 至少三轮交替用于筛选，选中候选再做五轮确认；建议3帧预热+20测量，双方相同。保留全部帧，报告逐轮p50/p95，更新帧和静态帧分类预先定义。
- 正确性、无探针测速、计数/归因探针分开。正常显示不增加阻塞等待；此处completion等待属于benchmark端点。
- 各路径记录Artist/点数、实际draw/dispatch/render-compute pass/resolve/submit、上传调用/字节/copy、资源数量/容量/RSS和实际退路。旧路径失败/rejected保持原状态，不补0。
- CPU prepare/提交与wait可使用既有计数；本轮不要求全面GPU profiler。wait包含GPU/排队/完成通知，不与GPU区间叠加，也不直接当作纯GPU耗时。
- 设置安全停止条件：单帧超10秒、进程RSS持续超过2 GiB或设备错误时保存现有证据并停止该用例；此为实验保护，不是产品性能预算。根据机器实际余量可更保守并在run.json记录。

GPU采样全局串行：共享锁 `tmp/performance-investigation-tasks/gpu-benchmark.lock`，原子新建，标任务/PID/时间，持有者释放；不删除他人锁。采样期间其他工兵暂停编译与GPU工作，可以阅读或整理材料。计划顺序为A微场景 → B资源控制 → C候选规模采样，时段由工兵协调登记。

可视化必须包含：耗时随N增长、Agg/GX速度比（1倍参考线）、pass/draw/资源数量增长、上传与RSS、Short/LongSin分面、实际画面/差图。保留每轮点和未运行/rejected标记。导出PNG/SVG及CSV/JSON，提供本地相对资源 `visualization/index.html`；作图在测量完成后运行，无需网络或服务。

## 9. 阶段与停止条件

| 阶段 | 工作与负责人 | 放行依据 |
|---|---|---|
| S0 基线冻结 | 主代理已完成，C核对manifest | 固定提交、归档与哈希、已知问题清单 |
| S1 语义与接口 | C定义独立oracle和输入；A/B确认 | schema、数值样例、支持边界、独占目录明确 |
| S2 分离原型 | A多draw单pass；B相同算法arena | 单独正确性、资源边界、原始对照；不混合变量 |
| S3 规模对照 | C调用固定候选二进制 | Short/LongSin 500/2000/5000、相同Agg输入、真实路径 |
| S4 条件产品化与组合 | A为集成owner，B提供arena，C独立验证 | 达到第13节条件，先保留独立开关再组合，逐次验证 |
| S5 产品交付审查 | 主代理复审 | 最终产品回归/图像/资源/性能及支持范围；正式accepted单独判断 |

A/B/C各先做90分钟timebox，记录绝对截止时间，到点交付已完成项；等待GPU或依赖时不无限延长。C首轮可只交oracle/schema与旧基线，候选到达后下一轮完成规模验证。失败/资源超限也应有清楚结论。

任何语义错误先停止性能结论；发现候选需要重写描边公式、突破内存预算或引入全局同步才能正确，交付原因，不自行扩大范围。新的逐sample抗锯齿兼容结论由主代理和用户基于图像确认，工兵不自行冻结正式阈值。

## 10. 空间分块作为备选路线

若深度方案在支持范围或画面契约上不适合，再考虑固定屏幕网格（例如32×32，尺寸为待测参数），以 `(Artist ID, Tile ID)` 为coverage并集单位：同Artist同格的全部primitive先union，之后只合成一次。

必须保留原始join/cap，不在人工切块边界生成新端帽；tile scissor半开区间避免边缘重复混合。长线通过几何/binning列表只引用经过的格子，单Artist大AABB不能直接代表占用。页按预算复用，合成仍按Artist顺序，不能按tile任意重排透明层。

这条路线保留旧resolve-before-blend语义的潜力更强，但引入binning、列表容量、重复引用、跨页顺序和缓存失效成本。当前只记录设计，不派第四人提前实现；深度实验结果不适合时再决定投入。

## 11. 文件、交接与授权

用户自行派发工兵。允许编写和运行本计划的隔离实验、benchmark、图像/资源验证及直接相关定向测试；满足第13节后允许产品化。不授权无关全量测试。主代理本轮只整理文件和写计划，未运行上述验证。

工兵不创建worktree、不启动其他助手、不commit/push，不清理其他任务材料。独立target分别位于 `output/build/render-scheduling/{depth-a,arena-b,validation-c}/`。

每人证据：`output/<实际日期>/<唯一时间>-scheduling-<角色>/`，保留环境、源码/程序/输入/lock身份、命令/退出码、全部样本、图像和必要源码快照。最终报告：`reports/<实际日期>-scheduling-<角色>.md`。tmp代码不能成为唯一的复现来源。

交接逐项写：采用/否定的假设、真实可执行入口及参数、支持与拒绝范围、文件清单、数据与图像、资源上界、未运行项及停止原因。不得把临时原型称为已上线或正式PASS。

## 12. 技术参考

- 现有参考源码：Matplotlib/AGG行为与绘图数学、pygfx几何执行思路；保持许可证与来源记录。
- WebGPU深度状态与格式能力：https://www.w3.org/TR/webgpu/#depth-stencil-state 、https://www.w3.org/TR/webgpu/#texture-format-caps
- 颜色混合域：https://learn.microsoft.com/en-us/windows/win32/direct3d11/d3d10-graphics-programming-guide-output-merger-stage
- 固定功能rasterization order的参考：https://docs.vulkan.org/spec/latest/chapters/primsrast.html#primsrast-order

规范支持机制和约束；本机DX12执行、图像与性能由实验验证。该实验使用合成顺序深度，不替代C09真实相机/投影与兼容排序计划。


## 13. 补充授权：实验达标后直接产品化

用户同意实验结果好时，由同一批工兵继续进入产品代码。以下条件决定是否进入，不以“看起来不错”或单个最好样本代替证据：

1. 支持范围内的独立oracle、负例、自交/顺序/clip和动态图像通过；新逐sample混合差异有解释，未支持能力显式处理。重要画质/兼容性权衡交审，不自行放宽正式标准。
2. Short与LongSin目标规模的整帧收益可重复，超出实测噪声；不得只凭pass数、单kernel或一轮成绩晋升。p95和其他场景的显著退化、额外内存代价明确交审；证据不足留在实验阶段。
3. 资源计数、容量上界、在途租约、扩容/删除/取消/重试和安全退路有直接证据；不靠额外正常帧阻塞或静默降画质换取收益。
4. A/B各自达标、C独立核对后，可以开始产品化；若只有一路达标，就只晋升该路，另一条继续实验，不强行组合。

### 13.1 产品写入所有权

- **A：集成owner。** 负责新有序MSAA透明策略模块及所有必要现有文件接线，包括render入口、LineRenderer、pipeline/shader ABI、提交与策略选择。新目录名称先记录职责表；原描边数学保持不变。A独占现有共享文件的写入与公共接口协调，不覆盖B模块。
- **B：共享arena owner。** 负责独立 `render/buffer_arena/`（若现有职责可容纳，先说明替代路径）的分配、租约、描述符与相关私有实现。需要修改现有line/resources、renderer、WGSL绑定、render/mod.rs或公共配置时，将精确改动交给A集成；B不并发写这些文件，不创建第二套staging上传系统。
- **C：验证owner。** 可将稳定的独立用例/fixtures晋升到独占的 `tests/unit/scheduling/`、`tests/fixtures/scheduling/` 和必要独立实验驱动；公共Cargo target注册、共享测试入口等接线交A。C不修改候选算法，不批准Baseline/正式阈值，不同时覆盖公共README。
- 共享签名、ABI和文件owner先记录到任务共享契约。若更合适的目录设计出现，三人先明确唯一owner和依赖方向；不能各自迁移同一文件。

### 13.2 接入与复验

- 保留当前路径作对照/退路；新增采样混合策略保留明确实验性能力与选择入口，避免把有限支持隐式推广到所有Artist或三维。
- 先分别接入深度策略与arena，保留独立选择，按相同输入重测；之后再组合，使回归能定位。组合后仍需验证透明顺序与在途数据安全。
- 进入产品后跑直接相关Debug协议/状态与GPU回归、fmt/check/严格clippy。正式静态检查若被基线既有问题挡住，记录准确范围，交唯一owner处理，不写全绿。
- 最终产品实现重新完成同口径整帧A/B、动态图像、资源与必要Surface smoke，原型成绩不继承成产品成绩。
- 新实现不复现收益或发现正确性问题时，关闭该新策略并保留证据；仅撤销自己本轮修改，不恢复整文件覆盖他人工作。

达到条件即可以继续做，无须为正常的已授权接线再次请求许可。正式依赖、公共行为范围或关键画质取舍超出本计划时交主代理；不把自动产品化等同于正式验收PASS。

不自动commit/push或发布。工兵交付最终diff、文件owner、独立/组合结果、原始证据、已知问题，主代理统一审查与版本整理。原90分钟timebox仍是首轮检查点；产品化是后续阶段，继续前给用户记录预计时间与验证范围，不自行无限延长。

## 14. 第三轮产品接入与主审收尾

深度透明路线在 `render/depth/`，共享存储在 `render/buffer_arena/`，主机适配分别在 `offscreen/depth.rs`、`surface/depth_route.rs`。device/queue 和描边算法保持复用。深度策略经 `experimental-depth` 启用；与旧透明策略同构选择需同时启用 `experimental-composite`。默认策略保留 Composite，arena 经显式构造开关选择。

帧提交边界统一为 `LineRenderer::commit_submission(queue, plan)`：先核验 owner，再确认 compute/upload，最后注册 arena 的队列完成通知。内部入口使用对应 validated 方法，避免逐入口遗漏通知。prepare/encode 与 submit/abort 保持独立，禁止把未提交帧计为 GPU 已完成。

共享 solid uniform 为80字节：旧64字节字段后追加 `point_base: u32` 与12字节 padding。arena uniform slot 为256字节，independent offset=0；storage通过 point_base 索引。Dash保持独立layout，Curve保持独立buffer。后端迁移和buffer身份变化必须使驻留数据/参数失效，即使模型 revision 未变化。

Atlas要求 `CoverageGeometry::supports_atlas()` 显式 opt-in；默认false，legacy或混合不支持源安全回退。深度 resolve 同时声明 render attachment、texture binding 和诊断copy用途，窗口显示无需读回。

第三轮C的修复前产品测量：5000透明短线arena约19 ms，长线约47 ms；这些是已有观察值。主审收尾后仅执行构建/静态检查，新GPU回归、窗口resize及同构测速尚未运行，保持experimental。细节、命令和未运行项见 [产品收尾记录](../reports/2026-11-13-scheduling-product-closure.md)。

下一项：短线instancing合批，保持输入、MSAA4和画家顺序，分别记录CPU编码、GPU执行、draw/绑定数及整帧成本。4–8 ms属于挑战目标，正式结论由修复后冻结源码的实验决定。资源回收、显示和画质验证须在用户明确授权后运行；不将本节视作启动测试指令。
