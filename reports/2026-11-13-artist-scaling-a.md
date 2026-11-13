# 多 Artist 规模扩展：500 / 2000 / 5000 对照 Matplotlib Agg

日期：2026-11-13
任务：`tmp/performance-investigation-tasks/task-a-artist-scaling.md`
权威运行：`output/2026-11-13/143542-artist-scaling-a/`
可视化入口：`output/2026-11-13/143542-artist-scaling-a/visualization/index.html`

## 结论

1. **各 N 的配对结果**：完整表见第 4 节。opaque/static 的 GX p50 为 0.92 / 2.02 / 5.46 / 17.19 ms（N=50/500/2000/5000），Agg 为 1.34 / 9.26 / 38.90 / 99.31 ms，速度比 1.46x / 4.59x / 7.12x / 5.78x；opaque/update 的 GX p50 为 2.94 / 14.81 / 37.23 / 98.10 ms，Agg 为 2.13 / 16.61 / 70.83 / 179.85 ms，速度比 0.73x / 1.12x / 1.90x / 1.83x；transparent/static 的 GX p50 为 15.57 / 114.13 / 2066.24 ms，Agg 为 1.50 / 9.94 / 39.34 ms，速度比 0.10x / 0.09x / 0.02x；transparent/update 的 GX p50 为 19.91 / 116.50 / 2162.62 ms，Agg 为 2.13 / 17.77 / 70.13 ms，速度比 0.11x / 0.15x / 0.03x。
2. **可扩展与退化**：opaque 单 pass 路径可扩展，耗时随 artist 数近似线性增长，N>=500 时静态帧保持 4.6x 到 7.1x 于 Agg。transparent 路径退化，实际走 sequential fallback，`scene_passes = N+1`、`coverage_passes = N`、`composite_passes = N`，pass 数与 N 严格成正比，N=2000 时 2.07 s，仅为 Agg 的 0.02x；N=5000 在 encode 前被 4096 artist 上限拒绝。
3. **静态帧的 O(N) 工作**：数据不变时没有上传、没有 buffer 创建、`data_point_scans = 0`。每帧仍有的 O(N) 工作是 2N 个 draw 和 N 次 scissor，这是把这批 artist 真正画出来所必需的工作。固定成本证据：N=50 静态帧 100 draw 用 0.92 ms，约 9.2 us/draw；N=5000 时 10000 draw 用 17.19 ms，约 1.7 us/draw，说明存在约 0.7 到 0.9 ms 的每帧固定开销，其余随 draw 数增长。
4. **增长来源**：已证部分为对象数量本身。opaque 每帧 draw 精确等于 2N，scissor 等于 N，render pass 恒为 1，耗时随 N 增长。transparent 的额外成本来自退路：每个 artist 一次 coverage clear 加 resolve，再做一次全目标颜色读和写，每层 3,993,648 B，另有 1,228,800 B 的场景清屏。N=2000 时估算 7,988,524,800 B，N=50 时已需要 76.8 MB，超过 64 MiB 预算。点数的影响较小：同样 500 个 artist，点数从 2 增到 128（64 倍），GX 静态帧从 2.02 ms 增到 5.94 ms（2.94 倍），Agg 从 9.26 ms 增到 18.90 ms（2.04 倍）。像素交叠没有单独隔离测量，本轮只记录固定位置产生的真实交叠。
5. **下一项建议**：只做一项架构优化，把 transparent 合成从全幅 coverage 目标改为按 artist 有界矩形分配和读写。全幅每层 1,536,000 B 是预算和带宽的双重瓶颈；按短线约 30x30 px 的包围盒估算，单层可降到 10 KB 量级，500 到 2000 层才有可能留在 64 MiB 内并批处理。Atlas 还受 480N <= max_texture_dimension_2d 限制（本机 16384，N=34 已到顶），需要二维分页布局；这不改变上述第一优先级。

## 暴露的问题（按优先级）

产品层面有 3 个硬问题，另有 1 个次要性能问题和 1 个测量缺口。

