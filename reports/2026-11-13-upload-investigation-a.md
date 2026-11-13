# 任务 A：几何上传、Staging 分配与批量化调查

执行日期 2026-11-13。调查阶段只读产品源码；在独立副本与独立 driver 上取得证据后，按任务文末授权把共享上传模块落入产品，并用最终产品实现重跑同口径 A/B、逐帧图像与定向回归。本报告中的百分比是实测性能差，不是统一验收 PASS。

## 结论

**建议实施，已落地。** 逐次 `Queue::write_buffer` 的成本主要由调用次数决定，本链路每帧 25 次小写入正是最差形态。共享的帧级 staging pool 把 25 次 native staging 分配换成 1 次可复用映射槽位 + 25 条 GPU copy，产品实测 geometry 帧 p50 从 **3.932 ms 降到 2.508 ms（1.57×，−36.2%）**，六轮交替全部改善；p95 中位数从 6.646 ms 降到 5.520 ms。

alpha-only 帧在产品中没有可测收益（1.972 → 1.922 ms，2.5%，在波动内）。原因明确：alpha-only 帧的 5 次写入全部来自 `render/composite/gpu.rs` 的层 uniform，该模块属于任务 B，不在 A 的写入边界内。原型阶段 alpha 的 1.22–1.44× 增益来自副本里同时拦截了这 5 次写入；产品没有复制这一步，也不应把该增益计入 A。

动态序列逐帧验证：两个负载各 45 帧，before/after 的逐帧 RGBA SHA-256 **45/45 完全一致**，PNG 哈希同样一致。

## 实验环境与身份

| 项 | 值 |
|---|---|
| 设备 | Intel(R) Iris(R) Xe Graphics，IntegratedGpu |
| 后端 / 驱动 | Dx12 / 31.0.101.4502 |
| 框架 | wgpu 30.0.1（`StagingBelt`、`map_buffer_on_submit` 源码在本机 registry 中核对） |
| 工具链 | rustc 1.99.1，edition 2024，release |
| 目标 | 640×480，MSAA4，`Rgba8UnormSrgb`，dpi 100 |
| 端点 | `update → render-target completion`，等待本次 submission；计时内无像素读回、PNG、磁盘写入 |
| 样本 | 5 warmup + 40 measured，全部样本保留 |
| 输入（冻结） | `timing-geometry.json` `e107c5d3…0b50`；`timing-alpha.json` `fa12b995…32cf` |
| 产品前源码树（`gx-engine/src`，109 文件） | `c21191a0…30c4` |
| 产品后源码树（110 文件，+`render/upload/mod.rs`） | `50d014d6…0677` |
| 产品前可执行文件 | `product-paired-before.exe` `a32f1730…07bf` |
| 产品后可执行文件 | `product-paired-after.exe` `f4d81960…1ca5` |
| 原型 4-arm 可执行文件 | `upload-paired.exe` `23da24a5…d4b1` |

两轮产品 A/B 使用同一份 driver 源码、同一锁文件、同一 target-dir；唯一变量是 `matplotlib-gx-core` 的路径依赖指向落地前快照还是当前产品源码。GPU 采样期间持有 `tmp/performance-investigation-tasks/gpu-benchmark.lock`（原子新建，结束删除）。

## 1. 上传清单

完整表在 `tmp/upload-investigation-a/inventory.md`，这里保留结论。

| Buffer | 所有者 | 缓存键 | 触发 | 每次字节 |
|---|---|---|---|---:|
| line points | `LineResources` | `resident_data_revision` | 数据 revision 变化 | `8 × N` |
| line run_ids | 同上 | 同一数据 revision | 同上（拓扑未变也重传） | `4 × N` |
| line uniform | 同上 | `UniformKey`（含数据 revision） | 键变化 | 64 |
| dash run_ranges | `DashState` | `last_run_revision` + scan 标志 | scan 且 revision 变化 | `8 × runs` |
| dash pattern | 同上 | `GeometryKey`（经 `PhaseKey` 含数据 revision） | 键变化 | 132 |
| dash uniform | 同上 | `last_uniform_key` | 键变化 | 96 |
| curve commands | `CurveResources` | 数据 revision 或重建 | 变化 | `40 × commands` |
| curve caps | 同上 | 数据 revision 或重建 | 变化且 cap>0 | `8 × caps` |
| curve counts | 同上 | 数据 revision / 重建 / 容量 | 变化 | `4 × commands` |
| curve params | 同上 | `ExpansionKey` | 变化 | 48 |
| curve uniform | 同上 | `RenderKey` | 变化 | 64 |
| composite layer uniform | `CompositeBinding` | 无 | 每层每帧 | 32 / 层（stride 256） |

