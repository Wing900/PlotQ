# Task B 续：预留资源池能否改善 Atlas 慢帧

- 时间盒：60 分钟（分两个会话执行，第二次会话因上下文超限重启）
- 范围：只回答"慢帧是否由资源申请引起"和"提前预留是否有超过噪声的收益"
- 本任务未修改产品源码、正式测试、依赖、Baseline、公共文档；未 commit / push（仓库里其他文件的既有改动与本任务无关）
- 被测对象：`reports/2026-11-13-coverage-atlas-b.md` 的纵向单图集臂（`layout=single-atlas`）

## 结论

1. **测量的 40 帧里，API 层的资源创建为零。** 两套 workload（geometry / alpha）全部 40 个 measured 帧的 `buffer_creations`、`coverage_rebuilds`、`binding_rebuilds` 都是 0，`coverage_targets` 恒为 1，`uniform_writes` 恒为 1。探针在整次运行（5 预热 + 40 测量）里只看到 **一次** staging 槽创建（frame 1，65,536 B），之后槽数恒为 1，`fallback_direct` 一次都没触发。这两个打印是无条件的，没有按帧取样，因此"只出现一次"是完整计数。
2. **慢帧由 GPU 完成等待主导，与资源申请没有可观测关联。** 两臂里最慢的那一帧，`wait` 占比中位数是 geometry 70–71%、alpha 83–84%；`update` 占整帧不超过 0.071%（最大 6.9 µs）。唯一的 draw 端离群帧（reserve 第 1 轮 f40，draw 9.269 ms / 85.4%）是 GPU 执行停顿，任何上传池都碰不到它。
3. **提前预留没有带来超过噪声的收益。** 两批各 5 轮交替 A/B（共 10 对配对样本）的方向在两批之间翻转：第一批 reserve 略快，第二批 reserve 略慢。合并后符号计数 4–6/10，配对中位数 −0.322 ~ +0.100 ms，符号检验 p = 0.754 ~ 1.000。没有可以归因的资源类别，因为 steady state 里已经没有惰性分配可挪。
4. **不需要新增池。** 现有 staging 池在 frame 1 就进入稳态，composite uniform ring 在构造时就按 `next_power_of_two(layers)` 预留满（本次 8 × 256 B = 2,048 B），coverage 图集纹理和绑定预热后零重建。新增池只会增加内存与复杂度，整帧收益为零。
5. **driver 内部行为未观测，不做断言。** 下面所有关于驱动侧物理分配、分页、首次触碰的说法都标为推断。

## 环境与身份

| 项目 | 值 |
|---|---|
| 适配器 / 后端 | Intel(R) Iris(R) Xe Graphics / Dx12 |
| 驱动 | 31.0.101.4502 |
| 帧 | 640 × 480，dpi 100，MSAA4，`Rgba8UnormSrgb` |
| 端点 | `update_and_draw_to_render_target_completion` |
| 预热 / 测量 | 5 帧 / 40 帧（两臂完全相同） |
| 输入 | geometry `e107c5d3…`，alpha `fa12b995…` |
| 顺序 | `[4, 0, 1, 2, 3]` |

四臂（`tmp/atlas-memory-tail-b/`，均从同一份 `product-atlas` 复制）：

| 臂 | 与 control 的差异 | exe sha256 |
|---|---|---|
| `control` | 无 | `d85aeac72586bc898e67360c8b08c04289b359239fe716c28fa46823fc3ea62c` |
| `reserve` | 3 行：`begin_frame` 里预建 staging 槽 | `5e260db1d21f8feb4ecbe551f4d562ab4f5ac049f506cb87b56511f83e0325fb` |
| `probe` | 仅 stderr 计数，无预留 | `84752486bb403943780136de9e8e32907c84672747beee4fd1f63b87ced9928b` |
| `reserve-probe` | 预留 + 计数 | `983a6ea35252bab9d767a2ba00859629d48a7b662de5a791b9a9cdd021a621b2` |

`control` 与 `reserve` 的源码差异只有 1 个文件、3 行：