| 优先级 | 问题 | 证据 |
|---|---|---|
| P0 | transparent 合成在最小规模就退化为逐 artist 全幅 pass | N=50 已需 50 x 1,536,000 B = 76.8 MB，超过 64 MiB 预算；480x50 = 24,000 超过 16384 atlas 上限。N=2000 时 2066.24 ms，为 Agg 的 0.02x；N=50 也只有 0.10x |
| P1 | 4096 artist 上限让 5000 条透明帧在 encode 前被拒绝 | 6 条记录均为 `composite plan exceeds 4096 artists`，没有降级渲染；同场景 Agg 可正常画出 |
| P1 | GX 驻留内存显著高于 Agg，需确认是缓冲池保留还是真实占用 | transparent N=2000 峰值 1558 MiB，opaque N=5000 峰值 1262 MiB；Agg 同期 74 与 94 MiB |
| P2 | opaque update 在 50 条时慢于 Agg，固定开销压过少量 draw | N=50 为 0.73x，N=500 回到 1.12x，交叉点在 50 到 500 之间；N=50 每帧 2.94 ms，其中 wait 2.37 ms |
| 观测缺口 | transparent 路径没有 CPU pack/submit 计数 | 产品在该路径返回 null；CPU 成本只能从 draw 与 wait 总时间推断，无法单独归因 |

前 3 项是产品层面的问题；P2 只影响很小的场景；最后一项不改变耗时结论，只限制 CPU 侧的归因精度。先修 P0，P1 的内存问题会随全幅分配与流量一起下降。

## 环境与身份

| 项 | 值 |
|---|---|
| 仓库 | `D:/project_2/matplotlib-GX-dev/matplotlib-GX` |
| 产品源码 | 114 文件，sha256 `eea7486ee22910fabe48bd4d55b9d5035db0d2d2a2104797b4704a19edd007e8` |
| 运行前后源码一致 | 是 |
| 计时用 driver | `artist-scaling.exe`，sha256 `353d933cc03eb702bec45cc67295530fb369e994fd60f4b28e95af164472e449` |
| 图像验证用 driver | 同一源码的验证分支修正后重建，sha256 `621460975fd25112ce8853adbdec5270a4ef655bbb7bcd562e02e07adba37cd7` |
| driver `Cargo.lock` | sha256 `7cf855bb48b24b4e9ea6c54e7cac0df911af3c87a828ecc2a8e8e4352c468f8f` |
| Agg 参考脚本 | sha256 `bd5cfff96d5b18b57df7c25fb08857cde0100d5655f0cab8399a5de37da9f7f8` |
| Python | 3.12.1 |
| Matplotlib | 3.11.2 |
| numpy | 2.5.4 |
| Agg 二进制 | `_backend_agg.cp312-win_amd64.pyd`，sha256 `416f902ecdb31fbc7e49c5b356a04e738fd53c8a1ba3f6faa62764a0d70ea70a` |
| Rust / Cargo | rustc 1.99.1 / cargo 1.99.1 |
| GPU | Intel(R) Iris(R) Xe Graphics，Dx12，驱动 31.0.101.4502 |
| 画布 | 640x480，100 DPI，MSAA4，白色背景，无坐标轴、文字和布局 |
| 采样 | release，3 轮交替，3 帧预热 + 20 帧测量，全部逐帧样本保留 |
| GPU 锁 | `tmp/performance-investigation-tasks/gpu-benchmark.lock`，owner `artist-scaling-a`，运行期间独占 |
| 运行时间 | 2026-11-13T14:35:42 至 14:44:31 |

计时 driver 与图像验证 driver 的差异只在 `--verify` 分支读取目标的方式：transparent 帧改用 `export_composite_scene()` 读取合成场景，opaque 仍用 `readback()`。计时循环、输入、提交与等待路径没有改动。图像验证用重建后的二进制；计时数值来自 `env.json` 记录的二进制。

输入身份（18 个 workload，均为确定性生成）：

