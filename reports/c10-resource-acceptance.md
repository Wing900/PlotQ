# C10.7 资源验收：离屏生命周期

**资源验收通过，完整C10声明域结项见 [审计报告](c10-native-interaction-closure.md)。** Windows DX12 Release，离屏生命周期为960×720、单采样、8px散点；5个renderer各8轮10k/100k交替，共8预热+32测量。每轮install/draw/wait/patch/draw/wait/remove，批末drop，退出0。

- 40 轮逐次验证：安装加编辑共 3 个 buffer、1 个 bind group、2 次排序；编辑阶段单独写 32 字节 source、4N 字节 index、80 字节 uniform，无新增 buffer/binding。移除幂等，移除后补丁拒绝，累计计数保留。
- 10k 循环 16 个样本：中位数 4.130 ms、nearest-rank P95 16.474 ms；100k：18.982／22.961 ms。P95 在此样本量等于最大值。含点集构造、安装、两次绘制及等待与移除，不含 renderer 创建和销毁。
- 外部 31 个进程快照，时钟 580–2,439 ms；Private Bytes 首／中／末／峰为 15.32／162.37／147.71／179.62 MiB，Working Set 为 19.36／164.98／161.28／184.00 MiB。外部时钟启动点与探针不同，采样未与 renderer 边界对齐；观察窗过短，不能据此判断长期增长或排除泄漏。
- Windows GPU 进程计数器类可查询，单次查询未捕获目标 PID 实例；GPU Dedicated/Shared Usage 缺测。API 创建计数不代表驱动分配或显存驻留。

[循环原始数据](c10-data/lifecycle.csv) · [进程内存样本](c10-data/lifecycle-process.csv)

```powershell
cargo build -p matplotlib-gx-core --offline --release --features gpu-text --example c10_drag_probe
& ./tools/c10_lifecycle_sample.ps1
```

## 60 秒 Release 窗口混合操作

Windows DX12，100,000 点，32 px 拾取网格。场景原生显示，操作由窗口适配器内部按 800 ms 间隔注入，未经过鼠标驱动或 OS 输入事件。每个六步周期含相机转动、拾取与拖动、释放提案、第二次拖动、取消和同一批稳定 ID 的槽位重排；模拟拥有者按真实期限确认。

- 窗口运行 60,000 ms，87 次提交、87 次应用重绘请求；13 次相机更新、13 次释放、12 次取消、12 次重排。移动缓冲消费 25 次，队列峰值 1、拒绝 0。
- Scatter 累计 39 个 buffer、13 个 bind group（初装加 12 次重排，每次 3/1）；41,601,568 字节 source、24,800,000 字节 index、62 次排序。Line 累计 15 个 buffer／5 个 bind group，32 字节 source。以上为应用计数，不等同显存。
- 外部进程采样 31 次。31.0 s 与 61.4 s 的 Private Bytes 为 146.9／151.7 MiB，Working Set 为 156.6／160.7 MiB；峰值 175.9／185.1 MiB。负载含周期重排；采样没有固定在同一阶段，不给出长期内存稳定或无泄漏结论。
- 6 次 Windows GPU 内存查询，每次返回两个实例；Dedicated Usage 均为 0。一个实例 Shared Usage 始终为 0，另一实例末值为 100.617 MiB、峰值为 100.621 MiB。未将 LUID 对应到具体物理适配器，也未把 Windows 用量解释成 GX 独占驻留。
- 随后复跑普通 Release picking smoke：600.3 ms 定时确认观察，受控 350 ms 内零提交、零应用请求、零数据传输。28 项窗口单测通过。

[进程内存 CSV](c10-data/interaction-soak-memory.csv) · [GPU 内存 CSV](c10-data/interaction-soak-gpu.csv)。窗口日志 `output/c10-interaction/interaction-soak.log`。

```powershell
cargo build -p matplotlib-gx-core --offline --release --features gpu-text --example native3d_window
& ./output/build/cargo/release/examples/native3d_window.exe --picking-points 100000 --picker tiles32 --interaction-soak-seconds 60
```

[最终真实OS矩阵及初轮窗口P95](c10-window-acceptance.md) 已补齐：最终三档各12项ChecksOnly通过，性能另保留120样本基线。最终69项不同测试、all-features和无GPU严格Clippy通过；脚本后复跑三点/百万scan/grid，受控350ms零提交、零应用请求、零data-line/scatter传输。31项最终窗口测试覆盖新增边界，前文28项是长测当时计数。跨DPI硬件、长期泄漏、百万点内存峰值及GPU时间/scanout未补测，未据短时观测外推。