冻结负载的实测形状（原型 trace，45 帧）：

| 负载 | writes/帧 | payload/帧 | 说明 |
|---|---:|---:|---|
| `timing-geometry.json` | 25 | 920 B | 4 条数据更新 + 1 条 path 更新 + 5 层 composite |
| `timing-alpha.json` | 5 | 160 B | 仅 5 层 composite；line/dash/curve 全部命中缓存 |

这与 C04 诊断中的“25 次、920 B”独立吻合。

## 2. 必须回答的问题

### 2.1 所有者、数据来源、Revision、触发条件

见上表。要点：line/dash/curve 的 revision 与缓存键由资源模块自己拥有；`LinePreparer` 按 `LineId + 数据 revision + view` 缓存编码，纯平移不重扫点；dash 的 GPU 计算由 `needs_scan` / `needs_tessellate` 与 `point_buffer_epoch` 失效；curve 的展开由 `ExpansionKey` 决定。上传模块不参与这些判断。

### 2.2 未变化仍上传、重复上传与错误失效

静态可确认 8 项，按性质分两类。

**A 类：上传组织问题（本轮解决）**

1. 所有 25 次写入都走 `Queue::write_buffer`，每次调用分配一块临时 staging（wgpu 30.0.1 `api/queue.rs` 文档明确建议改用 `StagingBelt` 或显式 buffer）。
2. 没有任何路径复用 staging 分配；跨帧复用为零。

**B 类：缓存键过严（另一类优化，未在本轮改动）**

3. composite layer uniform 没有缓存键，每帧每层都写；alpha-only 的全部上传量来自这里。
4. `run_ids` 随数据 revision 重传，但它只依赖 run 拓扑。
5. line uniform 的键含 `data: Revision`，只动数据也会重写 64 B。
6. dash `pattern` 经 `PhaseKey` 含数据 revision，只动点也会重写 132 B。
7. dash `run_ranges` 绑定数据 revision。
8. curve `caps` / `counts` 绑定整个数据 revision，端点不变也重写。

B 类改变“有多少次写入”，不改变“写入如何被 staging”；需要单独 A/B，本轮不动。

### 2.3 调用次数与 payload 的成本曲线

纯上传微基准（无绘制，`write-submit-completion`，3 轮 × 40 样本取中位数，`output/2026-11-13/000002-upload-sweep/sweep.json`）：

| 调度 | 调用 | 每笔 | direct p50 | batch | pool | belt |
|---|---:|---:|---:|---:|---:|---:|
| 固定 payload | 25 | 4 B | 3.078 ms | 0.739 (4.16×) | 0.511 (6.02×) | 0.500 (6.16×) |
| 固定 payload | 25 | 128 B | 3.216 | 0.532 (6.04×) | 0.232 (13.86×) | 0.239 (13.46×) |
| 固定 payload | 25 | 8 KiB | 2.736 | 1.091 (2.51×) | 0.765 (3.58×) | 0.814 (3.36×) |
| 固定次数 | 1 | 1 KiB | 0.295 | 0.354 (**0.83×，退化**) | 0.191 (1.55×) | 0.212 (1.39×) |
| 固定次数 | 64 | 16 B | 8.413 | 0.994 (8.46×) | 0.568 (14.80×) | 0.520 (16.17×) |

结论：

- 25 次 4 B 与 25 次 8 KiB 的 direct 成本几乎相同（3.08 / 2.74 ms），**固定调用成本主导**，payload 只在高位才有影响。
- 收益随调用次数增长；1 次/帧时一次性 batch 反而退化 17%，pool 仍然快 1.55×。
- pool 在每一档都不慢于 batch；belt 与 pool 接近，但 belt 需要额外的 recall 语义，且每次写入发放可写视图，接入面更大。

