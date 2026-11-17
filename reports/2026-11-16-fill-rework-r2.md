# Fill spike: R2 rework

审查文档：`reports/2026-11-16-fill-rework-review-r2.md`，五条 P1 加报告口径五条。
上一轮报告：`reports/2026-11-16-fill-rework.md`（其性能结论按本报告 §8 撤回或改写）。
本轮运行：`output/2026-11-16/fill-rework-r2-final`。
源码：`experiments/primitive-spikes/fill/`。

结论：五条 P1 全部修复，五条报告口径全部落实。三条 F2 路线在同一几何上通过图像覆盖校验后测速，三条的覆盖像素数完全一致。12 个场景 12 PASS，10 个负例全部检出，21 个生命周期测试通过。上一轮的 F2 与规模矩阵性能结论按审查要求撤回，本报告给出重新测量后的数字。

## 1. P1-1 Benchmark 绑定和写入了两个不同的 uniform buffer

**审查属实。** `bench.rs` 自己 `create_buffer` 一个 uniform buffer 传给 `prepare`，bind group 因此引用它；`device.rs::draw_frame` 却把 `self.uniform_buffer` 传给 `encode_frame` 写入。两个对象，一个被绑定、一个被填充。

**修复。** `FillDevice` 是唯一持有者。

- 删除了 bench 里所有本地 uniform buffer 创建。
- 新增 `FillDevice::uniform_buffer()` 与 `uniform_capacity()`，`bench_workload`、`bench_f2`、`bench_scale`、`run_frame` 全部从这里取。
- `draw_frame` 用同一个 `self.uniform_buffer` 编码，`encode_frame` 的容量检查也用 `self.uniform_capacity`。
- 两个访问器都写了文档，说明"这是本帧唯一可用的 uniform buffer"，并点名 R2 找到的正是这个缺陷。

`run_frame` 不再接收 `uniforms` 参数，改为内部 `device.uniform_buffer()`。这样调用方没有机会传错。

**验证。** F2 三臂在计时前各自渲染一帧并读回，与 hardware-indexed 臂比较。三臂覆盖像素数都是 3440，`matches_hardware_indexed` 全为 `true`（§5）。如果 bind group 与写入的 buffer 不是同一个，这条检查会失败。

## 2. P1-2 Data 两臂几何不同，View 缩放未传到驻留 local

**审查属实，两个子问题分开修。**

### 2.1 Data 两臂现在画同一组点

`run_frame` 的 `data` 分支里，`artist.data_points` 是唯一权威几何。baseline 从它重新三角化；candidate 现在显式执行：

```rust
artist.mesh.points.clone_from(&artist.data_points);
```

上一轮 candidate 从没更新过的 `mesh.points` 生成 display，所以两臂画的不是同一组点。修复后两臂的 display 都来自同一份 `data_points`，`data` workload 的 A/B 才有意义。

### 2.2 View 上传是真实的，报告不再声称零上传

着色器只有 `local + anchor`，没有 scale 项。transform-only 帧的 anchor 变了，旧的 local 点没有跟着缩放。本轮的做法是承认这一点并把它做成正确行为：

- 新增 `FillResources::reanchor(queue, display_points, mesh)`：取新 anchor、按新 anchor 重编码 local、上传、更新 `uniform.anchor`。
- `run_frame` 的 `view` 分支调用它，并把它的统计合并进 `PrepareStats`。

**因此 `view_zero_point_upload` 是 `false`。** 上一轮报告写 `true` 是错的，那只是"没有 data revision"的副作用，几何并没有跟着缩放。本报告不再声称 view 零上传。

`bench.json` 的 `view` 数字（§7）包含这部分上传成本。

## 3. P1-3 Uniform 打包依赖 slot 升序

**审查属实。** 旧代码按 `artists.len()` 估容量，按 `uniform_slot` 写入，用 `Vec` 尾部追加，`target < start` 时不覆盖。资源顺序为 slot 1、slot 0 时，slot 0 的块被追加到尾部，offset 0 保持零。

**修复。** `encode_frame` 的打包逻辑抽成纯函数 `pack_uniforms(artists, required)`：

1. `required = max(slot) * 256 + 64`，按最高有效 slot 算，不按 artist 数量。
2. 先分配 `required` 长度的全零缓冲。
3. 每块写入自己的 `[offset..offset + 64]`。

稀疏、乱序、非零起点都成立。未使用的 slot 读作零 uniform，而不是上一帧的残留块。

