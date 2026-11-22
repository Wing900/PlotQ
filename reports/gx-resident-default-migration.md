# GX Resident 默认迁移：第一批有序 Surface

范围：交互 Chart Frame 已调用 `SurfaceRenderer::draw_frame_depth_with_text_request`，合格的文字批次默认走 Resident，无需测试开关。全局迁移仍在进行。

| 调用链 | 状态 |
|---|---|
| Chart Frame `src/interactive.rs` → Surface 有序线条、路径和文字 | 已切换至自动选路。 |
| Chart Frame `src/main.rs` | 已切换自动选路；`--t3` 保留显式对照。 |
| Chart Frame `src/matrix.rs` → Offscreen 有序混合图元 | 默认 Resident；`--t3` 保留显式对照，14 对 PNG 字节一致。 |
| Chart Frame `src/perf.rs` 与历史 glyphon 实验 | 保留显式 T3 端点，便于对照。 |
| 公开的 prepared batch 与 overlay API | 保持兼容；调用者仍可显式选择 T3。 |

Resident 使用独立的有序 resolve 格式 overlay。编码顺序：有序几何 → 文字 → present bridge → 提交。容量不足、分数裁剪边缘、Resident atlas/arena 压力及 staging 无空闲槽时走 T3；T3 保留自己的输入校验。Resident 内部错误和无效 staging 不静默回退。两条路径共用同一个窗口帧提交点。

## 复验

- Release 检查：交互 Chart 和无 `gpu-text` 的 depth 构建通过。
- 37 项 Release 回归通过：Surface Resident 帧、T3 渲染和 Surface acquire。新增有序窗口用例覆盖默认 Resident、显式 T3、ID 容量回退及两种尺寸的逐像素一致性，另独立检查有色墨迹的裁剪边界。
- 原可见窗口门槛原样复跑两次。每次 12,600/12,600 帧提交、53/53 个快照零差异。该门槛针对既有普通 Surface 路径，不能作为 Chart 有序路径的性能结果。

| 原门槛场景 | 第一次 p50/p95 | 第二次 p50/p95 |
|---|---|---|
| 0.25 px 平移 | 0.434 / 0.780 | 0.352 / 0.470 |
| 1 px 平移 | 0.436 / **1.133** | 0.372 / 0.746 |
| 全量更新 | **1.119 / 1.188** | 1.049 / 1.087 |

第一次性能未达标，第二次通过；尚无足够证据判定波动原因或稳定余量。日志、原始帧和快照分别保存在 `output/text-core-ordered-acceptance/` 与 `output/text-core-ordered-recheck/`。交互 Chart 实跑见下节；Offscreen / 混合图元仍待迁移。

```bash
GX_GPU_TESTS=1 cargo test --offline --release -p matplotlib-gx-core   --features gpu-text,experimental-depth,test-hooks   --test gx_surface_resident_frame_contract --test gx_t3_text_render_contract   --test surface_acquire_contract -- --test-threads=1
```

原 5000 标签门槛的参数和环境变量见 [文字内核验收报告](gx-text-core-acceptance.md)。

## 真实交互 Chart：可见窗口成对实跑

同一窗口、Surface 和设备；客户端 1000×700，13 个标签、24 条曲线、每条 1200 点；场景静止，Immediate present。每臂 120 帧预热、300 帧采样，三轮交替顺序。计时从同一请求就绪后开始，含 T3 批准备、取帧、编码、提交和 present 调用，不含布局、读回或桌面合成。每轮两臂末尾各取一帧，所有样本和快照都检查实际提交与路由。

| 运行 | 轮 | Resident p50/p95 (ms) | T3 p50/p95 (ms) | Resident/T3 p50/p95 |
|---|---:|---:|---:|---:|
| `text-core-chart-paired` | 1 | 1.254 / 1.904 | 1.313 / 1.927 | 0.956 / 0.988 |
| `text-core-chart-paired` | 2 | 1.281 / 1.834 | 1.325 / 2.013 | 0.967 / 0.911 |
| `text-core-chart-paired` | 3 | 1.373 / 2.608 | 1.315 / 1.912 | 1.044 / 1.364 |
| `text-core-chart-paired-snapshots` | 1 | 1.487 / 2.580 | 1.080 / 1.669 | 1.377 / 1.546 |
| `text-core-chart-paired-snapshots` | 2 | 1.958 / 5.777 | 1.765 / 3.720 | 1.110 / 1.553 |
| `text-core-chart-paired-snapshots` | 3 | 1.035 / 1.682 | 1.215 / 2.817 | 0.852 / 0.597 |