### 2.4 哪种组织更适合当前链路

**可复用映射 pool，一次提交。** 理由：

1. 本链路每帧 5–25 次小写入，pool 的固定成本（取槽、写映射、N 条 copy）低于 N 次 native staging 分配。
2. pool 在 1 次写入时也不退化；batch 会。
3. pool 的回收点清晰：`map_buffer_on_submit` 在该次 submission 完成后回调，槽位才回到 `Free`。
4. 不需要每帧新建 buffer；实测 45 帧只分配 1 次 64 KiB。

`StagingBelt` 是可接受的备选，但它的内部 chunk 回收不可观测，且 API 以“每次写入取 view”为中心，会把资源模块的写调用改成两段式；pool 与现有 `update` 形态更贴合。

### 2.5 共享 `render/upload/` 的接口与边界

设计全文在 `tmp/upload-investigation-a/design.md`，要点：

- `FrameUploads` 由 `LineRenderer` 独占持有，用 `RefCell` 解决 `prepare_request(&mut self)` 与 `&mut self.lines` 的借用冲突。
- 帧边界放在已有唯一漏斗：`prepare_frame_with_mode` 开头 `begin_frame(device, queue)`；`encode_compute_tracked` 开头 `flush(encoder)`。四个入口（offscreen draw、offscreen composite、surface draw、surface composite）不需要改签名。
- 提交协议补上两个端点：`commit_compute*` 调用 `commit()`，`abort_compute*` 调用 `abort_frame()`。资源模块继续拥有缓存键与 revision。
- 槽位状态：`Free → Submitted → Free`，只有 `Free` 可写；`Lost` 是“encoder 被丢弃”的槽位，永不复用。
- 4 B 对齐；最小槽 64 KiB；单槽上限 8 MiB；槽数上限 8；超限回退 `Queue::write_buffer`，只慢不错。
- abort 时把本帧字节用一个独立 submit 重新发一遍，保持 `write_buffer` 的“提交后可见”语义；重试测试与对照图逐字节一致。

## 3. 隔离原型 4-arm A/B

副本保持绘制数学、MSAA4、WGSL、颜色与合成语义不变，只替换 `write_buffer` 的实现。3 轮交替，每轮顺序 direct/batch/pool/belt。

`timing-geometry.json`（p50 / p95，ms）：

| 轮 | direct | batch | pool | belt |
|---|---:|---:|---:|---:|
| 1 | 4.523 / 7.462 | 2.274 / 4.636 | 2.211 / 3.961 | 2.544 / 5.621 |
| 2 | 4.237 / 5.281 | 2.428 / 3.728 | 2.357 / 3.132 | 2.334 / 4.618 |
| 3 | 4.254 / 5.902 | 2.045 / 3.308 | 2.139 / 4.295 | 1.981 / 3.961 |
| 中位 | **4.254** | 2.274 (1.75–2.08×) | 2.211 (1.80–2.05×) | 2.334 (1.78–2.15×) |

`timing-alpha.json`：

| 轮 | direct | batch | pool | belt |
|---|---:|---:|---:|---:|
| 1 | 2.166 / 3.261 | 1.596 / 4.192 | 1.509 / 3.452 | 1.663 / 3.648 |
| 2 | 1.958 / 2.673 | 1.606 / 2.486 | 1.527 / 3.422 | 1.700 / 2.583 |
| 3 | 2.091 / 3.228 | 1.524 / 2.631 | 1.626 / 2.609 | 1.504 / 1.993 |
| 中位 | **2.091** | 1.596 (1.22–1.37×) | 1.527 (1.28–1.44×) | 1.663 (1.15–1.39×) |

原型 trace 计数：geometry direct 25 写 / 920 B；batch 1 次 920 B staging + 25 copy；pool 首帧 1 次 64 KiB，其后 100% 复用；alpha 5 写 / 160 B。

原型的 alpha 增益包含 `render/composite/gpu.rs` 的 5 次写入（副本里也拦截了它），产品结果（§5.2）证明这部分收益在产品中不存在。

## 4. 动态序列逐帧像素身份

