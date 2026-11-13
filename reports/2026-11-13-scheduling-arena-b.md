# 共享 GPU arena 与批量资源实验（2026-11-13）

状态：**REVIEW_REQUIRED**。实验阶段结果完整；12 个 A/B 用例图像逐字节一致，正确性检查 8/8 通过。未冻结阈值、Baseline 或性能预算，不宣称正式 PASS。

- 基线提交：`be8e23574f258230c84a8d76033fe5fa893d27a4`
- 基线归档：`output/2026-11-13/scheduling-experiment-baseline/base-be8e235.zip`（manifest 629 文件，缺失 0，哈希不符 0）
- 实验副本：`tmp/render-scheduling-experiments/arena-b/source/`
- 构建目录：`output/build/render-scheduling/arena-b/`
- 证据目录：`output/2026-11-13/1530-scheduling-arena-b/`
- 适配器：Intel(R) Iris(R) Xe Graphics（DX12，MSAA 4x）

## 1. 结论

在 opaque 实线路径上，把「每 Artist 独立 points/run-ids/uniform buffer + bind group」改为「共享 arena + 范围租约 + dynamic offset」后：

- 12 个用例（short/longsin × 500/2000/5000 × static/update）三轮交替，全部图像哈希一致。
- p50 整帧时间在 11/12 个用例上下降，比值区间 0.712–0.920；`longsin-500-static` 基本持平（1.010）。
- p95 在 9/12 个用例上更优；3 个更差（`short-500-update` 1.711、`longsin-500-static` 1.357、`longsin-500-update` 1.049），均伴随可识别的机器级停顿尖峰，交审。
- wgpu buffer 数从 1500/6000/15000 降到 3；uniform buffer 从 500/2000/5000 降到 1；bind group 从 500/2000/5000 降到 2。
- 峰值 RSS 在 N=5000 时从 1322–1371 MB 降到 202–258 MB（约 5.3–6.5 倍）。
- 上传量：static 两种模式都是 0 字节；update 两种模式完全相同，arena 没有增加上传开销。
- 请求字节数：short 场景 arena 更小（独立模式有 256 字节最小 buffer 浪费）；longsin 场景 arena 略大（uniform 槽 256 字节对 80 字节 uniform），但对象数优势压倒字节差异，RSS 仍显著更低。

## 2. 假设与支持范围

**采用的假设（计划 H4）**：资源对象数与驱动侧每对象开销是 N 较大时的主要成本；把 N 个 buffer/bind group 合并为常数个、用 offset 寻址，可以在不改变几何与 draw 顺序的前提下降低整帧时间与 RSS。

**支持范围**

- 2D 线性/反向轴、opaque、MSAA 4x 的实线 `Line2D`。
- 任意点数、任意 run 切分、NaN 断线、重复点折叠。
- 增删线、同 ID 合法更新、容量增长、多帧在途、churn 回收。

**明确不支持**

- dash 线：保持独立 buffer（dash 有自己的 uniform 布局与 compute 路径）。
- curve/Path2D：保持独立 buffer。
- 透明（`experimental-composite`）：走 coverage 路径，本次未改。
- instancing/间接批次：计划中的第二项独立对照，本轮未实现（见第 9 节）。

## 3. 实现

新增 `render/buffer_arena/`：

- 一个共享 points buffer、一个共享 run-id buffer、一个共享 uniform buffer（每条线一个 256 字节槽）、一个共享 bind group。
- 每条线持有 `LineLease { point_offset, point_capacity, uniform_slot, generation }`。模型稳定 `LineId` 与 storage 物理偏移完全分离。
- 描边数学不变：着色器把节点下标改为 `point_base + node`，`point_base` 来自每条线的 uniform；segment/join/cap 公式、draw 数、draw 顺序全部保持。
- uniform 槽用 dynamic offset 选择；binding 显式声明 80 字节大小，否则 wgpu 认为最大 offset 只能是 0。
- 增长：`prepare` 在请求循环之前一次性 `reserve`，按「本帧会 bump 分配的点数上界」和「本帧会 bump 分配的槽数上界」预增长。增长重建 buffer 并 bump generation，所有 live 线下一帧重传。
- 分配：first-fit free list，否则 bump；点区间按 4 点（32 字节）对齐。
- 回收：释放的区间带帧号进入 retired 队列，只有 `Queue::on_submitted_work_done` 确认该帧完成后才进入 free list。没有每帧全队列 wait。
- 上传：复用既有 `FrameUploads` 事务。未确认的上传在下一帧 `begin_frame` 自动重发，arena 不引入第二套 staging 系统。