两次均提交 1,800/1,800 采样帧，3/3 对快照零像素差异。数据保存在对应的 `output/` 子目录：`paired.csv`、`paired.log`，第二次另存六张 PNG。发布版无 acceptance feature 的 Release 编译通过。这是小标签实际调用验证，不能替代 5,000 标签门槛，也未覆盖交互手势或其他平台。

```bash
out="$(pwd -W)/output/text-core-chart-paired"
mkdir -p "$out"
GX_CHART_PAIRED_CSV="$out/paired.csv" cargo run --offline --release   --manifest-path experiments/2026-11-16-chart-frame/Cargo.toml   --features acceptance --bin interactive
```

### 固定二进制复跑：尾延迟超限可重现

同一 Release 二进制连续运行五组，每组新建一个窗口；每组两臂共用同一 Surface 和设备。固定 24×1200 曲线点、13 个标签、1000×700。每组合计 1,800 个采样帧提交、3 对快照零像素差异。原始 CSV、日志、PNG 和二进制 SHA-256 位于 `output/text-core-chart-repeat/`。

| 组 | 第 1 轮 | 第 2 轮 | 第 3 轮 | 三轮中位 |
|---|---:|---:|---:|---:|
| 1 | 1.229 / 1.532 | 1.096 / 1.603 | 1.289 / 1.708 | 1.229 / 1.603 |
| 2 | 0.985 / 1.174 | 0.457 / 0.402 | 1.056 / 1.156 | 0.985 / 1.156 |
| 3 | 0.466 / 0.421 | 0.513 / 0.487 | 0.481 / 0.519 | 0.481 / 0.487 |
| 4 | 0.474 / 0.539 | 1.224 / 1.193 | 1.018 / 0.943 | 1.018 / 0.943 |
| 5 | 1.843 / 1.953 | 0.916 / 0.984 | 0.954 / 1.043 | 0.954 / 1.043 |

表中为 Resident/T3 p50 / p95。以 1.10 作诊断参考线（并非本场景的验收门槛），新增 2/5 组的三轮中位 p95 超线，Resident 先跑及 T3 先跑均发生过。两次旧记录合计为 3/7 组；不能将首次观察到的超线作为孤立异常排除。现有计时仅覆盖整帧，无法归因。下一步按 Acquire、文字准备/编码、几何准备/编码、Submit/Present 分段，并用 T3/T3 对照量化测试本身的波动。

### 分段归因：慢帧主要耗在 Surface Acquire

同一 Release 二进制交替运行 6 组 Resident/T3 和 6 组 T3/T3。奇偶组反转首臂。实验初跑有一组 T3/T3 的输入从 13 标签变成 9 标签，像素校验拒绝该组。修复后仅在测量模式屏蔽交互输入，并校验尺寸和标签数；以下统计仅使用修复后的完整 12 组。21,600 帧全部提交，36 对快照零像素差异。

| 对照 | 三轮中位 p95 比值超过 1.10 的组数 | 超线轮数 | 慢帧额外耗时最大阶段 |
|---|---:|---:|---|
| Resident/T3 | 5/6 | 10/18 | Acquire（10/10） |
| T3/T3 | 2/6 | 8/18 | Acquire（8/8） |

每个超线轮分别取两臂整帧最慢的 15 帧，计算各阶段均值之差。Resident/T3 的 Acquire 差值范围为 +0.273 至 +6.949 ms；文字准备与编码差值为 −0.205 至 +0.173 ms。全部 18 轮的文字 p50 差值中位数（Resident − T3）为 −8.3 µs。T3/T3 的三轮中位整帧 p95 比值最高也到 2.100。结果定位到取交换链图像阶段，且无需切换文字后端即可重现；尚未区分 GPU 队列、驱动或系统调度，也不能排除后端对后续取帧等待的间接影响。此次数据仅用于 13 标签 Chart 归因，不更改原 5,000 标签门槛。

原始 CSV 含各阶段 ns、日志、PNG、二进制摘要：`output/text-core-chart-attribution-fixed/`；早期无效组保留在 `output/text-core-chart-attribution/`。用上节命令复跑，设置 `GX_CHART_PAIRED_AA=1` 选择 T3/T3，设置 `GX_CHART_PAIRED_FLIP=1` 反转首臂；变量未设置时使用默认顺序和 Resident/T3。

### 第二批：Offscreen 有序 Chart PNG

`gx-chart-frame` 的普通导出与 `--bench` 默认使用有序文字请求；显式 `--t3` 保留对照。Surface 与 Offscreen 共用 Resident 选路和生命周期，两者都在几何 resolve 后、提交前绘制文字。

