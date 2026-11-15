# 批量更新计划：先解决 15001 次 copy，再扩展 GX-E4

日期：2026-11-14。起点：Git `70d9d8a`。状态：IMPLEMENTED / REVIEW_REQUIRED。本轮产品短线已记录1 draw/2 copy，A最新短样本p50约8.49–9.45 ms；旧0.2124比值含错误控制臂，不能作为纯上传收益PASS。完整验收与2 ms目标未完成；最新事实见 [收工记录](../reports/2026-11-14-c04-round-closure.md)。
收工后优先级：C04边界修复/验收与C05/C06完整2D切片；CPU/GPU极限优化按专项继续追踪，多点Vertex Pulling待独立实验。本任务称为 **E4-U：批量更新地基**，与一个月计划的 E04 Scatter 能力编号分开。

## 1. 交付目标与已知事实

目标是让 5000 条两点短线每帧更新时，产品从逐 Artist 上传转为批量上传，追回隔离实验已经展示的效率。首轮保持现有描边数学、MSAA4、深度去重和画家顺序。

| 现象 | 当前证据 | 本任务处理方式 |
|---|---|---|
| 5000 条短线更新约 15001 次 copy | 旧产品真实 trace：点/run/uniform 各约 5000 次，descriptor 一次 | 同构复测后冻结控制臂，记录实际调用与字节 |
| 4.14 ms | 旧隔离实验的透明短线静态帧 | 静态历史参考，不能作为更新端点 |
| 更新约 6.5 ms | 旧隔离实验记录 | 本机同输入重新运行的追赶参考 |
| 更新 110.36 ms、较新约 75.70 ms | 不同轮次的历史产品记录 | 不能跨轮相减；本轮重新配对 |
| B 曾得出 15001 → 5003 | 模型提供了已知 padding；真实 trace 仍为 15001 → 15001 | 禁止沿用未知空洞合并；必须建立字节所有权 |
| 64 B InstanceDescriptor 已存在 | `render/line/instanced/descriptor.rs`，字段包含坐标变换、颜色、半宽、point_base、rank | 首轮作为紧凑 Artist 参数记录复用，不额外引入 80/96 B 重复表 |
| 主审刚修过深度和事务缓存 | 检查点报告列出设备验证 NOT_RUN | 先验证当前控制臂，失败时先收口正确性 |

15001 次上传是本任务明确要消除的机制；尚未证明它解释全部时间差。因此 copy 数与 update+draw 整帧时间同时验收。减少命令但整帧没有提速，性能闸门不通过。

## 2. 范围与不变量

首轮准入：两点、单 finite run、非零长、实线、Butt cap、有效颜色/线宽，当前 depth 路线已经支持的 MSAA4 与透明度。5000 条共享一个有效 clip 的纯准入场景是决定性场景。

继续保留多点、Dash、Round/Square、Curve、opaque/composite 等实际消费者的能力；混合帧形成明确 batch barrier。不得删除这些能力来制造快结果。每个 Artist 的 alpha、颜色、rank、裁剪和 f64 anchor/f32 local 精度契约保持不变。

CPU 继续处理模型、Revision、有限性与精度准备。数据真正变化时仍可能有 O(N) CPU 工作；本任务消除重复容器构建、小上传与无用参数准备，不承诺所有 CPU 工作归零。常规显示与性能端点不做像素读回。

## 3. 开工前阅读与源码入口

按顺序读：

1. `reports/2026-11-14-c04-update-checkpoint-review.md`：当前已知缺口与正确性修复。
2. `reports/2026-11-14-c04-upload-batching.md`：B 的模型、真实 trace、顶部主审补注。
3. `reports/2026-11-13-short-line-instancing.md`：快实验及端点；历史数字仅作参考。
4. `docx/03-development-workflow.md` 第 12 节、`docx/04-performance-code-standard.md`：实验、产品化、替换、解耦与事务规则。
5. 产品：`render/primitives/stroke/renderer/prepare.rs`、`renderer/instancing.rs`、`primitives/stroke/resources/{mod,plan,encoding}.rs`、`primitives/stroke/instanced/{classify,descriptor,resources}.rs` 与 `resources/ledger.rs`。
6. 共享设施：`render/core/memory/arena/`、`render/core/memory/upload/`、`render/depth/route.rs`、`render/backends/offscreen/depth.rs`、`render/backends/surface/depth_route.rs`。
7. 现有两个实验包：`experiments/2026-11-13-short-line-instancing/`、`experiments/2026-11-14-c04-upload-batching/`。

