# 共享 GPU arena 第二轮：C 冻结输入 adapter、租约回归、A 补丁包（2026-11-13）

状态：**PARTIAL**。adapter 与租约回归已就绪并编译通过；GPU 侧证据（状态测试、正确性
检查、A/B 对照）全部待运行，因为全局 GPU 锁由 C 持有。本报告不宣称 PASS。

- 首轮报告：`reports/2026-11-13-scheduling-arena-b.md`
- 首轮复审：`reports/2026-11-13-scheduling-first-round-review.md`
- 第二轮任务：`tmp/render-scheduling-experiments/task-round2-closure.md`
- 实验副本：`tmp/render-scheduling-experiments/arena-b/source/`
- adapter 包：`tmp/render-scheduling-experiments/arena-b/workload-driver/`
- 构建目录：`output/build/render-scheduling/arena-b/`、`.../arena-b-workload/`
- 证据目录：本轮尚未创建（GPU 锁被占）
- 适配器：Intel(R) Iris(R) Xe Graphics（DX12，MSAA 4x）

## 1. 结论

| 任务 | 状态 |
|---|---|
| 1. C 冻结 workload 的 adapter，独立/arena 同算法同 draw 数同输入，记录真实上传/copy 次数 | **完成并编译**，未运行 |
| 2. 记录 arena 容量、在途/退役/空闲 range 与增长上界；状态测试实际使用 arena 模式 | **完成并编译**，未运行 |
| 3. 把模块与共享文件的精确补丁交 A | **完成**，`git apply --check` 通过 |
| 4. 不自行边测边把尖峰归为环境噪声 | **遵守**，本轮零 GPU 运行 |

本轮最重要的产出是一个真实缺陷的修复：`LineRenderer::clear()` 丢弃 `LineResources`
时不释放 arena 租约，导致 `live` 永不下降、range 永不回收。这是任务点名的「arena 租约
回归」，已修并加了两个守卫（一个检查项 + 一个测试变体）。

## 2. 逐条回应首轮复审对 B 的四条批评

**批评 1：未使用约定的全局 GPU 锁，不能凭「单人作业」证明采样无干扰。**

承认。首轮确实未加锁。本轮不抢 C 持有的锁，也不在锁外跑任何 GPU 工作，所以本轮没有任何
新的性能结论。所有 GPU 命令列在第 8 节，等 C 释放后按序执行。

**批评 2：仍使用自有场景/输出，需 adapter 消费 C 冻结输入；C 独立确认图像、在途/回收和
资源身份。**

adapter 已写完：`gx-arena-workload`，直接消费 `gx.scheduling.workload/1`，输出
`gx.scheduling.result/1`。输入目录就是 C 的 `validation-c/inputs/`，没有自建场景。图像
核对通过 `--verify` 写 RGBA + sidecar（含 `rgba_sha256`），由 C 独立比对。在途/回收
通过 `ArenaStats` 的 `live_leases` / `retired_ranges` / `free_ranges` / `free_slots`
暴露，逐帧写入 `frames[i].stats`。

**批评 3：正式 Surface、Dash/Curve/透明尚未覆盖，支持范围保持 opaque 实线。**

维持。adapter 对 `semantic == "transparent"` 直接返回 `status: "unsupported"`，不创建
渲染器。dash 与 curve 在 arena 模式下仍走独立 buffer（`LineResources::update` 的 arena
分支条件是 `self.use_arena && input.dash.is_none()`）。12 个 opaque 输入是 B 的主战场，
15 个 transparent 输入全部 unsupported。

**批评 4：产品公共文件仍归 A 集成 owner；B 提供独立模块与精确补丁。**

遵守。本轮改了 6 个文件，全部在副本内；产品树 `matplotlib-GX/` 一个字节未动。补丁包
（`patch-for-a-round2.patch` + `patch-new-files/`）已生成，`git apply --check` 对 14 个
文件全部通过。

## 3. adapter 契约

