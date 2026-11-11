# GPU line 主性能端点改为绘制完成（无像素读回）

日期：2026-11-11。状态：**REVIEW_REQUIRED**（exit 2）。本任务把主性能端点从“CPU 可读 RGBA”改为“更新到 render target 绘制实际完成”，保留 `gpu-line-v1` 作为历史导出/读回 profile（仍可显式执行历史复验），新增 `gpu-line-v2` 承担主性能判定。未 commit。

## 1. 端点

新端点 ID：

```text
update_and_draw_to_render_target_completion
```

| 侧 | 计时范围 | 停止点 |
|---|---|---|
| 官方 Matplotlib 3.11.2 / Agg | 数据或视图更新开始 | `canvas.draw()` 返回；不调用 `buffer_rgba()`/`bytes()` |
| GX GPU line | 数据或视图更新开始 | `draw_line()` 提交后，等待该次 `SubmissionIndex` 的 `Device::poll` 完成 |

不包含：进程启动、设备/管线初始化、输入生成、预热、PNG 编码、磁盘 I/O、窗口 acquire/present/vsync。

CPU 等待通知的墙钟时间计入端点。该数字既不是纯 GPU kernel 时间，也不是实际上屏延迟。

## 2. 完成等待机制

使用 wgpu 30.0.1 正式 API：

```rust
device.poll(wgpu::PollType::Wait {
    submission_index: Some(submission),
    timeout: Some(Duration::from_secs(10)),
})
```

- `submission` 是本次 `Queue::submit(encoder.finish())` 返回的索引。
- 只接受 `PollStatus::WaitSucceeded` 或 `QueueEmpty`；其他状态返回 `RenderError::Poll`。
- `PollError::Timeout` 等错误同样映射为 `RenderError::Poll`，不会记作有效样本。
- 没有 `copy_texture_to_buffer`、`map_async` 或像素复制。

产品 API：`OffscreenRenderer::wait_for_last_draw(timeout)`。旧诊断等待路径改为复用该实现，避免两套完成语义。

## 3. 样本隔离

- `gpu-line-v1` 保留并可显式执行，端点仍是 `update_and_draw_to_completion`，包含 CPU RGBA 读回；它不承担主性能判定，历史证据不迁移、不重解释。
- `gpu-line-v2` 使用新端点，是主性能 profile。图像对照仍按需读回 PNG。
- 新标准 `input_sha256` 覆盖旧端点、读回字段或端点为旧值的 raw 记录。
- `validate_raw` 对新端点要求：
  - baseline/candidate 的 `endpoint` 等于新值；
  - 顶层与每帧 `pixel_readback_bytes == 0`、`readback_calls == 0`；
  - 旧端点样本直接拒绝。
- 单元回归覆盖：旧端点不能进入新判定、读回计数非零拒绝、缺少样本拒绝、完成状态只有 `WaitSucceeded/QueueEmpty` 才成功、poll 超时是 typed error。

## 4. 验证

最终干净运行：

```text
output/2026-11-11/153036-accept-gpu-line-v2-clean/
```

只读复验：

```text
output/2026-11-11/153405-accept-gpu-line-v2-clean-evaluate/
```

身份：

```text
standard_sha256  452093a5d66c52573ee3e195aec6a60bafe0709da04adfa393844f21a89bc2eb
source_sha256    14733fe949b645b09ab9c81d00cbf777ce61280b7d9612bd0b8e50a4c104c677
```

五闸门：

| 闸门 | 状态 | 说明 |
|---|---|---|
| Engineering | PASS | fmt、workspace/GPU 构建、严格 Clippy 与 receipt 身份一致 |
| Semantics | PASS | 核心 47/47、验收工具 19/19 |
| Image | REVIEW_REQUIRED | 23 帧无硬失败；阈值/Baseline/SSIM 未批准 |
| Resources | NOT_RUN | 资源 runner 未实现 |
| Performance | REVIEW_REQUIRED | 六组五轮完成；预算未冻结 |

提交前检查：

```text
cargo fmt --all -- --check
cargo build --workspace --locked
cargo build -p matplotlib-gx-core --features gpu --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p matplotlib-gx-core --features gpu --all-targets --locked -- -D warnings
cargo test --workspace --all-features --locked
```

