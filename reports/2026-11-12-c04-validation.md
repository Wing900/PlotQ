# C04 四阶段验收执行记录（2026-11-12）

最新owner执行：`220508-c04-owner-acceptance` 已重新运行回归、真实GPU、图像、窗口、资源和对称协议测速；32 target 399 passed/0 failed/6 ignored，另6项ignored GPU实际通过，17帧图像与14个负例无硬失败，基础资源7类不变量满足，新增3轮合成资源复用观察。性能alpha/geometry配对speedup中位0.481/0.249，整体仍REVIEW_REQUIRED。本文保留此前执行/修复历史；最新结果与未闭环事项以 [owner验收报告](2026-11-12-c04-owner-acceptance.md) 为准。

本轮按 `tmp/c04-finish/integration-ds` 的四阶段授权执行，并在复审
（`tmp/c04-validation/reviewer-next.md`）后完成一轮修复与证据重跑。判定口径取
`docx/10-unified-acceptance.md`：PASS=0、FAIL=1、REVIEW_REQUIRED=2、NOT_RUN=3，
聚合顺序 FAIL → REVIEW_REQUIRED → NOT_RUN → UNSUPPORTED → PASS。

第二轮只做复审要求的四件事：统一 Dash 对照单位、按契约修复 9 个回归失败、
补 post-compute/pre-submit 恢复验证、补候选来源身份。没有放宽阈值，没有重写
折线算法，没有 commit/push/reset/restore，没有创建 worktree，工作区原有未提交
改动全部保留。

## 1. 判定表

| 阶段 | 判定 | 一句话事实 |
|---|---|---|
| 一 正式回归 | **PASS** | 31 个测试目标、**379 通过、0 失败、6 忽略**，exit 0；`--ignored` 的 6 个 DX12 用例全部通过 |
| 二 真实 GPU 验证 | **PASS**（已执行项） | 离屏透明路径与窗口直显路径都在真实 DX12 设备上跑通；present 失败注入仍未执行 |
| 三 官方图像对照 | **REVIEW_REQUIRED** | 两条路径新证据 `hard_failures=[]`、`thresholds=null`；Dash 周期已对齐，最差 Dash 帧从 MAE 2.7546 降到 0.0990 |
| 四 性能 | **EXECUTED / REVIEW_REQUIRED** | 配对入口已实现；`210628` 是更新动作不对称的历史测量（alpha 0.257、geometry 0.135），不能作为公平 speedup；两侧变化掩码与逐帧更新计数已对齐，对称协议重测待授权；阈值仍为 `null` |

## 2. 身份与环境

| 项 | 值 |
|---|---|
| 基点 | `d663287`（`d6632875f603fb08002d4449da7655cc1d91ed57`），**只是人工标签** |
| 源码身份 | `source_identity.kind=content-tree/1`：产品树 104 文件、驱动树 8 文件，前后各取一次 |
| cargo | 1.99.1 (5f94df478 2026-08-27) |
| rustc | 1.99.1 (58cf8f9c3 2026-10-13) |
| rustfmt | 1.10.0-stable |
| 语言/依赖 | edition 2024，`wgpu = "=30.0.1"`（dx12 + wgsl），`pollster = "=0.4.0"` |
| Python | 3.12.1 (tags/v3.12.1:2305ca5, Dec 7 2023) |
| Matplotlib | 3.11.2，`.venv-baseline/Lib/site-packages/matplotlib/__init__.py`，Agg |
| 适配器 | `Intel(R) Iris(R) Xe Graphics`，Dx12，IntegratedGpu，驱动 `31.0.101.4502` |
| 帧目标 | MSAA 4，`Rgba8UnormSrgb` |

机器内存是这次回归的一个真实约束：物理内存 15.7 GB，执行时可用约 2.5 GB；
页面文件 47.7 GB。默认并行度下 `cargo test` 曾在链接/解码阶段报 `E0786`
“failed to mmap … rlib: 页面文件太小”（os error 1455）并引发 `can't find crate`
级联，`--jobs 2` 后通过。这是环境限制，不计为产品缺陷，但复现本轮数字必须带
`--jobs 2`。

`d663287` 是本轮工作区的起点，不是当前未提交实现的源码身份。两个候选驱动现在
在 `candidate/run.json` 写入：