### 命令

```text
gx-arena-workload <independent|arena> <workload.json> <out.json> [--verify <rgba>]
```

- 必须 release 构建（`cfg!(debug_assertions)` 时直接报错）。
- `run_id` 取输出文件的 stem。
- `--verify` 只画一帧、等待、读回，写 RGBA 与 `<stem>.image.json`，**不写** `out.json`。

### 输入

直接读 C 的 `gx.scheduling.workload/1`，逐字段消费：

- `frame.width/height/dpi/sample_count/background` → `RenderOptions` 与 `LineView`
- `artists[i].points` / `alt_points` → `LineData`
- `artists[i].color` → `LineStyle.color`（f64 → f32 直转，不做 sRGB 解码）
- `artists[i].width_points` → `LineStyle.width_points`（**点单位，不乘 72/100**）
- `artists[i].cap` / `join` / `miter_limit` → `LineAppearance`
- `artists[i].dash` → `LineDash::new(pattern, offset, cap, join, miter_limit)`
- `artists[i].clip` → `ClipRect::from_display_pixels(...)` 校验，不参与绘制
- `artists[i].rank` / `zorder` / `insertion_index` → **不消费**（opaque 单 pass 的绘制
  顺序由输入数组顺序决定，与 C 的驱动一致）

`sample_count != 4` 直接拒绝（本轮固定 MSAA4）。

### 输出

`gx.scheduling.result/1`，字段与 `shared/result-v1.md` 一致，另加一个顶层 `arena` 对象。

`status` 语义：

| 情况 | status | reject_reason |
|---|---|---|
| opaque，全部帧完成 | `ok` | null |
| opaque，某帧 draw/wait 失败 | `rejected` | 真实错误字符串 |
| `semantic == "transparent"` | `unsupported` | 说明透明走 coverage 路径，本副本未构建 |
| schema 不匹配 / sample_count ≠ 4 | 进程退出码 1 | stderr |

`path` 只在真正执行了渲染路径时报告路径标签（`independent-opaque` / `arena-opaque`）。
unsupported 的 workload 报告 `path: "unsupported"`，因为没有任何渲染路径执行过。

**追加字段 `arena`**（`status == ok` 时非 null）：

```json
{
  "point_capacity": 20000,
  "uniform_slots": 5000,
  "live_leases": 5000,
  "retired_ranges": 0,
  "free_ranges": 0,
  "free_slots": 0,
  "growths": 2,
  "growth_upper_bound": 2,
  "buffer_creations": 3,
  "bind_group_creations": 1,
  "generation": 3,
  "point_capacity_bytes": 160000,
  "run_id_capacity_bytes": 80000,
  "uniform_capacity_bytes": 1280000,
  "total_capacity_bytes": 1520000,
  "growth_copy_commands": 0
}
```

`result-v1.md` 的规则是「所有字段必须来自真实运行」，追加字段允许。C 若要严格版本化，
升 `gx.scheduling.result/2` 即可，字段内容不变。

### 独立模式与 arena 模式的等价性

两种模式共用同一份 `Model` 数组、同一个 `LineView`、同一个 `build_requests`、同一个
draw 循环。唯一差别是 `OffscreenRenderer::new_with_arena(options, use_arena)` 的第二个
参数。所以「同算法、同 draw 数、同输入」是结构保证，不是靠比对推断。

## 4. arena 容量与增长上界

### 容量

| 项 | 公式 |
|---|---|
| point buffer 字节 | `point_capacity * 8`（`vec2<f32>`） |
| run-id buffer 字节 | `point_capacity * 4`（`u32`） |
| uniform buffer 字节 | `uniform_slots * 256`（`minUniformBufferOffsetAlignment`） |
| `total_capacity_bytes` | 三者之和 |

`point_capacity` 等于「每条线输入点数按 4 点对齐后求和」，无翻倍浪费。首轮实测：
short-5000 → 20000 点、5000 槽、`total_capacity_bytes = 1520000`。