```text
n50-p2-opaque-static.json            42b9c368b93d9bdc46436e185c2addf2c773680f513127139a954cdefd2fbb19
n50-p2-opaque-update.json            310d21b75cdf32d5bcc02e5458548c9c6646d0e0d10218a539f29ce893c941b8
n50-p2-transparent-static.json       2b7aa5c2608affaae5bb2f3abec1570bb9d8b15433f0fdaf600912855922aae4
n50-p2-transparent-update.json       c19652aeca27463d79b16038071e68fb782e7f7c1fe78c5a3d7858b22c92a97e
n500-p2-opaque-static.json           51dd4e1ede22fdd431915064fe8387cc9e7a08b4f06afcab022782810c692635
n500-p2-opaque-update.json           04ad767c29868c5b8bdfa6ef20c4800d47eb98885e825b428b9e2033df17c5b7
n500-p2-transparent-static.json      64d57fea883c2e63553279166c1a2651bb1d78807c4fd270f2ede16a2d9572cd
n500-p2-transparent-update.json      848e05ef68bf905fe2cfc7b0f962745738a638847103ad91f8400579ffa470f9
n500-p128-opaque-static.json         ab82bea0a192a0c8b67fad3e8cbc43a0c4b449fd97d18e3a26891f07407e3474
n500-p128-opaque-update.json         bff046a47f66c9becabfef0025c191f23a9929389e57cd4dc6a0df1b58650d7e
n2000-p2-opaque-static.json          5da62b82abe6ea970f0f5652e7f259eeb019d110df3fbd47966b6e3299949502
n2000-p2-opaque-update.json          b266eaae16259565fd63c0326d1c99644391d9f73ef6b8dbad8870217168973b
n2000-p2-transparent-static.json     9d6059a85ac09ccbb28eb188527de50ca125cd91da6c99a85b58839e0bca2b46
n2000-p2-transparent-update.json     a409802bd5e28a71c25f06b0287658353ce732c914ee213522c26b34d65c7f7b
n5000-p2-opaque-static.json          ea27d989fd4456cf5ccd34c2c175b51c64c7a0fecf26dec3d7811feb5ad28dc4
n5000-p2-opaque-update.json          ee235408499877f93f8d9f696114eba6b6967bf626d9cc3f6e745f44d465ba20
n5000-p2-transparent-static.json     63ec2c2a29cc749e81f2fa093ea6461672a3eb4b588640d7164eaae6c59029b7
n5000-p2-transparent-update.json     942db4711fbb9ed731680cc6e56cde7a936a5760f4e3ec9e1fe669f4bc44e0fa
```

## 场景与执行

- 主矩阵：N = 50 / 500 / 2000 / 5000，每个 artist 固定 2 个点，opaque 与 alpha=0.5 transparent 两种语义，static 与 update 两种模式。位置按确定性公式生成，线宽 2 pt，Butt cap、Bevel join，颜色 8 色循环，顺序固定。
- 补测：N=500、每条 128 点的 opaque 折线，static 与 update 各一组。
- 双方读取同一份 workload JSON；同一画布、视图范围、颜色、线宽、cap/join、alpha、顺序，无 clip。
- 计时端点：GX 从 update 提交到 `wait_for_last_draw` 完成；Agg 从 update 到 `canvas.draw()` 返回。计时区间内没有像素读回、PNG、文件 I/O、输入生成或进程启动。
- 3 轮交替执行，GX 先/Agg 先交替，避免固定顺序偏差。每轮 3 帧预热 + 20 帧测量，保留每帧样本、最慢帧和每轮 p50/p95；跨轮取中位数。
- update 模式在测量帧内 update/static 交替。统计只取 `updates > 0` 的 10 帧作为 update 成本；这些帧每帧实际更新 N 条线（GX `updates = N`，Agg `update_counts = N`），双方都把每条线设置为同一份替代点集。static 帧保留在原始记录中，不计入 update 行的 p50/p95，避免把静态帧混进 update 数字。
- 每轮运行前获取 GPU 锁，结束后释放；未删除他人锁，未运行其他会干扰采样的构建或实验。