```json
"source_identity": {
  "kind": "content-tree/1",
  "commit_label": "d6632875...",
  "commit_label_role": "caller-supplied label; the working tree may be uncommitted, ...",
  "before": { "source_sha256": "88a74d11...", "source_files": 104,
              "program_sha256": "cb9a4c3f...", "program_files": 8,
              "lock_sha256": "e56b8725...", "input_sha256": "<scenes sha>" },
  "after":  { ... 同一组字段 ... },
  "verified": "unchanged"
}
```

`before`/`after` 逐字段比较；任一不同则 `verified=changed`，运行仍会写出
`run.json` 但以非零退出，避免把跨内容变更的证据当成一次运行。比较入口
（`compare_c04_images.py`）把 `source_identity` 的存在、`verified=unchanged`、
四个哈希的前后一致、以及 `input_sha256 == scenes_sha256` 都当成 hard failure。

上面的 104/8 是图像证据运行时的计数。阶段四的配对运行在同一工作树上更晚执行，
期间工作树里出现了同期的 `solve/axes` 改动，因此它记录的
`source_sha256 = 049cf444...`（111 文件）与 `program_files = 9` 是那次运行
自己的内容身份；两者不互相冒充，也不把旧 run 改标签成新证据。

## 3. 阶段一：正式回归（第二轮）

### 3.1 命令与退出码

```
cargo test --workspace --all-targets --all-features --locked --offline --no-fail-fast --jobs 2
  → exit 0，31 个测试目标，379 passed / 0 failed / 6 ignored
    （377 + 本轮新增的 2 个 alpha override 边界用例）

cargo test -p matplotlib-gx-core --features experimental-composite --offline --lib --jobs 2 -- --ignored
  → exit 0，6 passed（5 个 dash 驻留/缓存用例 + 1 个新增 abort/retry 用例）
```

日志：`tmp/c04-validation/logs/phase1.workspace.round4.log`（377）、
`round5.workspace.log`（379，含 alpha 边界修复）、
`phase1.ignored-gpu.round4.log`。第一轮的失败日志保留在
`phase1.workspace.log`、`phase1.workspace.j2.log`、`phase1.repro.orderclip.log`。

### 3.2 9 个失败的逐项处置

| # | 失败 | 判定 | 处理 |
|---|---|---|---|
| 1 | `blend::tests::alpha_one_matches_opaque_copy` | **产品修复** | 失败的那次迭代是 `BlendSpace::Linear`：alpha=1 仍走 sRGB→linear→sRGB 往返，低 1 LSB（199/200）。`composite_sample` 在 `effective_alpha >= 1.0` 时直接复制源 RGB（与 GPU 固定功能混合在 alpha=1 的行为一致）；输出 alpha 由下面的 P2 修正为解析 alpha，不再沿用 `color.a` |
| 2 | `layer::tests::one_translucent_layer_selects_the_ordered_route` | **fixture 修复** | `layer(None)` 的颜色 alpha=128，`resolved_source_alpha` 继承后确实应走 composite；旧断言与产品契约相反。第二处隐藏错误是 mixed 里两次 `layer(...)` 都用 `slot=1`，修完首条断言会触发 `DuplicateSlot`。辅助函数拆成 `opaque_layer`/`translucent_layer`/`layer_at`，用例改用 slot 0/1，并补继承 alpha 与 `Some(0.0)` 两个分支 |
| 3 | `alpha_zero_is_free_and_alpha_one_still_blends` | **产品修复** | Agg oracle 只实现了 `blend_pix`，缺少 `copy_or_blend_pix`（`extern/agg24-svn/include/agg_pixfmt_rgba.h:1590-1617`）的 opaque full-cover 直接复制分支。`reference.rs` 新增 `copy_or_blend`，编码分支改调它；254→255 来自复制路径，**没有把截断改成四舍五入** |
| 4 | `three_translucent_layers_keep_the_first_layer_visible` | **fixture 修复** | `all.r > without.r` 不是通用不变量。改为精确期望 `all={65,129,81,255}`、`without={70,156,108,255}`、`assert!(all.r < without.r)`，并增加“红色最后画”的次序用例（红通道必须更高） |
| 5/6 | `filtered_items_keep_their_slot_ids_and_clips`、`frame_plan_after_filtering_keeps_request_slots_and_clips` | **期望修正** | 显示边界 `[10,50]`、高 480：`top = 480 - 50 = 430`。`420` 是 `480-60`，属于另一个矩形；两处 `420→430` 各带推导注释，另两处 `420` 保持不动 |
| 7/8/9 | `c03_resources` 三个用例 | **fixture 修复** | `provenance` 本来就在夹具里，报告旧根因不成立。真实矛盾是 `phase()` 令 `steady.draw_calls=0`，违反 `steady.draw_calls > 0` 的 gate；`phase()` 现在显式接收 `draws`，五个 phase 行的 draws 改为 cold 1 / steady 5 / update 5 / empty 0 / rebuild 1。失败消息统一带 `details`。原 `healthy_evidence_waits_for_both_budgets` 断言的 “pending” 是旧 gate 顺序：schema 1 在扩展覆盖规则处就返回，到不了预算挂起分支；该用例改名为 `healthy_schema_one_evidence_stops_at_expanded_coverage` 并断言真实的 schema-1 原因；另加 schema-2 完整覆盖 + 未冻结预算的用例，真正覆盖 “Resource budgets are pending approval” 分支 |

