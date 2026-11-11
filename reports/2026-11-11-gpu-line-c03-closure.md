# GPU line C03 基础版收尾验证

日期：2026-11-11
基础版提交：`a6990b4`（元数据/报告）+ `fd691dd`（canonical hash 工具修复）；交接文档提交见最终交付消息
最终完整运行：`output/2026-11-11/152403-accept-gpu-line-c03-canonical/`
最终只读 evaluate（最终 HEAD / producer 根）：`output/2026-11-11/153552-accept-gpu-line-c03-final-head-producer-evaluate/`
canonical 同源复验：`output/2026-11-11/152837-accept-gpu-line-c03-canonical-evaluate/`

## 0. 状态分开记录

| 项目 | 状态 | 说明 |
|---|---|---|
| C03 基础版实现 | **完成（声明范围）** | 2D、线性/反向轴、opaque、Butt、Miter/Bevel、断线、重复点、数据/视图更新、现有精度范围、Surface/离屏 |
| 本轮验证执行 | **完成** | plan、测试、真实 GPU 图像、Agg 对照、六组配对测速、evaluate |
| 图像审批 | **未完成** | 无批准 Baseline、冻结阈值、负例校准、SSIM；保持 `REVIEW_REQUIRED` |
| 资源闸门 | **NOT_RUN** | 生命周期/预算 runner 未实现；未伪造 PASS |
| 统一验收 | **REVIEW_REQUIRED（exit 2）** | 工程/语义 PASS；图像/性能待审；资源未运行 |
| 矩形绘图区裁剪 | **未实现** | 按本轮范围归入 C04，记录缺口，不宣称整个 C03/C04 完成 |
| Round | **未实现** | 另一位助手负责；本轮不修改 Round 能力 |

结论：**C03 基础版已达到可继续开发的固定状态，但未达到统一验收 PASS。** 本轮未发现声明范围内的实质性产品缺陷；修复的是验收工具的身份元数据缺陷。

## 1. 范围

本轮覆盖：

- 2D 线性/反向轴；
- opaque 实线；
- Butt cap；
- Miter/Bevel join；
- NaN/Inf 断线；
- 空/单点/重复点；
- point 宽度、DPI、当前 anchor/local 精度范围；
- 数据 Revision 更新与视图更新；
- Surface/离屏输出；
- 真实 GPU、官方 Agg 对照、配对测速。

明确排除：

- 矩形绘图区裁剪（C04）；
- Round cap/join；
- dash、半透明、曲线、CPU/lyon fallback；
- 完整资源系统扩建；
- 统一验收 PASS 的伪造或阈值自批。

## 2. 最终运行与身份

### Plan

```text
output/2026-11-11/150025-gpu-line-c03-plan/plan.log
```

结果：

```text
CONFIG_VALID; NOT_AN_ACCEPTANCE_RESULT
required_gates=[Engineering, Semantics, Image, Resources, Performance]
execution=NONE
```

`plan` 退出 0 仅说明标准/固定输入有效，没有执行验收。

### 最终完整 run

命令：

```powershell
cargo accept run --standard acceptance/standards/gpu-line-v1.json `
  --output output/2026-11-11/152403-accept-gpu-line-c03-canonical `
  --execute-tests --execute-images --execute-benchmarks
```

结果：

```text
exit 2
overall REVIEW_REQUIRED
standard_sha256  a81a86847670f100511eb491e1458d5bf595203c121d542c4b18e39716b622eb
source_sha256    77d852edc8fcf694c18f78897d629d72972c0bde61eeec26f2dbd4c3b7006aad
```

`gx-run-receipt.json` 记录 **73 条固定命令全部 exit 0、complete=true**。CLI 在聚合状态为 `REVIEW_REQUIRED` 时按约定返回 2，cargo 将其显示为“process didn't exit successfully”；这不是测试、图像或测速命令失败。

### 只读 evaluate

```powershell
cargo accept evaluate --standard acceptance/standards/gpu-line-v1.json `
  --evidence output/2026-11-11/152403-accept-gpu-line-c03-canonical `
  --output output/2026-11-11/153552-accept-gpu-line-c03-final-head-producer-evaluate
```

结果：`REVIEW_REQUIRED`（exit 2），工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN。
`evidence_source`：

