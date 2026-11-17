# GX-T：增量坐标轴布局与高性能文字系统

日期：2026-11-15。来源：用户本轮GX-T开发任务书；本文补齐项目落点、阶段接口、依赖预检和可执行交接。当前状态：SPECIFIED / dependency preflight completed，T1–T6均未开始产品实现。

## 阶段状态（2026-11-17）

本表是当前阶段口径；第 4–9 节的原始规格保留为历史与验收定义，不随本表改写。状态只描述证据覆盖到的范围，未运行项一律 `NOT_RUN`。

| 阶段 | 状态 | 已落地 | 缺口 | 来源 |
|---|---|---|---|---|
| T1 测量与整形 | IMPLEMENTED / 定向契约 PASS | `text/` 服务、固定字体 manifest、`(text, StyleKey)` 缓存键、advance/ink/baseline 度量 | 字形 ink 与 Matplotlib 未 hint 轮廓存在一像素量级差异（见收尾报告） | [报告](../reports/2026-11-15-gx-t1-text.md)、`tests/unit/gx_t1_text.rs`、[收尾报告](../reports/2026-11-17-c05-c06-closure.md) |
| T2 增量轴布局 | IMPLEMENTED / 定向契约 PASS | 六状态独立 revision、失效表、三轮联合收敛、确定性降级、`ChartProductCache` | 0.3 ms 交互目标未测；resize/DPI 组合未出图 | [报告](../reports/2026-11-15-gx-t2-axis-layout-a.md)、`tests/unit/gx_t2_layout.rs`、[收尾报告](../reports/2026-11-17-c05-c06-closure.md) |
| T3 原版 glyphon 基线 | MEASURED (v3–v5) / 阶段闸门未闭合 | 冷/热帧、CPU 提交、GPU 完成、有界吞吐、深度路由单 submit、颜色检查 | R1.3 所需同端点纯曲线基线、标签规模扩展；Atlas 字节不可观察 | [基线报告](../reports/2026-11-15-gx-t3-glyphon-baseline.md)、`output/2026-11-15/gx-t3-glyphon-v5-run*` |
| T4 持久实例 | NOT_RUN | 稳定 Label ID 与 Shape 复用（C06 切片） | 持久 Glyph Instance、Label Transform 增量上传、Atlas 引用与在途安全；当前每帧仍执行 glyphon prepare | [恢复核对](../reports/2026-11-17-c05-c06-resumption-audit.md) |
| T5 数字快速路径 | NOT_RUN | 无 | 数字 glyph 预热与通用整形路径对照 | 本文第 8 节 |
| T6 Atlas 预算与淘汰 | NOT_RUN | 无 | CPU shape/raster 与 GPU Atlas 预算、淘汰与重入 | 本文第 9 节 |

C05/C06 基础切片的联合验收状态另见 [C05/C06 收尾报告](../reports/2026-11-17-c05-c06-closure.md)；T4–T6 分别独立维护，不随基础切片通过自动完成。

2026-11-17 收尾执行结果：组 1 CPU 契约 175 项全过，组 2 T3 GPU 31 项与 `gpu_image` 28 项通过，组 3 oracle 四步跑通且结论 `DIFF`（0 `structure_fail`，残余差异全部为 ink）。整体 `REVIEW_REQUIRED`。

## 1. 目标与阶段顺序

建设数字、拉丁文字、中文普通标签、旋转、DPI和亚像素文字基础设施。固定字体下刻度标签、轴名、标题先闭环，再支持数千个动态对象标签。基本路线为成熟整形服务、位图Glyph Atlas、增量布局、GX持久化实例。

严格依次交付 T1测量整形 → T2增量轴布局 → T3原版glyphon基线 → T4持久实例 → T5数字快速路径 → T6容量/淘汰策略。T4必须包含Atlas引用与在途安全基础，T6继续完善策略。公式排版、MSDF、GPU矢量字体和完整约束求解器不进入首版。