算法来源优先为本仓库已验证的描边、ABI 和 FrameUploads 生命周期；本轮重构资源与调度，不移植新的描边公式。B 的 span 规划可作为实验输入，不能直接搬进产品并假设 padding 已知。

## 4. 目标数据流与状态 owner

```text
Line2D / Revision / 本帧视图与样式
                 ↓
验证 frame route 与准入，冻结实际消费者
                 ↓
PointArena CPU shadow + InstanceDescriptor[64 B] scratch
                 ↓
收集 dirty ranges → 同目标、同 generation、已知字节的合并
                 ↓
FrameUploads：少量 spans → 同一 encoder → submit
                 ↓
既有 instanced shader / ordered depth route
                 ↓
匹配 token 的 commit；失败/放弃使相应 GPU residency 失效
```

| 状态 | 唯一 owner | 规则 |
|---|---|---|
| 原始数据/样式 Revision | model | 不为测试篡改更新协议 |
| point lease、容量、generation、CPU shadow | buffer_arena | 分配/扩容/回收/写入在同一所有者内维护 |
| descriptor ABI | instanced/descriptor | 继续 64 B，字段/偏移与 WGSL 核对 |
| descriptor scratch、buffer/binding/residency | instanced/resources | 使用已有 ledger，不另建平行缓存 |
| route/slot 实际消费者 | frame plan / prepare | 几何支持判定与本帧实际使用判定分开 |
| upload spans、staging 与完成回收 | upload | 继续现有提交与回收设施，无第二套队列/设备 |
| 批次提交与全局 painter rank | depth route | 顺序稳定；clip、pipeline、非准入 slot 都是 barrier |

## 5. 方案选择：先复用布局，按证据决定是否压紧点池

### U1：消除准入短线的冗余准备/上传

现有 instancing 已经读取 compact descriptor 与 PointArena；首轮不改 shader ABI。由不可变 frame plan 记录该 slot 本帧实际的资源消费者，准入短线只准备其真实消费的数据。

- 对实际走 instancing 的 slot，目标是 legacy uniform 上传 0 B、run-id 上传 0 B。
- 单纯 `supports(line)` 不能用来跳过上传。instancing Off、切换透明路线、混合帧、异常回退和公开 encode 路径都可能仍需要 legacy 数据。
- 将 CPU 数据已准备、GPU points resident、legacy uniform/run resident、instanced descriptors resident 分开识别；跳过一类上传，不能把那类内容标为有效。
- 后续切到需要 legacy 数据的入口时，必须在 prepare 阶段补齐缺失资源；encode 阶段不允许静默读取旧值。若 plan 与编码路径冲突，返回 typed error 或重新 prepare，禁止隐式使用旧绑定。
- 旧尝试跳过 80 B uniform 曾造成 152841 像素差，必须把该反例转成正式回归源码，不能凭直觉再次跳过。

### U2：PointArena shadow + 批量 point 上传

首选保留当前 lease 规则，增加由 arena 持有的可复用 CPU shadow，使目标上传区间的每个字节都可证明来源。

- 分配时初始化 owned padding；更新 payload 时原地覆盖对应 shadow；合并区间从完整 shadow 取字节。
- padding、活跃 lease、retired lease 与未拥有区域分别定义。禁止跨未知内容/不同 buffer/generation 合并，禁止用 GPU readback 补洞。
- 扩容时重建 shadow 与 GPU residency，恢复所有活跃区域；旧 buffer 按既有 in-flight 规则退休。
- dense 更新允许一次上传整个有效 point span；稀疏更新采用多个 dirty windows，记录额外上传字节，避免改一条线就无条件重传整池。
- shadow 表示最新 CPU 目标内容，GPU resident 状态表示已提交内容。abort 后 shadow 可继续保留最新数据，但对应 dirty/residency 必须正确失效，不能误判已上传。
- 若该方案已满足整帧目标，不额外改 lease packing。若空洞或 over-upload 仍是瓶颈，再实验 compact point storage；迁移 point_base、删除复用与扩容时统一更新引用。

### U3：紧凑更新组合

组合 U1/U2，复用已有 64 B descriptor。5000 线 descriptor 最多 320000 B；若更新后的 descriptor 内容不变，上传 0 B。现有两点 f32 数据有效 payload 为每线 16 B，5000 线共 80000 B；实际上传含 owned padding 时另外计数，不能把两者混报。

首轮不要求拆分 TransformTable、StyleTable；若 Style-only/Pan 场景显示重传 64 B 表仍占主要成本，再以独立实验细分。不得先增加三张表和缓存，再寻找收益。