### 增长上界

`grow_points` 用 `capacity = required.max(doubled).max(MIN_POINT_CAPACITY)`，
`grow_uniforms` 用 `slots = required.max(doubled).max(MIN_UNIFORM_SLOTS)`。

**`required` 直接参与 max，所以一次增长就能满足任意需求。** 对「首帧前建完所有线、每线
点数固定」的 workload：

- 点增长最多 1 次
- 槽增长最多 1 次
- 总计最多 2 次

这就是 `ArenaStats::FIXED_DEMAND_GROWTH_UPPER_BOUND = 2`。首轮实测 `growths = 2`、
`generation = 3`（初始 1 + 两次 bump），与此一致。

`growth_copy_commands` 恒为 0：增长重建 buffer 并 bump generation，所有 live 线下一帧
重传，不复制旧内容。这个字段存在的意义是让复审者**检查**这个声明，而不是相信它。

### 在途/退役/空闲

| 字段 | 含义 |
|---|---|
| `live_leases` | 当前持有租约的线数 |
| `retired_ranges` | 已 release 但未确认完成的区间数 |
| `free_ranges` | 可复用的区间数 |
| `free_slots` | 可复用的 uniform 槽数 |

`release()` 把区间 push 到 `retired`；`recycle_confirmed()` 在每帧 `begin_frame` 时把
`retired_at <= completed_frame` 的移到 `free_ranges` / `free_slots`。`completed_frame`
由 `Queue::on_submitted_work_done` 回调推进，没有每帧全队列 wait。

## 5. 真实上传/copy 计数

计数来源是 `FrameUploads` 的两个新字段，不是从字节数推导：

| 字段 | 观察点 | 语义 |
|---|---|---|
| `upload_calls` | `write()` 末尾 `writes += 1` | 非空上传写入数；空字节切片不计 |
| `copy_commands` | `encode_slot()` 的 span 循环内 `copies += 1` | `copy_buffer_to_buffer` 命令数；`fallback_direct()` 走 `Queue::write_buffer`，编 0 条 |

**时机**：`copies` 只在 `encode_compute_tracked` 的 flush 里增加，prepare 阶段恒为 0。
所以 `LineRenderer::upload_copy_count()` 必须在 `encode_compute_tracked` 之后读，
`draw.rs` 里两处回填（`draw_with_requests`、`draw_with_timestamps_repeat`）都在这个位置。

**本轮实测数据：无。** 需要 GPU。首轮的字节级数据（static 0 字节、update 两模式相同）
仍然有效，但那是从 `point_upload_bytes` 等字段求和，不是 `upload_calls` / `copy_commands`
的直接观测。

## 6. arena 模式状态测试

4 个既有 DX12 状态测试重构成「body + 双包装」，每个 body 接受 `use_arena: bool`：

| 原测试 | body | arena 变体 |
|---|---|---|
| `upload_late_commit_of_previous_frame_matches_control` | `late_commit_body` | `..._arena` |
| `upload_abort_storm_bounds_the_pool_and_recovers` | `abort_storm_body` | `..._arena` |
| `upload_over_budget_frame_falls_back_and_matches_control` | `over_budget_body` | `..._arena` |
| `upload_stale_transaction_survives_clear_and_rebuild` | `stale_transaction_body` | `..._arena` |

arena 变体的 subject 用 arena 模式，control 仍用独立模式。这比「只用 arena 跑一遍」更强：
它要求 arena 的输出与独立模式逐字节相同。

新增 helper：

```rust
fn renderer_with_arena(use_arena: bool) -> Result<OffscreenRenderer, Box<dyn Error>>
fn assert_arena_lease_state(renderer: &OffscreenRenderer, expected_leases: u32, label: &str)
```

`assert_arena_lease_state` 断言四件事：`live_leases == expected`、
`growths <= FIXED_DEMAND_GROWTH_UPPER_BOUND`、`growth_copy_commands == 0`、
`total_capacity_bytes >= 三个 buffer 容量之和`。

