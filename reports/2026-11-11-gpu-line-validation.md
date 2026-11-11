> **后续状态（2026-11-11）**：统一验收 `gpu-line-v1` 已接入并实际执行；C03 基础版收尾最终运行 `152403` 为 `REVIEW_REQUIRED`（工程/语义 PASS，图像/性能待审，资源 NOT_RUN）。本报告中的“验收工具 8/8”和“未接入统一验收”是独立实验阶段的历史事实；最新交接见 [C03 基础版收尾](2026-11-11-gpu-line-c03-closure.md)。

# GPU 折线首版验证交接

日期：2026-11-11  
状态：**首版实现与真实 GPU 验证完成；图像对照保持 REVIEW_REQUIRED；未接入统一验收 PASS。**  
授权：用户明确授权测试、真实 GPU 离屏/窗口实验、官方 Agg 图像对照和性能实验。未 commit/push。

统一证据索引：output/2026-11-11/135458-gpu-line-handoff/run.json、commands.log、summary.md。

## 1. 验证结论

已完成：

- 核心测试 45/45 通过；验收工具契约 8/8 通过。
- 真实 DX12 GPU：Intel Iris Xe，`Dx12`，`Rgba8UnormSrgb`，MSAA 4x。
- Shader/pipeline 实际创建成功；未出现 validation error。
- 20 个案例、23 帧离屏候选，逐一与官方 Matplotlib 3.11.2/Agg 对照。
- 图像硬性失败：0（无尺寸/身份/空 ROI 失败）。
- 窗口动画、resize、最小化恢复均观察成功；显示路径无应用读回。
- 不支持项、精度边界、重复 LineId、旧帧计划均返回预期 typed error。
- 静态重绘、缩放平移、全量更新三组性能测量完成，3 轮串行。

未完成/未通过：

- 图像阈值未冻结，整体图像状态保持 `REVIEW_REQUIRED`，不能称为验收 PASS。
- Matplotlib `Line2D` 不暴露 miter limit；`miter-limited-bevel` 的尖端差异属于语义口径差异。
- 没有可公平配对的历史 CPU/lyon baseline；不报告加速倍数。
- 显示时间受 Fifo/vsync 限制；显示 timing 只作观察，不作性能 PASS。

## 2. 复审问题修复

### LinePreparer 身份缓存

`src-core/gx-engine/src/render/line/prepare.rs`

- `LinePreparer` 保存 `line_id: Option<LineId>`。
- 不同 LineId 到达时清空 data/view/prepared/precision 缓存并重建。
- 不同线但相同 data Revision 不再复用数据。
- 回归：`preparer_identity_change_does_not_reuse_another_line`，通过。

验证器首次运行时曾因为跨 case 复用同一 LineId 触发精度错误；失败证据保留在 `output/2026-11-11/133847-gpu-line-validation/`。验证器已改为每 case 独立 LineId 命名空间，产品代码未因此回退。

### 帧计划代号

`src-core/gx-engine/src/render/line/mod.rs`、`pipeline.rs`

- `LineRenderer` 维护单调 `frame_id`。
- `LineFramePlan` 携带准备时的 `frame_id`。
- `encode`/`validate_plan` 校验代号；旧计划返回 `LineError::StaleFramePlan`。
- `remove_line`、`clear` 也推进代号。
- 回归：`stale_frame_plan_is_rejected`、`frame_plan_carries_generation_id`，通过。
- 真实 GPU 拒绝检查：stale after prepare/remove_line/clear 均返回 `StaleFramePlan`。

### 12N 性能事实

文档统一为：

```text
segment strip: 6 vertices/node
join strip:    6 vertices/node
total:         12N vertices, 2 draw/run
```

已更新 README、docx/12、docx/08、实现设计/交接、模块 README。4096 点实测 49152 顶点/帧、2 draw。

## 3. 测试结果

命令：`cargo test -p matplotlib-gx-core --features gpu --locked`

```text
lib: 3 passed
axis_ticks_contract: 24 passed
gpu_line_contract: 10 passed
line2d_contract: 8 passed
core total: 45 passed, 0 failed
```

命令：`cargo test -p gx-acceptance --locked`

```text
acceptance_contract: 8 passed, 0 failed
```

## 4. 真实 GPU 接入

证据：`output/2026-11-11/133519-gpu-line-smoke/`

- adapter: `Intel(R) Iris(R) Xe Graphics`
- backend: `Dx12`
- device type: `IntegratedGpu`
- driver: `31.0.101.4502`
- format: `Rgba8UnormSrgb`
- sample count: 4（`msaa4-gpu-resolve`）
- 冒烟输出：两条线、8 点、96 顶点（12N）、6 draws、PNG 7095 bytes。
- shader/pipeline 创建成功，未出现 validation error。