```text
current_source_sha256   77d852...
producer_source_sha256  77d852...
same_source_runner_receipt true
image_source_relation   same_source_content
```

### 运行历史与失败区分

| 目录 | exit | 性质 |
|---|---:|---|
| `output/2026-11-11/150044-accept-gpu-line-c03` | 64 | 输出目录被预建，工具按设计拒绝覆盖；未执行检查 |
| `output/2026-11-11/150050-accept-gpu-line-c03` | 2 | 修复根身份元数据前的完整运行；保留，不作为最终证据 |
| `output/2026-11-11/150452-accept-gpu-line-c03-final` | 2 | canonical hash 修复前的完整运行；保留，不作为最终证据 |
| `output/2026-11-11/151230-accept-gpu-line-c03-evaluate-postcommit` | 1 | 与另一助手未提交 v2 改动并发，源码身份变化导致性能闸门 FAIL；不是产品结果 |
| `output/2026-11-11/152403-accept-gpu-line-c03-canonical` | 2 | canonical hash 修复后的最终完整运行；`REVIEW_REQUIRED` |
| `output/2026-11-11/152837-accept-gpu-line-c03-canonical-evaluate` | 2 | canonical 源码的干净 checkout 复验；`REVIEW_REQUIRED` |
| `output/2026-11-11/153500-accept-gpu-line-c03-final-head-evaluate` | 1 | 从不同 checkout 根 evaluate；receipt 绝对路径不匹配，`FAIL`，不是源码/标准失败 |
| `output/2026-11-11/153552-accept-gpu-line-c03-final-head-producer-evaluate` | 2 | 最终 HEAD、producer 根复验；`REVIEW_REQUIRED` |

`150050`、`150452`、`152403` 的候选/参考/差异 PNG 逐文件哈希一致；最终运行只修正了根 `baseline-identity.json` 的 `case` 元数据和 source/standard 哈希口径。两轮修复都改变源码身份，所以最终使用新目录重跑并绑定 `77d852...`。

## 3. 五闸门

| 闸门 | 状态 | 证据 |
|---|---|---|
| Engineering | **PASS** | fmt、核心默认/GPU 构建、核心与验收工具严格 lint；命令、日志、源码/标准哈希一致 |
| Semantics | **PASS** | 核心 45/45、验收工具 17/17；receipt 绑定最终源码 |
| Image | **REVIEW_REQUIRED** | 23 帧重算，无硬失败；Baseline/阈值/负例/SSIM 未批准 |
| Resources | **NOT_RUN** | 资源 runner 未实现；未用历史自述替代 |
| Performance | **REVIEW_REQUIRED** | 六组五轮配对完成；速度/尾延迟/内存预算未冻结 |

聚合：

```text
FAIL not present
REVIEW_REQUIRED present (image, performance)
NOT_RUN present (resources)
overall REVIEW_REQUIRED
```

## 4. 构建、测试与静态检查

最终源码上的复验：

```text
cargo fmt --all -- --check                         PASS
cargo build --workspace --locked                   PASS
cargo build -p matplotlib-gx-core --lib --locked   PASS
cargo build -p matplotlib-gx-core --lib --features gpu --locked PASS
cargo clippy --workspace --all-targets --locked -- -D warnings PASS
cargo clippy -p matplotlib-gx-core --all-targets --features gpu --locked -- -D warnings PASS
cargo test --workspace --all-features --locked     PASS
Naga line.wgsl                                     WGSL_OK entry_points=3 globals=3
git diff --check                                   PASS
```

测试分布：

```text
gx-acceptance lib             7 passed
acceptance_contract          10 passed
core lib                      3 passed
axis_ticks_contract          24 passed
gpu_line_contract            10 passed
line2d_contract               8 passed
                             ---------
workspace total              62 passed, 0 failed
```

缓存/旧计划契约：

- `LinePreparer` 绑定 `LineId`，不同线相同 Revision 不复用；
- `LineFramePlan` 携带 `frame_id`，旧计划返回 `StaleFramePlan`；
- `remove_line` / `clear` 推进代号；
- 对应测试 `preparer_identity_change_does_not_reuse_another_line`、`stale_frame_plan_is_rejected`、`frame_plan_carries_generation_id` 通过。

`view-update` 第二帧工作量：

```text
data_point_scans    0
point_upload_bytes  0
run_id_upload_bytes 0
uniform_upload_bytes 64
buffer_creations    0
```