`frozen_budgets_cannot_promote_legacy_coverage` 的意图保持不变：schema 1 即使
冻结预算也不能升级为资源 PASS。

### 3.3 阶段一覆盖的回归面

owner、commit/abort、失败后重试、场景导出同一性、present 重试、Dash/Curve
缓存、既有不透明回归都有对应用例并已运行。present 重试的设备级注入仍未做，
逻辑层由 `present_ready_for` 单元测试覆盖
（`src-core/gx-engine/src/render/composite/frame/executor.rs`）。

### 3.4 恢复验证：post-compute / pre-submit

复审指出 `state-checks.json` 的失败发生在 `build_plan`（缺 `LayerPaint`），
早于 `encode_compute_tracked`，且用的是 `dash=None` 实线，不能证明 Dash/Curve
compute 编码后丢弃 encoder 的 abort/retry。本轮补了两处：

1. **产品入口的真实分支**：`OffscreenRenderer::draw_frame_composite` 在
   `encode_compute_tracked` 之后加入一个只在 `cfg(test)` 存在的 abort 探针；
   触发时走与 `coverage_stages`/`schedule_geometry`/`encode_frame` 失败完全
   相同的分支（`abort_compute_validated` + 丢弃 encoder + 不 submit），返回
   `FrameError::InjectedAfterCompute`。release 与普通测试构建不含该开关。
2. **DX12 用例**（`#[ignore]`，已执行）：
   `render::offscreen::composite::tests::abort_after_compute_retries_dash_and_curve_to_the_control_image`
   - 每帧同时含虚线（pattern/offset/cap/join）与 cubic path，两条 compute 轨道都会编码；
   - 首次帧 abort 后：`last_composite_report()==None`，`export_composite_scene()` 返回 `NoCompositeFrame`；
   - 同 revision 重试：导出的 RGBA 与独立控制渲染器逐字节相同，且非空白；
   - 更新帧（点、pattern、offset、曲线控制点都变）在已有 resident 的情况下 abort：
     上一已提交帧仍可导出且与控制帧逐字节相同，本次报告被清空；
   - 更新帧重试：与控制渲染器的第二帧逐字节相同。
3. `state-checks.json` 的原用例改名为
   `plan_rejection_then_same_revision_retry`，并写入 `scope` 说明它只覆盖
   plan 阶段的拒绝，不再暗示 post-compute abort 已被该 JSON 证明。

present 设备失败注入仍为 **NOT_RUN**，本轮没有扩大阶段二的 PASS 范围。

## 4. 阶段二：真实 GPU 验证

### 4.1 离屏透明路径（alpha 实验真实入口）

```
cargo run --manifest-path experiments/2026-11-12-c04-alpha/Cargo.toml --offline --jobs 2 -- --run
  → exit 0
```

输出（`tmp/c04-validation/logs/phase2.alpha_run_round2.log`；第二轮在当前源码上重跑，逐行与第一轮 `phase2.alpha_run_final.log` 相同）：

```
device adapter="Intel(R) Iris(R) Xe Graphics" backend=Dx12 device_type=IntegratedGpu driver="31.0.101.4502" samples=4 format=Rgba8UnormSrgb
export_before_draw=no experimental composite frame was submitted for the current scene
translucent_dash export=160x120 bytes=76800 scene_passes=2 coverage_draws=1 max_alpha=255
alpha_zero export=160x120 non_white=0 skipped_zero_alpha=1 scene_passes=1
transparent_background export=64x48 max_alpha=128 alpha_zero_pixels=2448
renderer_replaced export=128x96
```