复用model/solve/axes/draw/render及已验证的上传/提交协议；locator、formatter和轴几何不重写。CPU f64是权威源，GPU读取仍使用既有anchor/local精度边界。文字接入不得使原有无文字场景漏画、变色或发生未解释的性能退化。

用户已明确要求本任务每阶段运行相关测试和可复现测量；该授权适用于GX-T定向测试、必要的原有曲线回归、图像和测速。不得扩展为无关全仓长测，不逐阶段重复索要同一授权。

## 2. 开工前检查与依赖

现有入口：`src-core/gx-engine/src/solve/axis/`、`solve/axes/`；默认核心无设备依赖；GPU由feature门控。当前C04仍为REVIEW_REQUIRED，现有dirty成果需保存并确认唯一写入者，不能reset/clean。

固定依赖：wgpu =30.0.1、glyphon =0.12.0、cosmic-text =0.19.0。孤立预检在 `tmp/gx-t-preflight/` 完成，cargo tree确认只有一个wgpu 30.0.1，glyphon与直接依赖共用它。正式接入保留根Cargo.lock，不以临时新lock替换；首次空lock解析会取到更新的wgpu内部组件，可能改变驱动基线。根lock中wgpu/core/hal/types原为30.0.1；新增文字依赖不能顺带升级它们。

T1先引入可选CPU文字feature；GPU文字/基线依赖按实际阶段开启，默认model/solve继续设备无关。建议feature名为text、gpu-text、glyphon-reference，最终名由T1接口审查确定，不能宣称已存在。运行cargo tree -d，并记录wgpu、cosmic-text、fontdb及栅格依赖实际解析版本；其他重复crate逐项解释。

## 3. 模块所有权与建议目录

```text
src-core/gx-engine/src/
├── text/                     字体/整形服务；CPU职责，隐藏第三方类型
│   ├── types.rs              TextMetrics、ShapedText、字体/布局键
│   ├── fonts.rs              固定字体数据库、fallback、font revision
│   ├── shape.rs              cosmic-text适配与归一化glyph序列
│   ├── cache.rs              bounded ShapeCache、命中/整形计数
│   └── metrics.rs            advance/ink/baseline约定与测量
├── solve/axes/layout/        T2扩展；保持既有axes求解器
│   ├── state.rs              六类独立派生状态/revision
│   ├── dependencies.rs       失效表
│   ├── margins.rs            四边边距、旋转bbox
│   ├── collision.rs          可见性与确定性降级
│   └── convergence.rs        最多三轮求解
└── render/text/
    ├── glyphon/              T3独立A路径适配；原版算法不改
    ├── store/                T4 label/glyph槽位与generation
    ├── instances/            持久实例、transform、dirty ranges
    ├── atlas/                slot→page/UV/generation与引用生命周期
    ├── pipeline/             GX文字绑定/混合/渲染管线
    └── shaders/              WGSL字形取样/变换
```

这是职责图，文件按实际实现创建，不提前生成空壳。字体/形状缓存、GPU实例、Atlas资源、布局状态各自只有一个所有者。solve/axes不持有FontSystem/wgpu；通过测量接口消费TextMetrics。第三方Buffer通过text内部适配层管理，对外用GX类型/句柄。单元测试按职责拆到tests/子模块，不堆进协调文件。

产品代码放src-core；实验驱动放experiments；正式契约放tests；临时命令放tmp/gx-t/；证据放output。参考源码固定crate版本或commit、记录license和NOTICE，禁止直接依赖移动的main/master身份。

## 4. T1：测量、整形与固定字体

统一服务拥有FontSystem、受控字体数据库、ShapeCache与栅格缓存。FontSystem只初始化一次；从明确数据库/fallback构造，测试禁止加载OS默认字体。固定拉丁和中文字体文件、fallback次序、SHA256、face index、字重和许可证；缺字体必须明确失败，不能跳过中文用例冒充通过。

字号只转换一次：physical_px = pt×DPI/72。现有GX display是左下角原点、+Y向上；glyphon像素布局是另一适配约定。明确GX文本基线局部坐标和边界adapter，字号DPI转换、Y翻转各只有一个入口。上升/下降的正负、旋转正方向、旋转pivot、单位写入types文档。