`data-update` 第二帧按数据更新预期扫描/上传 2 点。
`resize` 第二帧由验证器重建 `OffscreenRenderer`，所以报告 1 次 buffer 创建和重新上传；这是验证器/target 生命周期现状，**不能**写成 resize 零上传。产品是否跨 target 保留 line 资源属于后续 C04/资源任务。

## 5. 图像结果

最终运行：

```text
23 frames
hard_failures = []
all 23 candidate/reference shapes are 640x480 or 400x300 RGBA
```

硬不变量：

- `empty` / `single`：前景 0/0，空白；
- `nan-break` gap ROI：前景 0/0；
- `inf-break` gap ROI：前景 0/0；
- 多线颜色/顺序/交点结构一致；
- 数据更新两帧均与对应官方帧一致；
- 视图更新、反向轴、Resize 形状一致；
- 水平线两端 cap 前景计数与 bbox 一致；
- 除 `miter-limited-bevel` 外，前景 bbox 最大差 1 px；`miter-limited-bevel` 差 8 px，属于已知 miter-limit 口径差异。

完整表格（MAE/RMSE/max 为整图 RGB；bbox 为前景包围盒最大坐标差；FG 为参考/候选前景像素）：

| case/frame | MAE | RMSE | max | bbox px | FG ref/cand |
|---|---:|---:|---:|---:|---:|
| data-update/frame-0 | 0.0433 | 0.7506 | 13 | 0 | 5120/5120 |
| data-update/frame-1 | 0.0433 | 0.7506 | 13 | 0 | 5120/5120 |
| diagonal/frame-0 | 0.2129 | 3.8754 | 96 | 1 | 6156/5894 |
| duplicate-points/frame-0 | 0.0433 | 0.7506 | 13 | 0 | 5120/5120 |
| empty/frame-0 | 0.0000 | 0.0000 | 0 | 0 | 0/0 |
| foldback/frame-0 | 0.1400 | 2.8000 | 56 | 0 | 3840/3840 |
| horizontal/frame-0 | 0.0433 | 0.7506 | 13 | 0 | 5120/5120 |
| inf-break/frame-0 | 0.0325 | 0.6500 | 13 | 0 | 3840/3840 |
| large-offset/frame-0 | 0.1581 | 2.9341 | 93 | 0 | 2863/2625 |
| miter-limited-bevel/frame-0 | 0.2372 | 4.5098 | 255 | 8 | 6600/6306 |
| multi-line/frame-0 | 0.4382 | 5.1162 | 96 | 1 | 16918/16160 |
| nan-break/frame-0 | 0.0325 | 0.6500 | 13 | 0 | 3840/3840 |
| resize/frame-0 | 0.1603 | 3.3631 | 96 | 1 | 4620/4422 |
| resize/frame-1 | 0.2588 | 4.2749 | 96 | 1 | 2892/2766 |
| reverse-x/frame-0 | 0.1804 | 3.5990 | 124 | 0 | 5576/5252 |
| reverse-y/frame-0 | 0.0873 | 1.7409 | 60 | 0 | 4998/4998 |
| right-angle-bevel/frame-0 | 0.2292 | 4.1152 | 88 | 0 | 5745/5745 |
| right-angle-miter/frame-0 | 0.2312 | 4.1364 | 88 | 0 | 5760/5760 |
| sharp-miter/frame-0 | 0.2117 | 3.7883 | 131 | 0 | 6600/6343 |
| single/frame-0 | 0.0000 | 0.0000 | 0 | 0 | 0/0 |
| vertical/frame-0 | 0.0325 | 0.6500 | 13 | 0 | 3840/3840 |
| view-update/frame-0 | 0.1577 | 3.2863 | 96 | 1 | 4620/4327 |
| view-update/frame-1 | 0.2803 | 4.5539 | 121 | 0 | 8176/7790 |

可提交审核的差异：