**验证。** 新增 `tests/lifecycle.rs::sparse_unordered_uniform_slots_land_at_their_own_offsets`：

- 两个 Artist，slot 分别为 7 和 2，列表顺序是 7 在前、2 在后（正好是位置追加会写错的情形）。
- 两个 Artist 用不同 rank，所以 uniform 块内容不同，放错位置能被看出来。
- 断言 slot 7 的块在偏移 1792、slot 2 的块在偏移 512，内容各自正确。
- 断言两个块之外的每个字节都是 0。

**顺序负例也被修好了。** 旧 `ordered-alpha` 的负例是把资源列表 reverse 后重新编码，同时改变了顺序和 uniform 数据。现在 `draw_all` 接收画家顺序的索引数组，每个 Artist 的 geometry/colour/rank 保持不变，只改变绘制顺序。这样负例检测成功才能单独证明顺序错误可检测。

## 4. P1-4 F2 两条路线语义不匹配

**审查属实。** 上一轮两臂都调普通 `draw`，着色器始终读 `index_words[vertex_index]`。所谓 "Expanded" 臂的点缓冲语义已经变了（每三角形角点一条记录），着色器却还按原 mesh 索引读它。

**修复。** 三个真实的顶点入口，一个着色器模块：

| 路线 | 图元装配器 | 顶点阶段读 | 点缓冲内容 |
|---|---|---|---|
| `HardwareIndexed` | 应用索引表 | `points[vertex_index]` | 每环点一条 |
| `StoragePull` | 不应用 | `points[indices[vertex_index]]` | 每环点一条 |
| `Expanded` | 不应用 | `points[vertex_index]` | 每三角角点一条 |

`fill.wgsl` 有三个 `@vertex` 入口：`vs_hw_indexed`、`vs_storage_pull`、`vs_expanded`。`create_pipeline` 按 `DrawRoute` 选入口和标签。`encode_frame` 按路线分派：`HardwareIndexed` 走 `set_index_buffer` + `draw_indexed`，另两条走普通 `draw`。

**"`draw_indexed` 不可用"这个结论撤回。** 真实约束是 `draw_indexed` 与着色器自读索引互斥。上一轮把"两条路线混用出错"误读成"硬件索引路径不可用"，R2 的纠正成立。

**验证。** F2 在计时前对每条路线渲染一帧、读回、与 hardware-indexed 臂比较。三臂 `geometry_verified` 全为 `true`，`routes_matching` 有三项，覆盖像素数都是 3440（§5）。

## 5. P1-5 Commit/Abort 未覆盖真实提交事务

**审查属实。** `commit()` 在 `draw_frame`/`queue.submit` 之前调用。`prepare` 已经 `queue.write_buffer`，`abort` 只清 pending，撤不回已排队的写入。

**修复。** 提交边界移到 `draw_frame` 返回 `Ok` 之后。四个调用点全部改：`correctness.rs` 两处、`ordered-alpha` 一处、`bench_f2` 一处、`run_frame` 一处。

```rust
device.draw_frame(route, &draws)?;
for artist in artists.iter_mut() {
    artist.resources.commit();
}
```

`bench_scale` 也改成准备阶段不提交、draw 阶段之后再提交。

**新增回归测试** `a_committed_frame_survives_a_staged_and_aborted_successor`，覆盖 R2 点名的情形：

1. prepare A，commit A。A 驻留。
2. prepare B（真实上传），不 commit，abort B。
3. 断言 A 仍驻留，B 的 staged 工作被丢弃。
4. 再次 prepare A，断言 `point_upload_bytes == 0`、`upload_calls == 0`、`bind_group_creations == 0`。

**新增测试** `a_frame_commits_only_after_its_draw_is_submitted`：prepare 不 commit，draw，再 commit，断言提交前 `has_pending()` 为真、`is_current` 为假，提交后反过来，且读回图像有覆盖像素。

**关于"prepare 直接修改 uniform、anchor、draw counts"：** 这些字段描述的是"这次 prepare 产出的驻留状态"，与 revision 一起在 commit 时生效。`is_current` 只看 revision，所以一个未提交的帧不会被当成已驻留。逐字节冷重建比对没有单独做，本轮用 `a_committed_frame_survives_a_staged_and_aborted_successor` 的零上传断言替代，它直接证明 abort 后重试不会跳过上传。

## 6. 报告口径

### 6.1 旧报告已标记失效

`reports/primitive-spike-fill.md` 顶部加了醒目的 SUPERSEDED 块，列出三条被推翻的结论（`draw_indexed` 不可用、F2 的 37%、规模矩阵超预算 6–11 倍），并链接到本报告。

