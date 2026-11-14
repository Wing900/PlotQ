# 短线 instancing：补齐证据与产品接入设计（交主代理审查）

日期：2026-11-14。本轮只改 `experiments/2026-11-13-short-line-instancing/` 与 `reports/`，
`src-core/` 未动。未提交、未推送。未跑正式测试套件与验收 runner。

对应审查：`reports/2026-11-14-short-line-instancing-root-review.md`

## 结论

审查提出的六项缺口全部补齐，且都留下了可复现的证据。原 384 轮测速矩阵原样保留，未重跑。

- 动态两状态画面：`--capture-states` 在计时外渲染 A / B / A2 三帧。8 场景 × 4 臂，
  27 个有效运行全部 `A == A2` 逐字节相同；5 个缺失是 `c0-opaque` 在透明场景上的诚实拒绝。
- 混合批次屏障：`batch.rs` 改为三分类 `Instanced` / `Legacy` / `FrameReject`，
  `plan_commands` 输出有序 `Batch`/`Legacy` 命令流。`mixed-barrier` 场景中 e2 发出
  4 个 batch + 3 个 legacy 交错命令，`c0 : e1 : e2` 逐字节相同。
- 真实资源生命周期：`--lifecycle` 跑 47 步固定脚本（增长、保持、收缩、再增长、峰值、
  resize、放弃 encoder、拒绝 encode、双提交、等待、收尾）。`converged = true`，
  6 次扩容、0 次收缩，512 帧在收缩前后 SHA-256 相同，第 42 步拒绝后第 43 步
  `recovered: true`。
- 计时口径：`encoder.finish()` 移入 encode 计时，两臂 submit 都只计 `Queue::submit`。
  每行带 `timing_semantics` 说明各阶段覆盖范围。
- 上传口径：产品臂拆出 `point_upload_bytes` / `run_id_upload_bytes` /
  `uniform_upload_bytes`，并保留 `frame_upload_bytes` 作为整帧总数。每行带
  `counter_sources`，`wired: false` 标记结构性零值。
- 身份：`shader_hash` / `driver_hash` / `scene_hash` 三个独立哈希，
  `scene_hash` 改为规范化字段编码而非 `Debug` 字符串。

## 代码改动

### `src/batch.rs`

三分类与有序命令流。

- `Support::{Instanced, Legacy(&'static str), FrameReject(&'static str)}`，带
  `label()` / `reason()`。
- `Command::{Batch, Legacy}`，带 `range()` / `clip()`。
- `plan_commands(slots, merge)`：`merge = false` 是 e1（每个实例化 artist 一个 batch），
  `merge = true` 是 e2（相邻且 clip 相同的实例化 artist 合并）。任何 `Legacy` slot
  都会截断当前 batch 并在原位置发出自己的命令。
- `RANK_LIMIT = 65_536`，与 depth 路线的 artist 上限一致，在 `run_experiment_frame`
  里做帧级校验。

### `src/renderer.rs`

- `encode(&[Command], background, gpu_timestamps)` 逐命令校验范围，校验失败在
  任何 GPU 工作之前返回错误。
- `upload_descriptors(&[])` 现在会把 `descriptors_len` 置零。这是审查第 4 点的
  直接后果：收缩到零后不能还按旧长度校验。
- `resize`、`points_capacity`、`descriptors_capacity`、`descriptors_len` 访问器。

### `src/metrics.rs`

- `FrameCounters` 新增 `batch_commands` / `legacy_commands`，直接来自命令流分区。
- `TimingSemantics::{PRODUCT, EXPERIMENT}` 写清每臂每个阶段测的是什么。
- `CounterSource` 与 `PRODUCT_COUNTER_SOURCES` / `EXPERIMENT_COUNTER_SOURCES`。

### `src/main.rs`

- `--capture-states`：三帧 A / B / A2，在计时循环外。
- `--lifecycle`：47 步资源脚本，与 `--scene` / `--all` 互斥。
- `run_experiment_frame` 在 `set_frame` 之后立即分类，任何 `FrameReject` 直接返回
  `Err(FrameFailure::Rejected(reason))`，不上传、不建 encoder、不写图像。
- `Legacy` artist 按 prepared run 拆成 2 点段，每段一个 descriptor，`painter_rank`
  保持原 artist 的排名。这是证明命令流协议的手段，不是产品回退方案。
