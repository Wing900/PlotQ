# GX-E6：融合 prepare 收口与配对测速（root）

## 结论

已在当前产品代码完成本轮三项收口：取消 batch-only run Vec、删除无用 uniform 构造与暂存上传、跨 reserve/geometry/invalidation 复用资源句柄。

最终冻结二进制五轮交替配对，prepare 与完整帧 p50 均 5/5 改善。
每轮 prepare 比值的中位数为 0.5715（耗时下降约 42.9%），完整帧比值中位数 0.6838（下降约 31.6%）。
五轮 p50 的中位数：prepare **3.6703 → 2.0765 ms**；完整帧 **6.0121 → 4.1822 ms**。

**E6 总体验收仍为 PARTIAL / REVIEW_REQUIRED。** prepare≤1 ms、完整帧≤2 ms 均未达到；原产品化 GO 条件 prepare 比值≤0.50 也未达到。没有修改任何预算、图像阈值或官方 Baseline。上述是本轮局部改造实测收益，不能换算为统一验收 PASS。

## 场景与端点

- Intel Iris Xe / DX12；640×480、100 DPI、MSAA4，5000 条透明两点短线，每帧更新所有端点。
- 相同实验驱动与输入，两个独立 release 二进制；每轮预热60帧、采样200帧，5轮按 AB/BA/AB/BA/AB 交替。
- `total_ns`：模型 commit → requests/slots 构造 → prepare → encode → submit → 等待本帧提交完成。不包含像素读回、PNG 编码或磁盘 I/O。
- `prepare_ns`：产品 CPU pack 阶段。wait 属于 CPU 等待，不能当作 GPU timestamp。
- 两个二进制内部 CLI 都使用 `--arm c0`，`c0` 的旧描述文字包含 frozen U3，不能据此认定二者源码相同。实际控制身份由独立 exe SHA、before 快照与 candidate 源码 manifest 指定。

## 最终五轮（ms）

| 轮次 | 控制 prepare p50 | 候选 prepare p50 | 控制整帧 p50 | 候选整帧 p50 | 控制整帧 p95 | 候选整帧 p95 |
|---|---:|---:|---:|---:|---:|---:|
| 1 | 3.5058 | 2.0035 | 6.0121 | 3.8511 | 11.9205 | 5.7036 |
| 2 | 3.7665 | 2.2037 | 5.8442 | 4.3492 | 11.4277 | 8.0465 |
| 3 | 3.7517 | 2.0765 | 6.0821 | 4.1590 | 11.1174 | 6.3385 |
| 4 | 3.4513 | 1.9650 | 5.6459 | 4.1822 | 7.3885 | 7.7129 |
| 5 | 3.6703 | 2.1070 | 7.0024 | 4.2069 | 12.0886 | 6.0783 |

p95 在4轮下降，第4轮上升约4.39%；最终比值中位数 0.5701。尾部仍波动，不能承诺每轮慢帧都改善。
早期 smoke、pair-*、final-pair-* 属于不同中间源码/二进制，保留用于追溯；其中出现过更大的 p95 退化。正式表仅对应最后完成精度边界修复后冻结的 candidate.exe 与 audited-pair-*，未删除慢样本或挑选最快轮次。

## 机制计数（决定性场景）

| 每帧指标 | 控制 | 候选 |
|---|---:|---:|
| Draw | 1 | 1 |
| Copy | 3 | 2 |
| point payload | 80000 B | 80000 B |
| descriptor payload | 320000 B | 320000 B |
| legacy uniform payload | 400000 B | 0 B |
| LineId lookup | 15000 | 5000 |
| 分配次数（样本末帧） | 10144 | 106 |
| 新建 GPU buffer（热帧） | 0 | 0 |

分配器计数区间覆盖 draw 调用及其后的业务 wait，排除此前的模型更新和 requests/slots 构造；它包含 wgpu/驱动相关分配，不能称为纯 prepare 分配数。106 次仍需后续定位，未声称全帧零分配。
lookup 仍有每条线一次身份查找；本轮消除了 reserve 和失效扫描中的重复哈希，尚未实现计划要求的热路径 HashMap 归零。

## 实现与所有权