## 5. 图像正确性对照

证据：

- 当前运行：`output/2026-11-11/135234-gpu-line-validation-r3/`
- 审图 contact sheet：`.../inspection/contact.png`
- 早期同结果：`output/2026-11-11/133918-gpu-line-validation-r2/`

参考：`.venv-baseline` 中 Matplotlib 3.11.2 / Agg，固定输入、尺寸、DPI、颜色、线宽、cap/join、范围。  
候选：GX 真实 GPU 离屏，MSAA 4x，显式读回 PNG。  
范围：20 cases / 23 frames；每帧保存 `reference.png`、`candidate.png`、`diff.png`、`metrics.json`。

硬性失败：0。  
整体状态：`REVIEW_REQUIRED`（阈值未冻结）。

代表指标：

| case | MAE | RMSE | max | 说明 |
|---|---:|---:|---:|---|
| horizontal | 0.0433 | 0.7506 | 13 | 边缘 AA |
| vertical | 0.0325 | 0.6500 | 13 | 边缘 AA |
| diagonal | 0.2129 | 3.8754 | 96 | 斜边 AA |
| right-angle-miter | 0.2312 | 4.1364 | 88 | join 边缘 |
| right-angle-bevel | 0.2292 | 4.1152 | 88 | join 边缘 |
| sharp-miter | 0.2117 | 3.7883 | 131 | 尖角边缘 |
| miter-limited-bevel | 0.2372 | 4.5098 | 255 | GX miter_limit=1.2 → Bevel；Agg 不暴露 limit |
| foldback | 0.1400 | 2.8000 | 56 | 折返端部 |
| nan-break | 0.0325 | 0.6500 | 13 | 断线正确，gap ROI 空 |
| inf-break | 0.0325 | 0.6500 | 13 | 断线正确，gap ROI 空 |
| duplicate-points | 0.0433 | 0.7506 | 13 | 重复点折叠 |
| empty / single | 0.0000 | 0.0000 | 0 | 无前景 |
| multi-line | 0.4382 | 5.1162 | 96 | 颜色/顺序正确，边缘 AA |
| reverse-x | 0.1804 | 3.5990 | 124 | 反向轴形状一致 |
| reverse-y | 0.0873 | 1.7409 | 60 | 反向轴形状一致 |
| large-offset | 0.1581 | 2.9341 | 93 | 大偏移小跨度形状一致 |
| data-update frame-0/1 | 0.0433 | 0.7506 | 13 | 两帧更新 |
| view-update frame-0/1 | 0.1577/0.2803 | 3.2863/4.5539 | 96/121 | zoom 前后 |
| resize frame-0/1 | 0.1603/0.2588 | 3.3631/4.2749 | 96 | 640x480 → 400x300 |

限制：

- Agg 与 MSAA 4x 的边缘覆盖不同；无冻结阈值，不能给 PASS。
- `miter-limited-bevel` 是明确的语义口径差异；用户已表示可接受。
- 没有实现 SSIM；没有用其他指标冒充。
- 图像阈值、Baseline 审核仍未冻结。

## 6. 窗口显示

证据：

- 窗口捕获：`output/2026-11-11/135219-gpu-line-window-r2/`
- 显示性能（Release）：`output/2026-11-11/135207-gpu-line-window-bench-release/display-bench.log`

捕获结果：

```text
initial_client 978x644, initial_dark 5690
changed_pixels 17746
resized 738x484, dark 5165
minimized_observed True
restored_observed True
restored_client 738x484, dark 4445
```

显示路径使用同一 `SurfaceRenderer`/GPU 折线算法；普通刷新无应用读回。  
Release display bench，4096 points，1000x700，Fifo：

```text
frames=120
acquire p50 13.295 ms (Fifo/vsync)
pack    p50 1.427 ms
submit  p50 1.182 ms
present p50 0.342 ms
total   p50 16.303 ms, p95 18.631 ms
frame_interval p50 16.640 ms
observed_fps 60.10
```

显示 timing 包含 Fifo acquire 等待；demo 的逐帧数据生成/commit 在 `draw_frame_timed` 之外，frame_interval 包含它。显示结果只作观察，不声称超过刷新率。

## 7. 不支持项/边界拒绝

证据：`output/2026-11-11/134552-gpu-line-rejections/rejections.json`

实际 typed 结果：