额外的逐帧断言：

- `abort_storm_body`：每帧 `arena.live_leases == 1`。abort 不释放租约（线还在），
  所以这个数字必须恒为 1。
- `stale_transaction_body`：`clear_line_resources()` 之后 `live_leases == 0`。这是
  `clear()` 泄漏缺陷的直接守卫。

**本轮实测数据：无。** 需要 GPU。当前只有编译证据（`cargo test --no-run` 通过）。

## 7. `clear()` 租约泄漏：缺陷与本轮修复

### 缺陷

`LineRenderer::clear()` 原实现：

```rust
pub fn clear(&mut self) {
    self.lines.clear();          // LineResources 被 drop
    self.paths.clear();
    self.frame_id = self.frame_id.wrapping_add(1);
    self.submission.reset();
}
```

`LineResources` 持有 `arena_lease: Option<LineLease>`。drop 时 lease 被遗忘，arena 的
`live` 永不下降，`point_offset` 与 `uniform_slot` 永不回收。`remove_line` 有
`release_arena` 调用，`clear()` 没有。

后果：任何「清空 → 重建」循环都会单调泄漏 arena 容量。`checks.rs` 的
`check_churn_recycles`（6 轮 120 条线 → 全删 → 两个空帧 → 等待）之所以首轮通过，是因为
它用的是 `remove_line` 而不是 `clear`。

### 修复

```rust
pub fn clear(&mut self) {
    if let Some(arena) = self.arena.as_mut() {
        for resources in self.lines.values_mut() {
            resources.release_arena(arena, self.frame_id);
        }
    }
    self.lines.clear();
    self.paths.clear();
    self.frame_id = self.frame_id.wrapping_add(1);
    self.submission.reset();
}
```

`clear_with_arena_reset` 不需要改：它调 `arena.reset(device)`，`live` 被清零。

### 守卫

新增 `check_clear_releases_leases`（`checks.rs` 第 9 项）：

- 4 轮「120 条实线 → 绘制 → `clear_line_resources()`」
- 每轮断言 `drawn.live_leases == 120`、`cleared.live_leases == 0`
- 4 轮容量 `(point_capacity, uniform_slots, growths)` 完全相同
- 4 轮图像逐字节相同

`upload_stale_transaction_survives_clear_and_rebuild_arena` 是第二个守卫，覆盖「清空后
旧事务仍可恢复」这条路径。

## 8. 交 A 的补丁

| 产物 | 内容 |
|---|---|
| `tmp/render-scheduling-experiments/arena-b/patch-for-a-round2.patch` | 1578 行，14 个 A-owned 文件 |
| `tmp/render-scheduling-experiments/arena-b/patch-new-files/buffer_arena/mod.rs` | 19027 字节，B 独占 |
| `tmp/render-scheduling-experiments/arena-b/patch-new-files/counters.rs` | 2045 字节，B 独占 |
| `tmp/render-scheduling-experiments/arena-b/patch-for-a-round2.md` | 逐文件说明、落地顺序、集成要求 |

补丁是**首轮 + 第二轮的全部 arena 改动**，因为产品树完全不含 arena 集成。`git apply
--check --verbose` 在 HEAD `6d6e862a` 上对 14 个文件全部通过。

每文件增删行数：

| 文件 | + | - |
|---|---|---|
| `render/mod.rs` | 17 | 0 |
| `render/upload/mod.rs` | 29 | 0 |
| `render/line/frame.rs` | 19 | 0 |
| `render/line/renderer.rs` | 96 | 11 |
| `render/line/renderer/prepare.rs` | 58 | 11 |
| `render/line/resources/mod.rs` | 222 | 60 |
| `render/line/resources/buffers.rs` | 13 | 1 |
| `render/line/resources/encoding.rs` | 13 | 4 |
| `render/line/curve/resources.rs` | 3 | 2 |
| `render/line/pipeline.rs` | 4 | 1 |
| `render/line/line.wgsl` | 36 | 20 |
| `render/offscreen/mod.rs` | 15 | 1 |
| `render/offscreen/draw.rs` | 21 | 2 |
| `render/offscreen/upload_tests.rs` | 130 | 4 |