## 结果表

各表使用 3 轮中位数。速度比 = Agg / GX。`GX draw` 对 opaque 是实际 encoded draw，对 transparent 是 `prepared_draws`（该路径的 encoded draw 字段为 0，实际绘制的是一次 coverage draw 与一次 composite draw，见第 5 节）。`passes` 是 `scene_passes`，`coverage passes` 是 `coverage_passes`。上传为每帧最大值；static 帧为 0。RSS 为进程自报 `PeakWorkingSetSize`。

### opaque / static

| N | 点数 | 样本/轮 | 路径 | GX p50 | GX p95 | Agg p50 | Agg p95 | 速度比 p50 | 速度比 p95 | GX draw | GX wait | CPU pack/submit us | passes | coverage passes | 上传 KiB/帧 | RSS GX/Agg MiB | 选路原因 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 50 | 2 | 20 | opaque-single-pass | 0.92 | 1.20 | 1.34 | 1.66 | 1.46x | 1.38x | 100 | 0.73 | 18/138 | 1 | 0 | 0.0 | 119/61 | opaque single pass |
| 500 | 2 | 20 | opaque-single-pass | 2.02 | 2.53 | 9.26 | 10.18 | 4.59x | 4.02x | 1000 | 1.04 | 149/720 | 1 | 0 | 0.0 | 224/64 | opaque single pass |
| 500 | 128 | 20 | opaque-single-pass | 5.94 | 10.97 | 18.90 | 20.40 | 3.18x | 1.86x | 1000 | 3.86 | 354/1382 | 1 | 0 | 0.0 | 233/91 | opaque single pass |
| 2000 | 2 | 20 | opaque-single-pass | 5.46 | 6.26 | 38.90 | 41.34 | 7.12x | 6.60x | 4000 | 1.33 | 748/2994 | 1 | 0 | 0.0 | 570/74 | opaque single pass |
| 5000 | 2 | 20 | opaque-single-pass | 17.19 | 19.39 | 99.31 | 106.95 | 5.78x | 5.52x | 10000 | 3.57 | 2495/8556 | 1 | 0 | 0.0 | 1262/94 | opaque single pass |

### opaque / update

| N | 点数 | 样本/轮 | 路径 | GX p50 | GX p95 | Agg p50 | Agg p95 | 速度比 p50 | 速度比 p95 | GX draw | GX wait | CPU pack/submit us | passes | coverage passes | 上传 KiB/帧 | RSS GX/Agg MiB | 选路原因 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 50 | 2 | 10 | opaque-single-pass | 2.94 | 3.34 | 2.13 | 2.61 | 0.73x | 0.78x | 100 | 2.37 | 43/333 | 1 | 0 | 4.3 | 119/61 | opaque single pass |
| 500 | 2 | 10 | opaque-single-pass | 14.81 | 19.75 | 16.61 | 17.83 | 1.12x | 0.90x | 1000 | 10.31 | 424/2286 | 1 | 0 | 43.0 | 228/64 | opaque single pass |
| 500 | 128 | 10 | opaque-single-pass | 17.02 | 19.06 | 38.25 | 40.44 | 2.25x | 2.12x | 1000 | 11.87 | 728/2265 | 1 | 0 | 781.2 | 237/91 | opaque single pass |
| 2000 | 2 | 10 | opaque-single-pass | 37.23 | 41.19 | 70.83 | 75.68 | 1.90x | 1.84x | 4000 | 21.55 | 1594/8638 | 1 | 0 | 171.9 | 585/75 | opaque single pass |
| 5000 | 2 | 10 | opaque-single-pass | 98.10 | 103.65 | 179.85 | 188.95 | 1.83x | 1.82x | 10000 | 56.25 | 4916/21834 | 1 | 0 | 429.7 | 1296/95 | opaque single pass |

### transparent / static