**关键参数**

| 项 | 值 | 说明 |
|---|---|---|
| `UNIFORM_SLOT_BYTES` | 256 | `minUniformBufferOffsetAlignment` |
| `UNIFORM_BYTES` | 80 | 原 64 + `point_base` + 3×pad |
| `POINT_ALIGN` | 4 点 | 32 字节点存储 / 16 字节 run-id 存储 |
| `MIN_POINT_CAPACITY` | 1024 点 | |
| `MIN_UNIFORM_SLOTS` | 16 | |

## 4. 资源上界与计数

`arena_stats()` 每轮结束时报告：

| case | point_capacity | uniform_slots | growths | generation | live_leases |
|---|---|---|---|---|---|
| short-500 | 2048 | 500 | 2 | 3 | 500 |
| short-2000 | 8000 | 2000 | 2 | 3 | 2000 |
| short-5000 | 20000 | 5000 | 2 | 3 | 5000 |
| longsin-500 | 64000 | 500 | 2 | 3 | 500 |
| longsin-2000 | 256000 | 2000 | 2 | 3 | 2000 |
| longsin-5000 | 640000 | 5000 | 2 | 3 | 5000 |

- `point_capacity` 正好等于「行数 × 每行对齐后点数」，无翻倍浪费。
- `growths=2`：一次点增长、一次槽增长，都发生在第一帧 `reserve`，请求循环内没有增长。
- 对象数：

| case | ind buffers | arena buffers | ind uniform bufs | arena | ind bind groups | arena |
|---|---|---|---|---|---|---|
| 500 | 1500 | 3 | 500 | 1 | 500 | 2 |
| 2000 | 6000 | 3 | 2000 | 1 | 2000 | 2 |
| 5000 | 15000 | 3 | 5000 | 1 | 5000 | 2 |

- 请求字节数：

| case | ind bytes | arena bytes | 差异 |
|---|---|---|---|
| short-500 | 296000 | 152576 | arena 更小 |
| short-2000 | 1184000 | 608000 | arena 更小 |
| short-5000 | 2960000 | 1520000 | arena 更小 |
| longsin-500 | 808000 | 896000 | arena 大 11% |
| longsin-2000 | 3232000 | 3584000 | arena 大 11% |
| longsin-5000 | 8080000 | 8960000 | arena 大 11% |

short 场景 arena 更小，因为独立模式每条线有 256 字节最小 point/run buffer；longsin 场景 arena 略大，因为 uniform 槽 256 字节对 80 字节 uniform。对象数优势远大于字节差异。

## 5. A/B 整帧结果

三轮交替，每轮 `independent → arena`，每轮新进程。端点：`update（若有）→ 本次 render-target submission 完成`，计时内无像素读回、无 PNG、无文件 I/O。

### 5.1 每轮中位数（主表）

| case | ind p50 | arena p50 | p50 比 | ind p95 | arena p95 | p95 比 | ind RSS MB | arena RSS MB |
|---|---|---|---|---|---|---|---|---|
| short-500-static | 2.292 | 1.956 | 0.854 | 4.385 | 2.469 | 0.563 | 236.3 | 123.6 |
| short-500-update | 11.412 | 8.124 | 0.712 | 14.649 | 10.769 | 0.735 | 242.4 | 126.3 |
| short-2000-static | 8.838 | 6.930 | 0.784 | 12.025 | 7.579 | 0.630 | 598.4 | 152.1 |
| short-2000-update | 42.861 | 33.760 | 0.788 | 46.028 | 41.007 | 0.891 | 613.4 | 164.9 |
| short-5000-static | 20.934 | 16.652 | 0.795 | 24.286 | 20.000 | 0.824 | 1322.7 | 202.7 |
| short-5000-update | 107.251 | 82.358 | 0.768 | 113.476 | 86.028 | 0.758 | 1359.9 | 236.5 |
| longsin-500-static | 2.620 | 2.647 | 1.010 | 3.698 | 6.578 | 1.779 | 240.6 | 129.3 |
| longsin-500-update | 12.385 | 9.865 | 0.797 | 14.406 | 11.586 | 0.804 | 245.1 | 133.0 |
| longsin-2000-static | 9.004 | 8.286 | 0.920 | 12.374 | 9.957 | 0.805 | 607.4 | 162.2 |
| longsin-2000-update | 49.809 | 41.410 | 0.831 | 54.457 | 44.800 | 0.823 | 621.4 | 174.6 |
| longsin-5000-static | 25.892 | 21.483 | 0.830 | 27.433 | 24.260 | 0.884 | 1334.3 | 223.0 |
| longsin-5000-update | 131.779 | 103.386 | 0.785 | 137.754 | 109.782 | 0.797 | 1371.5 | 258.2 |