独立导出 pass：每种模式、每个负载 45 帧（5 warmup + 40 measured），逐帧读回 RGBA、计算 SHA-256，同时保存 PNG。

| 对比 | 帧数 | 首个差异帧 | 差异帧 |
|---|---:|---|---|
| batch vs direct（geometry） | 45 | 无 | 0 |
| pool vs direct（geometry） | 45 | 无 | 0 |
| belt vs direct（geometry） | 45 | 无 | 0 |
| batch vs direct（alpha） | 45 | 无 | 0 |
| pool vs direct（alpha） | 45 | 无 | 0 |
| belt vs direct（alpha） | 45 | 无 | 0 |

产品落地后重复同一检查：before vs after，两个负载各 45 帧，差异帧 0。证据在 `output/2026-11-13/084336-upload-a/`（原型）与 `output/2026-11-13/085902-upload-a-product/`（产品）。

## 5. 产品落地

### 5.1 修改文件

| 文件 | 改动 |
|---|---|
| `src-core/gx-engine/src/render/upload/mod.rs` | 新增共享模块：arena、span、槽位状态机、提交/回收/重发 |
| `src-core/gx-engine/src/render/mod.rs` | 仅注册 `mod upload;` |
| `src-core/gx-engine/src/render/line/renderer.rs` | `LineRenderer` 持有 `RefCell<FrameUploads>` |
| `src-core/gx-engine/src/render/line/renderer/prepare.rs` | `begin_frame` 与把 `&mut FrameUploads` 传入更新 |
| `src-core/gx-engine/src/render/line/renderer/compute.rs` | `flush` / `commit` / `abort_frame` 接到既有提交协议 |
| `src-core/gx-engine/src/render/line/resources/mod.rs` | points、run_ids、uniform 改写入口 |
| `src-core/gx-engine/src/render/line/dash/resources.rs` | run_ranges、pattern、uniform 改写入口 |
| `src-core/gx-engine/src/render/line/curve/resources.rs` | params、uniform 与三个编码调用改写入口 |
| `src-core/gx-engine/src/render/line/curve/encoding.rs` | commands、caps、counts 改写入口 |

绘制数学、WGSL、颜色、MSAA、合成语义未改；`render/composite/`、`render/coverage/`、`render/offscreen/draw.rs` 未改。

### 5.2 产品 A/B（6 轮交替）

| 轮 | geometry before | geometry after | alpha before | alpha after |
|---|---:|---:|---:|---:|
| 1 | 4.255 / 6.735 | 2.387 / 6.519 | 2.022 / 3.510 | 1.839 / 3.702 |
| 2 | 3.952 / 6.190 | 2.769 / 5.700 | 1.863 / 4.934 | 2.230 / 4.359 |
| 3 | 4.768 / 7.656 | 2.466 / 5.339 | 2.057 / 4.160 | 1.962 / 6.835 |
| 4 | 3.863 / 6.557 | 2.454 / 3.474 | 1.923 / 3.844 | 1.979 / 3.220 |
| 5 | 3.904 / 5.904 | 2.550 / 6.414 | 2.113 / 3.526 | 1.812 / 2.637 |
| 6 | 3.913 / 6.860 | 2.639 / 4.551 | 1.771 / 3.135 | 1.883 / 3.413 |
| 中位 | **3.932 / 6.646** | **2.508 / 5.520** | **1.972 / 3.685** | **1.922 / 3.558** |

- geometry 六轮全部改善，p50 比值 1.57×（−36.2%）；p95 中位数改善 1.20×。
- alpha-only 比值 1.03×（2.5%），在波动内；该负载的 line/dash/curve 写入为 0，收益不在本任务边界。
- peak RSS：157.8 MB → 156.7 MB，没有因为 64 KiB 槽位或 arena 增长。
- 两个 arm 的 measured 区间内 `readback_calls = 0`、`pixel_readback_bytes = 0`。

### 5.3 回收与 abort 的直接证据