| N | 点数 | 样本/轮 | 路径 | GX p50 | GX p95 | Agg p50 | Agg p95 | 速度比 p50 | 速度比 p95 | GX draw | GX wait | CPU pack/submit us | passes | coverage passes | 上传 KiB/帧 | RSS GX/Agg MiB | 选路原因 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 50 | 2 | 20 | sequential-fallback | 15.57 | 19.96 | 1.50 | 1.65 | 0.10x | 0.08x | 100 | 9.42 | - | 51 | 50 | 0.0 | 149/61 | 顺序 fallback: N x 1,536,000 B > 64 MiB budget, 480N > 16384 atlas limit |
| 500 | 2 | 20 | sequential-fallback | 114.13 | 155.77 | 9.94 | 10.93 | 0.09x | 0.07x | 1000 | 57.36 | - | 501 | 500 | 0.0 | 475/64 | 顺序 fallback: N x 1,536,000 B > 64 MiB budget, 480N > 16384 atlas limit |
| 2000 | 2 | 20 | sequential-fallback | 2066.24 | 2249.40 | 39.34 | 41.93 | 0.02x | 0.02x | 4000 | 432.62 | - | 2001 | 2000 | 0.0 | 1558/74 | 顺序 fallback: N x 1,536,000 B > 64 MiB budget, 480N > 16384 atlas limit |
| 5000 | 2 | 0 | 未进入渲染：composite plan 超过 4096 artist 上限 | - | - | - | - | - | - | - | - | - | - | - | - | - | - |

### transparent / update

| N | 点数 | 样本/轮 | 路径 | GX p50 | GX p95 | Agg p50 | Agg p95 | 速度比 p50 | 速度比 p95 | GX draw | GX wait | CPU pack/submit us | passes | coverage passes | 上传 KiB/帧 | RSS GX/Agg MiB | 选路原因 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 50 | 2 | 10 | sequential-fallback | 19.91 | 26.51 | 2.13 | 2.51 | 0.11x | 0.09x | 100 | 12.43 | - | 51 | 50 | 4.3 | 149/61 | 顺序 fallback: N x 1,536,000 B > 64 MiB budget, 480N > 16384 atlas limit |
| 500 | 2 | 10 | sequential-fallback | 116.50 | 122.08 | 17.77 | 18.55 | 0.15x | 0.15x | 1000 | 61.44 | - | 501 | 500 | 43.0 | 479/64 | 顺序 fallback: N x 1,536,000 B > 64 MiB budget, 480N > 16384 atlas limit |
| 2000 | 2 | 10 | sequential-fallback | 2162.62 | 2514.56 | 70.13 | 74.01 | 0.03x | 0.03x | 4000 | 443.32 | - | 2001 | 2000 | 171.9 | 1574/74 | 顺序 fallback: N x 1,536,000 B > 64 MiB budget, 480N > 16384 atlas limit |
| 5000 | 2 | 0 | 未进入渲染：composite plan 超过 4096 artist 上限 | - | - | - | - | - | - | - | - | - | - | - | - | - | - |

## 逐帧计数与扩展归因

### opaque 单 pass

| N | draw | encoded draw | scissor | render pass | resolve | submit | wait | buffer 创建 | 上传 | data_point_scans |
|---|---|---|---|---|---|---|---|---|---|---|
| 50 | 100 | 100 | 50 | 1 | 1 | 1 | 1 | 0 | 0 | 0 |
| 500 | 1000 | 1000 | 500 | 1 | 1 | 1 | 1 | 0 | 0 | 0 |
| 2000 | 4000 | 4000 | 2000 | 1 | 1 | 1 | 1 | 0 | 0 | 0 |
| 5000 | 10000 | 10000 | 5000 | 1 | 1 | 1 | 1 | 0 | 0 | 0 |