```rust
// render/upload/mod.rs, FrameUploads::begin_frame
self.frame_open = true;
if self.slots.is_empty() {
    let _ = self.acquire(MIN_SLOT_BYTES);
}
```

预留臂请求 `used=65536` 而不是首次实际需要的 760 B，但两条路径最终都得到同一个 `capacity=65536`（`clamp(MIN_SLOT_BYTES, MAX_SLOT_BYTES)`）。也就是说这一臂移动的是**创建时机**，容量与 steady state 完全一致。

## 1. 测量的慢帧里有没有创建动作

### 1.1 逐帧资源计数

`work` 数组逐帧记录，40 个 measured 帧的取值完全一致：

| 计数 | geometry | alpha |
|---|---|---|
| `buffer_creations` | 0 | 0 |
| `coverage_rebuilds` | 0 | 0 |
| `binding_rebuilds` | 0 | 0 |
| `coverage_targets` | 1 | 1 |
| `coverage_passes` / `coverage_draws` | 1 / 11 | 1 / 11 |
| `composite_draws` / `uniform_writes` | 5 / 1 | 5 / 1 |
| `estimated_bytes` | 19,046,560 | 19,046,560 |
| `readback_calls` / `pixel_readback_bytes` | 0 / 0 | 0 / 0 |

### 1.2 探针事件（`output/2026-11-13/1130-atlas-memory-tail-b/probe/`）

| 事件 | frame_id | 次数 | 字节 | 调用耗时 |
|---|---|---|---|---|
| staging 槽创建 | control 1 / reserve 1 | 1 | 65,536（两臂同容量） | 未测（见下） |
| staging 再增长 | — | 0 | — | 不适用 |
| staging fallback（native `write_buffer`） | — | 0 | — | 不适用 |
| coverage 纹理 / view / bind group / pipeline 创建 | — | 0 | — | 不适用 |
| composite uniform 写入 | 每帧 | 40 | 1,280 / 帧 | 未测 |
| geometry 每帧 arena | 每帧 | 40 | 20 spans / 760 B | 未测 |

原始输出（`Start-Process -RedirectStandardError` 捕获，避免 PowerShell 把子进程 stderr 包成 `NativeCommandError` 记录并截断）：

```
geometry-reserve-probe: PROBE upload_slot_create frame=1 used=65536 capacity=65536 live=0
geometry-reserve-probe: PROBE upload_frame frame=1 spans=20 bytes=760 slots=1
geometry-reserve-probe: PROBE upload_frame frame=40 spans=20 bytes=760 slots=1
geometry-probe:         PROBE upload_frame frame=1 spans=20 bytes=760 slots=0
geometry-probe:         PROBE upload_slot_create frame=1 used=760 capacity=65536 live=0
alpha-probe:            PROBE upload_frame frame=1 spans=20 bytes=760 slots=0
alpha-probe:            PROBE upload_slot_create frame=1 used=760 capacity=65536 live=0
```

两个 workload 的 `PROBE upload_frame` 行为不同，原因已确认：geometry 每帧替换 artist 几何，走 CPU arena → staging（20 spans / 760 B 每帧）；alpha 每帧只改颜色 alpha，走 composite uniform，arena 只在首帧建图时用一次，所以 alpha 的 `upload_frame` 只打印 frame 1。这与 `point_upload_bytes`（geometry 64 B/帧、alpha 0）一致。

**调用耗时没有测**：零事件的耗时是"不适用"；唯一那次创建落在 warmup 第 1 帧，给计时区间塞时间探针会污染被测对象，所以没有为它单独计时。它两侧的路径在两种臂里字节数与容量完全相同，只是先后顺序不同。

**探针臂的帧耗时不能引用。** probe 臂在计时区间内做 stderr 写（无缓冲 syscall），其 p95 达到 11.3 / 23.5 ms，最慢帧 26–49 ms，明显高于干净臂。探针数据只用于计数，所有时间结论只来自 `control` / `reserve`。

## 2. 零创建之下，慢帧的组成

干净 A/B 臂里，每次运行的最慢帧：