Release 实跑普通轴和 `--offset` 两组：默认均发布 Resident，显式对照均使用 T3；四次各报告一次帧提交，两对 PNG 字节完全一致。36 项相关 GPU 回归通过，覆盖有序 Offscreen 透明文字、裁剪、单次帧提交以及容量触发的 T3 回退。证据：`output/text-core-ordered-export-212640/`。

从仓库根目录复跑（PNG 目标须不存在）：

```bash
cargo build --offline --release --manifest-path experiments/2026-11-16-chart-frame/Cargo.toml --bin gx-chart-frame
exe=output/build/cargo/release/gx-chart-frame.exe
"$exe" resident.png
"$exe" t3.png --t3
cmp resident.png t3.png
```

混合图元矩阵仍待迁移。本批未修改 5,000 标签门槛。

### 第三批：Offscreen 混合图元与调用审计

`matrix` 默认选择 Resident，在图像和线条合成后的 resolve 目标绘制文字，再提交同一个帧编码器。现有显式 T3 API 保持不变。Release 实跑共 14 对 PNG 字节一致，包含反向轴、反向图像范围、DPI、CJK、透明图像、裁剪和重建后的恢复。两条路线各 14 帧均记录一次帧提交，默认 14/14 发布 Resident；两条路线恢复后均与各自基线一致。`gpu-image` 不带 `gpu-text` 的 Release check 通过。

从仓库根目录复跑：

```bash
cargo build --offline --release --manifest-path experiments/2026-11-16-chart-frame/Cargo.toml --bin matrix
exe=output/build/cargo/release/matrix.exe
GX_GPU_TESTS=1 "$exe" output/matrix-resident
GX_GPU_TESTS=1 "$exe" output/matrix-t3 --t3
```

调用审计：交互 Chart、普通 Offscreen Chart 导出、混合矩阵三个已知默认调用已切换。`interactive/paired.rs`、`perf.rs` 保留测试/基准对照；`2026-11-15-gx-t3-glyphon` 与 `2026-11-16-pre-c05-c06-baseline` 保留历史参考。旧公开 prepared-batch/overlay API、明确的回退及测试保持兼容。未追踪实验与仓外调用不计入。证据、审计清单与对照输出：`output/text-core-mixed-matrix/`。

最终 5,000 标签窗口复跑使用原协议，53 对快照零像素差异。四分之一像素平移 p50/p95 0.361/0.668、整数平移 0.352/0.705，均达标；全更新 1.140/1.098，p50 超过 1.10。原始样本与失败日志保留于同目录 `final-5000/`、`final-5000.log`。仓内迁移完成，性能签收仍待完成。

### 5,000 标签全更新：CPU 分段诊断

上一轮三轮全更新的 p50 均为 Resident 较慢（3.557/2.973、3.456/3.036、3.324/2.937 ms，Resident/T3）。加 `GX_TEXT_PHASES=1` 按同一窗口协议复跑，仅对全更新记录分段到 `surface-phases.csv`，原始整帧 CSV 保持不变；证据见 `output/text-core-update-phases/`。分段测量用于归因，不替代原验收。

全更新 p50/p95 比值 1.048/1.718；53 对快照零差。Acquire p50 两臂均为 0.021–0.024 ms。分别取每臂最慢 15 帧，前两轮 Resident 的平均整帧耗时多 9.98/8.67 ms，未细分时段（含文本准备与编码）的平均差为 +8.87/+7.20 ms，Acquire 平均差为 −1.09/−0.60 ms。第三轮 Resident 的最慢 15 帧平均耗时少 0.80 ms。Submit 区间含提交、线条提交记账与 Resident 发布；其中位耗时在三轮均为 Resident 较高（约 +0.09–0.17 ms）。这组全更新诊断不支持沿用 13 标签 Chart 的 Acquire 归因；剩余时段尚未拆分到文本准备、上传编码等具体操作。两次失败指标不同，最终签收仍未通过。

细分复跑（`output/text-core-update-detail/`）：全更新 1.000/1.051。三轮 Resident 文本准备 p50 2.346–2.400 ms，T3 2.783–2.899 ms；Resident 额外的上传编码为 0.024–0.026 ms，绘制编码为 0.251–0.272 ms（T3 绘制编码约 0.003 ms，上传工作含于准备）。各臂最慢 15 帧中，Acquire 平均差有正有负，文本准备也未显示一致的 Resident 尾部劣势。本组没有复现上一轮异常幅度，不能据此定位上一轮慢帧。关闭分段计时后按原协议复跑（`output/text-core-update-final/`）：四分之一像素平移 0.333/0.729、整数平移 0.308/0.661；全更新 1.003/1.188，p95 未过线。两次均提交全部 12,600 帧，53 对像素比较全通过。无生产优化、无门槛调整。