`--contract`、`--export`、`--present` 各自 exit 0
（`phase2.alpha_modes.log`）；`--present` 拒绝透明背景与非 sRGB 格式，符合契约。

### 4.2 窗口直显路径

`experiments/gx-window-demo` 的 `composite` feature 与 `--composite N` 模式走
`SurfaceRenderer::draw_frame_composite`，一次 submit 一次 present，不做任何
像素读回：

```
cargo run -p gx-window-demo --features composite --offline --jobs 2 -- --composite 8
  → exit 0
```

输出（`tmp/c04-validation/logs/phase2.window_composite_round2.log`；第二轮重跑的 8 帧计数与第一轮相同）记录 8 帧
`scene_passes`/`coverage_draws`/`layers_drawn`/`layers_skipped`，全部
`readback=no`。

## 5. 阶段三：官方图像对照（第二轮）

### 5.1 Dash 口径统一

复审证据：`output/2026-11-12/200124-c04-composite-run5/reference/composite-dash-appears/frame-1/reference.png`
是密集短虚线，候选是少数长虚线，不能归为 AA 误差。源码核对结果：

- GX：`render/line/dash/mod.rs` 的 `scale` 用 `width_points * dpi / 72`，场景的
  pattern/offset 按点处理；两个驱动把场景值原样传给 `LineDash::new`。
- 参考：`agg_image_reference.py` 固定了 `lines.scale_dashes = False`，关掉了
  `Line2D._scale_dashes`，于是参考侧没有乘 linewidth。

**决定**：两侧都以官方默认口径为准——pattern/offset 是点，先乘 linewidth，
再按 `dpi/72` 转像素。参考侧改为 `lines.scale_dashes = True`（官方默认），
`identity` 新增 `dash_units` 说明该口径；GX 侧不改算法、不改 WGSL、不改阈值。
这不是按候选图反改参考：`_scale_dashes` 是官方 `lines.py` 的默认行为，改的是
参考侧被固定成非默认值的那个开关。

旧运行目录里的所有 Dash 图都是 `scale_dashes=False` 下生成的，保留为历史，
不再作为当前证据。本轮两条路径都重跑到新目录。

### 5.2 输入与运行目录（本轮新证据）

| 路径 | 场景文件 | scenes sha256 | 运行目录 |
|---|---|---|---|
| 不透明（`draw_frame_ordered`） | `scenes/image-scenes.json` | `2d5aa2ba...a5e9b8` | `output/2026-11-12/203553-c04-order-clip-final` |
| 透明复合（`draw_frame_composite`） | `scenes/composite-scenes.json` | `8a013408...a00318` | `output/2026-11-12/203553-c04-composite-final` |

命令形状（两条路径相同，只换场景文件与驱动 bin）：

```
# 候选（cwd = experiments/2026-11-12-c04-order-clip/gx-driver）
cargo run --offline --jobs 2 --bin c04-order-clip-driver -- ../scenes/image-scenes.json <run> --source-commit <sha>
cargo run --offline --jobs 2 --bin c04-composite-driver  -- ../scenes/composite-scenes.json <run> --source-commit <sha>
# 参考
MPLCONFIGDIR=<run>/mpl .venv-baseline/Scripts/python.exe experiments/2026-11-12-c04-order-clip/reference/agg_image_reference.py <scenes.json> --run <run> --source-commit <sha>
# 比较
.venv-baseline/Scripts/python.exe experiments/2026-11-12-c04-order-clip/compare/compare_c04_images.py <scenes.json> --run <run>
```

参考侧 `reference/run.json`（schema `gx.c04.order_clip.reference/2`）记录
`lines.scale_dashes=true`、`dash_units`、`input_sha256_before/after` 与
`input_verified=unchanged`；候选侧 `candidate/run.json`（schema
`gx.c04.composite_candidate/2` 或 `gx.c04.order_clip.candidate/2`）记录
`source_identity` 与 `executable_sha256`。两侧 `source_commit` 相同，
比较入口把它和参考侧标签交叉核对。

不透明路径：10 张参考图 + 11 个负例；透明路径：7 张参考图 + 3 个负例。
本轮没有改动场景文件的 schema、ROI 或负例定义；负例设施（`carry`/
`missing_clear`、`insertion_order_painted`、interleave 的 zorder 0.5）是上一
轮为补漏 clear 与错序而加，本轮只在新的参考图上复验其差值仍然存在。

