# 上传事务身份与槽位资源边界修复

日期：2026-11-13
任务：`tmp/performance-investigation-tasks/task-a-upload-fixes.md`
上游审查：`reports/2026-11-13-upload-composite-review.md` 的 P1-1、P1-2

## 结论

两个 P1 已修，批量上传路径保留。

- P1-1：上传事务显式携带 `FrameToken`（准备时记录的帧代 id），`begin`、`flush`、`commit`、`abort` 全部按事务自身 token 作用。旧帧迟到 commit/abort 不改变新帧的 arena、spans 或槽位；重复确认是确定的 no-op；外来 plan 仍在任何上传状态变化之前被拒绝。
- P1-2：槽位使用稳定 id + 交接 generation；槽位记录与总容量都有硬上界，`Lost` 计入预算并在需要空间时优先淘汰；过期回调按 id + generation 忽略；无法分配时按 span 顺序回退 `write_buffer`；每个被放弃的事务最多触发一次独立 reissue submit。
- 本轮不产生新的提速结论。正常帧仍只做一次 staging copy，未增加 poll/wait。

## 1 改动文件

| 文件 | 职责 | 本轮变化 |
|---|---|---|
| `src-core/gx-engine/src/render/upload/mod.rs` | 帧内上传收集、槽位生命周期、回退 | 事务 token 接入；槽位 id/generation；预算淘汰；空 span 不提交；提交前断言 |
| `src-core/gx-engine/src/render/upload/transaction.rs` | `FrameToken` 与事务状态 | 新增；设备无关 |
| `src-core/gx-engine/src/render/upload/budget.rs` | 槽位/容量预算与淘汰选择 | 新增；纯函数策略 |
| `src-core/gx-engine/src/render/upload/tests.rs` | 事务边界回归 | 旧帧 commit/abort、重复确认；过期回调 GPU 用例 |
| `src-core/gx-engine/src/render/upload/transaction/tests.rs` | 事务状态机回归 | 新增，无设备 |
| `src-core/gx-engine/src/render/upload/budget/tests.rs` | 预算策略回归 | 新增，无设备 |
| `src-core/gx-engine/src/render/line/renderer/prepare.rs` | 帧准备 | `begin_frame` 传 token |
| `src-core/gx-engine/src/render/line/renderer/compute.rs` | 提交协议 | `flush`/`commit`/`abort` 传 plan token；删除 `plan.frame_id() == self.frame_id` 临时判断 |
| `src-core/gx-engine/src/render/line/renderer.rs` | 测试可观察性 | `#[cfg(test)] upload_state()` |
| `src-core/gx-engine/src/render/offscreen/mod.rs` | 测试模块注册 | 一行 |
| `src-core/gx-engine/src/render/offscreen/upload_tests.rs` | GPU 动态序列 | 新增，全部 `#[ignore]` |

依赖方向不变：`line::renderer -> render::upload`。资源模块（line/dash/curve）签名不变。

## 2 P1-1：事务身份

### 状态机

```text
Idle --begin(token)--> Open --write(...)--> Open
Open --flush(token)--> Flushed（槽位 Submitted）
Open/Flushed --commit(token)--> Idle
Open/Flushed --abort(token)--> 先 reissue spans，再 Idle
Open/Flushed --begin(token2)--> 先 reissue 旧事务，再 Open(token2)
```

规则：

- `begin/flush/commit/abort` 先比较 token；不匹配的调用不触碰 arena、spans、槽位或统计。
- 同一 token 重复 `flush`/`commit`/`abort` 均为 no-op。
- token 是 prepare 生成的帧代 id，事务在 `begin_frame` 时记录；`remove_line`、`remove_path`、`clear`、`set_target` 推进 renderer 当前代 id 后，已开启事务仍按自己的 token 收尾。
- 正常帧不 poll、不 wait；被丢弃的 encoder 由 abort/reissue 补发，数据在下一个提交点可见。
- 便利 opaque 入口 `encode_compute` 仍是“encode 后立即确认”，与 tracked 入口共享同一 token 规则。

### 修复前的失败序列

```text
prepare A，encode + submit A，保留 plan A
prepare B，B 的写入进入 arena，资源缓存键更新
迟到 commit_compute(A)
encode B
```

修复前 `commit_compute(A)` 在 `submission.commit` 按代匹配后仍无条件 `uploads.commit()`，把 B 的 arena 清空，B 的 encoder 没有上传 copy，缓存键却已指向新数据。修复后 `uploads.commit(A)` 发现当前 token 是 B，直接返回；B 的数据、槽位和 flush 状态保持不变。

### 外来 plan

`commit_compute` / `abort_compute` 先走 `ComputeSubmission` 的 owner 检查，失败返回 `PlanInstanceMismatch`，不会调用上传层。GPU 用例让两个 renderer 的 plan 具有相同 frame id，确认仍被拒绝且当前 token 不变。

## 3 P1-2：槽位资源上界

