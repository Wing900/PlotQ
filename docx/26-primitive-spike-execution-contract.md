# 三路 Primitive Spike 执行协议

2026-11-16，关联 [算法情境](25-fill-marker-image-research-context.md)。本协议是后续三份任务共同约束。任务书保存在 `tmp/primitive-spikes/`，长期证据进入 reports/output。

## 最小开发单元

采用 **可验收能力切片**：一个明确用户行为 + 有边界的算法 + 输入/错误协议 + 驻留资源 + GPU Encode + 可运行实验 + 可复核证据。

例如“1000 个简单多边形改变 Transform，无点/索引上传，透明顺序正确”，比“写一个 Fill 接口”更接近完成定义。

三个完成层级分开记录：

1. Spike：隔离驱动真实执行了算法与 GPU 路径，输出正确性和性能证据。
2. 产品候选：模块职责、资源 owner、ABI、失败行为与集成 patch 齐备。
3. 产品接入：主审把候选接进共享 Frame Coordinator，完成混合图元、生命周期、Surface/Offscreen 与性能回归，才允许淘汰旧产品实现。

接口是切片的一部分。只有 Struct/trait 或编译通过无法完成上述任何运行验收。

## 授权与工作方式

用户已明确允许：执行任务相关单元/集成测试、GPU 渲染、窗口验证、Agg 对照、资源压力和 benchmark，无需逐阶段重复询问。允许从官方源查文档/拉只读参考源码，锁版本并保留许可证；不允许修改验收阈值来掩盖失败。

三名助手由用户自行派发；直接使用同一工作区，不建 worktree。CPU 编码/静态检查可并行，GPU 正确性与测速串行。每约 20 分钟在自己的 progress.md 更新完成项、证据与下一步；这属于检查点，无需牺牲验证来赶时间。

### 文件所有权