### 5.3 逐帧指标（整图，RGB）

不透明路径（`status REVIEW_REQUIRED`，`hard_failures []`，11 条帧记录，10 条
参与度量，`stale-plan-and-foreign-renderer` 为 logical-only、NOT_APPLICABLE）：

| 帧 | MAE | max | changed | SSIM |
|---|---|---|---|---|
| interleaved-line-path-line | 0.1755 | 119 | 1.27% | 0.9979 |
| same-zorder-and-negative-zorder | 0.0708 | 48 | 0.62% | 0.9977 |
| clip-unclipped-empty-clip | 0.0566 | 77 | 0.42% | 0.9992 |
| filtered-invisible-and-empty | 0.1279 | 53 | 0.74% | 0.9994 |
| all-empty-after-nonempty f0 | 0.1149 | 65 | 0.62% | 0.9995 |
| all-empty-after-nonempty f1 | 0.0000 | 0 | 0.00% | 1.0000 |
| half-pixel-reversed-outside-thin | 0.0184 | 30 | 0.33% | 0.9998 |
| half-pixel-resize-dpi200 | 0.0000 | 0 | 0.00% | 1.0000 |
| wide-round-dash-curve-one-clip | 0.2116 | 124 | 0.99% | 0.9978 |
| zero-clip-sentinel-divergence | 6.5742 | 216 | 4.81% | 0.9192 |

透明复合路径（`status REVIEW_REQUIRED`，`hard_failures []`，7 帧）：

| 帧 | MAE | max | changed | SSIM |
|---|---|---|---|---|
| composite-solid-round-dash-curve | 0.1905 | 66 | 6.56% | 0.9994 |
| composite-translucent-interleave | 0.2924 | 64 | 11.29% | 0.9981 |
| composite-alpha-zero-and-empty f0 | 0.0563 | 13 | 0.62% | 0.9999 |
| composite-alpha-zero-and-empty f1 | 0.0000 | 0 | 0.00% | 1.0000 |
| composite-clip | 0.1219 | 18 | 1.37% | 0.9997 |
| composite-dash-appears f0 | 0.0519 | 12 | 0.68% | 1.0000 |
| composite-dash-appears f1 | 0.0990 | 41 | 1.18% | 0.9999 |

Dash 三帧的前后对比（同一场景、同一比较代码，只换了 Dash 口径）：

| 帧 | 旧 MAE / max / SSIM | 新 MAE / max / SSIM |
|---|---|---|
| `composite-dash-appears` f1 | 2.7546 / 216 / 0.9692 | **0.0990 / 41 / 0.9999** |
| `composite-solid-round-dash-curve` | 0.5504 / 149 / 0.9916 | **0.1905 / 66 / 0.9994** |
| `wide-round-dash-curve-one-clip` | 0.3938 / 211 / 0.9933 | **0.2116 / 124 / 0.9978** |

非 Dash 帧的 MAE/max/changed/SSIM 在两轮之间一致，说明指标变化来自 Dash
周期，而不是环境或比较代码漂移。`zero-clip-sentinel-divergence` 仍是场景里显式声明的分歧
（GX 前景 0，Agg 3532），不是未声明的失配。

`composite-dash-appears` f1 的新 max=41 集中在 Dash 端点与线宽边缘的抗锯齿
样本上；周期已经对齐，剩余差异不再有“整段虚线错位”的形态。

直接测量（`composite-dash-appears` frame 1 的虚线中心行 y=119，统计红色 on 段）：

| 侧 | on 段数 | 段长（px） | 起点（px） |
|---|---|---|---|
| 新参考 | 2 | 89 / 88 | 30 / 175 |
| 新候选 | 2 | 89 / 88 | 30 / 175 |
| 旧参考（`scale_dashes=False`） | 15 | 每段约 11 | 30 起，间隔约 18 |
| 旧候选 | 2 | 89 / 88 | 30 / 175 |

场景是 8 pt 线宽、pattern `[8, 5]`、dpi 100，缩放后 on 应为
`8 × 8 × 100/72 = 88.9 px`、周期 `13 × 8 × 100/72 = 144.4 px`。新参考与新候选
在段数、段长和相位上一致；变化发生在参考侧，候选图没有按参考反改。

### 5.4 负例（证明场景确实能发现错误）

