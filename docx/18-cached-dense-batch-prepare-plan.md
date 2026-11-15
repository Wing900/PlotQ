# GX-E6：Cached Dense Batch Preparation 实施计划

日期：2026-11-14。产品起点：`37bf2d5`。状态：PLANNED，未实现、未运行。
用户最新决定：重新优先极限速度，C05/C06暂缓；本轮先攻CPU。此前17号文档的横向优先排程被本计划覆盖，C04正确性与正式验收条件继续有效，C01–C09范围不变。

## 1. 任务与交付目标

5000条透明两点短线，640×480、100 DPI、MSAA4、固定clip，每帧更新全部端点。保留现有GPU ABI、f64 anchor/f32 local、画家顺序与既有描边公式。当前候选1 draw/2 copy，A短样本完整帧约8.49–9.45 ms、prepare约5.03–5.86 ms；这些是历史筛选，不能直接用作新轮配对控制。

本任务先把CPU prepare压向≤1 ms，再争取完整帧p50≤2 ms/p95≤3 ms。GPU自身目前也存在毫秒级工作，CPU达标不能自动推导完整帧达标。

首轮主攻三个机制：连续资源槽位、缓存逻辑批次、融合批量准备。暂不引入完整ECS、FrameGraph、依赖图、SIMD/Rayon或新Shader，不把吞吐或encode时间冒充完整帧。

## 2. 开工必读与参考

本地必读：
- README、开发流程03、性能规范04、质量05、统一验收10。
- `reports/2026-11-14-c04-round-closure.md`、`reports/2026-11-14-e5-ab-integration-review.md`，以及tmp/e5-15m/a的最新handoff。
- B最新handoff-r4与 `reports/2026-11-14-e5-b-r7-r8-root-review.md` 的r9/r10修订；不要沿用已作废的计时。
- `model/line/mod.rs`、`render/line/{frame,prepare,types}.rs`、`renderer/{prepare,instancing,compute}.rs`、`resources/`、`instanced/resources/ledger.rs`、`buffer_arena/`、`upload/`。

参考来源与用途：