- `alloc-count` feature 提供计数分配器；默认二进制与产出矩阵的二进制一致。

### `src/workload.rs`

新增 `mixed_barrier_scene`（3 带 × (2 点线, 3 点折线, 2 点线)）与 `short_artist`。

### `scripts/`

- `compare_images.py` 重写：臂对比、两状态检查、lifecycle trace 检查。
- `identity_manifest.py` 新增：源码、`Cargo.toml`、`Cargo.lock`、二进制、产品镜像文件
  的 SHA-256，以及一个整体 `manifest_sha256`。

## 证据

| 位置 | 内容 |
|---|---|
| `output/2026-11-14/capture/` | 8 场景 × 4 臂 × (verify + 三状态)，lifecycle 一次 |
| `output/2026-11-14/barrier/` | `mixed-barrier`、`mixed-barrier-dash`、`degenerate`、`self-n1`、`dash-reject` |
| `output/2026-11-14/capture/identity_manifest.json` | `manifest_sha256 = 2ed5fcc45c2c17bdbaf46a6c1ee3b5c5acf79b523f9b6d1fb35323ad97c941ae` |

关键数字：

- 两状态：27/27 `A == A2`。
- 混合屏障：`mixed-barrier` 上 `c0 : e1 : e2` 逐字节相同；e2 为 4 batch + 3 legacy。
- 生命周期：47 步，`converged = true`，6 次扩容，0 次收缩，1 次拒绝后恢复。
- 回归：与 2026-11-13 记录重叠的 27 张 verify 图像全部逐字节相同。
- `degenerate` 差异从 2 692 px 降到 118 px，`self-n1` 从 11 164 px 降到 186 px，
  全部在边缘像素上。原因是新的 legacy 路径按段绘制，只丢 join 与 cap 几何。

## 报告与设计

- `reports/2026-11-13-short-line-instancing.md` 已改写：样本口径改为
  445 行 / 386 ok / 59 rejected（主矩阵 384 行：336 ok / 48 rejected）；
  补混合屏障、两状态、生命周期三节；`dash-reject` 更正为四臂全部拒绝、不写图像；
  上传口径按拆分数值重写；`scene_hash` 与 `source_hash` 的作用域收窄。
- `reports/2026-11-14-short-line-instancing-integration-design.md` 新增：descriptor
  ABI、命令流、support 谓词位置、帧拒绝策略、`FrameUploads` 复用、
  `commit_submission` 协议、产品自身 A/B 开关。

## NOT_RUN

- GPU timestamp 查询。适配器支持，代码路径存在，矩阵未启用。
- 正式测试套件与验收 runner。
- 超过 5000 artist 的场景。
- D3D12 validation layer。
- `alloc-count` 计数分配器不在矩阵内，因为它会改变二进制。已单独补 4 次单场景运行，
  见下节。

## 分配计数（2026-11-14 补测）

`--features alloc-count` 单独构建，跑 `short-n5000-transparent-*` 各 1 轮，20 帧计入：

| 场景 | 帧类型 | pack 分配次数 | pack 分配字节 | 上传字节 |
|---|---|---|---|---|
| transparent-static | e2 | 9 | 1 200 288 | 0 |
| transparent-update | e2 | 5 009 | 1 240 288 | 400 000 |

静态帧的 9 次 / 1.2 MB 是**每帧**发生，不是一次性的：20 帧合计 180 次、24 005 760 字节。
pack 阶段每帧重建 7 个容器（order、styles、zorders、clips、data_revisions、descriptors、
slots）加命令向量，再覆盖缓存副本。更新帧多出的 5000 次分配、40 000 字节来自
`point_runs` 的逐 artist `Vec<(u32, u32)>`。

结论：`0 upload` 是 GPU 侧事实，CPU 侧仍有每帧堆分配。产品接入必须复用这些容器，
设计文档已补 `PackScratch` 方案。计数来自另一个二进制，只有次数可比，时间不可比。

## 待内核所有者决定

1. support 谓词在产品准备顺序中的确切位置，以及它是否能看到隐藏 artist 与 clip 解析结果。
2. dash 的整帧回退是走 composite，还是只报错。
3. descriptor buffer 是每 renderer 一份还是每目标尺寸一份。
4. `Legacy` 命令是复用现有逐 artist 编码，还是也走实例段。
5. 产品现有的 buffer 增长策略是否与 lifecycle 假设的「二次幂、下限 4096、设备上限」
   一致。