- **槽位复用**：临时 trace（已移除）显示 geometry 45 帧中 `alloc=1, reuse=44`，始终是 slot 0；该槽位 64 KiB，`used=760 B`。alpha 只在首帧（场景建立）分配 1 次，其后无 line 写入。
- **abort / retry**：`cargo test … --lib abort_after_compute -- --ignored` 通过。该测试在 compute 后注入失败、丢弃 encoder，再重试同一帧，并把结果与对照图逐字节比较。abort 会把本帧字节用独立 submit 重发，重试图与对照图一致。
- **失败注入下的释放**：同一测试结束即 drop renderer，没有出现 mapped buffer 相关的 validation error。

### 5.4 定向回归

| 命令 | 结果 |
|---|---|
| `cargo test -p matplotlib-gx-core --features gpu,experimental-composite --test c04_composite_contract -- --test-threads=1` | 29 passed |
| `… --test gpu_line_contract` | 18 passed |
| `… --test gpu_curve_contract` | 23 passed |
| `… --test c04_frame_contract` | 13 passed |
| `… --test c04_order_clip_contract` | 13 passed |
| `… --lib abort_after_compute -- --ignored` | 1 passed |
| `cargo clippy … --lib` | 0 warning |
| `rustfmt --check`（改动文件） | 通过 |

未运行无关全量测试。

### 5.5 落地过程中发现并修复的两个问题

1. **缺少显式 commit。** 第一版只在 `flush` 后保留 `flushed_slot`，`begin_frame` 无法区分“已提交”和“被丢弃”，于是每帧都把上一帧当成 abort 重发：trace 显示 45 帧分配 45 个槽位、每帧多一次 submit，前 3 个 measured 帧出现 10–12 ms 尖峰。补上 `commit_compute* → commit()` 后恢复为 1 槽 + 44 复用。这一段是“提交边界必须有明确证据”的直接案例。
2. **`Buffer::unmap` 不是幂等。** 第一版在 `Drop` 里对每个槽位无条件 `unmap`，abort 测试报 `Buffer is not mapped` validation error。槽位现在记录 `mapped` 状态，只有映射中的槽位才 unmap；映射回调也回报成功与否，失败槽位标记 `Lost`。

## 6. 假设 → 实验 → 结果

| 假设 | 实验 | 结果 |
|---|---|---|
| 固定调用成本主导 | 25 次 × 4 B / 128 B / 8 KiB | 成立：3.08 / 3.22 / 2.74 ms |
| payload 只在很大时才有影响 | 1–64 次 × 固定 payload | 成立：1 次 1 KiB 0.295 ms，64 次 16 B 8.413 ms |
| batch 总是更快 | 1 次/帧 | **不成立**：0.354 vs 0.295 ms（0.83×） |
| 可复用 pool 优于一次性 batch | 25 次、64 次 | 成立：0.511 vs 0.739；0.568 vs 0.994 |
| pool 在 1 次/帧也不退化 | 1 次 1 KiB | 成立：1.55× |
| 端到端 geometry 有稳定收益 | 原型 3 轮、产品 6 轮 | 成立：原型 −42.7%…−53.4%，产品 −36.2% |
| alpha-only 在产品中也获益 | 产品 6 轮 | **不成立**：2.5%，波动内；5 次写入属于任务 B |
| 所有动态帧像素一致 | 45 帧 × 2 负载 × 3 模式；产品 45 帧 × 2 | 成立：差异帧 0 |
| flush 后不需要 commit | 第一版产品构建 | **不成立**：每帧重发 + 每帧新槽 |
| `unmap` 可重复调用 | abort 测试 | **不成立**：validation error |

## 7. 影响范围与剩余风险