## 6. 目录与解耦要求

新增以下目录/文件为计划，开工按实际需要建立；禁止创建空壳模块凑目录。

```text
experiments/2026-11-14-bulk-short-line-update/
├── Cargo.toml / Cargo.lock / README.md
├── src/
│   ├── main.rs          # CLI 与调度入口
│   ├── workload.rs      # 中立输入、更新序列与 identity
│   ├── runner.rs        # 各臂调用、端点与等待
│   ├── candidate.rs     # 隔离批量路径，仅实验阶段使用
│   ├── capture.rs       # 计时外图像/trace/资源检查
│   └── metrics.rs       # 原始样本、统计与机制计数
└── scripts/             # 顺序配对、汇总与可视化

src-core/gx-engine/src/render/
├── buffer_arena/
│   ├── shadow.rs        # 新增时：shadow、padding、dirty 状态的唯一 owner
│   └── ...              # 复用现有分配/lease/generation
├── upload/
│   ├── ranges.rs        # 确有通用职责时：纯区间规划，不持 GPU owner
│   └── ...              # 继续 FrameUploads staging 与提交回收
└── line/
    ├── renderer/prepare.rs
    ├── renderer/instancing.rs
    └── instanced/resources{.rs,/ledger.rs}  # descriptor 资源与事务
```

产品目录只在实验达到接入条件后修改。实验可用独立适配器复用产品基础类型；不允许产品依赖实验目录。若完成实验必须获得产品内部观测接口，先提交具体接口设计，限制为观测能力，不夹带候选算法。

状态归唯一 owner，纯 interval planner 不拥有 buffer；renderer 只协调，不继续堆 shadow/allocator/统计算法。文件约 500 行触发职责复审，接近 800 行必须写拆分方案；测试按职责放独立文件。禁止 `allow` 大包压告警、复制状态机测试、逐 Artist 转发包装和重复队列。

## 7. 详细阶段计划表

建议一位内核/实验负责人串行完成，主审负责阶段交接。时间为有效工作时间预算，起点由实际派发时刻 T0 记录；设备授权等待不计执行工时。超时交接当前证据与下一步，禁止为了赶时间删慢帧。

| 阶段 | 时间盒 | 具体工作 | 交付物 | 进入下一阶段的条件 |
|---|---:|---|---|---|
| P0 口径与地图 | T0+2h | 清点实际消费者；画 update→prepare→upload→encode→wait 调用链；列逐帧工作/资源所有权 | file-responsibilities.md、call-chain.md、输入规格草案 | 每一类 copy 有目标、原因、字节与 owner |
| P1 当前控制臂 | 再 2h | 锁源码/输入/配置；验证主审深度与缓存修复；同轮采集产品与快实验 | identity、baseline 原始样本、阶段分解、图像 | 控制臂正确；端点一致；未授权时停留静态准备 |
| P2 U1 隔离候选 | 再 3h | 固定实际消费者，消除无用 uniform/run；构造切回 legacy 的反例 | U1 源码、回归源码、机制计数 | 纯准入 uniform/run 为 0，切换无旧数据 |
| P3 U2 隔离候选 | 再 4h | arena shadow、dirty 合并、扩容/abort/复用；保留 descriptor | U2 源码、所有权表、填洞字节校验 | 每个覆盖字节可追溯，dense copy 达目标 |
| P4 组合与消融 | 再 3h | 控制/U1/U2/U3 四臂同构；与快实验对账 | 四臂原始结果、差距分解、可视化 | 正确性、资源、整帧门槛同时满足 |
| P5 产品接入 | 再 5h | 将胜出实现提取到目标模块；Offscreen/Surface 共用；补回归源码 | 产品 patch、删除清单、迁移说明 | 产品调用链实际使用新上传，非实验旁路 |
| P6 产品复验与收口 | 再 3h | 产品重跑同矩阵；删除被替代重复实现；同步规范与报告 | 最终报告、source manifest、交接 | 产品证据与源码一致；未运行项逐项列出 |

总预算约 22h；P1/P4/P6 的运行部分必须获得用户明确执行要求。若 P4 有效则继续准备产品接入，无需反复询问常规可逆编辑；运行验证仍遵守用户限制。实验未通过时交付失败原因，不把候选塞入默认路径。

## 8. 四臂与两层对照