| workload / 臂 | 最慢帧 `wait` 占比（5 轮范围） | 中位数 | `update` 占整帧最大值 |
|---|---|---|---|
| geometry control | 68–86% | 71% | 0.049% |
| geometry reserve | 15–79% | 70% | 0.071% |
| alpha control | 73–91% | 83% | 0.024% |
| alpha reserve | 76–93% | 84% | 0.017% |

全部 20 次运行里最慢的 8 帧：

| 臂 / 轮 | frame | 总 | wait | draw | update |
|---|---|---|---|---|---|
| reserve r1 | 40 | 10.852 ms | 1.582 (14.6%) | **9.269 (85.4%)** | 3.9 µs |
| reserve r3 | 28 | 9.776 | 6.891 (70.5%) | 2.885 (29.5%) | 6.9 µs |
| reserve r4 | 1 | 8.126 | 5.943 (73.1%) | 2.182 (26.9%) | 3.9 µs |
| reserve r4 | 5 | 8.057 | 5.367 (66.6%) | 2.690 (33.4%) | 3.2 µs |
| control r4 | 40 | 8.004 | 5.443 (68.0%) | 2.560 (32.0%) | 3.9 µs |
| control r4 | 34 | 7.846 | 5.375 (68.5%) | 2.471 (31.5%) | 3.8 µs |
| reserve r1 | 1 | 7.729 | 6.142 (79.5%) | 1.587 (20.5%) | 3.5 µs |
| control r3 | 35 | 7.700 | 5.454 (70.8%) | 2.247 (29.2%) | 3.6 µs |

measured 区间的第 1 帧（r1 f1、r4 f1）出现在最慢帧名单里，两臂都有，没有被剔除。

读数：

- 主导项是 `wait`，即 `queue.submit` 之后等待完成。两臂同构，差异不在这一项。
- `update` 是唯一可能暴露 CPU 侧分配/提交开销的阶段，它在最慢帧里也只有几微秒，**没有随慢帧增长**。如果存在每帧申请或首次触碰的开销，它会落在这里或 `draw` 里，实测两者都对不上。
- 有一个 `draw` 主导的离群帧（reserve r1 f40，draw 9.269 ms）。这类停顿是 GPU 执行侧的问题，上传池与它无关；它也说明 5 轮 A/B 里偶尔会出现单帧级尖峰，因此结论只能看配对分布，不能看单次 max。

### 推断（非观测）

- 推断 A：`wait` 的抖动与 iGPU 频率/热状态相关。跨两批实验，control 的 `draw` p50 中位数从 0.638 ms 升到 2.003 ms（geometry，3.1 倍），`wait` 同步抬高，而两臂代码相同部分没有变化。这是整机状态的漂移，不是资源申请。
- 推断 B：driver 可能在这 64 KiB buffer 首次使用时做物理驻留或分页。本次没有观测到它，也没有观测到它发生在 measured 区间；不声称已证明或已排除。
- 推断 C：`Queue::write_buffer` 内部的原生 staging 仍可能存在，但那属于 wgpu/DX12 内部路径，本任务无观测手段。

## 3. 预留容量 A/B

### 3.1 设计

- 5 轮，每轮两臂各跑一次；**单数轮 control 先跑，双数轮 reserve 先跑**，抵消顺序偏差。
- 每个 workload 都是同一份输入文件、同一套画质与 MSAA4、同一端点。
- 保留全部样本（每臂每 workload 5 × 40 = 200 帧），不剔除首帧、不剔除慢帧。
- 两批实验：第一批在两臂源码位于 `tmp/coverage-atlas-b/` 时执行（`ab-prepath/`），第二批把四臂迁移到任务指定的 `tmp/atlas-memory-tail-b/` 后重建重跑（`ab/`）。两批源码内容等价，只有内嵌路径不同，exe 哈希不同。

### 3.2 第二批（正式证据）