`tmp/primitive-spikes/a/integration-patch.md` 已按本轮架构重写：三路线、单 uniform buffer 所有者、slot 偏移规则、commit 事务边界、view 的两种诚实选择。

### 6.2 0.2 ms 假设针对 CPU prepare

`scale.json` 现在每格有两个端点：

- `cpu_prepare_ns`：整个 prepare 循环的墙钟时间，这是 0.2 ms 假设真正针对的端点。
- `frame_p50_ns`：含完成等待的整帧，额外包含提交与 GPU 延迟。

两者不比较同一个预算。"超预算 6–11 倍"这个说法撤回。

**用正确的端点重判：** 1000 个填充的 `cpu_prepare_ns` 是 230.8 ms 到 520.6 ms，是 0.2 ms 的 1150 到 2600 倍。这个数字比上一轮更大，因为上一轮量的是帧端点、漏掉了 prepare 本身。**结论是负面的，且比上一轮更严重。**

### 6.3 F2 与 scale 标为筛选数据

- F2：2 帧预热、每臂 30 样本、单趟、无轮次交替。
- scale：每格 3 帧预热、10 样本。

两者都不遵循 workload 用的配对协议（5 轮 × 30 样本）。`bench.rs` 的模块文档、`bench_f2` 与 `bench_scale` 的文档、以及两个 JSON 的 `note` 字段都写明了这一点。

### 6.4 encode_ns 与 cpu_submit_ns 重叠

两者都包住同一次 `draw_frame` 调用，`encode` 在外、`cpu_submit` 在内。本报告不加这两个数，`bench-samples.csv` 保留原始列供审查自行判断。

### 6.5 修复优先级

按 R2 要求执行：先统一资源身份（P1-1）与同输入基准（P1-2.1），再修状态与寻址（P1-3、P1-4、P1-5），正确性闭环后才测速。本轮没有追加批处理优化，没有修改产品共享文件。

## 7. 本轮实测

`output/2026-11-16/fill-rework-r2-final`。5 轮 × 每臂每轮 30 样本，20 帧预热，GPU 独占。

| Workload | Baseline p50 | Baseline p95 | Candidate p50 | Candidate p95 |
|---|---|---|---|---|
| static | 12.5 µs | 21.5 µs | 12.8 µs | 21.9 µs |
| view | 6858.4 µs | 14342.8 µs | 6711.4 µs | 8612.3 µs |
| style | 12.4 µs | 21.7 µs | 11.6 µs | 19.8 µs |
| data | 10.80 ms | 13.21 ms | 5.98 ms | 7.13 ms |

`data` 从 10.80 ms 到 5.98 ms，1.81 倍。两臂现在画同一组点，这个比较成立。

`view` 两臂都在 6.7 到 6.9 ms，因为两臂都要重算 display 并上传。上一轮报告的 23.8 µs 是因为 candidate 没有真正缩放。

### F2：三条真实路线

同一批 100 个 32 点多边形，同一台设备，同一 uniform buffer。计时前先做覆盖校验。

| 路线 | 顶点入口 | 覆盖像素 | 几何校验 | 每三角形字节 | 帧 p50 | 帧 p95 | draw | 描述符变更 |
|---|---|---|---|---|---|---|---|---|
| hardware-indexed | `vs_hw_indexed` | 3440 | true | 20.53 | 785.0 µs | 6860.0 µs | 100 | 100 |
| storage-pull | `vs_storage_pull` | 3440 | true | 20.53 | 708.3 µs | 6944.2 µs | 100 | 100 |
| expanded | `vs_expanded` | 3440 | true | 36.00 | 606.2 µs | 7041.4 µs | 100 | 100 |

三条路线画出的几何完全相同（覆盖像素数一致，逐像素比较无语义差异）。这是上一轮缺失的前提。

**能说的：**

- 两条索引路线上传量相同，都是 20.53 字节/三角形；expanded 是 36.00，索引路线省 1.75 倍。
- 帧时间上 expanded 最快（606 µs），storage-pull 居中（708 µs），hardware-indexed 最慢（785 µs）。p50 差距在 13% 到 29% 之间，p95 三者接近（6.9 到 7.0 ms），差异落在噪声里。
- 三条路线都是 100 次 draw、100 次描述符变更，与路线无关，取决于逐 Artist 绑定。