- 每帧一次 clear、一次 render pass、一次 MSAA resolve、一次 submit、一次显式 wait。没有 compute pass，没有逐 artist 的 pass 切换。
- 稳态帧 `buffer_creations = 0`；只有验证时的首帧会为每条线新建缓冲，例如 N=500 时首帧创建 500 个。
- static 帧上传字节为 0，`data_point_scans = 0`，说明已提交的 revision 被直接消费，没有重新扫描数据。
- update 帧每帧一次分组上传，3 次 upload op：points、run ids、uniform。字节为每个点 12 B（8 B point + 4 B run id）加每个 artist 64 B uniform；2 点/线时等于 88 B/artist，N=5000 对应 440,000 B（429.7 KiB）。总量 4.3 / 43.0 / 171.9 / 429.7 KiB，500x128 场景为 800,000 B（781.2 KiB）。
- CPU 准备与提交随 N 增长，但仍远小于整帧：N=5000 static 的 pack/submit 为 2.50 / 8.56 ms，整帧 17.19 ms。

### transparent sequential fallback

| N | scene_passes | coverage_passes | coverage_resolves | composite_draws | composite_passes | coverage_targets | merged | 估算字节 |
|---|---|---|---|---|---|---|---|---|
| 50 | 51 | 50 | 50 | 50 | 50 | 1 | false | 200,911,200 |
| 500 | 501 | 500 | 500 | 500 | 500 | 1 | false | 1,998,052,800 |
| 2000 | 2001 | 2000 | 2000 | 2000 | 2000 | 1 | false | 7,988,524,800 |

- 每层字节：coverage clear 1,228,800（640x480 MSAA4 R8）+ resolve 307,200 + 颜色读 1,228,800 + 颜色写 1,228,800 + uniform 48 = 3,993,648 B；另有一次 1,228,800 B 的场景清屏。
- N=50 时 50 层就需要 76,800,000 B，已经超过 64 MiB（67,108,864 B）预算；`merged = false` 从最小规模就成立，与代码里的 `fits(spec, required)` 判断一致（`render/composite/frame/encode.rs:84`，`render/coverage/gpu.rs:132`，`render/coverage/pool.rs:22`）。
- atlas 需要把 N 个 480 行 tile 纵向堆叠，480x50 = 24,000 已超过本机 `max_texture_dimension_2d = 16384`，`AtlasLayout::plan` 返回 None（`render/coverage/atlas.rs:30`，`render/composite/frame/encode.rs:89-105`）。因此两条批量路径在本场景都不可用，产品按设计退到逐 artist coverage/composite。
- 耗时中等待占比随 N 增大：N=2000 static 的 p50 为 2066.24 ms，其中 wait 中位 432.62 ms；draw 中位约 1.63 s。等待与绘制都随 pass 数增长。
- 该路径的 `encoded_draws` 为 0 是统计口径：线条 draw 被记录在 `prepared_draws`（2N），实际提交的是 coverage draw（2N）加 N 次 composite draw。

### 增长归因

已证：

- opaque 的 draw、scissor 与 N 精确成比例，pass 数恒定，稳态无资源创建。规模增长来自 artist 对象数量。
- transparent 的 scene/coverage/composite pass 数与 N 精确成比例，估算字节随 N 线性增长。规模增长来自逐 artist pass 和全幅颜色读写。
- 点数的边际成本较小：同样 500 个 artist，2 点与 128 点的 GX 静态帧为 2.02 ms 与 5.94 ms，点数 64 倍只带来 2.94 倍耗时；Agg 为 2.04 倍。
- Agg 的耗时随 N 近似线性：1.34 / 9.26 / 38.90 / 99.31 ms。

推断（未用 GPU profiler 单独隔离）：

- transparent 在 N=500 到 2000 之间的超线性（114 ms 到 2066 ms，artist 数 4 倍，耗时 18 倍）来自全幅颜色读写在带宽上饱和，加上 pass 切换和 resolve 的固定成本。本轮只有 pass 计数与估算字节支持这一解释。
- 像素交叠对耗时的影响未单独测量；本轮只保留固定位置产生的交叠，双方一致。
- opaque 的固定成本约 0.7 到 0.9 ms/帧，由 N=50 与 N=5000 两个端点推算；没有做空场景对照。

## 实际选路证据