| 轮 | geometry control p50 / p95 | geometry reserve p50 / p95 | alpha control p50 / p95 | alpha reserve p50 / p95 |
|---|---|---|---|---|
| 1 | 3.649 / 6.632 | 3.959 / 7.386 | 2.279 / 5.701 | 2.515 / 4.962 |
| 2 | 2.894 / 5.387 | 3.774 / 7.063 | 2.402 / 4.983 | 2.265 / 5.917 |
| 3 | 3.716 / 7.020 | 3.608 / 7.130 | 2.417 / 6.074 | 2.564 / 5.430 |
| 4 | 3.782 / 7.542 | 4.098 / 7.489 | 1.159 / 3.973 | 2.534 / 5.269 |
| 5 | 2.031 / 3.715 | 2.033 / 3.890 | 1.204 / 2.459 | 1.254 / 5.488 |
| 中位数 | 3.649 / 6.632 | 3.774 / 7.130 | 2.279 / 4.983 | 2.515 / 5.430 |
| 配对差（reserve − control） | +0.310 +0.879 −0.108 +0.316 +0.001 → 中位 +0.310 | | +0.236 −0.137 +0.147 +1.376 +0.050 → 中位 +0.147 | |

### 3.3 两批合并

| 指标 | 第一批 5 个配对差 | 第二批 5 个配对差 | 合并中位 | 正号数 | 符号检验 p |
|---|---|---|---|---|---|
| geometry p50 | −0.425 −0.307 −1.394 +0.201 +0.198 | +0.310 +0.879 −0.108 +0.316 +0.001 | +0.100 | 6/10 | 0.754 |
| geometry p95 | −0.624 −0.673 −3.812 +0.485 −1.827 | +0.754 +1.676 +0.110 −0.052 +0.176 | +0.029 | 5/10 | 1.000 |
| alpha p50 | +0.065 −1.125 −0.157 −0.086 −0.314 | +0.236 −0.137 +0.147 +1.376 +0.050 | −0.018 | 5/10 | 1.000 |
| alpha p95 | −0.617 −1.934 +1.126 −2.357 −0.026 | −0.739 +0.933 −0.644 +1.296 +3.029 | −0.322 | 4/10 | 0.754 |

**方向在两批之间翻转**：第一批 geometry p95 中位 −0.673 ms（reserve 看起来更快），第二批 +0.176 ms（reserve 看起来更慢）。同一个 3 行改动不可能让符号随会话反转，这只是漂移。合并后正号数落在 4–6/10，符号检验 p ≥ 0.75。

轮内漂移的量级（第一批）：geometry 每轮两臂 p50 的均值在 1.63–4.77 ms 之间波动（单轮最差 4.77，最好 1.63，跨 3.1 ms）；任何 ±0.3 ms 的"改善"都被这个包住。

**哪一个资源类别可以解释改善：没有。** steady state 里惰性分配只剩 staging 槽这一项，而它两臂容量相同、创建次数相同（各 1 次）、都在 warmup 内。composite uniform ring 在构造时已按 `ring_capacity_for(5) = 8` 槽预留满，coverage 纹理与绑定预热后零重建。预留没有可作用的对象。

## 4. 新增池的收益与成本

当前实现已经是复用路径：staging 池有一个 64 KiB 槽，按提交完成回收（`map_buffer_on_submit`），`MAX_SLOTS = 8`；composite uniform 是每帧一次原生 `Queue::write_buffer`，1,280 B。

新增池能加的只有两处：

- **更大的 staging 预留**：本 workload 每帧 760 B，64 KiB 已经够用两个数量级，加大槽不会改变任何帧。
- **composite uniform 的 staging 复用**：把 1,280 B 的原生写入改走 mapped staging。它每帧一次、字节数固定、耗时不在最慢帧里（`update` ≤ 6.9 µs），换池的收益上限在这几微秒里，低于噪声。

结论：**无收益**。新增池会引入额外的槽生命周期管理、额外的 `map`/`unmap` 同步点和额外的常驻内存，而慢帧仍由 `wait` 主导。

## 内存与预算

| 项目 | 数值 |
|---|---|
| `estimated_bytes`（两臂相同） | 19,046,560 B |
| 默认预算 `DEFAULT_COVERAGE_BUDGET_BYTES` | 67,108,864 B（64 MiB） |
| 占用比 | 28.4% |
| staging 槽 | 1 × 65,536 B（两臂相同容量） |
| composite uniform ring | 8 × 256 B = 2,048 B，构造时一次分配；每帧写入 1,280 B |
| 峰值 RSS（geometry） | control 157.2 MiB / reserve 157.3 MiB |
| 峰值 RSS（alpha） | control 156.6 MiB / reserve 156.5 MiB |
| 超限退路 | 未触发；`used > MAX_SLOT_BYTES` 才走 `fallback_direct`，本次 0 次 |