| 臂 | 变化 | 作用 |
|---|---|---|
| C0 | 当前修复后产品，明确 instancing On + SharedArena + OrderedMsaa | 真正控制臂；不能用 Off 冒充控制来夸大收益 |
| U1 | 只消除实际 instanced 消费者的 legacy uniform/run 准备与上传 | 量化冗余工作 |
| U2 | 只改 point 的 shadow/批量上传 | 量化小 copy 合并及额外字节成本 |
| U3 | U1 + U2，沿用 compact descriptor | 最终候选 |
| X | 旧快实验，按相同输入/端点重新采集 | 差距参考；其更新协议与资源工作量须披露 |

消融应尽量使用同一构建/运行器，U1/U2 不引入无关几何变化。X 不自动具备产品完整语义；单列功能差距，不能通过省略 model update、校验或等待赢得数字。

实验合格之后，还要比较“修复后产品 C0”与“产品化 U3”，不直接继承隔离候选性能。对 Agg 的比较保留原中立输入与同端点协议，属于另一组对照；本任务先解释 GX 内部落差。

## 9. 场景矩阵

| 场景组 | 数量/变化 | 主要检查 |
|---|---|---|
| 决定性 dense update | 5000 条、两点、透明、同 clip，每帧全量换坐标 | copy 数、整帧、每帧正确状态 |
| 规模曲线 | 1/128/500/2000/5000 条，透明和不透明 depth 子集 | 固定成本、小图退化、扩展性 |
| 热静态 | 相同数据/视图/样式 | point/run/uniform/descriptor 上传均 0 |
| Pan/Scale | 仅变视图 | points/run 0；参数上传有明确预算 |
| Style-only | alpha/颜色/线宽改变 | points/run 0；descriptor 原地更新 |
| Sparse update | 改 1 条、1%、10%；连续与离散 | 正确 dirty、额外字节与时间；不强制个位数 copy |
| 拓扑与生命周期 | 增删、空帧、重排、容量增长、ID 重用 | 引用/retire/generation、rank 与缓存 |
| 混合 frame | 短线间插入多点、Round、Dash、Curve；clip 变化 | 顺序与 barrier，legacy 数据有效 |
| 消费者切换 | On→Off→On、depth→composite/opaque、视口 resize | 被跳过的数据在需要时补齐，无旧 uniform/run |
| 事务链 | prepare A/B；A→B→A；abort、重试、未 submit、增长后中止 | 读取最新正确数据、旧 token 不污染新状态 |
| 深度边界 | rank 0/32767/32768/65535，必要时用小目标 | depth 范围与 mixed pipeline 一致；计时外做 |

不要求对全部正确性组合重复长性能矩阵。先覆盖正确性，再将 dense、small、static、sparse、style/pan、mixed 的代表场景纳入多轮计时。

## 10. 指标、时间端点与实测方法

主端点：CPU 模型更新开始 → prepare/上传/绘制 → 等待本次 submission 完成。包含输入替换和真实 Revision，排除输入生成、进程启动、预热、trace、PNG/磁盘、像素读回、present/vsync。另报无等待 CPU 提交时间，不能替代主端点。

记录互不重复的 CPU update、prepare/classify、pack/shadow、encode upload、encode draw、finish、queue.submit、wait；若区间嵌套需给包含关系，禁止求和双算。wait 不等于纯 GPU render。设备支持时加 GPU copy/render timestamps，缺失则标 NOT_AVAILABLE。

每帧报告：requested/uploaded/extra bytes、write 调用、实际 copy 数、staging spans/容量/块数、draw/pass/submit 数、buffer/bind group 创建、shadow/scratch capacity、CPU 分配次数与字节、data scans、命中/失效原因。allocator 与 trace 等侵入观测单独构建/单独运行，不混进正式计时。

性能顺序：同一设备串行运行；release、locked、同尺寸/DPI/MSAA/线宽/颜色/输入和 seed；每臂先预热至少 60 帧，再采至少 200 帧；5 轮配对，交替臂顺序。保存所有样本和慢帧，记录适配器/驱动/电源/温度或频率可用信息。设备漂移时交错重测控制臂，不选择最快轮。不得同时让其他助手占 GPU。

报告每轮 p50/p95、候选/控制耗时比、改善轮次与分布；不得将逐轮 p95 求均值当作总体 p95。相同源码/输入应做产物 SHA 核对。trace 只采独立诊断帧。

## 11. 验收表：机制、正确性、资源、性能分开判定

以下为本任务拟定门槛，派发前登记到任务配置；属于 scoped experiment 准入，不修改统一 acceptance 的已冻结 Baseline/图像阈值，也不自动将 C04 标为 PASS。