所有 12 个用例 `image_match = true`（逐字节相同）。

### 5.2 合并 60 帧的分位数（补充，降低单轮噪声）

每轮 20 帧，p95 只取第 19 个样本，单轮噪声大。把三轮 60 帧合并后：

| case | ind p50 | arena p50 | p50 比 | ind p95 | arena p95 | p95 比 |
|---|---|---|---|---|---|---|
| short-500-static | 2.309 | 1.962 | 0.850 | 5.034 | 3.261 | 0.648 |
| short-500-update | 10.893 | 8.040 | 0.738 | 15.207 | 26.015 | **1.711** |
| short-2000-static | 8.608 | 6.884 | 0.800 | 15.559 | 7.798 | 0.501 |
| short-2000-update | 42.867 | 33.579 | 0.783 | 45.963 | 40.840 | 0.889 |
| short-5000-static | 21.276 | 16.652 | 0.783 | 29.151 | 20.073 | 0.689 |
| short-5000-update | 105.000 | 81.946 | 0.780 | 117.905 | 86.887 | 0.737 |
| longsin-500-static | 2.746 | 2.667 | 0.971 | 5.632 | 7.645 | **1.357** |
| longsin-500-update | 12.126 | 10.026 | 0.827 | 14.557 | 15.273 | 1.049 |
| longsin-2000-static | 9.349 | 8.222 | 0.879 | 14.180 | 11.088 | 0.782 |
| longsin-2000-update | 49.840 | 41.351 | 0.830 | 54.890 | 44.907 | 0.818 |
| longsin-5000-static | 25.971 | 21.416 | 0.825 | 27.732 | 24.118 | 0.870 |
| longsin-5000-update | 131.839 | 103.517 | 0.785 | 140.472 | 109.753 | 0.781 |

p50 在 11/12 个用例上 arena 更快，`longsin-500-static` 基本持平（0.971）。p95 有 9/12 更优，3 个更差，原因见第 8 节。

### 5.3 上传量

`uploads_total` 是测量帧（20 帧）内的累计上传字节，`uploads_per_frame` 是逐帧明细：

| case | workload | ind 总字节 | arena 总字节 | 每帧 |
|---|---|---|---|---|
| short-500 | static | 0 | 0 | 0 |
| short-500 | update | 1,040,000 | 1,040,000 | 52,000 |
| short-2000 | static | 0 | 0 | 0 |
| short-2000 | update | 4,160,000 | 4,160,000 | 208,000 |
| short-5000 | static | 0 | 0 | 0 |
| short-5000 | update | 10,400,000 | 10,400,000 | 520,000 |
| longsin-500 | static | 0 | 0 | 0 |
| longsin-500 | update | 16,160,000 | 16,160,000 | 808,000 |
| longsin-2000 | static | 0 | 0 | 0 |
| longsin-2000 | update | 64,640,000 | 64,640,000 | 3,232,000 |
| longsin-5000 | static | 0 | 0 | 0 |
| longsin-5000 | update | 161,600,000 | 161,600,000 | 8,080,000 |

- static 工作负载在两种模式下都是 0 字节上传，满足「static 零无效上传」。
- update 工作负载两种模式上传字节完全相同：arena 没有增加上传量，也没有减少（数据本身必须重传）。
- 没有 `copy_buffer_to_buffer`：增长走 reserve，不复制旧内容。

## 6. 正确性证据

`gx-arena-checks` 8/8 通过，证据在 `output/2026-11-13/1530-scheduling-arena-b/checks/`：

1. `sparse_identity`：40 条分离水平线，两模式哈希相同 `068739f7…`。
2. `intermediate_frames`：24 条线交替更新 6 帧，每帧两模式相等。
3. `add_remove_recreate`：删除中间两条 → 重建两条新 ID → 全清空，三步都相等。
4. `capacity_growth`：单线 2→512→3 点，再 600 条线，都相等。
5. `in_flight_frames`：连提交 4 帧不等待，最后读回相等，`live_leases=64`。
6. `repeated_update`：200 条线 40 帧交替更新，第 3 帧与第 40 帧容量相同（`point_capacity=1024, slots=200, growths=1`）。
7. `churn_recycles`：6 轮「120 条线 → 绘制 → 全删 → 两个空帧 → 等待」，容量恒定为 `(1024, 120, 1)`，`max_free_ranges=120`，`live=0`。
8. `negative_distinct_inputs`：不同输入产生不同哈希，防止比较器恒通过。