`upload/budget.rs`、`upload/transaction.rs`、`line/renderer/compute.rs`、
`offscreen/composite.rs` 无差异。

三条硬要求（详见 `patch-for-a-round2.md` 第 16 节）：

1. `UNIFORM_BYTES = 80` 与 WGSL 的四个 padding u32 必须同时落。
2. `has_dynamic_offset: true` 与所有 `set_bind_group(0, ..., &[])` 必须同时落。
3. `clear()` 的 release 循环不能省。

## 9. 未运行项与缺证

**GPU 锁状态**（18:35 检查）：

```text
task=scheduling-validation-c-round2
pid=30292
acquired=2026-11-13T18:26:00.823160
evidence=output/2026-11-13/round2-scheduling-validation-c
```

`pid=30292` 是 `gpu_lock.py` 自己的 PID，脚本 acquire 完就退出，所以这个 PID 永远查不到。
锁是标记文件，不是活进程锁；这不是 stale lock 的证据。B 不抢、不删。

因此以下全部**未运行**：

- `cargo test --lib -- --ignored`（4 个新 arena 变体 + 7 个既有 GPU 测试）
- `gx-arena-checks`（9 项正确性检查，含新的 `clear_releases_leases`）
- `run_workload_ab.py`（12 个 opaque 输入 × 2 模式 × 3 轮 + 24 次 verify）
- `cargo clippy` / `cargo fmt --check`

**已运行**：

| 项 | 结果 |
|---|---|
| `cargo build --release -p matplotlib-gx-core --features gpu` | 通过 |
| `cargo build --release -p gx-arena-ab` | 通过 |
| `cargo build --release`（workload-driver） | 通过 |
| `cargo test --no-run -p matplotlib-gx-core --features gpu` | 通过 |
| `cargo test -p matplotlib-gx-core --features gpu --lib` | 91 passed / 0 failed / 15 ignored |

唯一警告是 `abort_compute_validated` dead code，产品树里也一样，不是本轮引入。

### 不依赖 GPU 的 adapter 预检（已跑）

`output/2026-11-13/arena-b-round2-preflight/`：

| 用例 | 结果 |
|---|---|
| `short-n500-transparent-static` × independent | `status=unsupported`、`path=unsupported`、`arena=null`、`counters=null`、`identity=null`、退出码 0 |
| `short-n500-transparent-static` × arena | 同上 |
| `workload_sha256` 与输入文件 sha256 | 两模式都等于 `295dbceff8818e9a…` |
| schema `gx.scheduling.workload/2` | 退出码 1，`unsupported workload schema` |
| 不存在的输入文件 | 退出码 1，`os error 2` |
| 缺参数 | 退出码 1，usage |

这证明三件事：透明拒绝路径在创建渲染器之前返回、`workload_sha256` 是真实文件哈希、
错误路径有清晰退出码。它不证明任何渲染正确性。

### 测试注册（已跑，不需要 GPU）

`cargo test --lib -- --list` → 106 tests。`-- --list --ignored` → 15 tests，其中包含
4 个 arena 变体：

```text
render::offscreen::upload_tests::upload_late_commit_of_previous_frame_matches_control_arena
render::offscreen::upload_tests::upload_abort_storm_bounds_the_pool_and_recovers_arena
render::offscreen::upload_tests::upload_over_budget_frame_falls_back_and_matches_control_arena
render::offscreen::upload_tests::upload_stale_transaction_survives_clear_and_rebuild_arena
```

这证明 arena 变体真的被注册进 ignored 集合，`-- --ignored` 会执行它们。它不证明它们
通过。

