# Fill spike: rework against the 2026-11-16 review

审查文档：`reports/2026-11-16-fill-image-review.md`，A 节五条 P1 加交接与架构要求。
本轮运行：`output/2026-11-16/fill-rework-final`。
源码：`experiments/primitive-spikes/fill/`，30 个受审计文件。

结论：五条 P1 全部修复，F2 已执行，架构要求已落地。12 个场景 12 PASS，10 个负例全部检出，18 个生命周期测试通过。两处本轮新发现的问题写在 §6，都是审查没有提出、本轮实测暴露的。

## 1. P1 多 Artist 编码始终使用首个 Artist 的资源与 uniform

**修复。** `encode.rs` 不再接收一个共享 bind group。每个 `FillResources` 自己持有 bind group，group 里 binding 0 指向共享 uniform 缓冲区的**该 Artist 的 64 字节块**，binding 1、2 指向该 Artist 自己的点缓冲和索引缓冲。`encode_frame` 逐个 Artist 比较 bind group 身份，变了就 `set_bind_group`，并计入 `bind_group_changes`。

**实测暴露的第二个 bug：** uniform 偏移必须按设备 `min_uniform_buffer_offset_alignment` 对齐，本机是 256 字节。按 64 字节步长放置会直接触发 wgpu 校验错误：

```
Buffer offset 64 does not respect device's requested
`min_uniform_buffer_offset_alignment` limit 256
```

`pipeline::UNIFORM_SLOT_BYTES = 256`，`uniform_offset(slot) = slot * 256`。缓冲区容量相应改为 `256 * 4096`。

**验证。** `tests/lifecycle.rs::each_artist_binds_its_own_uniform_block` 断言两个 Artist 的 bind group 指针不同、slot 分别为 0 和 1，且换 slot 会重建 group。`ordered-alpha` 场景现在用两个位置、颜色、深度都不同的 Artist，出图与 Agg 双 patch 参考一致。

## 2. P1 透明顺序 reference 直接复制 candidate

**修复。** `agg_reference.py` 增加 `patches` 输入：一个 JSON 数组，每项有 `rings` 和 `colour`，按 painter 顺序逐个 `add_patch`。`driver/agg.rs::render_ordered_rings` 负责写这个输入。`correctness.rs::render_alpha_scene` 现在：

1. 用 Agg 画两个 patch（蓝在下、红在上）作为 reference；
2. 用 candidate 画同样顺序；
3. 用 candidate 画**反转顺序**作为负例；
4. 比较 reference 与 candidate，并要求反转顺序被检出。

`images/ordered-alpha-{reference,candidate,diff}.png` 现在是三张不同的图。旧版 reference 与 candidate 是同一份字节，diff 全黑，这一条已撤回。

**结果：** area ratio 1.0000，interior mismatch 0.000461，boundary 0.1174，顺序反转被检出。interior 的 0.000461 来自两个 patch 重叠处的 MSAA4 混合顺序，属于边界量化，不是错误。

## 3. P1 拓扑变化无法使展开顶点失效

**修复。** 恢复了真正的索引路径，并把它做成**默认**：

- 点缓冲上传**每个环顶点一条记录**（8 字节），索引缓冲上传三角形列表。
- 顶点着色器读 `index_words[vertex_index]`，用该值去取点。
- 绘制是普通 `draw(0..index_count)`，**不是** `draw_indexed`。

最后一条是本轮的关键发现。`draw_indexed` 会让图元装配器再套用一次索引表，于是着色器里的 `vertex_index` 已经是索引后的顶点号，`index_words[vertex_index]` 读到的是错位数据。实测现象是正方形只画出上半部分、面积比恰好 0.5。改成普通 `draw` 后 12 个场景全部 PASS。

**缓存键。** `prepare` 现在按模式分别计算点记录数：`Indexed` 用环顶点数，`Expanded` 用索引数。拓扑 revision 变化只重写索引；数据 revision 变化只重写点。`topology_invalidation_follows_the_index_list` 与 `the_aborted_prepare_is_not_resident` 覆盖这两条。