TextMetrics区分advance与ink bounds：前者决定推进/对齐，后者防裁切；空串/空白可以没有ink，但advance仍有定义。bearing、baseline、ascent/descent、行高不能混为同一高度。ink bounds说明是布局/轮廓界还是实际栅格界；实际亚像素分桶可能改变位图bearing，需单独记录。

ShapedText含归一化glyphs及metrics；通过Arc/稳定句柄共享，不在命中缓存时clone整个Vec。ShapeKey包含文本内容、字体配置/数据库revision、物理字号或等价DPI依赖、字重、features、语言、方向/整形方式、wrap/宽度/行高等实际布局参数。颜色、位置不进ShapeKey。缓存必须有限额并报告hit/miss/eviction；同文同参重复测量不得重新整形。

共享布局产物必须能同时供两条路径消费：保留受控cosmic Buffer/布局对象供glyphon TextArea使用，同时导出同一次布局的归一化glyph序列供GX后端。禁止A/B各自重新整形后声称布局相同。

T1验收：拉丁/中文/中英混排、AV kerning、Unicode负号/ASCII减号、小数点、空串/空白、baseline/advance/ink；重复测量零reshape，位置/颜色变化零reshape，DPI/字体数据库变化正确失效。交冷/热shape及metrics测量、字体manifest、cargo tree、API/测试和原始证据。

## 5. T2：增量坐标轴布局

保留现有locator/formatter/锚点求解。AxisLayoutCache拆为TickSet、FormattedLabels、TextMetrics、Margins/PlotRect、LabelPlacements、VisibilityMask；独立revision与显式依赖。单个全局dirty不得触发全部重算。

流程：窗口/视图 → locator → formatter →测量 →边距 →冲突 →最终PlotRect →既有轴几何/锚点。四边边距计入标签ink/bearing、轴名、标题、刻度长度、padding，以及科学计数/offset text。旋转bbox围绕约定pivot变换。

| 变化 | 必须更新/复用 |
|---|---|
| 稳定帧 | 全部复用，无layout/shape/upload |
| 曲线数据变化 | 固定范围下轴不更新；autoranging改变范围时才失效 |
| 平移 | 必要TickSet/锚点/冲突；相同字符串复用metrics |
| 缩放 | 刻度密度、格式与布局检查 |
| Resize | PlotRect、密度、锚点；字体物理字号不变时复用shape |
| 标签变长 | 对应shape/metrics及边距检查 |
| 字号/DPI | shape、glyph和layout按真实依赖失效 |
| 颜色 | 仅渲染数据 |
| 旋转 | bbox/锚点/transform，通常复用shape |

上一稳定布局为初值，最多三轮；同周期边距只增、密度只降。边距变化<0.5物理px且TickSet稳定时收敛。否则确定性降低密度/隐藏冲突标签，保证合法PlotRect；记录降级原因，禁止修改用户数据范围。交互中优先稳定边距，只在必要时扩张/临时隐藏；交互结束允许缩小。边距不变时不得重建整套布局。

刻度增量作为有闸门的可选优化：稳定逻辑值/步长索引作身份，不用数组下标；步长、formatter或offset上下文改变即失效。逐次与原locator完整结果A/B比对负值、端点浮点边界、科学计数、offset、反向范围。没有证据时保留原locator为权威结果。

T2验收：六状态计数、稳定帧0重算、无关曲线更新0轴重算；长中文/小窗口/90°/DPI/拖动缩放/offset text；最多三轮、确定性降级、数据范围不变。测普通轴交互，0.3ms为目标。

## 6. T3：原版glyphon基线

A路径为未修改glyphon 0.12.0；使用T1相同FontSystem/字体和同次布局产物。与曲线共享Device/Queue、目标、明确的层顺序；尽量合批，禁止逐标签开pass。先水平文字，固定字号/DPI/颜色/clip。