1. **MSAA4 对 Agg AA 的边缘覆盖差**：绝大多数帧只出现在线边 1–2 px；MAE 0.03–0.44，RMSE 0.65–5.12，max 13–131。水平/垂直线宽、Butt 两端、Bevel/Miter 主体、断线 gap 和多线结构均一致。
2. **`miter-limited-bevel` 语义差**：GX 在 `miter_limit=1.2` 时按限制退化为 Bevel；Matplotlib `Line2D` 不暴露 stroke miter-limit，官方 Agg 仍输出 miter 尖端。表现为拐点 bbox 差 8 px、max 255。该帧保留显式审核，不能靠放宽容差消除。
3. **候选前景像素略少**：`diagonal`、`large-offset`、`sharp-miter`、`multi-line`、`reverse-x`、`resize`、`view-update` 的候选前景数少于 Agg，差异集中在斜边/拐角覆盖率；bbox 与结构未发现缺失线段、错误桥接或错位。

当前没有批准 Baseline、阈值、负例校准和 SSIM，图像闸门不得 PASS。
可审证据：

```text
output/2026-11-11/152403-accept-gpu-line-c03-canonical/images/summary.md
output/2026-11-11/152403-accept-gpu-line-c03-canonical/inspection/contact-1.png
output/2026-11-11/152403-accept-gpu-line-c03-canonical/inspection/contact-2.png
output/2026-11-11/152403-accept-gpu-line-c03-canonical/inspection/roi-*.png
```

## 6. 性能

协议：`gpu-line-v1`，六组，10 帧预热、40 帧测量、每组五轮；baseline-first / candidate-first 交替；同机串行。端点为 `update_and_draw_to_completion`：

```text
GX:  normal draw + explicit CPU-readable RGBA readback
Agg: draw + RGBA copy
```

不包含窗口显示；没有 GPU timestamp 探针；不能把这里的数字当成无读回窗口性能。

最终运行（p50 为各轮 p50 的中位数；速度/尾延迟取五轮最差值）：

| workload | Agg p50 ms | GX p50 ms | 最低 p50 提速 | 最差 p95 变化 | 峰值 RSS |
|---|---:|---:|---:|---:|---:|
| small-static | 1.312 | 0.906 | 1.0831× | +272.37% | 116,355,072 B |
| small-pan | 1.493 | 1.237 | 1.1182× | +192.11% | 115,302,400 B |
| small-update | 1.422 | 1.611 | 0.7442× | +250.16% | 115,290,112 B |
| dense-static | 4.045 | 1.058 | 3.4339× | -2.90% | 118,308,864 B |
| dense-pan | 4.240 | 1.369 | 3.0035× | -3.01% | 118,681,600 B |
| dense-update | 4.153 | 1.857 | 2.1084× | +14.15% | 119,287,808 B |

工作量（每帧）：

| workload | 扫描点 | 点上传 | run-id 上传 | buffer 创建 | 顶点 | draw |
|---|---:|---:|---:|---:|---:|---:|
| small static/pan | 0 | 0 | 0 | 0 | 1,536 | 2 |
| small update | 128 | 1,024 B | 512 B | 0 | 1,536 | 2 |
| dense static/pan | 0 | 0 | 0 | 0 | 196,608 | 2 |
| dense update | 16,384 | 131,072 B | 65,536 B | 0 | 196,608 | 2 |

解释：

- 静态与视图更新在 warmup 后零全点扫描、零点/run-id 上传、零 buffer 创建；
- 全量更新按设计扫描/上传全部点；
- 12N 顶点、2 draw/run 与实现声明一致；
- dense 组 p50 有 2.11–3.43× 提升，p95 变化为 -3% 到 +14%；small 组 p50 在 0.74–1.12× 区间，p95 退化 192–272%。这是一组不稳定的离屏读回尾延迟数据，不能据此宣称整体加速；
- 峰值 RSS 约 115–119 MB；
- 阈值、小图 p95 上限、内存预算和 Baseline 均未冻结，性能闸门保持 `REVIEW_REQUIRED`。

## 7. 修复与工具缺陷

- 修复 `experiments/2026-11-11-gpu-line/validation/official_agg_validation.py` 的根身份 case：
  - 旧：`directory.parent.parent.name`，所有帧写成 `"cases"`；
  - 新：`directory.parent.name`，最终 23 帧正确对应 20 个 case。
