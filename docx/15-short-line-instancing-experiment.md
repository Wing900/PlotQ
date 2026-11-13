# 单人任务：短线 instancing 合批实验

## 1. 任务与边界

只安排一位实验负责人，用户自行分发，主代理最终审查。本文件同时作为任务书。先做隔离实验，不修改产品实现，不自动合入、不创建worktree、不再派助手。

起点：`43089bf`，包含深度透明路线、共享arena及主审源码修复。开工记录实际HEAD、status和源码身份；起点变化时说明差异，不reset或覆盖他人文件。

草稿/命令集中 `tmp/short-line-instancing/`；实验程序放 `experiments/2026-11-13-short-line-instancing/`，独立Cargo包，不添加workspace成员；证据放 `output/<日期>/<时间>-short-line-instancing/`，最终一份报告放 `reports/<日期>-short-line-instancing.md`。

用户下达执行本实验的指令后再运行手工GPU实验、截图和测速。写计划或阅读文档不自动启动实验。`cargo test`、`pytest`及正式验收runner仍须用户明确要求；本任务不修改正式标准、Baseline或预算。

## 2. 要回答什么

1. 5000条短线的CPU准备、命令编码、提交与GPU执行各占多少？
2. 省掉退化join draw、再把逐Artist绘制换成instancing，各自能改善多少整帧耗时？
3. 同输入、同MSAA4、同颜色/透明顺序下，画面和资源生命周期能否保持？

主攻500/2000/5000条两点短线。5000条静态短线4–8 ms是挑战目标；20–30 ms长线和120 FPS整应用均未被证明。

C修复前产品结果：5000透明短线depth/arena约19.02 ms、独立资源约26.67 ms；depth/arena长线约47.01 ms。历史数据只作背景，控制组须实际构建、测量修复后的起点源码。

## 3. 首切片和算法来源

首切片：2D、每Artist两个有效且不同的点、单开放run、实线、Butt cap、每Artist常量颜色/alpha、MSAA4、不透明背景。保留每Artist独立变换和半线宽；颜色/alpha可以在同批内不同。

首个性能对照使用同scissor；不同clip按连续批次切分，禁止用fragment裁剪替换已有sample覆盖语义。Dash、Curve、ClosePath、多run、Round、Square和3D继续原算法，实验明确记录未命中原因。

本轮不扩展通用长折线合批，不做MRT、multi-draw-indirect、GPU culling、LOD、关闭MSAA或降点数。

直接参考已有源码，无需先拉新库：

| 来源 | 复用内容 |
|---|---|
| `render/line/line.wgsl::vs_segment` | 每节点6虚拟顶点、端点截面、屏幕法向和现有三角带次序 |
| `line.wgsl::screen_point/to_ndc` | anchor/local变换、像素到NDC，保留f64 anchor与f32 local协议 |
| `render/line/depth.rs`、`depth_fs.wgsl` | MSAA4、Less、depth write、encoded预乘颜色及混合 |
| `render/depth/route.rs::depth_for` | `z = 1 - (rank+1)/65536`，保持严格画家顺序 |
| `render/buffer_arena/` | 共享points/run_ids、容量/generation与安全回收协议 |
| `render/line/resources/encoding.rs` | 80 B solid参数字段、point_base和现有单位 |

本轮改变提交粒度和数据绑定，描边边界沿用现有公式。虚拟顶点展开的历史参考包括pygfx；这轮直接行为控制为冻结GX，不重新移植其他Round/join算法。

### 关键实现细节

当前逐Artist深度来自 `set_viewport(..., depth, depth)`。单次instanced draw无法逐instance设置viewport：候选改用全局viewport深度0..1，vertex输出每instance的rank深度，w=1、同Artist全部顶点同深度。禁止整批误用同一viewport深度。

第一版建议保留两节点共12虚拟顶点、原triangle-strip次序：`draw(0..12, 0..instance_count)`。每instance独立组装，不连接两条线。6顶点矩形作为后续独立消融，时间不足就不做。

通过instance_index读取storage descriptor表，包含现有变换/样式、point_base、painter_rank和padding；点保持anchor/local，不在CPU生成屏幕四边形。先写Rust/WGSL偏移和stride表，核对WGSL alignment，禁止按Rust字段大小猜布局。descriptor复用容量，静态时不重建或全量上传。