glyphon TextAtlas的bind group、mask/color atlas和grow入口属于私有实现；公开接口无法直接给GX自定义shader提供UV/slot/绑定。T3记录这一边界。T4默认由GX拥有Atlas适配/页表，复用成熟分配和栅格能力；若选择局部fork，先ADR记录最小改动、固定源码和license，禁止私有字段强转或绑定布局猜测。

A路径只冻结其支持范围；不把stock glyphon当作任意旋转基准。90°/任意角另建规范化字形+旋转的几何/像素契约及Agg参考，明确哪些比较属于水平A/B。

文字是连续coverage，独立采用与A一致的混合管线；禁止套用折线的同artist LESS深度去重。首版可冻结文字overlay层；若允许曲线/文字交错，按artist顺序分段提交，pipeline/clip成为batch barrier。记录直通/预乘alpha、颜色空间和采样约定。

T3必须实际交付原版prepare、shape/raster、Atlas上传、CPU编码/提交、GPU绘制、内存与冷/热缓存基线。公开API不能分离的阶段报告合并区间或采用独立观测构建，禁止猜测拆分比例。此阶段没有测量结果不得启动T4产品实现。

## 7. T4：GX持久实例及必要Atlas安全

GlyphInstance保存相对label的local_pos、size、atlas_slot、label_slot；LabelTransform保存origin、rotation(sin/cos约定)、color。GPU从label_slot取变换。稳定label句柄带generation，旧句柄不能访问复用槽位。

连续数组、容量复用、连续区间分配；文字长度变动只改对应区间，搬迁显式更新range generation。dirty ranges合并；全量变更连续上传，禁止每label一次write_buffer、逐帧HashMap全查找或临时Vec。稳定帧零文字上传。

位置→transform，旋转→transform+bbox，颜色→color，文字→对应glyph范围。共享camera处理全视图变化；世界锚点沿用f64 anchor/local，不直接把世界坐标转f32。

A/B后端开关在唯一集成层选择，基线保留至批准GO。两者共享输入/布局/字体，独立且同条件预热各自缓存。记录glyph数、有效覆盖、布局身份；不得只按标签数宣称同工作量。

亚像素分桶跟随实际物理定位API；跨桶更新glyph引用，必要时栅格化新bucket。移动快速模式单独声明，并提交视觉差异。旋转不能假定平移亚像素策略自然成立，先冻结pivot、采样/栅格尺度和clip契约。

T4就必须有Atlas live引用/pinning或准确失效通知、slot generation、未提交/已提交/完成边界、扩容/重绑、失败重试。Buffer上传和texture上传是不同操作；复用现有frame token及生命周期协议，但不能假设当前buffer上传器已经支持texture事务。

T4验收：稳定帧0实例重建/0上传，5000位置更新仅transform，颜色不reshape，删/复用/乱序/扩容/abort/路由切换，原曲线回归及水平A/B图像。目标5000标签仅移动CPU≤0.5ms；未达需保留真实结论。

## 8. T5：数字快速路径

预热0123456789、+、-、−、.、,、e/E、×和声明的指数字符。固定字体及features，缓存glyph ID、advance、bearing及所需kerning。优先验证tabular figures。不能只拼glyph忽略字体替换/连字/上下文规则。

只有字符、features、fallback与方向全符合契约才启用；其他输入回退cosmic-text。保持formatter输出原样；正负号、指数、对齐、字形和advance与通用路径比较。复用glyph容量，5000数字全变CPU争取≤2ms，先实测再接入。

## 9. T6：Atlas与缓存预算

首版灰度R8Unorm，固定monochrome字体；彩色glyph/emoji不默认为支持。缓存键包括真实font face/revision、glyph ID、物理字号、subpixel bucket、hint/raster参数。引用的glyph须驻留，或淘汰后准确通知所有引用者。

优先稳定atlas_slot→page/UV/generation描述符；扩容/搬迁/重绑有独立revision。位置更新不改变slot，槽位复用检查generation。活跃实例、在途提交和待编码计划的引用边界清楚；禁止每帧全Atlas扫描/LRU淘汰后留悬空UV。