- 修复 acceptance 工具的源码/标准身份哈希：源码和标准文本在哈希前做 Git 风格 CRLF→LF 规范化；输入 fixture、图像、日志仍按原始字节哈希。这样 Windows CRLF 工作区与 LF checkout 得到同一 `source_sha256` / `standard_sha256`。
- 最终运行 `152403` 的参考/候选/差异 PNG 与 `150452`、`150050` 逐文件哈希一致；两轮修复分别只改证据身份元数据和哈希口径，不改产品渲染。
- 预建输出目录 `150044` 被工具以 exit 64 拒绝，未执行检查；这是防覆盖保护，不属于验收失败。
- `151230` 的 post-commit evaluate 与另一助手未提交的 v2/render-completion 改动并发，`receipt()` 重算源码时看到变化，性能闸门报 FAIL；该目录保留为并发失败证据，不作为最终结论。
- `153500` 从另一个 checkout 根 evaluate 时，receipt 里的 `generate-images` / benchmark 命令仍带 producer 绝对路径，路径一致性检查报 `missing`；源码/标准哈希实际相同。最终在 producer 根、最终 HEAD 的 `153552` 复验为 `REVIEW_REQUIRED`。跨 checkout 根的命令路径可移植性仍是工具限制。
- 未发现声明范围内的产品渲染缺陷；未通过改官方图、删场景或放宽阈值求通过。

## 8. 待批准与后续

标准待批准：

1. 冻结图像 Baseline、阈值、负例校准和 SSIM；当前 `baseline_manifest=null`、`thresholds_calibrated=false`。
2. 实现资源生命周期/预算 runner；当前 Resources 必须保持 NOT_RUN。
3. 为 small 组 p95 的毫秒级尾延迟做归因，冻结小图 p95 上限、目标图提速和峰值 RSS 预算。
4. 审核 `miter-limited-bevel` 的 Agg 口径差异并记录批准/排除理由。

后续任务：

- **C04**：矩形绘图区裁剪（矩形 clip 语义、scissor/边界测试、与 Agg clipbox 对照）；本轮未实现。
- **Round 助手**：Round cap/join；当前 `LineCapabilities::CURRENT` 和 `LineAppearance::validate` 明确拒绝 Round。
- C04/资源：Resize 时保留 line 资源，避免验证器重建 renderer 导致冷上传；本轮只记录现状。

## 9. Round 接口交接

当前公开接口：

```rust
LineRenderer::new(device, format, sample_count)
LineRenderer::prepare_frame(device, queue, target, requests)
LineRenderer::encode(&existing_pass, &plan)
LineRenderer::validate_plan(&plan)
LineRenderer::remove_line(id)
LineRenderer::clear()
```

请求/样式：

```rust
LineRenderRequest { line, view, appearance }
LineAppearance { cap, join, miter_limit }
```

约束：

- `LineAppearance::validate` 当前拒绝 `cap != Butt` 和 `join == Round`；
- `line.wgsl` 的 `cap_mode` 当前固定 0；`join_mode` 0=Miter、1=Bevel；
- 每条 run 两条 strip，每节点 6 虚拟顶点；Round 需要额外几何/片元形状，不要恢复 CPU 三角化；
- `LineFramePlan` 的 `frame_id`、LineId 缓存、重复 ID 拒绝和 `StaleFramePlan` 必须保留；
- Round 实现后需要更新 `LineCapabilities::CURRENT`、shader 分支、`tests/unit/gpu_line.rs`、`rejections.rs` 的 Round 期望，以及 `gpu-line-v1` 的场景/标准范围；
- 当前图像阈值/Baseline 未冻结，Round 不能直接继承为 accepted；需要新的审核范围和证据。

## 10. 提交与证据

本任务提交只包含：

- `experiments/2026-11-11-gpu-line/validation/official_agg_validation.py` 身份元数据修复；
- 本报告及当前入口文档更新。

不包含 `output/`、`tmp/`、`.venv-baseline/`、缓存或同级参考仓库。
最终证据绑定：

```text
source_sha256    77d852edc8fcf694c18f78897d629d72972c0bde61eeec26f2dbd4c3b7006aad
standard_sha256  a81a86847670f100511eb491e1458d5bf595203c121d542c4b18e39716b622eb
baseline_sha256  692a2b56a821adaeb3406691595ab3416d7ec6a9a81a496f7e2129cd4b99dea4
environment_sha256 ac2d1e30f60adac4d6dd431ea02ba10abc484584e730e25a8a5becc2b1a71627
```

最终结论：**C03 基础版实现和验证已收尾，可继续开发；图像审批、资源闸门、性能预算和统一验收 PASS 仍未完成。**