| 来源 | 具体借鉴 | 本轮边界 |
|---|---|---|
| [slotmap DenseSlotMap](https://docs.rs/slotmap/latest/src/slotmap/dense.rs.html) | generation key、slot→dense、删除swap_remove与反向索引修正 | 先实验轻量索引；不因参考就全局换库 |
| [Lazy Incremental Computation，2013](https://doi.org/10.1145/2492045.2492051) | 源变化与派生缓存失效 | 粗粒度版本起步，不建设完整依赖图 |
| [An Incremental Rendering VM，2015](https://diglib.eg.org/items/769679b7-0fff-4ca6-a6f2-59f6412e8714) | 常驻渲染表示、结构与数据更新分离 | 不移植VM/JIT |
| [egui-wgpu renderer](https://docs.rs/egui-wgpu/latest/src/egui_wgpu/renderer.rs.html) | update_buffers容量复用、连续区间打包 | 沿用GX FrameUploads和提交协议 |
| [wgpu 30.0.1 StagingBelt](https://docs.rs/wgpu/30.0.1/wgpu/util/struct.StagingBelt.html) | 上传/提交/回收边界参考 | 不替换现有上传器 |

开工记录实际阅读的版本/commit、文件与函数、许可证；latest链接是入口，不能代替冻结身份。只借鉴算法/设计时明确标注，实际移植代码履行相应通知义务。

## 3. 所有权与API决策：首轮明确采用

当前LineRenderRequest借用调用方的Line2D，Line2D拥有权威f64数据和Revision。

首轮保持该所有权：renderer的DenseResourceStore只拥有派生资源；连续Endpoints64若需要建立，属于CPU派生快照，不接受独立源数据commit。采集源数据、验证和复制的成本全部计入模型更新/CPU准备和完整帧。

首轮可新增短线批量准备入口，消费有生命周期的SourceView与受控注册token；不跨帧保存裸引用/裸指针，不复制第二套可独立修改的Line2D。GPU缓存不能成为权威源数据。

若实测证明5000次现有model commit仍占主要成本，第二阶段单列model-owned批量更新API设计：批量输入先整体验证再提交、明确错误回滚、冲突和溢出、每个受影响对象的Revision及旧接口读写一致。禁止为了实验绕过模型更新或偷偷改变正式Line2D语义。未完成该设计之前，不实现双权威LineStore。

## 4. 计划缓存与执行凭证必须分开

现有LineFramePlan包含renderer身份、frame_id、target、GPU引用、统计与提交状态。它属于一次prepare，禁止将整份旧plan跨帧重用或取消stale检查。

```text
Source / Revision（模型持有）
          ↓
DenseResourceStore（句柄与连续派生资源）
          ↓
CachedBatchLayout（常驻逻辑计划）
          ↓
本帧精度检查与融合打包
          ↓
PreparedFrame（新frame token、当前binding、dirty、统计）
          ↓
现有FrameUploads → submit → submitted stamp → 完成后回收
```

| 层 | 缓存什么 | 每帧变化 |
|---|---|---|
| 逻辑布局 | draw顺序、资源dense索引、实例顺序、batch边界、静态模板 | key未变则不重建 |
| 动态输出 | point/descriptor可复用scratch | 覆盖必要字段，保持已分配容量 |
| 执行凭证 | 本帧owner/token、binding generation、目标、dirty/统计 | 本帧创建/复用存储但更新身份，旧凭证仍被拒绝 |
| GPU residency | 每类资源独立源/视图/allocation stamp | 仅匹配提交确认后发布；完成后才回收物理资源 |

候选PlanKey：scene identity、topology/layout/order/route/clip/material/view-plan epochs。视图只有影响规划时才重建；仅参数变化可patch descriptor。按epoch判断的前提是所有结构写入都由owner跟踪。

当前借用request接口允许调用方任意改ID、顺序与元数据：未接入受控epoch时，保留必要的O(N)身份/结构验证，不能假定全局key可靠。应将适配检查单列；受控Batch API才能宣称常量级plan-key检查。

端点变化仍逐条检查有限性、零长度、run和精度边界；融合到数据转换循环。变成不支持情况时正确重建/选择既有路径或返回既有typed error，不静默改变语义。无需重排的普通端点更新，完整分类/排序/临时runs构造为0。

## 5. 三项最小实现

### E6.1 连续资源访问

采用稳定句柄slot+generation，slot映射dense index，dense store保持紧凑。LineId→handle映射保留用于注册、外部API寻址与结构修改。

删除可swap_remove，但需同步所有关联列及dense_to_slot，推进layout_epoch；旧句柄不接受，旧缓存索引失效。slot复用、generation溢出、跨scene句柄明确拒绝/退休，不静默回绕形成旧句柄复活。

透明绘制顺序使用独立instance order；dense顺序变化不得改变画家顺序。首轮仅在实验中比较资源查询层，证实价值后再决定依赖slotmap或维护最小安全容器；避免一次性重构全部line/path资源。

### E6.2 CachedBatchLayout

首帧构建，结构不变时复用批次、实例映射和descriptor模板。模板包含字段不等于字段永久静态：anchor、view、宽度、颜色、rank、point_base变化按依赖patch。

GPU扩容首先刷新物理绑定/generation；point_base等引用若变则patch/使相关布局失效，不能笼统声称逻辑plan总可复用。prepare期间发现结构/分类变化时不发布半成品缓存。

### E6.3 融合准备

单一串行连续循环：读权威源/派生快照 → 精度和短线有效性 → 调用共享的既有端点编码数学 → 原地写point与descriptor最终输出。不得保留每线PendingLineUpdate/LegacyLineWrite临时对象来冒充融合。

抽取可复用的纯端点kernel，旧路径与新批量路径调用同一份数学；保留运算顺序、符号零、舍入、anchor选择和精度拒绝。禁止通过fast-math/FMA重关联等悄悄换数值口径。

静态模板不能导致重复持久化同一状态；scratch由批次资源owner持有并扩容，热帧保持容量。首版保留完整points/64 B descriptor上传，≤2次主要数据copy，不拆GPU ABI，不优化point packing或新建队列。

## 6. 代码目录与职责

新目录为计划，按实际职责建立，禁止预建大量空壳：

```text
experiments/<实际日期>-cached-dense-prepare/
├── Cargo.toml / Cargo.lock / README.md
├── src/
│   ├── main.rs          # CLI与调度
│   ├── workload.rs      # 固定输入与真实更新序列
│   ├── arms.rs          # C0/E1/E2/E3开关、相同端点
│   ├── cpu_probe.rs     # CPU输出比对、分配/查询计数
│   ├── runner.rs        # GPU接线与完整帧计时
│   └── evidence.rs      # manifest、原样本、图像与汇总
└── scripts/             # 配对与图表

src-core/gx-engine/src/render/line/
├── batch/
│   ├── mod.rs           # 有界内部入口
│   ├── store.rs         # 派生资源句柄、dense映射与layout epoch
│   ├── layout.rs        # 纯逻辑计划/失效key，无提交状态
│   ├── prepare.rs       # 融合循环与纯kernel协调
│   └── scratch.rs       # 最终输出scratch与复用
├── renderer/            # 接线，复用frame/compute/instancing协议
├── frame.rs             # 当前执行凭证，保留owner/generation校验
└── resources/           # legacy按需准备，拆分既有过厚职责
```

产品batch模块只在候选证明正确且有收益后接入；先有隔离实验即可。产品禁止依赖experiments/tmp/output。每个状态只有一个owner；不要新增一套并行arena/上传缓存/提交状态。

约500行触发职责审查，接近800行必须拆分或提交理由；独立测试文件，真实状态模块被测试，禁止复制状态机；不靠allow(dead_code/unused)保留被替代代码。新类型先写file-responsibilities.md，记录依赖和唯一状态owner。

## 7. 阶段与证据闸门

| 阶段 | 具体工作 | 阶段完成条件 |
|---|---|---|
| E6.0 基线 | 冻结当前U3输入、source/lock/exe；测source update/gather、lookup、plan、转换、pack、CPU/GPU分段与分配 | 能解释5–6 ms来自哪些工作，观测不污染正式样本 |
| E6.1 索引实验 | 现有HashMap与缓存连续索引，仅切查询方式 | 快路径prepare资源HashMap查询为0，结构操作仍正确 |
| E6.2 逻辑缓存 | 只缓存布局/批次/模板，每帧执行token重新绑定 | 稳态布局rebuild=0，失效负例全部正确 |
| E6.3 融合输出 | 保持ABI，连续写最终points/descriptors，去临时runs/计划 | 输出一致，无逐线临时分配，无无用legacy生成 |
| E6.4 产品化 | 共享真实入口接入胜出实现，Offscreen/Surface语义一致 | 产品同构验证，不继承独立实验PASS |
| E6.5 结构收口 | 删除该支持范围被替代重复准备代码，迁移文档/例子 | 单一正式实现；其他几何仍使用的路径保留 |

SIMD/Rayon为后续可选专项，只有纯转换实测成为瓶颈才开；不纳入这轮必须实现项。首轮不加依赖、不修改shader。

## 8. 消融与负载

控制C0为当前37bf2d5的U3能力：instancing On、merge points On、skip legacy On，1 draw/2 copy。不得用15001 copy的c0作为本次CPU优化唯一控制。

| 实验臂 | 相对控制的变化 |
|---|---|
| C0 | 当前逐线U3准备 |
| E1 | 仅稳定资源索引 |
| E2 | E1 + 逻辑batch缓存 |
| E3 | E2 + 融合连续输出 |

E2/E3相对上一步做配对；另单列C0对最终E3。若需要正交组合，最多增加有明确问题的臂，不强行跑所有组合。诊断开关留在实验/内部，验证后不长期新增一排公共setter。

决定性输入5000透明两点线，仅坐标更新，样式/视图保持固定。必须修正现有驱动无条件切alt_style的缺陷；Static不更新任何属性，Style才变样式，Sparse只更新选中数据。分别报告data/style changed count，采集/转换不得放到计时前。

补充：1/128/500/2000规模；静态、pan/scale、style-only；1条/1%/10%稀疏更新；随机增删/重排/ID复用；NaN/Inf/零长/大偏移/反向轴；多点/Round/Dash/Curve混合；clip改变；On/Off和depth/opaque/composite；resize、扩容、abort、prepare A/B与A→B→A。

## 9. 精度、生命周期与事务

首个CPU实验直接比较旧路径与新kernel的point/descriptor有效字节，padding确定初始化。输入合法性、精度typed拒绝必须一致；对NaN等错误不要用普通浮点==作唯一判断。

Source revision、logical layout key、physical binding generation与submitted stamp分别维护。Scene/renderer/token owner明确，epoch只覆盖其声明范围。提交成功后发布对应资源stamp；完成后回收staging/retired lease。CPU准备失败和未提交帧不发布有效GPU缓存。

先验证全批次再发布输出/缓存。批内部分精度失败时不能污染先前已提交状态。不要通过丢弃encoder假定queue.write_buffer已撤销，沿用当前FrameUploads的实际abort语义。

已知shadow问题必须收口：重建后claim成Padding会丢失活跃payload，稀疏跨区间上传可能覆盖零。保持数据副本/有效性或阻断未恢复区间，运行中开关、扩容、退休复用都有回归。alpha Experimental不等于实际depth consumer，切换入口的合法资源需求必须正确。

## 10. 计时与验收

主CPU_prepare为本帧验证、查询、plan处理、精度编码、最终打包等准备的真实成本；source update/gather单列并纳入完整帧和CPU总工作量。只搬动函数边界不能计为提速。

完整端点：模型更新开始 → 本次业务submission完成。GPU query resolve/map、PNG、trace、日志落盘都在端点外。若计时辅助函数还要读query，返回业务结束Instant，外层只做 `business_end - frame_start`；禁止结束后的elapsed再加wait。

CPU-only微基准必须消费最终输出/校验摘要，防止优化器删除计算；allocation/profile版与正式测速版分开。输出hash在计时外。CPU/GPU时间域不直接相加，prepare包含的子阶段不重复求和。

| 项目 | 判据 |
|---|---|
| 主目标 | 决定性场景CPU prepare p50≤1 ms；完整帧p50≤2 ms/p95≤3 ms为全项目持续冲刺，分别判断 |
| 机制 | 稳态结构rebuild=0，快路径资源HashMap查询=0，无逐线临时Vec/runs/legacy生成，热帧buffer/bind group创建=0 |
| 图形工作 | 决定性纯批次1 draw、≤2主要数据copy；上传字节与声明一致 |
| 准备输出 | 相同输入point/descriptor有效字节一致；既有精度拒绝一致 |
| 图像 | 固定A/B/A和跨臂逐字节一致优先；差异定位后按已有批准契约审核，不改阈值掩盖问题 |
| 失效 | 删除/复用、epoch、顺序、clip、视图、路由、绑定扩容、中止全部正确 |
| 产品化GO | 同构五轮中至少4轮改善，最终/控制prepare p50比值中位数≤0.50，完整帧p95比值中位数≤1.05；正确性/资源通过 |
| 回归 | 小图/静态/稀疏/切换代表场景p50与p95比值中位数≤1.10；低样本噪声不自动放行 |

预算0.05 plan、0.15 source、0.35转换、0.25 descriptor、0.20其他（单位ms）为工程分配参考，不能写成实测或通过。首轮计时后再按实际阶段调整实现，不自行改正式门槛。

先小矩阵筛选（60预热/100采样、至少2对交替）；通过后五轮60预热/200采样、交替顺序、同一设备串行，保存所有样本和慢帧。发布每轮p50/p95与配对比值，不能择优轮次。功能变更先验证正确性，再长测速。

未达1 ms但GO成立：可准备产品化，明确剩余目标；CPU达标而完整帧未达：转GPU/同步调查，不能说任务全面完成。正确性或资源失败时停止扩大接入。

## 11. 人员、时间盒与权限

一位新助手负责本轮实验和胜出实现，主审审核。直接使用当前仓库，不建worktree，不调度额外助手。修改产品前确认A/B旧任务停止写入，记录dirty清单，保留现有未提交文档。源码基线37bf2d5，文档新增不改变产品控制版本。

开工记录T0、设置可核对闹钟；每15分钟自检记录“已完成/证据/剩余/下一步”。首个15分钟交职责图、基线工作表和最小实验设计，不承诺在15分钟内完成整套E6。用户另行指定硬截止时以该截止优先，到点交真实状态，禁止自行延长并冒充已达标。

任务定义包含实现与上述定向验证流程，但本文落盘不等于运行授权。用户明确要求运行本任务验证后，在该范围沿用授权，不逐轮确认；无明确执行要求则完成源码、静态检查和验证脚本，运行项NOT_RUN。禁止默认启动全仓库/GPU长测试。

实验达到接入闸门后，继续完成授权范围内的产品提取与收口，无需反复询问可逆编辑；正式源码验收不能继承实验的PASS。不commit/push，不修改冻结baseline/标准阈值，不清理其他助手证据，最终交主审。

## 12. 产物

- `tmp/e6-cached-dense-prepare/`：task.md、file-responsibilities.md、progress.md、handoff.md。
- `experiments/<实际日期>-cached-dense-prepare/`：可复现四臂、定向验证、配对脚本和README。
- `reports/<实际日期>-cached-dense-prepare.md`：真实结论、失败例、未达目标和剩余瓶颈。
- `output/<实际日期>/<run-id>-cached-dense-prepare/`：run.json、source/lock/exe manifest、原始输入与样本、输出哈希/图像/资源计数。
- 可视化至少：CPU各阶段对比、规模与p50/p95、分配/查询/plan rebuild计数、图像与diff。

handoff必须回答：权威源数据在哪里、谁使逻辑plan失效、谁拥有执行token、每帧具体减少什么、总帧是否改善、哪些未验证。代码量、文件数、单次最快帧均不作为完成指标。


## 13. 2026-11-14 root 收口状态

三项局部优化已接入：取消 batch-only run Vec、删除无用 uniform 构造/暂存/上传、一次解析句柄供多阶段复用。详情见[实测报告](../reports/2026-11-14-e6-root-close.md)。五轮 prepare 比值中位数0.5715，未达0.50；prepare p50 中位数2.0765 ms，完整帧4.1822 ms。E6总体保持PARTIAL，不修改原闸门。热路径仍每帧5000次哈希，静态/稀疏 resident 缓存仍待完善。


## 14. 2026-11-15增量缓存结果

稳定请求prepare资源哈希已归零，短线静态热帧零扫描/零点上传/零copy。全量更新约2.04 ms prepare持平；静态、10%更新、1%更新约1.68/1.72/1.68 ms，均为五轮p50中位数。目标未达，不宣布E6 PASS。当前按[横向接入交接](19-c04-integration-handoff.md)组织明早工作；全部原始配对、第一版退化与修复过程见[报告](../reports/2026-11-15-c04-night-handoff.md)。