### 全更新同后端对照与止损结论

同一可见窗口、设备及 Surface 上交错运行四组 Resident/T3 和四组 T3/T3，平衡首臂顺序。每组 3 轮，每臂每轮 120 预热 + 300 采样；开启分段计时，仅执行全更新。各组截图在计时后抓取。14,400 个样本全部提交，8 对截图零差异。T3/T3 共用渲染器的 T3 GPU 资源，两臂各用自己的 TextService。

| 对照 | 各组三轮中位 p95 比值 | p95 > 1.10 轮数 |
|---|---|---:|
| Resident/T3 | 1.049、0.989、0.933、1.190 | 5/12 |
| T3/T3 | 0.973、1.028、0.911、1.060 | 1/12 |

T3/T3 可单轮超线，本次未复现三轮中位超线。样本不足以宣称等价或把 Resident/T3 的组级超线归为背景噪声。对每臂取整帧最慢 15 帧：Resident 的绘制编码在 12 轮均多 0.302–0.392 ms，但在超线轮中，有的以 Acquire 增量为主，有的 Acquire 更短；文本准备的差值也有正有负。绘制编码是可测的固定成本，当前证据不能将它定为反复超线的主因。按预定止损点，保留仓内默认切换与像素验收，暂停性能签收，不改生产路径或验收线。

使用此前可见窗口命令，额外设置 `GX_TEXT_FULL_UPDATE_CONTROL=1 GX_TEXT_PHASES=1` 复现；取消这两个变量恢复原验收。对照模式的测试成功仅表示提交与像素校验成功，不表示性能通过。原始 CSV、截图与日志：`output/text-core-full-update-control/`。

### Bind Group 缓存：同 Surface 开关对照及原门槛复验

缓存四个 bind group，atlas 纹理视图变化时重建；每帧仍更新 draw count，尺寸变化仍更新 params。`GX_TEXT_BIND_CACHE_CONTROL=1 GX_TEXT_PHASES=1` 在同一窗口/Surface、同一个二进制交替开关缓存，四组各三轮，逐臂 120 预热和 300 采样。7,200 样本全部提交，4 对截图零差异。四组三轮中位 cached/uncached p50 为 0.880、0.912、0.734、0.758，p95 为 1.210、0.994、0.593、0.603。每轮绘制编码 p50 缓存开启 0.003–0.006 ms，关闭 0.224–0.742 ms；第一组尾部 Acquire 明显波动，不能将缓存视作所有场次 p95 保证。原始 CSV/截图：`output/text-core-bind-cache-paired/`。

不启用分段计时、按原协议重跑：优化后首次全更新 0.850/1.113（失败）；再次重跑全更新 0.911/0.524、四分之一像素平移 0.214/0.194、整数平移 0.197/0.144（通过）。两次均 12,600 样本、53 对快照零差异；日志分别在 `output/text-core-bind-cache-after/` 和 `output/text-core-bind-cache-recheck/`。35 项 Resident GPU 回归（包括 atlas 增长）通过，生产 feature Release check 通过。保留失败结果，不能将一次通过解释为跨运行稳定性保证。

## 收尾与交接：下一站 C09 原生 3D

**Resident 按本机 Windows/DX12 原协议复验通过收尾。** 已知仓内默认调用（交互 Chart、普通 Offscreen 导出、混合图元矩阵）均已切换；显式 T3 API、兼容回退和基准对照继续保留。绑定缓存已提交 `7ff27e7`。最新 5,000 标签复验全部 12,600 帧提交，53 对快照零像素差异；四分之一像素平移、整数平移、全更新均达到原门槛。全更新 p50/p95 为 0.911/0.524；同版本前一轮为 0.850/1.113，失败记录保留。结论限本机复验，不外推跨运行或跨平台稳定性。本轮仅整理报告，不追加测试或改动渲染代码。

**建议下一站：C09 的「可旋转 3D 地形」演示。** C09 已列入[三维实施计划](../docx/13-native-3d-compatibility-plan.md)。从相机与投影（C09.1）入手：用锁定版 Matplotlib 对照固定视角的投影坐标，再用一条空间折线验证 GPU 驻留投影（C09.2）。演示目标是一张可拖拽旋转、缩放的高度图：不透明三角曲面按高度着色，带三轴标签和固定视角 PNG。借此验证相机变化、面排序与标签锚点；相机操作无需重新上传地形顶点或回读投影点。面排序沿用 C09 的 mplot3d 兼容规则。先交付这个可见切片，透明排序、散点与完整 Python 接入后续按 C09 计划推进；演示通过不等同于 C09 整体签收。
