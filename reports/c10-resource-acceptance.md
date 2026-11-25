# C10.7 资源验收：离屏生命周期

**离屏短循环通过；C10.7 仍开放。** Windows DX12 Release，960×720、单采样、8 px 散点。5 个独立 renderer，每个交替运行 10k/100k 场景各 4 轮；合计 8 轮预热、32 轮测量。每轮安装并绘制，等 queue completion，再改一条记录并绘制、等待，最后移除。批末销毁 renderer。探针退出 0。

- 40 轮逐次验证：安装加编辑共 3 个 buffer、1 个 bind group、2 次排序；编辑阶段单独写 32 字节 source、4N 字节 index、80 字节 uniform，无新增 buffer/binding。移除幂等，移除后补丁拒绝，累计计数保留。
- 10k 循环 16 个样本：中位数 4.130 ms、nearest-rank P95 16.474 ms；100k：18.982／22.961 ms。P95 在此样本量等于最大值。含点集构造、安装、两次绘制及等待与移除，不含 renderer 创建和销毁。
- 外部 31 个进程快照，时钟 580–2,439 ms；Private Bytes 首／中／末／峰为 15.32／162.37／147.71／179.62 MiB，Working Set 为 19.36／164.98／161.28／184.00 MiB。外部时钟启动点与探针不同，采样未与 renderer 边界对齐；观察窗过短，不能据此判断长期增长或排除泄漏。
- Windows GPU 进程计数器类可查询，单次查询未捕获目标 PID 实例；GPU Dedicated/Shared Usage 缺测。API 创建计数不代表驱动分配或显存驻留。

[循环原始数据](c10-data/lifecycle.csv) · [进程内存样本](c10-data/lifecycle-process.csv)

```powershell
cargo build -p matplotlib-gx-core --offline --release --features gpu-text --example c10_drag_probe
& ./tools/c10_lifecycle_sample.ps1
```

60 秒真实窗口混合输入、OS/DPI 矩阵、窗口输入到提交 P95 与最终总回归仍待验收。此次离屏短循环不替代上述项目。