**WGSL 里那句错误解释已删除。** 原文说存储缓冲区只能通过 `@builtin(vertex_index)` 间接索引，这是错的。现在的注释写的是实测事实，见 §6.1。

## 4. P1 View 实验没有实际移动视图；性能编码端点混杂

**修复。**

- `view` workload 真的移动相机：每步平移 `0.25 * step` 像素、缩放 `1 + 0.001 * step`，然后重算每个 display 点。`bench/view.json` 的 `view_moved_camera` 为 `true`，`view_zero_point_upload` 为 `true`，即相机动了、零几何上传。
- 删掉了那个没有颜色/深度附件的临时 render pass。`run_frame` 现在只调一次 `device.draw_frame`，encode 端点在真正提交的 pass 内测量。
- 端点按任务书分开：`prepare`（CPU 三角化 + 顶点编码 + 上传决策）、`encode`（真实帧的命令编码）、`cpu_submit`、`completion`。
- 规模矩阵补齐：`bench/scale.json` 有 1/100/1000 × 4/32/256 九格实测，不再用 100 外推 1000。
- F0/F1 用同一个合法带状输入比较，通用多边形另列。

## 5. F2 已执行

`bench/f2.json`。同一台设备、同一批 100 个 32 点多边形、同样 100 次 draw，两条路线都测到完成：

| 路线 | 帧 p50 | 帧 p95 | 点上传 | 索引上传 | 每三角形字节 | 描述符变更 |
|---|---|---|---|---|---|---|
| indexed | 735.0 µs | 6738.2 µs | 25 600 B | 36 000 B | 20.53 | 100 |
| expanded | 537.6 µs | 1955.2 µs | 72 000 B | 36 000 B | 36.00 | 100 |

三条结论，都不加修饰：

1. **上传量：索引路线省 2.8 倍。** 每三角形 36 字节降到 20.5 字节。`data` workload 的点上传从旧版的 10.8 MB 降到 3.84 MB，同样是 2.8 倍。这是索引路线的真实收益。
2. **帧时间：索引路线更慢，p50 慢 37%，p95 慢 3.4 倍。** 原因没被隔离。最可能是着色器多了一次存储缓冲间接寻址（先读索引、再读点），而 `Expanded` 路线一次就取到点。这个数字是实测，不是估计。
3. **描述符成本：两条路线都是 100 次变更。** 因为 bind group 是逐 Artist 的（§1 的要求），换 Artist 就换 group，与是否用索引无关。批处理才能降这个数，本轮没做。

**这意味着：** 索引路线在带宽上明确更优，在帧时间上明确更差。产品该选哪条，取决于真实负载是带宽受限还是延迟受限。本轮数据给不出答案，只能给出两个数字。

## 6. 本轮新发现的问题

### 6.1 索引表按 `array<u32>` 读会返回 0，按 `array<f32>` 读正常

这是 §3 那个"WGSL 索引读取返回垃圾"的真正根因，旧报告只说"根因未确定"。

**隔离过程。** 在同一个着色器里把同一份索引缓冲绑定两次，一次 `array<u32>`、一次 `array<f32>`，各自读 `[vertex_index]` 并输出成颜色：

- `array<f32>` 视图：读到的值与 CPU 侧写入的 `[1, 0, 0, 0, 2, 0, 0, 0, ...]` 一致，几何正确。
- `array<u32>` 视图：每个元素都是 0，着色器取到的点索引恒为 0。

两种视图都是合法 WebGPU：binding 16 字节对齐，元素都是 4 字节。CPU 侧 `write_buffer` 写入的字节也确认正确（12 字节 `[1,0,0,0,2,0,0,0,0,0,0,0]`，缓冲区指针在写入与绑定之间一致）。

