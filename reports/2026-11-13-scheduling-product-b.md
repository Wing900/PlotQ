# B 报告：round-3 共享 arena 产品接入

日期：2026-11-13
角色：B（arena owner）
起点：产品 HEAD `07631c9944717a4f14c964964088dc67147757ef`
状态：arena 已进入产品树并接线；A 已应用 B 的补丁；全量 CPU/GPU 测试通过；未 commit、未 push。

## 0. 结论

- 共享 arena 已作为 `render::buffer_arena` 进入产品模块树，`counters` 同层。
- 5000 Artist churn 4 轮完全收敛：容量恒定 20000 点 × 5000 slot，`growths=2`，`total_capacity_bytes=1520000`。
- 租约协议（live/retired/free + generation）在 9 项 arena 检查与 16 项 GPU 回归中验证。
- 统一 ABI（80 B uniform、`point_base` offset 64、dynamic offset 256 对齐）逐条确认。
- 产品树当前：275 CPU 测试 + 16 GPU 测试 + 13 测试 target 编译，0 失败。

## 1. 交付物

### 1.1 B 独占写入

| 文件 | 字节 | 职责 |
|---|---:|---|
| `src-core/gx-engine/src/render/buffer_arena/mod.rs` | 21200 | `LineArena`、`LineLease`、`ArenaStats`；分配/释放/回收/合并/增长/generation |
| `src-core/gx-engine/src/render/buffer_arena/tests.rs` | 9551 | 5000 Artist churn，`#[ignore]`（需 DX12） |
| `src-core/gx-engine/src/render/counters.rs` | 2045 | 进程级 buffer/uniform/bind group 创建计数 |

### 1.2 补丁（A 已应用）

| 文件 | 字节 | 基准 |
|---|---:|---|
| `tmp/scheduling-product/b/patch-for-a-round3.patch` | 93814 | 产品 HEAD，21 文件 |
| `tmp/scheduling-product/b/patch-for-a-round3-adapted.patch` | 51596 | A 21:20 快照，16 文件 |

A 的应用结果与 B 的合并结果逐字节一致（仅 `line.wgsl` 少 2 行注释）。

## 2. arena 设计

### 2.1 常量

| 名称 | 值 | 说明 |
|---|---:|---|
| `UNIFORM_SLOT_BYTES` | 256 | 每线 uniform slot，dynamic offset 步长 |
| `POINT_ALIGN` | 4 | 点分配对齐（2 点线实际占 4 点） |
| `MIN_POINT_CAPACITY` | 1024 | 初始点容量 |
| `MIN_UNIFORM_SLOTS` | 16 | 初始 uniform slot 数 |

### 2.2 租约状态机

```
acquire(need) -> LineLease { point_offset, point_capacity, uniform_slot, generation }
release(frame_id, lease) -> retired（本帧不可复用）
after_submit() -> retired -> free
recycle_confirmed() -> 合并空闲区间，尾区间回退 next_point
```

- `generation` 在扩容时递增；line 侧记录 `arena_upload_generation`，generation 变化触发重传。
- `clear()` 释放全部 lease 并重置 arena。
- `reserve(device, points, slots)` 在 prepare 阶段批量预估，避免逐线扩容。

### 2.3 容量回收

`coalesce_free_ranges()`：排序 → 合并相邻 → 若最高区间结束于 `next_point` 则回退 `next_point`。

这是本轮修的第二个真实缺陷。修复前 `next_point` 单调递增，5000 线整轮 churn 后重建判定 `40000 > 20000` → 扩容到 40000，`growths=3`。修复后 `growths=2`，容量恒定。

安全性：空闲区间只来自已确认完成的租约，覆盖空间没有 live 或 retired 租约，合并与尾回退安全。

## 3. 5000 Artist churn 证据

测试：`render::buffer_arena::tests::churn_5000_artists_converges_and_recovers`
参数：`WIDTH=320, HEIGHT=240, LINES=5000, ROUNDS=4`