设置CPU shape/raster和GPU Atlas预算，压力场景测峰值、淘汰/重入、连续字号循环/变化。预算未批准不默认为无限或PASS。

## 10. 测量、图像与阶段交付

规模：静态100/1000/5000；5000全移动；10%和全量文字变化；固定字号循环/连续字号变化；轴pan/zoom/resize。记录label数、glyph数、实际像素覆盖、字体/输入/设备/source/lock/exe SHA、冷/热缓存和raw samples。

分别记录layout、shape、raster、prepare、上传字节/调用、draw/pass、缓存hit/miss、内存、P50/P95/P99、GPU timestamps。无timestamp支持标NOT_AVAILABLE；CPU submit/wait不能冒充GPU时间。

吞吐主基准采用有界在途帧和延迟回读timestamp，禁止每帧阻塞再拿结果代表异步吞吐；另列单帧提交完成延迟。两种端点分别报告，吞吐计数以实际完成帧为准，禁止无界排队制造高FPS。仅稳定GPU负载上测足够P99样本；GPU全局串行锁沿用现有路径。

工程目标：稳定布局/文字准备接近零，普通轴交互0.3ms，5000位置更新0.5ms，5000数字全变争取2ms；均为目标，尚非批准实测门槛。每阶段先固定正确性和A/B端点，再记录收益/退化，禁止自调阈值换PASS。

外部Agg固定3.11.2、字体SHA、DPI、pt、hinting，比较刻度字符串、锚点/基线/旋转/PlotRect几何。Swash与FreeType不要求截图SHA全等；GX内部golden使用另一套契约。覆盖中文、科学计数、90°、小窗口、DPI/字号、边距振荡、删除复用/乱序、Atlas扩容淘汰、半透明文字叠加曲线。

阶段交付：代码/职责图、定向测试命令和真实日志、冷/热测量、原始样本与图像、源码/字体身份、依赖tree、ADR、修改清单、未解决项。失败记录保留；T1–T6状态分别维护，不能因某个demo成功宣布文字系统完成。

## 11. 工兵与接线顺序

- 工兵B负责T1和T3文字基线，随后按批准阶段做T4–T6；拥有text及render/text职责。
- 工兵A负责T2，复用solve/axes；T1测量接口冻结前可做接口草案/既有代码核对，T2正式验收依赖T1字体和metrics。
- 共享Cargo.toml/lock、lib/mod导出、Offscreen/Surface和公共渲染阶段由唯一集成人修改。工兵提交补丁/接线需求，禁止同时写共享文件。
- GPU实验串行；产品源码交付后冻结写入，再由主审接手。

两份任务见tmp/gx-t/tasks/。本轮只做依赖/架构预检与任务落盘，未创建产品text目录、未改产品依赖、未执行GX-T阶段测试或测速，所有阶段状态保持NOT_RUN。

## 12. 参考源码与预检证据

- glyphon 0.12.0公开API：https://docs.rs/glyphon/0.12.0/glyphon/struct.TextAtlas.html 和 TextRenderer；crate源码已由cargo取得，使用精确发布版。
- cosmic-text 0.19.0 FontSystem：https://docs.rs/cosmic-text/0.19.0/cosmic_text/struct.FontSystem.html 。
- Matplotlib固定版本：https://github.com/matplotlib/matplotlib/blob/v3.11.2/lib/matplotlib/_constrained_layout.py 。
- ECharts参考：https://github.com/apache/echarts/blob/master/src/component/axis/AxisBuilder.ts；采用时需固定commit并记录license。
- 用户指定glyphon text_render.rs、text_atlas.rs、shader.wgsl作为参考；使用已下载0.12.0源码核对，移动分支链接仅导航。
- 本轮预检：tmp/gx-t-preflight/Cargo.toml、Cargo.lock、dependency-check.log、unified-wgpu.log。只影响临时包；根Cargo.lock未修改。