- opaque 每帧 `path = opaque-single-pass`，`FrameReport.scene_passes = 1`，`composite = null`。这是产品默认的单 pass 直绘路径。
- transparent 每帧 `path = sequential-fallback`，`merged = false`，`coverage_targets = 1`，`scene_passes = N+1`，`coverage_passes = N`。实际执行的是逐 artist coverage 加 composite，未使用 atlas，也未使用多 target 合并。
- 选路不是由本实验强制：driver 只调用 `draw_frame_composite`，路径由产品在 `render/composite/frame/encode.rs` 内根据预算与维度决定。
- N=5000 transparent 在 encode 前失败，错误为 `error: transparent frame: composite: composite plan exceeds 4096 artists`，来自 `MAX_ARTISTS_PER_FRAME = 4096`（`render/composite/layer.rs:44`，`render/composite/mod.rs:175`）。3 轮、static/update 共 6 条记录全部记为 rejected，没有当作耗时样本，也没有补 0。对应日志在 `logs/n5000-p2-transparent-*.gx_r*.err.log`。
- Agg 侧 N=5000 transparent 正常运行，wall time 3.2 到 3.3 s（static）与 4.0 到 4.2 s（update），说明拒绝来自 GX 的 artist 上限，场景本身可画。

## 图像验证

图像验证单独运行，不在计时区间内。每个场景在初始状态画一帧（verify 帧，frame 0），GX 保存 RGBA，Agg 保存 PNG，再按同一 ink 阈值（与白色差 > 8）计算 ink 数、IoU、包围盒和差图。GX 为 MSAA4，Agg 为解析抗锯齿，边缘取整不同，因此结构指标与 bbox 是主判据。

| 场景 | GX ink | Agg ink | ink IoU | bbox GX | bbox Agg | 平均差（ink 并集） | >8 差像素 |
|---|---|---|---|---|---|---|---|
| n500-p2-opaque-static | 43551 | 46153 | 0.944 | [0, 17, 622, 464] | [0, 17, 622, 464] | 14.01 | 21852 |
| n2000-p2-opaque-static | 152841 | 158095 | 0.967 | [0, 16, 622, 464] | [0, 16, 622, 464] | 13.49 | 73449 |
| n5000-p2-opaque-static | 252235 | 253815 | 0.994 | [0, 16, 622, 464] | [0, 16, 622, 464] | 13.86 | 112882 |
| n500-p128-opaque-static | 112192 | 118573 | 0.946 | [0, 11, 609, 469] | [0, 11, 609, 469] | 16.77 | 53672 |
| n50-p2-transparent-static | 4437 | 4566 | 0.958 | [0, 23, 609, 464] | [0, 23, 608, 464] | 4.51 | 1401 |
| n500-p2-transparent-static | 43551 | 44978 | 0.959 | [0, 17, 622, 464] | [0, 17, 622, 464] | 4.52 | 13670 |
| n2000-p2-transparent-static | 152841 | 156109 | 0.975 | [0, 16, 622, 464] | [0, 16, 622, 464] | 4.70 | 47584 |

- 7 个场景全部 `status = ok`，没有空图、缺对象或形状不一致。
- 同几何的 GX 与 Agg 包围盒一致，唯一差异是 n50 transparent 的右边界 609 与 608，1 px 取整差。ink IoU 0.944 到 0.994，说明对象数量、位置与交叠结构一致；平均差主要集中在描边边缘。
- transparent 的 GX 图由 `export_composite_scene()` 导出，Agg 图由 `canvas.print_png` 导出；两侧都保留完整 RGBA/PNG 与差图。图像见 `verify/` 与 `visualization/image_samples.png|.svg`。
- 早先运行 `output/2026-11-13/142127-artist-scaling-a/` 的 Agg 图为空图：裸 `Line2D` 未设置 `IdentityTransform`，坐标被按 figure 比例映射到画布外。该轮 Agg 计时与图像全部作废，只保留为排查记录；本报告与所有结论只使用 143542 这一轮（Agg 已改为 `IdentityTransform`，坐标即显示像素）。