```
churn round 0: capacity=20000x5000 growths=2 live=0 retired=0 free_ranges=0 free_slots=5000 live_point_bytes=0 live_uniform_bytes=0
churn round 1: capacity=20000x5000 growths=2 live=0 retired=0 free_ranges=0 free_slots=5000 live_point_bytes=0 live_uniform_bytes=0
churn round 2: capacity=20000x5000 growths=2 live=0 retired=0 free_ranges=0 free_slots=5000 live_point_bytes=0 live_uniform_bytes=0
churn round 3: capacity=20000x5000 growths=2 live=0 retired=0 free_ranges=0 free_slots=5000 live_point_bytes=0 live_uniform_bytes=0
churn final: live=40 retired=0 free_ranges=0 free_slots=4960 capacity=20000x5000 growths=2 total_capacity_bytes=1520000
```

容量算术：

| 项 | 计算 | 值 |
|---|---|---:|
| 点容量 | 5000 线 × 2 点 → 对齐到 4 → 20000 | 20000 |
| 点字节 | 20000 × 8 B | 160000 |
| run id 字节 | 20000 × 4 B | 80000 |
| uniform slot | 5000 × 256 B | 1280000 |
| `total_capacity_bytes` | 160000 + 80000 + 1280000 | **1520000** |

`growths=2`：points 1024→20000，uniforms 16→5000。

## 4. 支持 / 拒绝矩阵（B 侧）

| 场景 | 状态 | 证据 |
|---|---|---|
| opaque solid line + arena | 支持 | `churn_5000`、`upload_*_arena` 对照测试 |
| opaque solid line + independent | 支持 | 同左，`*_arena` 与 `*` 成对 |
| dash + arena | 退 independent | `prepare.rs` 中 `input.dash.is_none()` 才走 arena |
| curve + arena | 退 independent | curve 有独立 buffers |
| 超预算帧 | 退 independent | `upload_over_budget_frame_falls_back_and_matches_control_arena` |
| 迟到提交 / 取消 | 正确隔离 | `upload_late_commit_*`、`upload_stale_transaction_*` |
| abort storm | 有界并恢复 | `upload_abort_storm_bounds_the_pool_and_recovers_arena` |
| resize | 目标重建，arena 不受影响 | `clear_line_resources_with_arena_reset` |
| clear | 释放全部 lease 并重置 arena | `clear_with_arena_reset` |

## 5. 统一 ABI 确认（逐条对应 `product-abi.md` §5）

| 项 | 要求 | B 确认 |
|---|---|---|
| uniform 大小 | 80 B | 是（`UNIFORM_BYTES = 80`） |
| `point_base` offset | 64 | 是（`abi_contract.rs::point_base_sits_at_offset_sixty_four` 通过） |
| padding | 68..80 为 3×u32 | 是（`declared_field_bytes_plus_padding_fill_the_uniform` 通过） |
| `has_dynamic_offset` | true | 是 |
| `min_binding_size` | 80 | 是（A 的比 B 补丁里的 `None` 更精确） |
| independent buffer | 80 B offset 0 | 是 |
| arena slot | 256 B，offset 为 256 倍数 | 是（`UNIFORM_SLOT_BYTES = 256`，`arena_slot_stride_is_a_whole_number_of_dynamic_offsets` 通过） |
| WGSL 索引 | `points[u.point_base + index]` | 是（`shaders_index_points_through_point_base` 通过） |

## 6. 资源所有权与预算

| 项 | 值 |
|---|---|
| 有效字节 | `live_point_bytes` + `live_uniform_bytes`（`ArenaStats`） |
| 保留容量 | `total_capacity_bytes` |
| 总预算 | `device.limits().max_storage_buffer_binding_size` |
| 超限行为 | `LineError::LimitExceeded { resource, required, limit }` |
| buffer 创建计数 | `counters::snapshot()` 返回 `ResourceCounters` |
| bind group 创建计数 | 同上 |

## 7. 检查记录

### 7.1 本轮在 A 当前树上执行