fragment通过flat descriptor索引或等价flat varying取得颜色，避免整批共用一个uniform颜色或插值污染。必要的参数转换、打包和缓存维护全部计入候选整帧成本。

## 4. 连续批次与顺序

沿最终painter顺序遍历，仅合并连续且pipeline/target/sample/scissor相容的短线。颜色、alpha、变换、宽度可来自descriptor，无需相同。

遇不支持几何或不同scissor，结束当前批次，在原位置编码控制路径后继续。禁止跨中间Artist重聚合，禁止先画所有segment再画所有join。rank沿整帧分配，跨批不重置；65536上限仍显式处理。

同clip纯短线帧预期：1个color/depth pass、1次resolve、1次submit、1次instanced draw。混合场景draw随连续批次数增长，报告实际值，不承诺所有输入都只需1次draw。

## 5. 实验模块职责

```text
experiments/2026-11-13-short-line-instancing/
  Cargo.toml          # 独立包，产品依赖限公开接口
  src/
    main.rs           # 参数与实验臂调度
    workload.rs       # 固定输入及身份核对
    batch.rs          # 支持判断、连续批次、rank映射
    descriptors.rs    # 唯一ABI、打包、revision失效
    renderer.rs       # 实验device/targets/提交生命周期
    pipeline.rs       # 管线与绑定创建，按设备复用
    metrics.rs        # 时间、计数、原始样本
    instanced.wgsl    # 原两点描边公式+instance取数
  README.md           # 支持边界、命令、状态
```

这是职责示意，复杂程度足够时才拆文件，禁止空包装和通用utils。入口不堆算法/缓冲管理/报告。产品代码、binding layout、公开API和WGSL均冻结；需复制少量私有控制逻辑时注明源路径/起点哈希，仅留实验目录，不为实验增加临时产品API。

先检查公开LinePreparer等接口能否提供anchor/local。无法访问时采用实验最小受控适配并记录复制/准备成本。禁止用CPU逐点屏幕变换掩盖GPU成本。产品控制用公开renderer，候选用实验renderer；adapter、格式、分辨率和计时端点一致，device创建排除计时。

## 6. 实验步骤

### T0：起点与最小验证

记录adapter、backend、驱动、尺寸、DPI、sample、格式、feature、源码和输入哈希。按用户明确授权范围验证产品收尾的GPU/窗口缺口；未授权测试保持NOT_RUN。

先小规模离屏，确认shader创建、非空、颜色和深度。起点若画错、资源失控或Surface失败，保存最小复现交主审，不偷偷改产品。离屏研究可继续，但窗口状态独立记录。

### T1：三个实验臂

| 臂 | 内容 | 用途 |
|---|---|---|
| C0 | 当前GX depth+arena，公开产品入口 | 主控制，包含完整CPU工作 |
| E1 | 实验适配：逐Artist、保留原segment、省略两点无内角的join draw | 分离空draw及数据组织影响 |
| E2 | 与E1同描述符/数据组织，连续短线instancing | 分离合批、绑定、编码收益 |

E1/E2共用输入、上传、targets、shader数学和计时框架；E1逐Artist选择instance范围，E2合并连续范围。viewport深度改成vertex深度的等价性单独核对。E1相对C0包含适配/布局变化，差值不能全部归因于省join；需要纯省join归因时再做最小隔离消融。

### T2：冻结后测速

正确性确认后冻结源码、ABI、输入和臂。先3轮筛选，再对保留方案5轮确认；C0/E1/E2轮转顺序，GPU采样时暂停其他编译/窗口负载。每臂预热后至少20帧，保留全部样本，初始化/首帧另列。

update逐帧在两套不同点数组间切换，禁止只改revision或首帧更新后反复复用。状态哈希在计时外核对。

## 7. 场景与画面检查

主矩阵：Short × 500/2000/5000 × opaque/transparent × static/update，共12项。opaque样式可走相同深度实验管线；另列产品opaque快路径参考，避免混淆两种端点。

补充定向场景：

- 1/16/32条；pan/scale；单Artist改色/alpha/宽度/数据；重排。
- 同批不同颜色/alpha，重合/交叉，水平/垂直/斜线及亚像素偏移。
- 不同clip、空clip、短线/不支持几何/短线穿插，核对原顺序。
- 零长度/重复点/NaN/多run/不同cap明确回退或拒绝。
- add/remove、取消/重试、扩容和resize；在途descriptor/点范围禁止提前覆盖。