| 预算项 | 上界 | 说明 |
|---|---|---|
| 槽位记录 | 8 | 含 `Free`/`Submitted`/`Lost`；`swap_remove` 后 id 仍稳定 |
| 总容量 | 16 MiB | 含 `Lost`；单槽 64 KiB 到 8 MiB |
| 在途 | ≤ 8 个、≤ 16 MiB | 只有 `Submitted`；不淘汰、不映射、不覆写 |
| 可复用 | ≤ 8 个、≤ 16 MiB | `Free` 且 `capacity >= used` |
| 废弃 | ≤ 8 个、≤ 16 MiB | 计入两个预算；优先被淘汰 |

- 槽位 id 单调递增且不复用；每次交接递增 generation。回调携带 `(id, generation, mapped)`，先按 id + generation 查找；找不到（已淘汰）或 generation 不符（旧交接）时忽略，不会改到复用后的新槽。`Free` 槽位收到重复回调也忽略，避免把 `mapped` 改错。
- 需要新槽时先 `drain` 已完成回调；空间不足先淘汰最旧 `Lost`，其次最旧 `Free`；只剩 `Submitted` 时返回 `Full`。
- 淘汰只释放本模块持有的 `wgpu::Buffer` 引用；在途命令由 wgpu submission 持有到 fence 完成。清空槽位记录不等于物理显存立即释放，报告不以计数下降声称 RSS 立即下降。
- 单帧超过 8 MiB 或预算耗尽且无可淘汰槽位时，使用原有 `Queue::write_buffer` 按 span 顺序写入；图像与提交顺序保持。
- 空 span 不再创建 encoder/submit。每次 abort/被放弃事务最多一次 reissue submit；重复 abort 不再提交。

## 4 验证

### 4.1 无设备回归

命令：

```text
cargo test -p matplotlib-gx-core --features gpu,experimental-composite --lib upload \
  --target-dir output/build/upload-fixes-a -- --test-threads=1
```

结果：14 passed，6 ignored，0 failed。6 个 ignored 为需要 DX12 的动态序列（4.2–4.4 与 `stale_callback_cannot_change_a_reused_slot`）。

覆盖：

- 旧帧 commit/abort 保留当前 arena 与 token；
- 重复 commit/abort、同 token 重复 flush；
- token 不匹配的 close 不改变事务；
- 新 begin 拒绝旧 token；
- 预算：可复用、先淘汰 Lost、Lost 计入总容量、满额拒绝、精确填充、上下界顺序。

### 4.2 GPU 动态序列

证据：`output/2026-11-13/105011-upload-fixes-a/gpu-upload-tests.log`。

`upload_late_commit_of_previous_frame_matches_control`：

- 帧 A 含实线、Dash、三次曲线；prepare A 后 encode + submit 但不确认。
- prepare B 后 B 的写入进入 arena；此时调用 `commit_compute(&plan_a)`，断言 `upload_state().token` 仍为 B 的 token。
- 随后 encode + submit + confirm B；B 帧 2327 个非空像素，控制图 2327 个。
- 图像哈希 actual `4d254f434085aac9` = expected `4d254f434085aac9`，0 字节差异。

`stale_callback_cannot_change_a_reused_slot`：过期回调携带旧 generation，被忽略，复用槽状态不变（通过）。

### 4.3 连续取消

证据同上。`upload_abort_storm_bounds_the_pool_and_recovers` 连续 64 次（8 × `MAX_SLOTS`）prepare → encode → 丢弃 encoder → `abort_compute`，每 16 次插入一帧 300 000 点。

| 里程碑 | slots | capacity | lost | free | submitted | evictions | fallbacks | reissues |
|---|---|---|---|---|---|---|---|---|
| iter 5 | 8 | 524 288 | 5 | 0 | 3 | 1 | 0 | 6 |
| iter 15（首个大帧） | 8 | 8 781 824 | 5 | 0 | 3 | 11 | 0 | 16 |
| iter 47（第三个大帧） | 8 | 8 781 824 | 4 | 2 | 2 | 44 | 0 | 48 |
| iter 63 | 8 | 8 781 824 | 4 | 2 | 2 | 60 | 0 | 64 |
| 最终 | 8 | 8 781 824 | 4 | 2 | 2 | 60 | 0 | 64 |

- 槽位记录始终 ≤ 8；总容量峰值 8 781 824 B（8.37 MiB）≤ 16 MiB。
- 每个被放弃的事务恰好 reissue 1 次（64/64）；大帧的两个 4 MiB 槽来自 flush 与 reissue 各一次 acquire。
- 当 8 个槽全部处于 `Submitted` 时 `acquire` 返回 `Full`，该帧整体回退到 `write_buffer`，不等待、不覆写。
- 第一个证据目录（`104735-upload-fixes-a`）的同用例在真实时序下记录到 `fallbacks` 20 次、`evictions` 44 次、`reissues` 44 次后停止 reissue（flush 已回退、spans 已清空），随后正常帧恢复；本次重跑回调更快，回退为 0。两种时序下上界断言均通过。
- 之后正常帧恢复：哈希 `0cab258776956429`，0 字节差异。