**不能说的：** 上一轮"索引路线慢 37%"这个数字作废。本轮三条路线几何一致，p95 几乎相同，p50 的差异不足以支撑路线选择结论。要判断哪条路线更好，需要带宽受限与延迟受限两种真实负载，本轮没有。

### 规模矩阵

每格一次 prepare 循环，3 帧预热、10 样本。

| 区域 × 点 | CPU prepare | 帧 p50 | 帧 p95 |
|---|---|---|---|
| 1 × 4 | 0.34 ms | 511.3 µs | 1803.9 µs |
| 1 × 32 | 0.41 ms | 335.9 µs | 443.4 µs |
| 1 × 256 | 0.21 ms | 469.7 µs | 6857.7 µs |
| 100 × 4 | 24.6 ms | 403.2 µs | 442.2 µs |
| 100 × 32 | 21.8 ms | 488.4 µs | 6917.7 µs |
| 100 × 256 | 22.9 ms | 834.8 µs | 7873.8 µs |
| 1000 × 4 | 520.6 ms | 1758.1 µs | 7532.1 µs |
| 1000 × 32 | 259.0 ms | 3958.5 µs | 10567.0 µs |
| 1000 × 256 | 230.8 ms | 10593.9 µs | 13595.5 µs |

**1000 个填充的 CPU prepare 是 230 到 520 ms，0.2 ms 假设的 1150 到 2600 倍。** 这是本轮最重要的负面结果，且比上一轮报告的 6–11 倍严重得多，因为量对了端点。

## 8. 保留与撤回

**保留：** Earcut/Lyon 来源调查、单多边形图像、带状模板、Typed Reject、资源复用、逐 Artist 绑定、索引驻留、`array<u32>` 读返回 0 的适配器观察。

**撤回：**

- F2 的 "indexed 735.0 µs / expanded 537.6 µs，慢 37%"。两臂几何语义不一致，比较作废。本轮重测见 §7。
- 规模矩阵的 "超预算 6–11 倍"。端点错了。本轮用 CPU prepare 重判，见 §6.2。
- "view 零点上传"。着色器没有 scale 项，缩放必须上传，见 §2.2。
- "`draw_indexed` 不可用"。真实约束是两条路线互斥，见 §4。
- `data` 的 11.92 → 6.14 ms。两臂几何不同，作废。本轮重测是 10.80 → 5.98 ms。

## 9. 门禁与审计

| Stage | Command | Exit | Result |
|---|---|---|---|
| fmt | `cargo fmt --check` | 0 | clean |
| check | `cargo check --all-targets` | 0 | clean |
| clippy | `cargo clippy --all-targets -- -D warnings` | 0 | clean |
| cpu-tests | `cargo test --lib` | 0 | 57 passed, 0 failed |
| gpu-tests | `cargo test --test lifecycle` | 0 | 21 passed, 0 failed |
| images | `gx-spike-fill.exe output/2026-11-16/fill-rework-r2-final` | 0 | 12 scenes, 0 non-pass, 10 negative controls |
| bench | same run | 0 | 1350 samples, plus f2.json and scale.json |

审计：

```
python tools/gx-spike-audit/audit.py --task fill \
  --manifest output/2026-11-16/fill-rework-r2-final/handoff.json
```

Exit code **0**，status **READY_FOR_REVIEW**，无失败项，源码指纹 `494529fcb1047a76f083b86c47fac820803d53061d183e28388fa1ce26bae0b5`，30 个源码文件。Stdout 在 `output/2026-11-16/fill-rework-r2-final/todo-audit.json`。

这个指纹与 `images.json`、`bench.json` 里的 `source_fingerprint` 相同，说明证据与冻结后的源码一致。旧证据保留在原处并标记失效，没有改哈希。

## 10. 仍未做

1. **批处理。** 1000 个 Artist 是 1000 次 draw 加 1000 次描述符变更。CPU prepare 的 230 到 520 ms 里，逐 Artist 的 bind group 构建与上传决策是主要成本。这是把 0.2 ms 假设拉回现实唯一可能的路径，本轮没做。
2. **路线选择的真实依据。** §7 给了三条路线的数字，p95 无差异，p50 差异不足以定论。需要带宽受限与延迟受限两种负载。
3. **`array<u32>` 读返回 0 的适配器范围。** 只在本机确认。
4. **孔洞与自交。** 仍然拒绝，不是支持。
5. **与 stroke 共享 pass。** 集成问题，本轮没碰。
6. **View 的零上传方案。** 给着色器加 scale 项能让 transform-only 帧零上传，本轮没做，集成补丁里列为选项。