不透明路径 11 个：错序 4 个（`paths_first_then_lines` 122 px、
`ties_reversed` 563 px、`insertion_index_ignored` 4000 px、
`zorder_ignored` 4000 px）；裁剪 6 个（`previous_scissor_leaks` 3096、
`empty_drawn_unclipped` 7680、`unfiltered_clip_table_zip` 507、
`cap_disc_bleeds_outside_clip` 10、`dash_bleeds_left_of_clip` 108、
`curve_bleeds_above_clip` 429）；漏 clear 1 个（`empty_frame_skips_clear`
5416，`frame_replacement` 型）。

透明路径 3 个：`duplicate_blend` 480 px（重复混合）、
`insertion_order_painted` 298 px（把 4 号层的 zorder 压到最底后的错序）、
`missing_clear` 2880 px（把第 0 帧的艺术家带进空帧）。三者在新参考图上
复验通过，差值像素数与上一轮相同。

### 5.5 重复性

第一轮中 `194217`/`195949`（不透明）与 `200500`/`200124`（复合，除被改动的
interleave 帧）逐帧指标完全一致。本轮 Dash 口径变化后，非 Dash 帧的指标继续与第一
轮一致；Dash 帧的变化方向与“周期对齐”一致，没有出现随机漂移。

## 6. 阶段四：性能

**EXECUTED / REVIEW_REQUIRED。** 复合路径的配对入口已实现，报告见
[`2026-11-12-c04-performance.md`](2026-11-12-c04-performance.md)，历史运行
目录 `output/2026-11-12/210628-c04-composite-paired/`。

- 端点：`update_and_draw_to_render_target_completion`；候选是
  `draw_frame_composite` + `wait_for_last_draw(10 s)`，基线是 `canvas.draw()`；
  两侧循环内零像素读回、零 PNG、零写盘、无窗口 present/vsync。
- 输入：`scenes/timing-alpha.json`（sha `fa12b995...`）与
  `scenes/timing-geometry.json`（sha `e107c5d3...`），5 warmup + 40 测量帧。
- **协议修正**：旧运行的 Agg 侧在 alpha 负载里对全部 artist 重设 data/path，
  GX 只提交几何变化者，更新动作不对称。两侧入口现在都在计时前从同一份冻结
  输入独立推导每 artist 变化掩码，计时内只更新实际变化的 data/path/alpha；
  逐帧 `{data,path,alpha}` 次数写入记录，runner 校验两侧掩码与次数一致，并
  强制 alpha 负载 data/path 为 0、geometry 负载 alpha 为 0。
- 历史结果：`composite-alpha` speedup 中位 **0.257**（0.239–0.276），
  `composite-geometry` **0.135**（0.119–0.147）；数字保留用于追溯，不当作
  公平加速比。场景一致性（循环外各导出一次最后一帧）：MAE 0.1622、max 71、
  changed 9.29%、SSIM 0.9994。
- 身份：10 条候选记录的 `source_sha256=049cf444...`（111 文件）、
  `executable_sha256=71c1353d...`，全部 `verified=unchanged`。

没有 `min_speedup`、没有内存预算、没有冻结基线，对称协议下的新跑分尚未
产生（复测需用户明确授权，且必须写入新目录）；当前 5-artist 场景不能代替
small/dense 与 static/pan/update 完整矩阵。因此本轮只登记入口与历史测量，
不批准 PASS，也不据此认定回归。

## 7. 缺陷与修复分类

### 7.1 产品修复

**P0：全覆盖 alpha override 的返回 alpha 错误（本轮复审新增）。**
`composite_sample` 的满 alpha 快捷分支原来返回整个 `color`，包括调用方传入的
`color.a`。显式 Artist alpha 已经把 `color.a` 覆盖掉（着色器里
`u.color.a` 就是解析后的 alpha），因此 `(200,40,90,128)` + 显式 `alpha=1` +
满覆盖应得到 `(200,40,90,255)`，旧分支返回 `a=128`，绕过了 `copy_or_blend`
里正确的 `a=255`。修复只改这一处：保留源 RGB 直接复制，输出 alpha 固定为 255。
新增两个用例，`Linear` 与 `SrgbEncodedByte` 各跑一遍：
`full_resolved_alpha_overrides_the_color_alpha_byte`（`color.a=0/128/255` +
显式 alpha=1 → a=255）与 `inherited_translucent_color_alpha_still_runs_the_blender`
（继承 alpha、alpha=0、部分覆盖的既有规则保持不变）。没有放宽任何断言。

