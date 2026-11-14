# 短线 instancing：主审结论

日期：2026-11-14。只读检查源码及已有JSON，未构建、未运行测试/GPU/窗口/benchmark。产品源码未改，工兵实验与报告尚未提交。

结论：**GO进入受控产品化，实验整体计划尚未全部闭环；禁止直接整体复制实验渲染器。** 主矩阵足以支持短线批量提交路线，动态状态画面、混合回退和资源生命周期仍需补证据。保留性能成果，无需因报告问题重跑全部矩阵。

## 1. 原始样本核对

来源：`output/2026-11-13/000603-short-line-instancing/runs/`，共445份，386份ok、59份rejected。rejected单独保留，不能将445份都称为成功运行。

- 5000透明static，按每轮20样本的标准median计算、再取paired ratio中位数：8轮E2/C0 = **0.2172385**，8/8改善。
- 独立取确认轮3..7：paired p50比 **0.2207060**，5/5改善；p95采用脚本nearest-rank口径，比值中位数约 **0.3843**，通过门槛。
- 12项主场景单取后5轮，p50、p95和改善轮数均通过实验判据。median采用中央两项平均与脚本分位点取法会有少量差异，不改变判断；正式报告应统一写明算法。
- pooled整帧p50支持报告的5000透明静态20.11→4.14 ms；这是同一depth采样语义的比较。
- 当前WGSL原始字节SHA-256与identity中的source_hash一致；该字段仅覆盖shader，无法证明完整Rust、依赖、产品源码与测量二进制的身份。

## 2. 动态图像只采了base状态

位置：`src/main.rs:480,497,665,682`。

两条路线都每帧切换alternate，说明数据更新计时有实际工作。但是默认warmup=3、frames=20，最后frame=22，alternate=false；readback仅在循环后执行。因此修改颜色/alpha/宽度/数据、重排、clip变化和pan/scale的图像只覆盖base结尾，不能证明alternate画面正确。

后续按授权补两状态及A→B→A的逐帧图像，在计时外采集，并与控制路径逐帧核对。无需为了补截图重复完整速度矩阵。

## 3. lifecycle名称超出实际内容

`src/workload.rs:485`只构造16条普通update线；`main.rs`保持models长度、renderer尺寸与资源集合固定。没有真实add/remove、resize、放弃encoder、提交失败、扩容后恢复或多帧在途。

每帧等待完成使同步实验具备有限资源安全性，不能证明异步产品生命周期。固定warmup后创建数为0证明稳定规模复用，不能证明churn收敛。产品化必须复用既有arena/FrameUploads/commit_submission协议，补充实际状态序列，禁止另造实验私有Device/queue或每帧wait。

## 4. 不支持项必须保留在有序命令流中

`main.rs:811-815`将不支持Artist计数后continue；`batch.rs::plan_batches`只收到过滤后的dense instance列表。这样无法表达两条支持短线之间穿插一条不支持几何时的批次屏障。

这可用来测支持子集，但不能照搬为产品准入/回退。产品需要同一painter序列中的Batch/Legacy命令或等价表达；遇不支持Artist截断批次，在原位置渲染，然后继续。隐藏Artist、rank边界、精度检查和clip解析也要走产品契约，实验support_of尚不足以直接成为完整产品准入。

Dash目前被depth路线明确拒绝，不能如报告末尾所说回退depth处理；应根据现有能力在prepare之前选择composite整帧回退或明确报错。不得漏线后仍返回完整帧成功。

dash-reject原始结果：E1/E2为supported=0、rejected=4、draws=0，输出白背景。报告“实验draw solid”的描述与源码及计数矛盾，应改为过滤全部dash，画面不构成支持/回退通过。

## 5. 时间和计数解释需修正

- `main.rs:585-587`中C0 submit来自产品cpu.submit，即queue.submit调用时间；encode另由draw总时长扣除pack/submit得到。E2 renderer.submit还包含encoder.finish。两臂submit并非完全相同边界，不能写成单纯“编码10000 draw的8.88 ms”。整帧加速仍有效。
- wait是CPU等提交完成的剩余阻塞，可含驱动/调度/回调成本，也会遗漏submit返回前已执行的GPU工作。本轮GPU timestamp NOT_RUN，禁止把wait直接写成GPU执行时间或据此宣布GPU份额。
- 产品与实验都调用带缓存的LinePreparer；prepare每帧被调用不能证明产品每帧全点重算。候选静态仍逐Artist创建styles/revisions/support/descriptors/batches等Vec，0上传不等于0 CPU打包/分配。
- C0的point_upload_bytes实际写入DepthFrameReport.upload_bytes，包含points、run_ids、uniform。520000 B = 80000点 + 40000 run_ids + 400000 uniform，不能与候选80000点bytes直接按“点上传”对照。候选更新合计为80000点 + 320000 descriptor = 400000 B。
- 部分C0计数字段未接线而默认0，包括bind设置和扫描；不能据此认定实际工作为0。

## 6. opaque采样语义与身份

C0-depth与E2逐sample encoded混合一致，C0-opaque使用不同颜色/resolve域。图像差异有合理机制解释，但未因此获得替换opaque产品管线的许可。首个产品切片优先接depth路线；如接opaque，要分别保留正确颜色域的fragment/pipeline并验证。

scene_hash来源是Rust Scene Debug字符串；报告称与旧JSON输入一致，目前只有公式注释，未见统一输入字节或规范化字段对照。补充完整源码manifest、Cargo.lock、二进制哈希及新旧场景字段身份，后续测量以冻结身份为准，不能把shader hash称为整个实现hash。

## 7. 结构与建议

实验代码职责有初步分离，适合机制spike；`main.rs`超过千行，包含模型适配、两条frame loop、身份、Windows内存统计和手写SHA-256。产品化仅迁移有价值的ABI/批次协议/shader；driver按职责收口，复用现有哈希能力，避免把整套实验脚手架塞入render。

建议下一步：单人继续产品化，公开接口和生命周期由内核所有者统一；先补两状态画面、真实churn/取消及混合屏障，再接入depth短线批次，保留旧segment/join路径。完成后用产品自身开关做同构A/B。原实验GO作为路线选择证据，不直接记为产品PASS。