## 必交可视化

`output/2026-11-13/143542-artist-scaling-a/visualization/index.html`

- 耗时增长：`timing_growth.png|.svg`，2x2 分面（opaque/transparent x static/update），p50 实线、p95 虚线，每轮一个半透明点，横轴 50/500/2000/5000，纵轴 ms。
- 加速比：`speedup.png|.svg`，2x2 分面，Agg/GX，1x 参考线，高于 1 表示 GX 更快，p50/p95 分开，标注 GX rejected。
- 调度增长：`schedule_growth.png|.svg`，三面板：render pass、draw 与 coverage pass、上传 KiB/帧；标出 sequential fallback 区间与 5000 拒绝位置。
- 资源：`resources.png|.svg`，左为逻辑驻留（scene + points 或 coverage targets）与 64 MiB 预算线，右为实测峰值 RSS，按语义分开。
- 真实画面：`image_samples.png|.svg`，7 个场景的 GX / Agg / |diff| x4 三列网格，逐场景链接到 `verify/` 原图。
- 页面还链接 `results.csv`、`summary.json`、`matrix.json`、`env.json`、`image_metrics.json` 和原始 `raw/`、`logs/`。所有资源为本地相对链接，无需服务器。

## 未测与限制

- 未测 4K、坐标轴、文字、布局或 3D；本报告是多 artist 线条切片。
- 只做了 3 轮交替、每轮 20 帧；没有更多轮次或更长的热稳定时间。第一轮与后续轮次存在可见的时钟/热状态差异（早先 142127 的 N=2000 opaque static 轮内 p50 从 6.65 漂到 10.32 ms），143542 轮内稳定，报告采用 143542。
- 长线补测只有 N=500、128 点这一组，没有覆盖 2000/5000 的长线。
- 像素交叠没有单独隔离；不同 N 的交叠面积随确定性位置变化，未做“同对象数、只改交叠”的对照。
- transparent 的 CPU pack/submit 阶段没有记录（产品在该路径返回 null）；该路径的 CPU 成本只体现在 draw 与 wait 的总时间中。
- 没有新增 GPU profiler；pass 数、draw 数、字节数与耗时是直接测量，带宽饱和与固定成本拆分属于推断，已在文中标注。
- N=5000 transparent 是产品上限拒绝，不是超时，也不是正常样本；Agg 侧同一场景有完整数据，仅用于说明场景可画。

## 交接

- 权威证据：`output/2026-11-13/143542-artist-scaling-a/`，含 `results.csv`（108 行，102 ok + 6 rejected）、`summary.json`、`matrix.json`、`env.json`、`report_tables.md`、`raw/`、`logs/`、`verify/`、`visualization/`。
- 复现脚本：`tmp/artist-scaling-a/make_inputs.py`、`run_matrix.py`、`analyze.py`、`verify_images.py`、`make_report_table.py`、`make_index.py`、`agg_reference.py`、`source_hash.py`；driver 在 `tmp/artist-scaling-a/driver/`。
- 构建：`cargo build --release --manifest-path tmp/artist-scaling-a/driver/Cargo.toml --target-dir D:/project_2/matplotlib-GX-dev/matplotlib-GX/output/build/artist-scaling-a`。
- 复跑：`.venv-baseline/Scripts/python.exe tmp/artist-scaling-a/run_matrix.py --rounds 3`，然后依次运行 `analyze.py`、`verify_images.py`、`make_report_table.py`、`make_index.py <run_dir> --conclusions tmp/artist-scaling-a/index_conclusions.json`。
- 本实验未改动产品源码、正式测试、依赖、标准、Baseline、公共文档；运行前后产品源码 sha256 一致（114 文件）；没有 commit、push 或 worktree。
- 下一步只做一项：为 transparent 合成引入按 artist 有界矩形的 coverage 与颜色读写，替换全幅 1,536,000 B/层的分配与流量，再用本报告的同一矩阵复测 N=50/500/2000 的 pass 数、估算字节、p50/p95 与 RSS。