| 角色 | 可写 |
|---|---|
| A | experiments/primitive-spikes/fill/**、tmp/primitive-spikes/a/**、reports/primitive-spike-fill.md |
| B | experiments/primitive-spikes/marker/**、tmp/primitive-spikes/b/**、reports/primitive-spike-marker.md |
| C | experiments/primitive-spikes/image/**、tmp/primitive-spikes/c/**、reports/primitive-spike-image.md |

候选 Rust/WGSL 放各自实验 crate 的 `src/candidate/`，由驱动调用；不得只写一个绕开 GPU 的 host 模拟。每个 crate 声明独立 workspace，避免争抢根 Cargo.toml/Cargo.lock。实现完成提供迁入 `render/primitives/<family>/` 的 patch，主审应用。

共享产品目录、根 Cargo 文件、tools/gx-spike-audit、验收标准与其他实验均只读。需要 Upload Collector 扩展、FrameSlot 新种类或通用 ArtistTable 时写 integration-needs.md，不在自己目录复制第二套共享调度。

实验 crate 可以拥有测试设备/Queue/Encoder，candidate primitive 仅借用它们，不创建 Surface、Device、Queue，不 Submit/Wait/Readback。实验具备 Upload Adapter 的明确薄边界；隔离驱动中的上传统计不能冒充已使用产品 Upload Collector。

### GPU 串行锁

统一锁路径 `tmp/primitive-spikes/gpu.lock`。每位助手写自己的执行 wrapper，使用原子 create_new/OpenOptions 获取锁，记录 task/PID/UTC，finally/RAII 释放。禁止看到锁就删除；无法确认旧 owner 已退出时先交接。等待锁期间继续 CPU 工作。超过 10 分钟无法获取则报告占用，不能将未执行阶段标 DONE。

正式测速前关闭交互预览等额外 GPU 工作。只能关闭自身拥有的已知实验进程；用户操作中的窗口先协调，不能杀掉其他助手。计时日志记录排他条件。锁只防止遵守协议的任务竞争，不证明系统完全空闲。

## 实现纪律

1. 阅读锁定当前源码，不用历史报告猜测 Render API。
2. 先提交 source-review.md：CPU/GPU 分工、支持子集、ABI、更新表、资源 owner、错误与回退策略。
3. 复用成熟数学/三角化/形状公式，固定官方来源 commit/version/license。公开论文与代码分别检查许可证。
4. 权威科学数据保留 f64，转换误差有屏幕像素预算；超过预算 Typed Reject 或明确降级。
5. Pipeline、BindGroup、Buffer/Texture 的生命周期与容量复用要有计数，不能仅凭源码推断零分配。
6. Static/View/Style/Data/Topology/Order 的失效分别定义。View-only 零全数据扫描应以计数证明。
7. 单一 Owner；Request/Validation、算法、Resources、Pipeline/ABI、Encode、驱动、比较器分开。约 500 行审查职责，800 行以上必须拆分或给出理由。
8. 减少 Draw 必须保持画家顺序、透明语义、Clip 与高精度。禁止为了一个 Draw 每帧全量重打包。
9. 每阶段改动后执行直接相关验证；正式证据必须对应最后源码。更改注释也更新源码 manifest；可以重新评估纯注释关系，但不得谎称同哈希。

## 四阶段交付

### S0：输入、来源与实验模型

固定字体以外所需的尺寸、DPI、颜色、样式、Alpha、Clip、坐标范围、随机种子。定义参考输入 SHA-256、候选算法源与支持矩阵。固定实验 arm，避免运行后择优换基线。

### S1：最小正确性闭环

CPU 测试 + 真实 GPU 小场景 + Agg 外部对照。验证面积/位置/边界/混合语义，保留 reference/candidate/diff 和 per-frame.json。加入故意破坏的负例，证明比较器能检出实际错误。

Agg 边缘与 MSAA/SDF 差异单列指标与 ROI；不要求跨引擎 SHA 相等。与同算法旧候选做等价 A/B 时，优先逐字节检查。无冻结阈值可为 REVIEW_REQUIRED，几何/语义硬错误必须失败。

### S2：缓存与资源闭环

验证 Static、A→B→A、连续 Prepare、Abort/Retry、提交失败前状态、删除复用、容量扩张、Resize、多个在途帧。检查对象身份、Revision、Allocation Generation 和过期 Request 拒绝。使用相同输入冷重建作为图像对照。

实验明确区分 encoded/submitted/completed，实际 Queue 上传不能靠丢弃逻辑帧撤销。Stable 测量应证明相应数据上传 0、创建 0；做不到时报告真实值。

### S3：配对性能与可视化

Release；每臂至少 20 帧预热，5 轮交替 A/B，每臂每轮至少 30 帧。保留全部样本、慢帧和失败轮，不静默裁样。大规模输入先做容量检查，显式记录上限，避免 OOM。

至少报告 static/view/style/data 四组；Topology/Order 和模块专属变化另列。独立记录 CPU prepare、encode/submit、GPU Timestamp（若支持）、精确完成延迟、无等待连续帧吞吐。受硬件限制的 Timestamp 返回不可用，不编造零。VSync 帧率不作为 GPU 执行时间。

显示端点不读回；Readback、PNG、文件 I/O、进程启动排除计时。两臂必须相同结果要求；CPU RGBA vs GPU Scalar 比较须包含 CPU 映射成本，并单列预生成 RGBA 情形。

输出趋势图、p50/p95 图、阶段分解、上传/资源曲线和至少一张正确性拼图。机器空闲、锁、Adapter/Driver/Backend、Feature、编译配置、源码/输入哈希写入 run.json。

挑战预算作为 hypothesis，不预先批准 PASS：1000 Fill static prepare 0.2 ms；100万 Marker view prepare 0.2 ms/零点上传；4096² Image 换 LUT prepare 0.1 ms/零矩阵上传。未达到预算仍可交付诚实实验，主审决定继续优化或拒绝产品化。

## 自检：跑出来才算交付完成

每人必须生成 output/<run>/handoff.json，字段详见 [自检 schema](../tools/gx-spike-audit/README.md)。任务专属 TODO 和公共 TODO 全部关联哈希证据。

```powershell
python tools/gx-spike-audit/audit.py --task fill --manifest output/<run>/handoff.json
```

角色 B/C 将 task 换成 marker/image。保存 stdout 为自己的 todo-audit.json，并核对真实退出码。0 表示 READY_FOR_REVIEW，随后停止写入。图像待审核、性能未胜出允许进入人工评审，但不得写为产品 PASS。

非零意味着未完成交付。硬件阻塞或算法不适用时也必须保留非零结果，写出 blocker 和证据，交回用户；禁止无限循环或伪造 DONE。脚本可机械检查完整性和哈希，源码覆盖、日志真实性、实验设计与算法正确性由主审复核。

交接必须列出：改变哪些文件、算法来源、实现子集、命令/退出码、原始证据、资源/性能数据、已知限制、集成 patch、自检结果。未收到主审指令，不 commit/push，不删除参考或失败样本。

## 已核验参考入口

- [Earcut 官方仓库](https://github.com/mapbox/earcut)：官方说明其复杂输入处理不保证所有情况正确，候选不能免除输入验证。
- [Lyon 官方仓库](https://github.com/nical/lyon)：作为路径 Tessellation 候选；使用版本与精度边界由 A 固定。
- [Rougier Marker Shader 论文入口](https://jcgt.org/published/0003/04/01/)：B 下载正文核验形状、描边和 AA 公式及代码许可。
- [wgpu 30.0.1 Queue](https://docs.rs/wgpu/30.0.1/wgpu/struct.Queue.html)：Buffer 写入在后续 Submit 生效，C 必须进一步核查 Texture 上传与行对齐 API。

本文已核查入口和当前产品职责，尚未执行三路 Spike；不把文献建议视为 GX 实测结论。