结果全部通过；workspace 全 feature 测试 **66/66**。日志见运行目录 `post-run-checks.log`。

## 5. 原始样本检查

60 个 paired raw 文件全部记录新端点：

```text
endpoint = update_and_draw_to_render_target_completion
pixel_readback_bytes = 0
readback_calls = 0
```

候选每帧工作计数：

- static/pan：`data_point_scans=0`、`point_upload_bytes=0`、`run_id_upload_bytes=0`、`buffer_creations=0`。
- small：1536 顶点、2 draw/run。
- dense：196608 顶点、2 draw/run。
- update：small 扫描 128 点、上传 1024+512 B；dense 扫描 16384 点、上传 131072+65536 B。

## 6. 配对测速（干净运行）

端点：更新开始 → 绘制完成。640×480、100 DPI、2pt、Butt/Bevel、GX MSAA4；五轮、40 帧/轮、10 帧预热，交替顺序串行。

| 场景 | 最低 p50 比值（Agg/GX） | 最差 p95 变化（GX/Agg−1） | GX 峰值 RSS |
|---|---:|---:|---:|
| small-static | 1.9409× | +142.29% | 111,312,896 B |
| small-pan | 1.2182× | +128.88% | 111,316,992 B |
| small-update | 0.8383× | +505.25% | 111,546,368 B |
| dense-static | 4.2415× | −11.53% | 114,614,272 B |
| dense-pan | 3.9056× | +4.12% | 114,683,904 B |
| dense-update | 2.4339× | +30.18% | 115,359,744 B |

解释：

- dense 典型帧 p50 为 2.43–4.24×，dense-static p95 也改善 11.53%。
- small-static/pan 的 p50 有 1.22–1.94×，但 small-update p50 仍慢。
- small 的 p95 仍显著退化，clean run 范围为 +128.88% 到 +505.25%；慢帧问题仍存在。
- dense-update 的 p95 仍退化 30.18%。
- 峰值 RSS 约 111–115 MB，未冻结预算。

运行中出现了另一个 C03 canonical 测速进程（15:24–15:28），与本轮 `152725` 重叠。该轮原始数据保留为无效争用证据，不进入本报告结论，也不删除。`153036` 是 GPU 空闲后重跑的干净结果；两轮不拼接、不择优。

## 7. 图像与限制

图像路径未改变：

- 23 帧，`hard_failures=[]`。
- `empty`/`single` 为空白；NaN/Inf gap ROI 前景为 0。
- `miter-limited-bevel` 仍是显式语义差异：GX 按 `miter_limit=1.2` 输出 bevel，官方 Agg 的 `Line2D` 不暴露该参数。
- 图像 Baseline/阈值/SSIM/负例校准未批准，保持 `REVIEW_REQUIRED`。

尚未解决：

1. 性能预算、Baseline identity、小图 p95 上限、峰值 RSS 预算未冻结。
2. small-update p50 与 small/dense 的 p95 慢帧仍需阶段归因。
3. 窗口 acquire/present/vsync 不在本端点内；该结果不能称为实际上屏延迟。
4. 资源 runner 未实现。
5. 新 profile 的阈值校准与人工审核未完成。

## 8. 文件边界

本任务修改：

- `src-core/gx-engine/src/render/offscreen/draw.rs`
- `src-core/gx-engine/src/render/diagnostics/mod.rs`
- `experiments/2026-11-11-gpu-line/src/bin/paired.rs`
- `experiments/2026-11-11-gpu-line/validation/paired_agg.py`
- `tools/gx-acceptance/src/{standard.rs,performance.rs,runner.rs,evidence.rs,lib.rs,main.rs}`
- `tools/gx-acceptance/src/gpu_line/{mod.rs,benchmark.rs,image.rs}`
- `tests/unit/acceptance.rs`
- 新增 `acceptance/standards/gpu-line-v2.json`
- README/docx/报告同步（见工作树）

其他助手的 C03 已提交工作与 `round-cap-join` 独立 worktree 未覆盖；`official_agg_validation.py` 的 C03 identity 修复保持原样。

本轮不 commit，等待集中审查。