```text
transparency          → UnsupportedTransparency
round_cap             → Unsupported
round_join            → Unsupported
duplicate_line_id     → DuplicateLineId
target_sample_mismatch→ TargetMismatch (pipeline 4, target 1)
precision_boundary    → PrecisionBudgetExceeded (76,293,945 px > 0.01 px)
stale_after_prepare   → StaleFramePlan
stale_after_remove_line→ StaleFramePlan
stale_after_clear     → StaleFramePlan
```

均未产生空白图伪成功或 hidden fallback。

## 8. 性能

证据：`output/2026-11-11/135000-gpu-line-perf-r2/`

协议：Release；4096 点；warmup 5；measured 20；3 轮串行；离屏 stamped draw + 显式读回。  
submit 返回时间不称为 GPU 完成；GPU draw 是 render-pass timestamp。

| workload | total p50 ms | p95 ms | max ms | draw submit p50 | draw wait p50 | readback wait p50 | GPU draw p50 | GPU copy p50 | peak RSS MiB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| static | 1.601 | 5.225 | 6.539 | 0.096 | 0.303 | 0.305 | 0.111 | 0.093 | 109.7 |
| pan | 1.739 | 5.045 | 5.542 | 0.214 | 0.370 | 0.266 | 0.115 | 0.106 | 109.8 |
| update | 1.845 | 5.887 | 6.098 | 0.338 | 0.393 | 0.262 | 0.089 | 0.080 | 110.1 |

工作计数（每帧）：

| workload | data point scans | point upload | run-id upload | uniform | buffer creations | segment vertices | join vertices | draws |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| static | 0 | 0 | 0 | 0 | 0 | 24576 | 24576 | 2 |
| pan | 0 | 0 | 0 | 64 | 0 | 24576 | 24576 | 2 |
| update | 4096 | 32768 | 16384 | 64 | 0 | 24576 | 24576 | 2 |

- 12N = 49152 顶点/帧；2 draw；离屏 stamped readback 3 submits/frame（draw、copy、timestamp resolve）。
- 静态与 pan/zoom 在 warmup 后 data point scans=0、point/run-id upload=0、buffer creations=0。
- 全量更新按设计扫描/上传全部点。
- CPU 三角化路径不存在；CPU 只做 finite-run/anchor-local 编码。
- 显示路径无应用读回；离屏读回路径单独测量。
- 没有公平的历史 CPU/lyon 配对 baseline；不报告加速倍数。
- 性能阈值未冻结；状态 `MEASURED_NOT_EVALUATED`。

## 9. 关键命令

```powershell
cargo test -p matplotlib-gx-core --features gpu --locked
cargo test -p gx-acceptance --locked
cargo run -p gx-gpu-line --bin validation --locked -- experiments/2026-11-11-gpu-line/validation/cases.json <new-run-dir>
.venv-baseline\Scripts\python.exe experiments\2026-11-11-gpu-line\validation\official_agg_validation.py <run-dir>
.venv-baseline\Scripts\python.exe experiments\2026-11-11-gpu-line\validation\compare_validation.py <run-dir>
cargo run -p gx-gpu-line --bin rejections --locked -- <new-run-dir>
powershell -ExecutionPolicy Bypass -File experiments/gx-window-demo/verify-window.ps1 -OutDir <new-dir>
cargo build --release -p gx-gpu-line --locked
output\build\cargo\release\perf.exe static 4096 5 20 <output.json>
output\build\cargo\release\perf.exe pan 4096 5 20 <output.json>
output\build\cargo\release\perf.exe update 4096 5 20 <output.json>
cargo run -p gx-window-demo --locked -- --bench 120 --points 4096
```

构建/lint 本轮此前已通过：

```text
cargo fmt --all -- --check
cargo build --workspace --locked
cargo build -p matplotlib-gx-core --lib --locked
cargo build -p matplotlib-gx-core --lib --features gpu --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p matplotlib-gx-core --all-targets --features gpu --locked -- -D warnings
Naga: WGSL_OK entry_points=3 globals=3; Uniforms span=64
```

## 10. 限制与后续

- 图像阈值/Baseline 未冻结；不能宣告验收 PASS。
- `stroke-gpu-v1` 仍退役；新 GPU line image/benchmark profile 尚未接入统一 acceptance runner。
- `miter-limited-bevel` 的 Agg 口径差异需要审核记录，不能通过放宽容差掩盖。
- 显示 timing 受 Fifo/vsync 限制，且 demo 数据更新在 timing 区间外；只作观察。
- 无设备丢失恢复、自动缓存淘汰、多线 arena。
- 下一步：审核图像/性能证据，冻结新 profile、阈值、官方 Baseline 和 paired workload，再接入统一验收。

未 commit/push。