| 检查 | 结果 |
|---|---|
| `cargo check --features gpu,experimental-depth` | 0 errors，2 个既有 dead-code 警告 |
| `cargo test --features gpu,experimental-depth` | **275 passed / 0 failed / 18 ignored** |
| `cargo test --lib -- --ignored` | **16 passed / 0 failed** |
| `cargo test --test scheduling_abi_contract` | **8/8** |
| `cargo test --test scheduling_policy_contract` | **9/9** |
| `rustfmt --check`（B 三个文件） | clean |
| `cargo clippy --lib -D warnings -A dead_code` | clean |

### 7.2 第二轮继承

| 检查 | 结果 | 可继承性 |
|---|---|---|
| `gx-arena-checks` | 9/9 | arena 模块源码未变，可继承 |
| `cargo test --lib -- --ignored`（arena-b source） | 16/16 | 本轮已在产品树重跑，16/16 |

### 7.3 未跑 / 归他人

| 项 | 原因 | 归属 |
|---|---|---|
| `tests/unit/scheduling/*.rs` 的 rustfmt | A 写的测试文件格式未整理 | A |
| `tests/unit/scheduling/abi_contract.rs` 的 `expect_used` | A 写的测试用了 `expect` | A |
| `upload/budget/tests.rs` 常量断言 | 既有问题 | A（任务文档 §7 已明确） |
| Surface + arena 窗口 smoke | 需窗口环境 | C §5.1 |
| 5000 对象上界与 resize 峰值（A 侧） | B 未插桩 A 的 target 创建 | C §2 |

**fmt 差异明细**（A 的文件）：

- `tests/unit/scheduling/abi_contract.rs:65`、`:96`：`line.split("//").next()...` 需折行
- `tests/unit/scheduling/policy_contract.rs:47`：`(DepthUnsupported::TransparentBackground, "opaque background")` 需单行

**clippy 错误明细**：

- `tests/unit/scheduling/abi_contract.rs:90/94/95`：`expect()` on `Option`（`expect_used`）
- `src-core/gx-engine/src/render/upload/budget/tests.rs:79/80/81`：常量断言（`assertions_on_constants`）

## 8. 本轮修复的缺陷

1. **abort storm 测试断言错误**。风暴线（`LineId(11)`）从未 `remove_line`，租约保持 live，最终绘制时 `live=2` 而非 1。修复：最终绘制前显式 `remove_line(LineId::new(11))`。这是测试理解问题，代码正确。

2. **arena 容量翻倍浪费**。`reserve()` 用 `next_point + points` 估算，`next_point` 从不回退。整轮 churn 后重建判定 40000 > 20000 → 扩容到 40000。修复：`recycle()` 中加 `coalesce_free_ranges()`。修复后容量恒定 20000，`growths=2`。

3. **`check_churn_recycles` 断言过时**。合并逻辑使 `free_ranges` 按设计变为 0。修复：改为断言容量恒定 + `free_slots == 120` + `live == 0` + `retired == 0`。

## 9. 已知风险

1. **`coalesce_free_ranges` 每帧排序**：5000 空闲区间时约 60k 次比较/帧。相对 GPU 工作可忽略；10 万级再考虑分桶。
2. **`ArenaStats` 是 `pub` 结构体**：加字段属于 API 变更，本轮未加。
3. **`gx-arena-checks` 不在产品树**：C 若要求产品树内可复现，需迁移或提供独立 crate。
4. **arena 只覆盖 opaque solid line**：dash、curve、transparent 走 independent 或 depth 路径，这是设计选择。

## 10. 时间与状态

| 项 | 值 |
|---|---|
| GPU 锁 | `task=arena-b-product`，`acquired=2026-11-13T21:07:30.817452`，证据目录 `output/2026-11-13/210726-scheduling-product-b` |
| 锁释放 | 本轮结束前释放，交 C 独占采样 |
| commit / push | 未做 |
| 正式 Baseline / 阈值 | 未动 |