**P1：不透明样本必须走 Agg 的 `copy_or_blend_pix` 分支。**
`agg_source_over` 只表达 `blend_pix` 的 8.8 定点混合；Agg 在覆盖率为满、源
alpha=255 时走 `pixfmt_alpha_blend_type::copy_or_blend_pix`
（`agg_pixfmt_rgba.h:1590-1617`）直接复制。`render/composite/reference.rs`
新增 `copy_or_blend`（alpha=255 复制，否则委托 `agg_source_over`），
`blend.rs` 的 `composite_sample` 在 `effective_alpha >= 1.0` 时复制源 RGB 并把
输出 alpha 固定为 255，编码分支改调 `copy_or_blend`。这同时修掉 `Linear`
空间 alpha=1 的 1 LSB 往返误差。截断语义保持不变，没有改成四舍五入。

### 7.2 fixture 修复

**F1：layer 路由用例的两个隐藏缺陷**（继承 alpha=128 的语义、两次 `slot=1`）。
**F2：三层保留首层的不等式不成立**，改为精确像素 + 次序用例。
**F3：resources 的 `steady.draw_calls=0` 与 gate 自相矛盾**，`phase()` 显式接收
`draws`，并在失败消息里带 `details`。
**F4：`healthy_evidence_waits_for_both_budgets` 断言了 schema 1 到不了的分支**，
改名并断言真实的 schema-1 覆盖原因；新增 schema-2 预算挂起用例。

### 7.3 期望/证据修正

**E1/E2：scissor 字面量 `420→430`**，由 `480-50` 推导；另一个矩形的 `420`
保持不变。
**E3：Dash 对照单位**，参考侧从非默认的 `scale_dashes=False` 回到官方默认
`True`，并在身份里记录 `dash_units`。

### 7.4 本轮新增的契约缺口与处理

**G1：恢复验证缺口。** 原 `state-checks.json` 的“重试”发生在 `build_plan`，
证明不了 compute 编码后的 abort/retry。处理见 3.4：真实入口的 `cfg(test)`
abort 探针 + DX12 内容比对用例；原 JSON 条目改名并标注范围。
**G2：来源身份缺口。** 候选 `run.json` 原只有人工 `source_commit`。处理见第 2
节：内容树/程序树/lock/输入四项哈希、前后核验、比较入口强制校验。

### 7.5 报告旧根因的更正

第一轮报告把 resources 的失败归因为“夹具缺 provenance”，该说法不成立：
`provenance` 当时已经在夹具里。真实原因是 `steady.draw_calls=0` 违反
`steady.draw_calls > 0`，以及 schema-1 早返回使 “pending” 分支不可达。
第一轮把 blend 失败笼统写成“浮点往返”，本轮明确为 `Linear` 迭代的 1 LSB
往返（产品修复）与 Agg oracle 缺少 `copy_or_blend_pix`（产品修复），两者
不是同一个缺陷。

## 8. 未执行项

- 性能阈值、基线、内存预算的冻结与批准：本轮只采集配对数字，不设阈值。
- present 失败注入后的设备级重试（只到纯契约与 `present_ready_for` 单测）。
- Baseline、阈值、ROI 的冻结与批准：本轮不自行批准，也不把
  REVIEW_REQUIRED 改写成 PASS。
- 窗口路径的像素级验证：按约定窗口不读回，图像验证全部走离屏导出。
- 绑定层 `LineStyle.color` → straight sRGB8 转换。

## 9. 证据索引

运行目录（本轮新证据）：

- `output/2026-11-12/203553-c04-order-clip-final/`（不透明：candidate、
  reference、compare、`comparison.json`/`.md`、`mpl`）
- `output/2026-11-12/203553-c04-composite-final/`（透明复合：同上，另含
  `candidate/state-checks.json`，schema `/2`）
- `output/2026-11-12/210628-c04-composite-paired/`（阶段四历史测量：
  更新动作不对称，20 条配对采样、20 份日志、2 组一致性图、
  `performance.json`/`.md`；保留，不覆盖）
- 同一代码树上的中间证据 `202752-c04-order-clip-dashfix` /
  `202831-c04-composite-dashfix` 保留；两者在两次 CPU-only oracle 编辑之前
  生成，指标与最终证据一致，源码哈希不同（`f6fb7d0b...`）。