复用 `tests/fixtures/scheduling/workloads-manifest.json` 与保留生成器，先核对身份。新增微场景集中实验fixtures。不修改旧输入制造命中，不重复跑完整Agg矩阵；本轮比较相同GX采样策略的调度成本。

## 8. 时间与计数口径

主端点：`[必要update] → prepare → upload编码 → render编码 → submit → 提交完成`，无像素读回。帧级等待用于此对照端点，禁止每Artist等待。另列异步正常提交的CPU成本，避免把串行完成端点当窗口FPS。

| 分类 | 至少记录 |
|---|---|
| CPU | model update、prepare/批次规划、descriptor打包、upload编码、render编码、submit调用、completion等待、total |
| GPU | 支持时timestamp标记上传copy区间、color pass/resolve；是否包含resolve明确说明 |
| 调度 | 实际render/compute pass、draw、dispatch、bind group/viewport/scissor设置数、submit |
| 数据 | 点/descriptor上传bytes、calls、copy数、扫描点数、快路径命中/拒绝数、批次数 |
| 资源 | 创建累计、存活/退役/空闲、有效bytes、保留容量、峰值RSS、growths |

CPU区间不重叠，不把等待叫GPU耗时。timestamp的query resolve/map在主计时外，记录timestamp period；不可用时写UNAVAILABLE，不虚构CPU/GPU分摊比例。细探针模式与正式整帧采样分开，说明探针开销。

计时内无PNG、日志格式化、输入生成、哈希、进程启动或磁盘写入。带宽/驱动归因无计数器时只列假设。静态热帧预期点上传0、descriptor上传0、buffer/bind group创建0；视图变化不重传点。缓存维护计入整帧，禁止只计预准备后的draw。

## 9. 判定与下一步

同策略C0/E1/E2先逐字节对照，检查非空、bbox、背景、交叉顺序、重合alpha和clip。有差异就定位数量/最大值/ROI，给解释供审核，禁止自行放宽正式阈值；1级差异也要记录。

资源要求：固定规模反复增删后容量收敛，无丢对象、旧帧、未提交缓存命中或提前回收。计数证明draw降到连续批次数，代码出现instance参数不足以验收。

筛选前锁定实验性能口径：主目标5000透明短线static，E2/C0配对p50比≤0.80，5轮至少4轮改善；p95比中位数≤1.05。5000 update、2000 static和小场景独立报告，不能删掉回归。此口径仅决定实验是否值得晋升，不修改正式性能预算。

漂移导致结果不稳定时判证据不足，保留慢帧和全部轮次。小场景回归可提出显式选择旧路径，交审后决定。

- 正确性/资源/性能均有证据：建议产品化，主代理审查后另开接入任务，本轮不改产品。
- 局部时间改善而整帧无收益：报告工作转移，不宣称整体加速。
- 未达到4–8 ms但稳定改善：报告实际收益，不为目标重写其他描边算法。
- GPU主导再查覆盖/带宽；CPU编码主导再查批次/绑定；prepare主导再查扫描/打包/缓存。下一步由阶段证据决定。

## 10. 交付与时间盒

第一检查点90分钟：可构建C0/E1/E2、最小画质证据、5000静态初测、实际draw和阶段时间。运行未获授权则交ready-to-run命令及NOT_RUN。正确性未过，停止大矩阵测速，先交最小失败样例。

到点交已完成/剩余及估时，由用户安排续期，不自动无限延长。最终一份报告包含支持范围、源码/输入/设备身份、每轮p50/p95、paired比值、CPU/GPU阶段、资源上限、原始结果、未运行项和产品化建议。

可视化保存PNG/SVG及原始表：

1. 数量—p50/p95曲线，C0/E1/E2同图，opaque/transparent与static/update分面。
2. CPU阶段堆叠；GPU独立图，禁止重复累计GPU和等待。
3. draw/绑定数、上传bytes、资源容量曲线。
4. 控制/候选/ROI放大/差图拼图，覆盖混色和clip。

标明单位、端点、轮次、语义与不支持项，rejected不画成0 ms。用标准绘图工具生成可分享文件；报告脚本不进入产品热路径。

交接不自动commit/push，不清理他人材料。只有一位实验负责人，主代理复核后决定后续。