core 测试：91+24+30+13+13+14+20+23+18+8 = 254 通过，0 失败。clippy 仅剩基线既有 `abort_compute_validated` dead_code 警告。`cargo fmt --all -- --check` 清洁。

### 6.1 取消/重试、budget fallback、旧回调、重建

arena 复用既有 `FrameUploads` 事务，以下 DX12 硬件测试（`cargo test --lib -- --ignored`）全部通过，11/11：

- `upload_abort_storm_bounds_the_pool_and_recovers`：64 次「prepare → 编码 → 丢弃 encoder → abort」，池大小与容量有界，`reissues > 0`，每个被放弃的事务最多重发一次，随后的正常帧与控制帧一致。
- `upload_over_budget_frame_falls_back_and_matches_control`：超预算帧走 direct fallback，图像与控制帧一致。
- `upload_late_commit_of_previous_frame_matches_control`：上一帧的迟到提交不会破坏当前帧事务。
- `upload_stale_transaction_survives_clear_and_rebuild`：清空并重建后旧事务仍可恢复。
- `stale_callback_cannot_change_a_reused_slot`：旧回调不能修改已复用的 slot。
- `upload_foreign_plan_is_rejected_before_state_change`：外来 plan 在状态改变前被拒绝。

arena 在这些路径上的规则：`reserve` 只在请求循环前增长；`acquire` 不增长、容量不足直接报错；未确认上传由 `begin_frame` 重发；旧 buffer 上的重发无害，因为 generation 已 bump、所有 live 线会重传。

## 7. 本轮发现并修复的缺陷

1. **uniform buffer 尺寸**：arena 的 uniform buffer 只建 80 字节，写 offset 256 越界。改为 `create_slot_buffer(device, slots)`，size = slots × 256。
2. **dynamic offset 需要显式 binding size**：`uniform.as_entire_binding()` 把整个 buffer 绑上，wgpu 认为最大 offset 只能是 0。改为 `BindingResource::Buffer(BufferBinding { size: NonZeroU64::new(UNIFORM_BYTES) })`。
3. **增长复制与 upload flush 的顺序**：早期用 `copy_buffer_to_buffer` 搬运增长内容，复制在 upload flush 之前编码，导致写入落在已被替换的旧 buffer。已放弃 copy 方案，改为 `prepare` 前一次性 `reserve`。
4. **reserve 上界不准**：`reserve` 原先用输入点数求和，但每条线实际按 4 点对齐，5000 条 2 点线需要 20000 而非 10000，循环中途增长 → generation bump → 早先 lines 的写入落在旧 buffer。已改为 `next_multiple_of(POINT_ALIGN)`。
5. **静态帧空打包**：静态帧 `data_changed=false`，`point_upload` 是空 `Vec`；generation 变化触发「重新上传」时写了 0 字节 → 数据永久丢失 → arena 图像完全空白。已改为在打包**之前**读 `arena.generation()`，`needs_upload = data_changed || arena_stale` 时才打包。
6. **槽位 reserve 低估**：`reserve` 原先只比较 `slots` 与容量，忽略 `next_slot` 与 free slot。已改为 `next_slot + slots - free_slots.len()`。
7. **acquire 静默增长**：`acquire` 原先在容量不足时自行增长，会在请求循环中途 bump generation 并丢失早先写入。已改为返回 `LimitExceeded`，把静默损坏变成响亮错误；`reserve` 的精确预计算保证它不会触发。

## 8. 交审项