历史目录（保留，不覆盖；Dash 图基于 `scale_dashes=False`）：

- `output/2026-11-12/195949-c04-order-clip-run4/`
- `output/2026-11-12/200124-c04-composite-run5/`
- `194217-c04-order-clip`、`195500-c04-composite`、`200500-c04-composite-run2`、
  `203500-c04-composite-rerun`、`195921-c04-composite-run4`

日志（`tmp/c04-validation/logs/`）：

- `phase1.workspace.round4.log`（377/0/6）、`round5.workspace.log`
  （379/0/6，含 alpha 边界修复）、`phase1.ignored-gpu.round4.log`（6/6）
- `phase1.workspace.round3.log`（最终树之前的全绿快照）
- `phase1.workspace.round2.log`、`phase1.ignored-gpu.round2.log`（修复中途）
- `phase1.workspace.log`、`phase1.workspace.j2.log`、`phase1.repro.orderclip.log`
  （第一轮失败与复现）
- `round2.clippy.workspace.log`、`round2.clippy.driver.log`
- `fmt.log`、`clippy.workspace.final.log`、`clippy.driver.final.log`（第三轮
  最终树静态检查，含 `blend.rs` 改动后，全部 exit 0）
- `fmt.protocol.log`、`clippy.workspace.protocol.log`、
  `clippy.driver.protocol.log`（第四轮更新协议修正后的最终树静态检查，
  全部 exit 0）
- `phase2.alpha_run_round2.log`、`phase2.window_composite_round2.log`（当前源码）
- `perf.build.log`（配对候选 release 构建）
- `phase2.alpha_run_final.log`、`phase2.alpha_modes.log`、`phase2.window_composite.log`（第一轮）
- `p3.agg_opaque_final.log`、`p3.compare_opaque_final.log`、
  `p3.agg_composite_final.log`、`p3.compare_composite_final.log`（最终证据）
- 中间证据：`p3.agg_opaque_dashfix.log`、`p3.compare_opaque_dashfix.log`、
  `p3.agg_composite_dashfix.log`、`p3.compare_composite_dashfix.log`
- 第一轮：`p3.check_scenes_final.log`、`p3.gx_opaque_run4.log`、
  `p3.agg_opaque_run4.log`、`p3.compare_opaque_run4.log`、
  `p3.gx_composite_run5.log`、`p3.agg_composite_run5.log`、
  `p3.compare_composite_run5.log`

本轮新增/修改的实验代码：

- `experiments/2026-11-12-c04-order-clip/gx-driver/src/identity.rs`（新）
- 两个驱动 bin：`source_identity`、`executable_sha256`、schema `/2`
- `experiments/2026-11-12-c04-order-clip/reference/agg_image_reference.py`
  （`scale_dashes=True`、`dash_units`、输入前后核验、schema `/2`）
- `experiments/2026-11-12-c04-order-clip/compare/compare_c04_images.py`
  （强制 `source_identity`）
- `experiments/gx-window-demo/src/composite.rs`（第一轮新增）
- `src-core/gx-engine/src/render/offscreen/composite.rs`（`cfg(test)` abort
  探针 + DX12 用例）
- `src-core/gx-engine/src/render/composite/{reference,blend}.rs`
  （`copy_or_blend`、满 alpha 输出 a=255）
- `experiments/2026-11-12-c04-order-clip/benchmark/make_timing_inputs.py`（新，
  冻结输入生成器）
- `experiments/2026-11-12-c04-order-clip/benchmark/run_paired.py`（新，
  5 轮交替配对 runner + 统计）
- `experiments/2026-11-12-c04-order-clip/reference/paired_agg_composite.py`
  （新，Agg 基线侧）
- `experiments/2026-11-12-c04-order-clip/gx-driver/src/bin/composite-paired.rs`
  （新，GX 候选侧）

## 10. 边界

本记录是执行证据，不是验收结论。阶段一现在是 0 失败的全绿回归；阶段三的两条
对照都以 REVIEW_REQUIRED 结束，表示“没有硬失败，也没有被批准的基线”；阶段四
已有可复现的配对入口，`210628` 的旧数字因更新动作不对称只作历史记录；对称
协议重测尚未授权，阈值与基线仍未批准，因此同样是 REVIEW_REQUIRED。`d663287` 只是人工标签，当前实现的
身份以 `source_identity` 的内容哈希为准。