### 4.4 扩容、超预算、回调、clear/重建

证据同上。

- 超预算：单帧 999 000 点，arena 约 11.99 MB，超过单槽 8 MiB；`acquire` 返回 `None` 后整帧按 span 顺序走 `write_buffer`，`fallbacks ≥ 1`；与控制在哈希 `dc6572f60b9b9054` 上一致，0 字节差异。首次参数 1 050 000 点触发的是 `LineData` 的 1 000 000 点输入上限（`LimitExceeded { resource: "input points" }`），改为 999 000 点后仍超过单槽上限。
- clear/重建：丢弃 encoder 后 `clear_line_resources()` 再绘制，与同样 clear 的控制图哈希 `5cf23a56d0163e56`，0 字节差异。
- 外来 plan：两个 renderer 的 plan frame id 相同；`commit_compute`/`abort_compute` 均返回 `PlanInstanceMismatch`，token 保持 `Some(token)`，直到本帧 abort 才清空。
- 回调迟到：`stale_callback_cannot_change_a_reused_slot` 与 4.2 末项，均在真实设备上通过。

### 4.5 定向回归、格式、检查

| 检查 | 结果 |
|---|---|
| `cargo test -p matplotlib-gx-core --features gpu,experimental-composite --test c04_composite_contract --target-dir output/build/upload-fixes-a -- --test-threads=1` | 29 passed |
| `cargo test ... --test gpu_line_contract ...` | 18 passed |
| `cargo test ... --test gpu_curve_contract ...` | 23 passed |
| `cargo test ... --test c04_frame_contract ...` | 13 passed |
| `cargo test ... --test c04_order_clip_contract ...` | 13 passed |
| `cargo test ... --lib --release upload -- --ignored --test-threads=1 --nocapture` | 6 passed，25.60s |
| `cargo test ... --lib --release abort_after_compute -- --ignored --test-threads=1 --nocapture` | 1 passed，6.25s |
| `cargo check -p matplotlib-gx-core --features gpu,experimental-composite --lib --target-dir output/build/upload-fixes-a` | clean |
| `cargo clippy -p matplotlib-gx-core --features gpu,experimental-composite --lib --target-dir output/build/upload-fixes-a -- -D warnings` | clean，无 warning |
| `cargo fmt --all && cargo fmt --all -- --check` | clean |

### 4.6 未运行项与证据等级

- 未运行完整 benchmark 矩阵、无关全量测试、4K/多 Artist 场景。
- 未做性能验收；本轮只做可靠性与资源边界。
- `Lost` 槽位的物理显存释放依赖 wgpu submission fence，未用外部显存工具测量。
- 证据等级：事务状态机、预算策略与 arena 边界为设备无关回归；迟到确认、连续取消、超预算、clear/重建、外来 plan、过期回调为 Intel Iris Xe DX12 真实设备（`upload_tests.rs` 与 `stale_callback_cannot_change_a_reused_slot`）。连续取消的状态序列依赖真实回调时序，两次运行的 evictions/fallbacks 分布不同，但上界断言一致通过。
- 超预算用例的输入点数从 1 050 000 调整为 999 000（`LineData` 上限 1 000 000 点），不改变“单帧超过 8 MiB 单槽”的测点。
- 未 commit/push。

## 5 复现

- 源码哈希：113 文件 `b88bd62a3a5f5f0fb203f4e725cde6615ee2358fe51fc51b6b7ca50f6ba1f32a`（`tmp/upload-fixes-a/source_hash.py`，`src-core/gx-engine/src` 下 `.rs/.wgsl/.toml`，覆盖当前未提交工作树）。
- 临时文件：`tmp/upload-fixes-a/`。
- 独立 target：`output/build/upload-fixes-a/`。
- GPU 证据：`output/2026-11-13/105011-upload-fixes-a/`（`gpu-upload-tests.log`、`gpu-abort-retry.log`）；首次失败日志保留在 `output/2026-11-13/104735-upload-fixes-a/`。
- GPU 串行：`tmp/performance-investigation-tasks/gpu-benchmark.lock`；本轮等待 B 释放后获取，未删除他人锁。
- 全部 GPU 用例需要 `--features gpu,experimental-composite --lib --release -- --ignored --test-threads=1 --nocapture`。

## 6 交接

- 产品上传接口保持不变：`FrameUploads::begin_frame(token, device, queue)`、`write(queue, target, offset, bytes)`、`flush(token, encoder)`、`commit(token)`、`abort_frame(token)`。
- 事务 token 由 `LineFramePlan::frame_id()` 提供；`prepare` 打开，`encode_compute_tracked` flush，`commit_compute*`/`abort_compute*` 收尾。
- B 合入 coverage atlas 时，按现有 `LineRenderer` 协议调用即可；不得在未 encode 的情况下 `commit_compute`（debug 断言会捕获）。
- 未修改 `render/composite/`、`render/coverage/`、线条 WGSL 数学、产品依赖、验收标准与 Baseline。