1. **p95 尾部噪声**：合并 60 帧后，p95 有 3 个用例更差：`short-500-update` 26.0 vs 15.2 ms（1.711）、`longsin-500-static` 7.6 vs 5.6 ms（1.357）、`longsin-500-update` 15.3 vs 14.6 ms（1.049）。逐帧数据表明这些来自可识别的机器级停顿尖峰（例如 `short-500-update` 某一轮 arena 连续 6 帧 26–29 ms，其余帧 7–8 ms；`longsin-500-static` 每轮 1–2 帧 8 ms 尖峰），同样的尖峰也出现在 independent 模式的其他用例。p50 稳定且一致更优，说明尖峰不是 arena 的稳态成本。需要更受控的环境（固定 GPU 时钟、关闭后台采样）复测才能定论。
2. **longsin 请求字节数增加 11%**：uniform 槽 256 字节对 80 字节 uniform。对象数优势远大于字节差异（RSS 仍低 5–6 倍），但若未来 `minUniformBufferOffsetAlignment` 更小，可考虑缩槽。
3. **`POINT_ALIGN = 4` 的容量浪费**：short 线 2 点 → 4 点（32 字节），比独立模式的 256 字节最小 buffer 小得多；但极短线的对齐浪费仍需在正式预算中确认。
4. **增长会 bump generation**：所有 live 线下一帧重传。增长是翻倍摊销，但首帧成本需要纳入正式预算。

## 9. 未运行项

- instancing / 间接批次：计划中的第二项独立对照，本轮未实现（任务允许首轮不做）。
- 透明（`experimental-composite`）路径：arena 只覆盖 opaque 实线。
- dash / curve 的 arena 化：它们有自己的 uniform 布局与 compute 路径，本轮明确排除。
- GPU timestamp query：只用 CPU 侧 submission 完成时间。
- 正式 Surface smoke：只跑 offscreen。
- 全局 GPU 串行锁 `tmp/performance-investigation-tasks/gpu-benchmark.lock`：本次单人作业，未创建该锁；如果与其他工兵并发，需要先加锁。

## 10. 复现

```text
cd tmp/render-scheduling-experiments/arena-b/source
CARGO_TARGET_DIR=output/build/render-scheduling/arena-b cargo build --release -p gx-arena-ab

cd ../../..
python tmp/render-scheduling-experiments/arena-b/source/experiments/2026-11-13-scheduling-arena-b/run_ab.py \
  output/build/render-scheduling/arena-b/release/gx-arena-ab.exe \
  output/2026-11-13/1530-scheduling-arena-b --rounds 3

output/build/render-scheduling/arena-b/release/gx-arena-checks.exe \
  output/2026-11-13/1530-scheduling-arena-b/checks
```

单次运行：

```text
gx-arena-ab <independent|arena> <short|longsin|sparse> <n> <static|update> \
            <warmup> <frames> <out.json> [out.png]
```

## 11. 文件与 owner

本副本内新增/修改（产品目录 `matplotlib-GX/` 未改）：

| 文件 | 作用 | owner |
|---|---|---|
| `src-core/gx-engine/src/render/buffer_arena/mod.rs` | 新增：arena、lease、reserve、回收、统计 | B |
| `src-core/gx-engine/src/render/counters.rs` | 新增：进程级 buffer/bind group 创建计数 | B |
| `experiments/2026-11-13-scheduling-arena-b/` | 新增：A/B 驱动与正确性检查 | B |
| `src-core/gx-engine/src/render/mod.rs` | 声明模块，`OffscreenRenderer::new_with_arena`、`arena_stats` | A |
| `src-core/gx-engine/src/render/line/pipeline.rs` | uniform binding 改 `has_dynamic_offset: true` | A |
| `src-core/gx-engine/src/render/line/line.wgsl` | `point_at`/`run_at` 加 `point_base` | A |
| `src-core/gx-engine/src/render/line/resources/mod.rs` | `LineResources` 双模式、`LineBinding`、lease 释放 | A |
| `src-core/gx-engine/src/render/line/resources/buffers.rs` | uniform 绑定显式 80 字节、创建计数 | A |
| `src-core/gx-engine/src/render/line/resources/encoding.rs` | uniform 64→80 字节，写 `point_base` | A |
| `src-core/gx-engine/src/render/line/renderer.rs` | arena 字段、`new_with_arena`、按 binding 编码 | A |
| `src-core/gx-engine/src/render/line/renderer/prepare.rs` | 传入 arena 与 frame id，每帧 reserve | A |
| `src-core/gx-engine/src/render/line/curve/resources.rs` | uniform 偏移传 0 | A |
| `src-core/gx-engine/src/render/offscreen/*` | `new_with_arena`、提交回调 | A |

按计划第 13.1 节，B 只独占 `render/buffer_arena/`；其余文件的精确改动交给 A 集成。本副本的改动可直接作为 A 的补丁来源。

## 12. 时间与状态

- 90 分钟 timebox 首轮检查点已过；实验阶段完成，产品化阶段未开始。
- 本报告不宣称正式 PASS；正式验收由主代理按计划第 13 节判断。