| 闸门 | 明确标准 |
|---|---|
| Dense copy | 5000 纯准入短线全量更新，稳态每帧 copy **≤4**，按实际 encoder 计数 |
| Dense 冗余资源 | 该 instanced 批次 legacy uniform/run 上传各 **0 B**；不适用 slot 单列 |
| Dense 图形提交 | 同 clip 纯准入：1 个线条 draw；沿用既有单 color pass/单 submit，不用新增逐 Artist compute 掩盖开销 |
| 静态 | 热帧 point/run/uniform/descriptor 各 0 B；0 个新 buffer/bind group |
| 生命周期 | 容量足够的热更新帧 0 个新 buffer/bind group；shadow/scratch 无逐帧分配；长序列容量有界，增长/退休可解释 |
| 字节所有权 | 所有补洞来源有据；不同 buffer/generation 不混；abort/重试/删除复用正确 |
| 图像/语义 | 先以控制臂逐字节一致为目标；SHA 不同必须定位，已有批准契约内才可判定；禁止助手自行放宽阈值 |
| 性能 GO | 决定性场景 U3/C0 每轮 p50 比值的中位数 **≤0.50**，至少 4/5 轮改善；p95 比值中位数 **≤1.05** |
| 回归预算 | 代表 small/static/sparse/mixed 场景 p50、p95 比值中位数均 **≤1.10**；噪声/低样本不能直接放行 |
| 追赶目标 | 同轮端点一致的 X 参考，U3 p50 **≤1.25× X**；当前旧值约 6.5 ms 时可暂按 **≤8 ms** 作为挑战目标，发布新数值须同轮复核 |
| 可复现 | 命令、源码 manifest、lock、输入、GPU 信息、原始样本、图片和脚本齐全 |

通过 copy 门槛但未达到性能 GO：结论为机制成功、性能未达标，继续分解瓶颈。达到 GO 但未追上 X：允许准备产品化，报告必须列剩余差距，不能宣称追回 4–6 ms。正确性或资源失败：停止该候选的接入，保留证据并修复。

“复制次数是 4”仅针对声明的 dense 纯准入场景。稀疏、多 buffer、混合几何和设备限制可产生更多次，须有场景级解释。已有区间合并必须计算 over-upload，禁止以全池无条件重传伪装低成本。

## 12. 产品接入与删除规则

1. 接入胜出方案，Offscreen/Surface 使用同一上传实现、同一资源 owner 与提交协议。
2. 保留公开配置语义；不恢复 RenderOptions/new_with_arena，不因实现方便新增重复构造器或长期新旧双引擎。
3. 在当前 slot 实际被新路径接管后，删除其多余旧 uniform/run 写入与重复打包；通用路径仍消费的资源继续维护。
4. 产品同构验证通过后删除该范围被替代的旧分支；历史 C0 保存在 Git 检查点/隔离实验。临时消融开关不默认转成永久公共 API。
5. 更新 README、模块职责、规范与报告。图像/资源/性能未验证时保持 REVIEW_REQUIRED/NOT_RUN，绝不由“代码接上了”推导 PASS。
6. 进入多点 E4 的条件：短线更新产品证据闭环，剩余差距已解释。共享 shadow/descriptor/事务设施可复用，随后研究 Segment+Join/Cluster，不重写既有描边数学。

## 13. 交接、可视化与执行权限

临时任务材料集中到 `tmp/e4-bulk-update/`：task.md、file-responsibilities.md、call-chain.md、handoff.md。正式报告使用 `reports/<实际日期>-bulk-short-line-update.md`；原始运行保存到 `output/<实际日期>/<run-id>-bulk-short-line-update/`。

原始证据包含 run.json、source-manifest.json、inputs、raw samples、trace、resource counters、images/diff 与 summary。可视化至少三张：四臂各阶段堆叠耗时、数量→p50/p95 曲线、copy 数/上传字节对照；图上注明单位、端点和来源，附新旧画面及差异图。

每次交接只回答：改了哪些文件、机制计数变成什么、整帧变成什么、画面/资源是否正确、哪些未运行、下阶段需要什么。严禁只报 draw/encode 的快数字。

此计划授权范围是文档和后续任务定义。用户现行规则为“未经要求不启动测试”；阅读本文、收到源码开发任务、计划列出命令都不会自动授权 cargo test、GPU 回归、窗口或 benchmark。实现者先完成静态开发和可执行验证脚本，运行部分等用户明确要求后执行。产品常规可逆编辑与审查按派发任务推进，不重复索取已有授权。
