# C04 透明合成性能调查：上传粒度与逐层 pass

用户要求主代理亲自调查。执行跨越 2026-11-12 / 13 午夜；证据按开始日期保存于 `output/2026-11-12/235210-c04-profile/`。本轮为实际 DX12 性能实验，未启动单元测试或正式验收。

## 结论与下一步

当前小型 5-Artist 场景的明显成本来自碎片 staging 上传、CPU 命令编码/finish，以及逐层 coverage/resolve/composite。数学准备计算很短。继续将这些计算搬到 GPU，收益有限。

**优先实现可复用的 frame upload batch，再评估合成区域与 pass 调度。保留折线、Round、Dash、Curve 的绘制数学。** 隔离批量上传 spike 在三轮中使几何更新耗时降低 44.8%–48.6%，输出末帧 PNG 六组 A/B 全部哈希相同。这个结果支持调整上传组织方式。

该 spike 仍慢于此前同机约 1.08 ms 的 Agg 几何负载；本轮没有重跑 Agg，因此不产生新的跨引擎 speedup 或性能 PASS。

## 实验边界与证据

- 环境：Intel Iris Xe / DX12 / wgpu 30.0.1，release，640×480，默认 MSAA4。
- 固定负载：原有 `timing-alpha.json` 与 `timing-geometry.json`；5 warmup + 40 measured frames，更新规则维持原 driver。
- 端点：更新开始至本次 render-target submission 完成；计时内无像素读回、PNG、文件写入、present/vsync。
- 产品源码及原 driver 的调查前后文件哈希一致：`diagnostic-summary.json` 中 `original_source_changed=[]`。
- 插桩及 spike 位于 `tmp/c04-profile-235210/snapshot2/`，独立 target 为 `output/build/c04-profile/`；产品源码未改。
- 最终可执行文件、源码/脚本 ZIP、原始帧样本、输入/源码/程序身份、PNG 与产物哈希均已归档。`diagnostic-sources.zip` 保存最终副本及构造脚本；早期诊断构建可按 setup → add-nested → refine 顺序重建，最终再执行 batch-spike 脚本并修正 BufferViewMut 的 slice 调用。
- 第一次 setup 中断后 shell 继续构建了不完整副本；其结果未纳入分析。该构建占用了默认 target。调查结束已用原 manifest `--release --locked --offline` 重建原 `c04-composite-paired`，日志见 tmp 下 `restore-original-build.log`。

## 1. CPU 分段：上传数据少，调用成本高

未启用 GPU timestamps 的轮次中，CPU `draw` 调用约 0.80–0.88 ms（alpha）和 1.94–2.32 ms（geometry）；CPU 准备、编码、finish、submit 都包含其中。`encoder.finish()` 在最初轮次中约 0.47–0.66 ms，值得后续进一步拆分 validation/backend 处理。

逐次包装真实 `Queue::write_buffer` 后获得：

| 负载 | 每帧 write 次数 | 总 payload | write 调用耗时之和 p50 | CPU preparer 耗时之和 p50 |
|---|---:|---:|---:|---:|
| alpha-only | 5 | 160 B | 0.27–0.30 ms | 约 0.0005–0.0006 ms |
| geometry update | 25 | 920 B | 1.16–1.44 ms | 约 0.0035–0.0042 ms |

`alpha-cpu-4.json` / `geometry-cpu-4.json` 逐帧保存 `trace.write_calls`，每项为 `[payload_bytes, elapsed_ns]`。例如 alpha 的五次写均为 32 B；geometry 包含 points、run ids、uniforms、dash pattern/ranges、curve controls 等写入。

preparer 测量只涵盖 `LinePreparer::prepare` / `CurvePreparer::prepare`，包含缓存命中或扫描/局部坐标准备；资源规划和字节打包仍在外层。write 调用计时包含 native staging/校验/调度的 CPU 成本，不能解释为这几百字节的总线传输时间。

本机安装的 wgpu 30.0.1 `src/api/queue.rs` 文档说明 native `write_buffer` 使用临时 staging 分配，传输在下一次 submit 前执行；它建议用 StagingBelt 或显式 buffer 降低短生命周期分配。此次未进一步拆 allocator、driver 与锁耗时，具体 native 子项仍待底层 profiler 确认。

## 2. GPU timestamps：计算量有限，逐层 coverage 占大头

timestamps 插在同一 encoder 的 compute、clear、每层 coverage 和 composite 前后。resolve/map 使用额外 submission，发生在测量端点结束后。时间戳读回为诊断元数据；无计时内像素读回。

| MSAA4 负载 | compute | scene clear | coverage 总和 | composite 总和 | GPU 总区间 |
|---|---:|---:|---:|---:|---:|
| alpha-only，两轮 p50 范围 | 约 0 | 0.012–0.013 ms | 0.431–0.515 ms | 0.129–0.160 ms | 0.569–0.691 ms |
| geometry，两轮 p50 范围 | 0.307–0.311 ms | 0.011–0.012 ms | 0.421–0.427 ms | 0.131–0.132 ms | 0.870–0.877 ms |

5 层对应 1 次 scene clear + 5 次 coverage（含 resolve）+ 5 次 composite，共 11 个 render pass。所有 Artist 均走 coverage scratch，然后 Source-over 到 scene；当前 composite 对整个有效 scissor 绘制 fullscreen triangle。