### 为什么没有 CPU-only 的 arena 分配测试

`LineArena` 同时持有分配状态（`free_ranges`、`free_slots`、`next_point`、`next_slot`、
`retired`、`live`）与 wgpu 对象（三个 buffer、一个 bind group）。分配逻辑本身不碰
wgpu，但要构造 `LineArena` 就必须有 `wgpu::Device`。抽离分配状态会重构 B 独占模块，
而重构后的 GPU 路径在当前锁状态下无法验证。判断：不值得在交 A 之前做，留给下一轮在
锁内完成 GPU 证据后再考虑。

**其他未覆盖**：透明（coverage 路径）、dash 的 arena 化、curve 的 arena 化、正式 Surface、
instancing/间接批次、GPU timestamp query。

## 10. 复现命令

### 构建（不需要 GPU 锁）

```bash
cd D:/project_2/matplotlib-GX-dev/matplotlib-GX/tmp/render-scheduling-experiments/arena-b/source
CARGO_TARGET_DIR="D:/project_2/matplotlib-GX-dev/matplotlib-GX/output/build/render-scheduling/arena-b" \
  cargo build --release -p matplotlib-gx-core --features gpu
CARGO_TARGET_DIR="D:/project_2/matplotlib-GX-dev/matplotlib-GX/output/build/render-scheduling/arena-b" \
  cargo build --release -p gx-arena-ab

cd ../workload-driver
CARGO_TARGET_DIR="D:/project_2/matplotlib-GX-dev/matplotlib-GX/output/build/render-scheduling/arena-b-workload" \
  cargo build --release
```

### GPU 运行（需要锁，按序）

```bash
cd D:/project_2/matplotlib-GX-dev/matplotlib-GX
python tmp/render-scheduling-experiments/validation-c/scripts/gpu_lock.py status
python tmp/render-scheduling-experiments/validation-c/scripts/gpu_lock.py \
  acquire arena-b-round2 output/2026-11-13/<ts>-scheduling-arena-b-round2

cd tmp/render-scheduling-experiments/arena-b/source
CARGO_TARGET_DIR="D:/project_2/matplotlib-GX-dev/matplotlib-GX/output/build/render-scheduling/arena-b" \
  cargo test -p matplotlib-gx-core --features gpu --lib -- --ignored
CARGO_TARGET_DIR="D:/project_2/matplotlib-GX-dev/matplotlib-GX/output/build/render-scheduling/arena-b" \
  cargo clippy --release -p gx-arena-ab --all-targets
cargo fmt --all -- --check

cd D:/project_2/matplotlib-GX-dev/matplotlib-GX
output/build/render-scheduling/arena-b/release/gx-arena-checks.exe \
  output/2026-11-13/<ts>-scheduling-arena-b-round2/checks

python tmp/render-scheduling-experiments/arena-b/source/experiments/2026-11-13-scheduling-arena-b/run_workload_ab.py \
  output/build/render-scheduling/arena-b-workload/release/gx-arena-workload.exe \
  tmp/render-scheduling-experiments/validation-c/inputs \
  output/2026-11-13/<ts>-scheduling-arena-b-round2/workload-ab \
  --rounds 3

python tmp/render-scheduling-experiments/validation-c/scripts/gpu_lock.py release arena-b-round2
```

`gx-arena-checks` 的输出目录必须不存在（`write_new` 用 `create_new(true)`）。

### 单次 adapter 运行

```text
gx-arena-workload <independent|arena> <workload.json> <out.json> [--verify <rgba>]
```

## 11. 时间与状态

- 本轮 90 分钟检查点：18:35 已过，交付物为 adapter、租约修复、补丁包、A/B 驱动。
- GPU 侧证据为 0，原因是 C 持有全局锁。这是缺证，不是「已验证」。
- 下一轮优先级：锁释放后按第 10 节顺序跑完，把第 5、6 节的实测数据填回，再由 C 做独立
  核对。
