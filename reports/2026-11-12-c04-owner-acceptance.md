# C04 主代理实际验收

执行授权：用户明确要求“现在验收”。日期：2026-11-12。
证据根目录：`output/2026-11-12/220508-c04-owner-acceptance/`。
机器可读总表：`acceptance-audit.json`；原始命令/退出码在 `logs/`。

**执行已完成，整体 REVIEW_REQUIRED。** 已有功能、图像结构与资源复用观察支持继续集成 C05；当前测量的透明复合路径尚未达到相对 Agg 的提速目标，不能宣称 C04 全部验收通过。

## 本次实际结果

| 检查 | 结果 | 证据与边界 |
|---|---|---|
| 工程 | PASS | workspace fmt、all-targets/all-features 严格 Clippy、C04 独立 driver 严格 Clippy均 exit 0 |
| 正式回归 | PASS | 32 target，399 passed / 0 failed / 6 ignored；含已注册的 C05 A 的20项单测，不包含 B 的 oracle/candidate 执行 |
| 显式 GPU 回归 | PASS | 6项 ignored DX12用例全部实际执行通过，含 post-compute/pre-submit 中止后 Dash/Curve 与控制图逐字节一致 |
| 图像 | REVIEW_REQUIRED | 当前源码重新生成10帧 opaque +7帧 composite，14个负例，无 hard failure；阈值/Baseline未冻结 |
| 窗口 | 已执行 | 8帧 Surface composite，实际尺寸变化1898×1115→1000×700；显示路径无像素读回 |
| 基础资源 | REVIEW_REQUIRED | 受控 resources --execute 真实运行，7类场景齐备，不变量满足；RSS预算未冻结 |
| 透明合成资源 | 观察不变量满足 | 3轮真实设备检查，cold/steady、alpha更新、首次Dash、ring扩容复用、清空与重建图像通过；不等于完整资源预算验收 |
| 性能 | REVIEW_REQUIRED，提速目标未达到 | 新协议5轮×2负载，两侧更新次数完全一致、零像素读回；每轮GX均慢于Agg |

回归使用 `GX_GPU_TESTS=1`，`--jobs 2 -- --test-threads=1`。正式回归399项与另外运行的6项ignored分开记录，共405次通过，无失败。已关闭的终端会话、未运行的测试不能算进这个数字。

## 对称更新下的性能

| 640×480、5个Artist、MSAA4 | Agg各轮p50的中位数 | GX各轮p50的中位数 | 配对speedup中位数 |
|---|---:|---:|---:|
| 仅alpha更新 | 0.998 ms | 2.095 ms | 0.481（0.455–0.510） |
| 几何更新 | 1.081 ms | 4.344 ms | 0.249（0.226–0.254） |

speedup = Agg/GX；小于1表示GX耗时更长。本组场景约为2.1倍/4.0倍耗时，不能归因于像素读回：端点是 update→render-target completion，双方读回计数都为0，PNG在计时结束后才显式导出。

alpha每个测量帧双方 data/path/alpha更新分别为0/0/5；geometry为4/1/0。runner核对变化掩码与全部40个测量帧。每负载5轮交替顺序，原始样本全部保留；没有删慢帧或选择最佳轮。p95 speedup中位数分别0.315/0.202。

本次owner没有让构建、测试、窗口或资源probe与benchmark重叠。采样前后进程快照没有列出匹配的cargo/rustc；B的工作独立于C04。没有持续监测系统/GPU争用或频率，不能声称机器全程空闲。旧`210628`是非对称历史协议，不能从两次数字推断产品优化幅度。

这里只有一个5-Artist场景的两种update负载；不覆盖small/dense、static/pan/update完整矩阵，也不能外推整个GPU引擎或所有图表。

## 图像与身份

- `opaque-images/`：10帧、11个负例；`composite-images/`：7帧、3个负例。两份comparison状态均为REVIEW_REQUIRED，thresholds=null，hard_failures=[]。
- composite最差SSIM约0.998143；Dash首次出现帧MAE约0.0990、SSIM约0.999914。
- 全零clip矩形仍是显式语义分歧：GX Empty、Agg sentinel不裁剪。不能把该帧当作像素兼容已通过。
- 两个image candidate都核对运行前后 source/program/lock/input，且本次汇总重新计算产品与driver哈希，与证据一致。
- 所有图像、PNG校验、负例与状态检查绑定这次运行；旧图像仍保留原身份。

## 资源执行

`core-resources/`保存实际受控执行回执：EXECUTED、pre/post身份一致；7/7场景齐备，steady零分配零上传，clear后零逻辑驻留，churn工作集增长0字节；该probe进程peak RSS=313675776字节（约299MiB）。未冻结任何RSS/VRAM预算，gate正确退出2。

另新增临时公共API实验`tmp/c04-owner-acceptance/resource-probe/`，执行3轮创建/销毁：

- 首次coverage/binding各创建1次；四次相同帧均不重建，几何零上传，图像与控制帧完全一致。
- alpha变化无scratch/ring重建，像素确实改变。
- 由1层增至2层并首次加入Dash，coverage复用、ring恰好扩容1次；下一帧复用。
- clear后Line/Path逻辑驻留均为0；空帧清屏，无历史像素；重建几何复用合成目标，图像回到控制帧。

原始记录在`composite-resources.json`。这些是资源功能观察，不能证明物理显存即时回收。该实验不覆盖合成RSS/VRAM预算、Resize资源峰值或真实设备丢失。

## 最终判断与下一步

验收执行不再停在“未运行”。当前C04可以作为实验性功能继续与C05集成，但不能以“GPU加速已经达成”关闭任务。

下一项性能工作应先分解prepare/upload/compute/coverage/composite/wait成本，再决定优化；现有计数不能证明哪一阶段占了主要耗时。本轮没有重写描边算法或修改产品代码。

完整C04仍缺图像阈值/Baseline批准、资源预算与更广生命周期覆盖、设备present失败注入，以及完整性能矩阵。没有自行放宽门槛，也没有把旧证据重新贴到新源码。

临时执行程序与选定产品/runner源码已随`source-snapshot.zip`、`source-snapshot.manifest.json`归档。该包为源码摘录，非完整独立构建分发。工作区仍有并行开发的未提交改动，本轮未commit/push。