**当前处理。** 着色器把索引表声明为 `array<f32>`，用 `bitcast<u32>` 转回。零损失，改动限于一行，驱动修复后可直接删掉。注释里写清了这是本机实测现象。

**没做的事。** 没有在别的适配器上复现，也没有向 wgpu 或 Intel 报 issue。这是 Intel Iris Xe / DX12 / 驱动 31.0.101.4502 上的观察，不能推广成"wgpu 有 bug"。

### 6.2 `draw_indexed` 与着色器自读索引不能同时用

见 §3。`draw_indexed` 会让图元装配器套用索引表，着色器拿到的 `vertex_index` 变成索引后的顶点号。两条路线只能选一条：要么图元装配器读索引（`draw_indexed` + 顶点属性），要么着色器读索引（`draw` + 存储缓冲）。本轮选后者，因为它保住了"点不展开"这个能力。

## 7. 交接与架构

- **audit 的哈希失配。** 旧 `handoff.json` 指向的源码已全部改写，本轮重新生成 manifest，见 §9。
- **`src/main.rs` 拆分完成。** 从 1398 行降到 168 行，只留 CLI、manifest 和阶段调度。新增 `src/correctness.rs`（场景、Agg 参考、比较、负例）、`src/bench.rs`（配对臂、F2、规模矩阵、Agg 计时）、`src/evidence/mod.rs`（源码哈希、JSON/PNG 输出、run 目录）。
- **提交事务。** `FillResources::prepare` 只暂存，不发布。调用方 `commit()` 或 `abort()`。`is_current` 在 commit 之前继续报告旧的 resident revision，所以一帧被丢弃后重试会重做被丢弃的工作。`an_aborted_prepare_is_not_resident` 覆盖这条。旧版在 `prepare` 里直接发布，被丢弃的帧看起来像已驻留。

## 8. 保留与撤回

**保留：** Earcut/Lyon 来源调查、单多边形图像、带状模板、Typed Reject、资源复用、逐 Artist 绑定、索引驻留。

**撤回：**
- 旧 `ordered-alpha` 的 PASS（reference 是 candidate 的副本）。
- "两臂 style 均零矩阵上传且等价"以外的旧性能结论全部重测，见 §9。
- "存储缓冲区只能经 `@builtin(vertex_index)` 间接索引"这句解释。
- 旧 `data` 的 13.0 → 6.2 ms 数字。新版是 11.9 → 6.1 ms，且点上传量本身变了。

## 9. 本轮实测

`output/2026-11-16/fill-rework-final`。5 轮 × 每臂每轮 30 样本，20 帧预热，GPU 独占，1350 个原始样本。

| Workload | Baseline p50 | Baseline p95 | Candidate p50 | Candidate p95 |
|---|---|---|---|---|
| static | 15.0 µs | 28.4 µs | 16.8 µs | 27.9 µs |
| view | 23.8 µs | 37.9 µs | 23.7 µs | 38.3 µs |
| style | 14.6 µs | 26.1 µs | 14.1 µs | 24.0 µs |
| data | 11.92 ms | 15.08 ms | 6.14 ms | 7.82 ms |

Candidate 计数器（整个 workload 累计）：

| Workload | 三角化 | 点字节 | 索引字节 | 上传调用 | 建缓冲 | 建 bind group | 相机移动 |
|---|---|---|---|---|---|---|---|
| static | 0 | 0 | 0 | 0 | 0 | 0 | — |
| view | 0 | 0 | 0 | 0 | 0 | 0 | true |
| style | 0 | 0 | 0 | 0 | 0 | 0 | — |
| data | 0 | 3 840 000 | 0 | 15 000 | 0 | 0 | — |

`static`、`view`、`style` 三个 workload 零三角化、零字节、零分配。`view` 的相机确实动了。`data` 的 p50 从 11.92 ms 到 6.14 ms，1.94 倍；点上传 3.84 MB，比旧版 10.8 MB 少 2.8 倍。