- `renderer/prepare.rs`：一次解析 LineId，reserve、geometry 与失效处理复用带 generation/epoch 检查的 `LineSlotRef`。保持透明顺序。
- `renderer/batch.rs`：共享既有 `encode_points` 与 `encoding_precision`；保留输入数量上限、half-width 有效性及 `finite_f32` 转换检查，只产生 points 与最终 descriptor。
- `frame.rs`：batch-only 项没有 legacy runs 分配；descriptor 在 painter order 中取得 rank。
- `resources/mod.rs`：shadow 写入错误通过 Result 传播。取消 batch uniform 帮助方法。
- `buffer_arena/mod.rs`：删除 staged batch uniform 列表及合并上传逻辑。
- 明确区分 `prepare_frame_depth` 与通用 experimental 消费者；只有 ordered-depth 入口可生成 batch-only 项。composite、opaque、非 Butt 或其他不支持项使用完整通用准备路径。per-slot 编码器明确拒绝 batch-only 项，避免读到未更新的 uniform。
- 本轮没有修改 WGSL、GPU ABI、f64 权威源、描边公式或提交事务的发布边界。

## 图像核对

1. 原驱动17场景，覆盖 dense/sparse/style/static、不同规模及透明/不透明。在控制与最终候选之间，各自3个状态的 RGBA SHA 全部相同：**51/51**；各场景 A→B→A 确定性成立。小矩阵为5帧预热/12帧采样，仅用作图像和机制筛查，不作为小图性能回归达标证明。
2. 独立 `tmp/e6-root-close-probe/`：12组状态，各运行 depth→composite→depth-return；混合两点线、多点折线、Round/Butt cap、宽度与顺序变化、零长度、NaN 分段。fuse=true 与 fuse=false **36/36 逐字节相同**，同时检查图像非空。
3. 这是对当前通用路径的等价性检查。本轮没有重新运行官方 Agg 全量对照，也没有批准新的图像阈值。

## 检查与未运行项

通过：fmt check；核心 gpu/all-features 两组 all-targets 严格 clippy；核心无默认 feature check；workspace build。all-targets 编译测试源码，未执行测试。
用户授权的图像实验、真实 GPU 与测速已执行；本轮没有启动 cargo test/pytest、全仓库正式测试、窗口 present、完整资源生命周期 runner 或统一 cargo accept。
扩容/删除复用/abort 专项仍需定向覆盖，不能从本轮36张等价图推断全部生命周期通过。

## 证据与复现

- 目录：`output/2026-11-14/e6-root-close/`。
- 最终控制：`before.exe`，SHA256 `3c5e3a371a4101344d2b63615afbed8f4987b69afa7442d56a4a1b81035c028f`。
- 最终候选：`candidate.exe`，SHA256 `582a77f425799d303f3dda1ecf0617726de2e2733857682bbd130aba50b533ce`。
- `before.zip` / `before-manifest.json`：接手时47个未提交文件快照。HEAD 为37bf2d5。
- `candidate-source-manifest.json`：156项核心/实验源码及 Cargo 身份；`source-stability.json` 确认最终采样期间全部未变。
- `sampling-lock.json` / `commands.json` / `validation.log`：最终采样锁身份、命令和输出。锁已释放。早期探索采样未持该锁，不作为正式五轮结果。
- `summary.json`：逐轮比值、17场景51状态与36个 route probe 的图像哈希、机制计数。
- `root-only.patch` / `root-changes.json`：相对于接手快照的本轮修改，排除其他助手已有改动。
- `candidate-matrix/`、`before-matrix/`、`route-probe/`：图像及原始 RGBA；`audited-pair-1..5-*`：每帧原始样本。
- 执行脚本：`python tmp/e6-root-close/run_validation.py`。输出路径固定，复跑前应改为新目录，保留本次证据。

## 剩余工作

1. 持久缓存请求身份→资源槽位的映射，使稳定布局下每帧5000次哈希归零；必须处理请求顺序、删除、slot复用与场景身份失效。
2. 静态/稀疏帧仍逐线扫描并写入 point shadow；短线 resident 编码及数据 revision 缓存尚未完成。
3. 当前 `geometry_scan` 计时包围整个融合 prepare_one，包含 reserve lease、转换、pack、shadow 写入等工作，不能把该数值解释为纯端点数学成本或不可突破的扫描地板。
4. 后续再细分共享编码循环、资源检查和帧级 Vec/driver 分配；本轮没有引入 SIMD、多线程或新 Shader。

未 commit、未 push；保留其他助手未提交成果。本轮三项收口完成，E6整体目标继续开放。