1. **alpha-only 的 5 次写入仍走 native 路径。** 它们属于 `render/composite/gpu.rs`（任务 B）。给 B 的接口建议：`CompositeBinding::write` 接收 `&mut FrameUploads`，由调用方在帧内传入；`FrameUploads` 已是 `pub(crate)`，不需要改公共契约。B 接入后 alpha-only 才会获得原型中那部分收益。
2. **p95 波动大于 p50。** 六轮中 geometry p95 有 3 轮改善、1 轮持平、2 轮略差，中位数改善 1.20×；尖峰在两个 arm 都出现过（20–35 ms 的环境噪声）。没有观察到系统性的 p95 退化。
3. **abort 风暴的内存边界。** 每次 abort 会把旧槽标记 `Lost` 并保留其 64 KiB 直到 renderer drop；正常帧路径不产生 `Lost`。若未来出现高频 abort，需要把 `Lost` 槽的 buffer 释放掉（当前设计选择保留，换取索引稳定）。
4. **单帧超过 8 MiB 或槽位耗尽时回退 `write_buffer`。** 该帧退化为旧行为，正确性不变；当前冻结负载 760–920 B，余量很大。
5. **`RefCell` 假设单线程帧路径。** 现有四个入口都是 `&mut self`，不存在重入；若未来并行录制，需要把 `FrameUploads` 改成显式 `&mut` 参数。
6. **设备丢失。** 池与 `LineRenderer` 的其他 buffer 一样随 renderer 重建，没有额外状态需要恢复。
7. **未覆盖场景。** 本轮只跑了两份冻结负载与 1–64 次调用的微基准；没有单独构造 small/dense/多图元输入。由于改动只影响 staging 组织，且成本曲线已覆盖 1–64 次调用与 4 B–8 KiB payload，风险主要由“调用次数”决定；但正式验收前仍应补一个 dense 场景的动态图像检查。

## 8. 复现

```text
# 产品前/后 A/B（六轮交替 + 逐帧导出）
.venv-baseline/Scripts/python.exe tmp/upload-investigation-a/run_product_ab.py

# 原型 4-arm（direct/batch/pool/belt）
.venv-baseline/Scripts/python.exe tmp/upload-investigation-a/run_ab.py <输出目录>
.venv-baseline/Scripts/python.exe tmp/upload-investigation-a/analyze_ab.py output/2026-11-13/084336-upload-a/ab-summary.json

# 微基准
.venv-baseline/Scripts/python.exe tmp/upload-investigation-a/analyze_sweep.py output/2026-11-13/000002-upload-sweep/sweep.json

# 构建（独立 target-dir）
cargo build --release --target-dir output/build/upload-investigation-a/product \
  （在 tmp/upload-investigation-a/gx-driver-product-before 与 -after 各执行一次）

# 定向回归
cargo test -p matplotlib-gx-core --features gpu,experimental-composite --test c04_composite_contract -- --test-threads=1
cargo test -p matplotlib-gx-core --features gpu,experimental-composite --test gpu_line_contract -- --test-threads=1
cargo test -p matplotlib-gx-core --features gpu,experimental-composite --test gpu_curve_contract -- --test-threads=1
cargo test -p matplotlib-gx-core --features gpu,experimental-composite --test c04_frame_contract -- --test-threads=1
cargo test -p matplotlib-gx-core --features gpu,experimental-composite --test c04_order_clip_contract -- --test-threads=1
cargo test -p matplotlib-gx-core --features gpu,experimental-composite --lib abort_after_compute -- --ignored --test-threads=1
```

证据目录：

- 原型：`output/2026-11-13/084336-upload-a/`（24 份 timing JSON、PNG、逐帧 hash、`ab-summary.json`）
- 微基准：`output/2026-11-13/000002-upload-sweep/sweep.json`
- 产品：`output/2026-11-13/085902-upload-a-product/`（12 份 timing JSON、逐帧导出、`product-ab-summary.json`）
- 槽位复用 trace：`tmp/upload-investigation-a/logs/product-pool-recycle-*.log`
- 上传清单与设计：`tmp/upload-investigation-a/inventory.md`、`design.md`

## 9. 交付清单对照

| 要求 | 位置 |
|---|---|
| 上传清单（buffer、触发、次数、字节、分配/重建） | §1 + `inventory.md` |
| 假设 → 实验 → 结果，含失败与无收益 | §6 |
| 逐帧原始数据、所有轮次、图像差异、复现命令 | §4、§5.2、§8，`output/…` 目录 |
| 设备、后端、构建、源码/程序/输入身份、可执行文件哈希 | §实验环境与身份 |
| 推荐接口、所有权、生命周期、影响范围、剩余风险 | §2.5、§5.1、§7、`design.md` |
| 明确结论 | §结论：建议实施；alpha-only 待任务 B |

本报告不把实验速度比标为统一验收 PASS；冻结标准、预算与 Baseline 未改动。