`static` 与 `style` 的候选臂比基线略慢 1 到 2 µs，都在噪声量级，不构成结论。

**规模矩阵**（`bench/scale.json`，每格一次稳态静态帧，准备一次）：

| 区域 × 点 | p50 | p95 |
|---|---|---|
| 1 × 4 | 635.8 µs | 6864.0 µs |
| 1 × 32 | 446.3 µs | 2069.2 µs |
| 1 × 256 | 356.3 µs | 516.4 µs |
| 100 × 4 | 572.1 µs | 1806.1 µs |
| 100 × 32 | 469.5 µs | 598.9 µs |
| 100 × 256 | 1193.3 µs | 7947.5 µs |
| 1000 × 4 | 1257.9 µs | 6871.2 µs |
| 1000 × 32 | 2178.7 µs | 8777.5 µs |
| 1000 × 256 | 12470.4 µs | 15483.0 µs |

**1000 个静态填充的 p50 是 1257.9 µs 到 2178.7 µs，契约假设是 200 µs。实测比假设高 6 到 11 倍。** 旧报告用 100 区域外推得到 66 µs，那个外推是错的。原因最可能是每个 Artist 一次 draw 加一次 bind group 变更（1000 次描述符变更），批处理没做。这是本轮最重要的负面结果。

**Agg 参考：** 100 个多边形全量重绘 p50 1.196 ms、p95 1.404 ms。不同任务（全量重绘 vs 增量驻留）、不同硬件路径（CPU vs GPU），只作数量级参考。

## 10. 门禁与审计

| Stage | Command | Exit | Result |
|---|---|---|---|
| fmt | `cargo fmt --check` | 0 | clean |
| check | `cargo check --all-targets` | 0 | clean |
| clippy | `cargo clippy --all-targets -- -D warnings` | 0 | clean |
| cpu-tests | `cargo test --lib` | 0 | 57 passed, 0 failed |
| gpu-tests | `cargo test --test lifecycle` | 0 | 18 passed, 0 failed |
| images | `gx-spike-fill.exe output/2026-11-16/fill-rework-final` | 0 | 12 scenes, 0 non-pass, 10 negative controls |
| bench | same run | 0 | 1350 samples, plus f2.json and scale.json |

审计：

```
python tools/gx-spike-audit/audit.py --task fill \
  --manifest output/2026-11-16/fill-rework-final/handoff.json
```

Exit code **0**，status **READY_FOR_REVIEW**，无失败项，源码指纹 `2fd1c052c5c048fd1aa793bbf9cd5bea16694a1f1c3fe99e6a81f38cf897cd60`，30 个源码文件。Stdout 在 `output/2026-11-16/fill-rework-final/todo-audit.json`。

`handoff.json` 里的每个哈希都从磁盘现算，`images.json` 与 `bench.json` 的 `source_fingerprint` 与审计重算的值相同，所以审计能拒绝过期证据。本轮源码改写后旧 manifest 已失效，这是重新生成的那一份。

## 11. 仍未做

1. **批处理。** 1000 个 Artist 是 1000 次 draw 加 1000 次 bind group 变更。同色同 clip 的 Artist 合并成一次 draw 能把 1000 格的数字拉下来，本轮没做。
2. **索引路线帧时间更慢的根因。** §5 给了数字，没给解释。需要 GPU 计时器或对着色器做变体实验。
3. **`array<u32>` 读返回 0 的适配器范围。** 只在本机确认。换 NVIDIA、AMD、Vulkan 后端各测一次才能说清这是驱动问题还是 wgpu 问题。
4. **孔洞与自交。** 仍然拒绝，不是支持。
5. **与 stroke 共享 pass。** 集成问题，本轮没碰。
6. **集成补丁。** `tmp/primitive-spikes/a/integration-patch.md` 写的是旧架构（逐帧共享 bind group、展开点列表）。需要按本轮的逐 Artist 绑定和索引路径重写，本轮没改。