GPU 区间从 compute 开始至最后合成结束，排除了队列前置 staging copy。时间戳插桩和额外 query submission 会影响命令/驱动开销与设备时钟；它是归因工具，不替代无插桩验收样本。

CPU blocking wait 包含 GPU 队列执行、前置上传、驱动完成通知与线程唤醒。不得将 GPU 区间再与整个 wait 相加，也不得把 `wait − GPU区间` 全部认定为线程唤醒。

## 3. 因果对照：层数与 MSAA

层数实验复制相同实线，保持相同尺寸和 MSAA4，仅改变层数；使用 diagnostic 输入，driver 的固定 5 层检查仅在副本中推广为输入 Artist 数。alpha-only/geometry 的原有计算检查保留。

| 相同简单线条层数 | 整帧 p50 | GPU 区间 p50 |
|---:|---:|---:|
| 1 | 0.569 ms | 0.116 ms |
| 3 | 1.438 ms | 0.350 ms |
| 5 | 1.885 ms | 0.597 ms |
| 10 | 3.214 ms | 1.014 ms |

此单轮扫参支持逐层 pass/上传的重复成本随层数增长；它无法区分 pass 数、uniform 上传、coverage 工作与 scene 带宽各自贡献，不能单独据此承诺减少 pass 后的收益。

将同一 5-Artist 负载改为 MSAA1：alpha GPU 区间降到约 0.268 ms，geometry 降到约 0.571 ms；coverage 约 0.146–0.147 ms。整帧仍约 2.01 / 3.99 ms。CPU 成本依然存在。**MSAA1 改变画质，仅作成本探针，未修改产品 MSAA4 契约。**

早期 ablation 输入的 id 不符合 alpha 后缀约定，触发原 driver 的 geometry 检查，未产出结果；随后修正 diagnostic id 并重跑。`geometry-msaa1.json` 是先前成功的重复样本，表中采用 `*-msaa1-final.json`。

## 4. 因果对照：只改上传组织，绘制数学不动

最终同一诊断二进制通过 `GX_C04_BATCH_UPLOAD=0/1` 切换：

- 0：调用真实 `queue.write_buffer`。
- 1：收集目标 buffer / offset / bytes，构造单个 mapped-at-creation COPY_SRC buffer，在独立 upload encoder 中按原顺序复制，再以 `[upload_commands, draw_commands]` 一次提交。
- 每帧仍创建 staging buffer，尚无复用池；保持 copy-before-compute/render 顺序，保留 MSAA4、所有 shader 和全部层。
- 每轮先原上传、后批量上传，alpha/geometry 交错，三轮；顺序未随机化。原始数据全部保留，未择优剔除慢帧。
- 每个进程计时结束后，显式导出末帧 PNG；同场景同轮两种方式 PNG SHA-256 完全一致，共六组。该检查覆盖末帧，尚未覆盖所有中间帧或完整失败重试/资源生命周期。

| 负载 / 轮次 | 原上传 p50 | batch p50 | 同轮速度比 |
|---|---:|---:|---:|
| alpha / 1 | 2.1058 ms | 1.7294 ms | 1.218× |
| alpha / 2 | 1.9022 ms | 1.7514 ms | 1.086× |
| alpha / 3 | 1.9417 ms | 1.8110 ms | 1.072× |
| geometry / 1 | 4.4340 ms | 2.4475 ms | 1.812× |
| geometry / 2 | 4.5526 ms | 2.3396 ms | 1.946× |
| geometry / 3 | 4.4134 ms | 2.3244 ms | 1.899× |

末帧 PNG 相同与三轮同方向收益，支持将 batch 上传纳入下一项产品开发。收益属于本机、本负载的隔离 spike；正式产品尚无该优化。

## 5. 产品实现建议与关闭条件

1. 增加独立、设备相关的 upload 模块：frame-local UploadBatch 收集 copy，统一处理对齐、大小和提交顺序；Line/Dash/Curve/Composite 资源模块通过明确接口请求上传。避免全局 thread-local 拦截进入产品。
2. 先将 composite uniform ring 按对齐后的 slot 打包后一次上传，覆盖 alpha-only 最直接的五次小写。再接入几何 buffer 的 staging batch。保持资源模块的 revision/cache key 职责。
3. staging pool 通过 submission completion 回收；定义未提交、abort、失败重试、扩容和设备丢失时的所有权。GPU 使用期间不得映射或重写同一区域。现有 commit_compute/abort_compute 身份与提交协议保留。
4. 固定 workload 重跑无插桩 A/B，再做图像逐帧及资源/失败恢复验证；用户明确要求后运行相关正式测试。不得直接将 spike 计为统一 PASS。
5. 上传优化后，再测量 coverage 区域收缩、composite scissor、逐层 pass 调度。必须保留 Artist 顺序、交叠覆盖与 Source-over 语义，不能随意将同一 Artist 的几何 alpha 逐三角形直接混合。

复现最终 A/B：解压快照，release 编译快照 driver；设置 `GX_C04_GPU_TRACE=0`，分别令 `GX_C04_BATCH_UPLOAD=0/1`，运行 `c04-composite-paired <原timing负载> <新json> --verify-png <新png>`。无 GPU query resolve 的 A/B 为上传 spike 的主证据。

本轮未修改产品算法、验收阈值或 Baseline，未 commit/push。工程功能与性能验收状态沿用此前报告。