预留没有增加任何设备端常驻内存，因为容量上限 `MIN_SLOT_BYTES` 与 `MAX_SLOT_BYTES` 把两次请求归一到同一个 65,536 B。

## 准备成本与计时边界

- 两臂的 `create_buffer` 各发生 1 次，容量相同、字节相同，只是位置从 frame 1 的 `flush` 内部前移到 `begin_frame` 开头。
- 因此没有把额外工作搬到计时区间外：两臂的总准备工作完全相同，且都落在 harness 的 5 帧 warmup 里。
- 也没有声称锁住物理显存；创建 buffer 只保证 wgpu 层的资源存在。
- 第一帧的绝对耗时两臂不可比（driver 不单独输出 warmup 帧的样本），这一点是本轮的测量边界。

## 复现

```powershell
python D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-memory-tail-b/make_arms.py
foreach ($arm in @('control','reserve','probe','reserve-probe')) {
  cargo build --release --offline `
    --manifest-path D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-memory-tail-b/driver-atlas-tail-$arm/Cargo.toml `
    --target-dir D:/project_2/matplotlib-GX-dev/matplotlib-GX/output/build/atlas-memory-tail-b/driver-atlas-tail-$arm
}
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-memory-tail-b/run_tail_ab.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-memory-tail-b/run_tail_probe.ps1
python D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/atlas-memory-tail-b/analyze_tail_ab.py
```

GPU 占用标记：`tmp/performance-investigation-tasks/gpu-benchmark.lock`（`task=coverage-atlas-b`），构建与采样期间独占，结束时释放。

证据目录 `output/2026-11-13/1130-atlas-memory-tail-b/`：

| 子目录 | 内容 |
|---|---|
| `ab/` | 第二批 20 个 JSON（5 轮 × 2 臂 × 2 workload） |
| `ab-prepath/` | 第一批同名 20 个 JSON，源码迁移前 |
| `probe/` | 4 个探针 JSON + 4 份原始 stderr（迁移后） |
| `probe-prepath/` | 迁移前的 4 组探针输出，含一份旧版 `reserve-probe` |

## 剩余风险与最短后续动作

- 慢帧的 4–11 ms 抖动来源仍未分解。要定位它需要 GPU timestamp query 或 PresentMon 级别的帧时间，本任务的 60 分钟时间盒内不做。`wait` 主导意味着下一步应该量的是提交到完成之间 GPU 在跑什么，而不是 CPU 在分配什么。
- 只有在出现"measured 帧里 `update` 或 `draw` 随慢帧增长"的证据时，才值得回到上传池分支。当前证据相反。
- 跨会话绝对水平漂移 3 倍，说明这套 harness 的 p95 不适合做跨会话比较，只适合轮内配对。后续任何 A/B 都应沿用"交替顺序 + 多轮配对 + 符号检验"的形式。

## 交付清单对照

| 要求 | 落点 |
|---|---|
| 慢帧是否有创建/扩容/新槽/fallback，含 frame_id/数量/字节/耗时 | §1.1、§1.2 |
| API 层为零时找首次使用/remap/native staging/CPU 分配/同步等待线索，推断须标注 | §2 及"推断 A/B/C" |
| 预留/预热是否稳定改善 p50/p95，来自哪个资源类别 | §3.2、§3.3 |
| 稳态复用下新增池是否有额外收益 | §4 |
| 至少 5 轮交替 A/B，保留全部样本，报告实际最慢帧 | §3.1–§3.3、§2 表 |
| 准备成本在计时区间外并单独报告 | "准备成本与计时边界" |
| 预留更多资源须记录总容量、RSS、预算、超限退路 | "内存与预算" |
| 结论落在采用 / 无需新增池 / 证据不足 | 结论 4：无需新增池 |
