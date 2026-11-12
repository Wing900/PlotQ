# GPU line Dash 专项报告（2026-11-11）

状态：**REVIEW_REQUIRED**。工程/语义 PASS；图像/性能 REVIEW_REQUIRED；资源 NOT_RUN。未冻结阈值、Baseline 或性能预算，不宣称 PASS。

证据目录：`output/2026-11-11/224729-gpu-line-dash-cache-proof/`

源码哈希：`833519c66d720062a0b506f059b96bd4081a3f52932061e6abb18cfcbe5a1a8f`；标准哈希：`f9acab0001cebba239725df3d8181f96bce9e9f4769c530ba6ce50ab32d639b4`。
缓存回归日志：`tmp/2026-11-11-dash-research/cache-regression-tests.log`（SHA-256 `4d3054d427c93ec7f02cf6b82df53dd8beea527433f465734a1d6d4a269b9a39`）。
标准：`acceptance/standards/gpu-line-dash-v1.json`
固定图像：52 帧，`tests/fixtures/gpu-line-dash-v1/`
测速规格：6 组，`tests/fixtures/gpu-line-dash-timing-v1/`

## 1. 范围

- 2D 线性/反向轴，opaque，MSAA4。
- `dash_pattern`、`dash_offset`、dash 独立 `cap`/`join`。
- Butt/Square/Round dash cap；Miter/Bevel/Round dash join；miter limit。
- NaN/Inf 断线、重复点、空/单点、多 run、多线。
- 平移、等比/非等比缩放、DPI、linewidth、奇数 pattern、零元素、零 gap、极短 dash。
- 不包含 Bezier、闭合路径、透明度、裁剪；实线保持独立快路径。

## 2. 实现与算法

- CPU：参数校验、point→px、奇偶 pattern 展开、interval/prefix 表、cache key、容量上界。
- GPU compute：`cs_scan` 按 run 做屏幕长度前缀和并按 period 取模；`cs_tessellate` 每点切分 on 区间并写 body/cap/join 三角形；`cs_finalize` 写 indirect draw args。
- 相位存储为 modulo period，长路径不累积 f32 绝对长度；非等比缩放使用 `(dx*sx, dy*sy)` 逐段长度。
- Dash 与实线资源分离：实线不创建 dash buffer，不执行 scan/tessellate。
- 主要文件：`src-core/gx-engine/src/render/line/dash/{mod.rs,resources.rs,dash.wgsl,dash_render.wgsl}`。

## 3. 本轮发现并修复的问题

1. **负 offset 语义错误**：Matplotlib `_get_dash_pattern` 先做正模，`-2 % 9 = 7`；原先 GX 使用 `abs()`，等同 `+2`。已改为 `rem_euclid`，新增回归测试。
2. **奇数 pattern 顶点上界低估**：`[5,3,1]` 每个周期有 3 个 on 区间，原上界只按 1 个计，尾部被容量 guard 截断。已把 body 与 cap 计数拆开，并补单元测试。
3. **垂直 cap 丢失**：shader 用 `dir.x == 0.0` 判断无效方向，竖直方向被误判，Square/Round cap 消失。改为检查方向长度。
4. **垂直 join 丢失**：`emit_join` 同样用 `u_dir.x == 0.0`，竖直折线的 join 全部跳过。已修复并补垂直 V 用例。
5. **body 三角形重复**：`emit_quad` 第一个三角形发射两次，几何不变但浪费顶点。已删除重复。
6. **cap 变化触发全量重扫**：cap/join 增大顶点上界时，原实现重建全部 dash buffer 并重扫 phase。已拆出 vertex-only 增长，保留 cumdist/scan bind group。
7. **P1 奇数 pattern offset 错位**：Matplotlib 按原始 pattern 总和归一化 offset；GX 先复制 pattern，再按双倍周期归一化，`[5,3,1]` + offset 9 被保留为 9。已保存原始周期，只对 offset 使用原始周期正模；渲染仍使用复制后的 intervals。补 `offset=9`、`offset=10` 单测与固定图像。
8. **P1 连续 prepare 丢失计算**：`update` 在 `encode_compute` 之前写 resident key，第二次相同 prepare 会清掉尚未编码的 scan/tessellate。已拆为 resident/pending key，只在 `encode_compute` 成功后提交 resident；补纯状态测试和 `#[ignore]` 的真实 DX12 双 prepare 回归。
9. **P1 多短 run 容量低估**：原上界用总长度除 period，漏掉每个 run 重启相位的成本。已改为按最小正 interval 推导相位片段上界，并加 `run_count` 与 `point_count`；body 与 cap 分开计。100 个 15 px run / 4800 body 顶点的回归通过。
10. **P1 prepare 破坏已缓存绘制**：已绘制 A → prepare B（仅 offset）→ prepare A 时，B 在 prepare 阶段清零 counter/indirect args；A 命中 resident 缓存跳过计算，导致 args 为 0、图像消失。已把 counter/args 清零移入 `encode_compute` 的同一 encoder，放在 tessellate 之前；prepare 只更新 pattern/uniform/key，不触碰 GPU 绘制状态。新增 pattern resident key，避免 B 的 pattern 与 A 的缓存几何错配。

## 4. 图像验证

52 个固定帧全部完成 Agg 3.11.2 对照，`hard_failures=0`。

- 最大全图 MAE：0.3318 / 255
- 最大全图 RMSE：5.1367
- 最大单通道差：187
- 最大前景像素差：396（`zero-gap-v-square`，6236 vs 5840）
- Round cap/join 的墨水质量比约 0.956–0.986；同场景实线约 0.957–0.988。差异主要来自 MSAA4 与 Agg AA。

覆盖：水平、垂直、斜线、V 形折线；Butt/Square/Round cap；Miter/Bevel/Round join；跨角 dash、dash 边界落在节点；offset 0/正/负/跨周期；奇数 pattern 含 offset=9；`[0,3]`、`[6,0]`；100 个短 run；空/单点/重复点/NaN/Inf；极短 dash；反向轴、DPI、非等比缩放、多线。

冻结图像中 `tiny-dash-butt` 使用 `0.05pt` on。`0.001pt` Butt 在 Agg 上为空图，GX MSAA4 会因采样格点产生 1 px 灰列；该亚像素量化边界保留为 REVIEW_REQUIRED，不进入冻结 profile。

## 5. 缓存实测

同一进程、同一 line，逐帧改变条件后的 GPU 统计。counter/args 清零已移入 encoder；prepare 阶段不再上传它们：

| 变化 | dash scan points | tessellations | buffer creations |
|---|---:|---:|---:|
| 仅平移 | 0 | 0 | 0 |
| 缩放 | 2 | 1 | 0 |
| offset 改变 | 0 | 1 | 0 |
| cap 改变 | 0 | 1 | 1（仅 vertex buffer） |
| linewidth 改变 | 2 | 1 | 1 |
| DPI 改变 | 2 | 1 | 0 |
| 数据 revision 改变 | 2 | 1 | 0 |

平移帧的点上传与 run-id 上传均为 0，仅 uniform 上传；静态帧 dash 上传为 0。prepare 的 `dash_upload_bytes` 现在只含 pattern/uniform（以及数据变化时的 run ranges），counter/args 不在其中。

## 6. 性能

主端点：`update_and_draw_to_render_target_completion`，GX 等待该次 submission；无 CPU 像素读回、无窗口 present/vsync。Agg 为锁定 3.11.2 `canvas.draw()`。5 轮交替顺序，200 个样本/工作负载。

### Dash vs Agg（最新统一运行，聚合 p50）

| 工作负载 | Agg p50 (ms) | GX p50 (ms) | 比值 |
|---|---:|---:|---:|
| small-static | 0.854 | 0.863 | 0.99x |
| small-pan | 1.079 | 0.933 | 1.16x |
| small-update | 0.933 | 2.256 | 0.41x |
| dense-static | 2.822 | 0.938 | 3.01x |
| dense-pan | 3.098 | 1.708 | 1.81x |
| dense-update | 3.018 | 3.803 | 0.79x |

运行间噪声明显；统一 runner 的逐轮最低 p50 比值见 acceptance 详情。预算未冻结，状态保持 REVIEW_REQUIRED。

### GX Dash vs GX Solid（同场景、不同图像，仅功能成本）

5 轮，GX 对 GX：

| 工作负载 | Dash p50 (ms) | Solid p50 (ms) | Dash/Solid |
|---|---:|---:|---:|
| static-128 | 1.048 | 0.734 | 1.43x |
| pan-128 | 1.179 | 0.970 | 1.22x |
| update-128 | 2.293 | 1.184 | 1.94x |
| static-16384 | 1.860 | 1.924 | 0.97x |
| pan-16384 | 1.230 | 1.028 | 1.20x |
| update-16384 | 4.066 | 2.271 | 1.79x |

直接 GX/GX 对比也受机器噪声影响；dense static 曾接近持平，其余场景 Dash 成本仍高于 Solid，主要来自 scan/tessellate/finalize 三次 compute dispatch 与 submission 等待。该慢点必须保留在报告中，不能用静态成绩替代。

### Scan 粒度诊断（非正式端点）

同一 16384 点、单 line、单 indirect draw、pattern `[6,3]`、Butt/Miter，update 每帧改数据；GPU timestamp 覆盖 compute + render：

| run 数 | points/run | update GPU p50 (ms) | update total p50 (ms) |
|---:|---:|---:|---:|
| 1 | 16384 | 3.180 | 5.315 |
| 4 | 4096 | 2.285 | 4.435 |
| 16 | 1024 | 2.141 | 4.273 |
| 32 | 512 | 2.118 | 4.210 |
| 64 | 256 | 2.079 | 4.289 |
| 1 | 16384 | static 1.643 | static 2.632 |

run 数增加后 update GPU 时间下降约 1.1 ms，static 基本不变；这支持“长 run 单 workgroup 串行 scan”是瓶颈之一。该实验改变了 run 边界与 dash 重启，结果只作诊断，不作为正式预算；多 workgroup scan 改造尚未实施。原始样本：`tmp/2026-11-11-dash-research/scan-probe2/`；probe：`experiments/2026-11-11-gpu-line/src/bin/dash_scan_probe.rs`。

## 7. 资源与限制

- 峰值 RSS 约 124–131 MB。
- 顶点容量上界按最小正 interval 推导相位片段，再加 run 重启与点分割；body 与 cap 分开计。dense 16384 点 Round 上界约 55 万顶点；100 个短 run 的静态示例上界 12006，实际 body 4800。
- 资源生命周期 runner 未实现，统一验收固定 NOT_RUN。
- 未实现 `lines.scale_dashes=False` 的 classic 模式；当前锁定默认 True。
- pattern 偶数化后超过 16 个 interval 返回 typed error；不静默截断。
- 0.001pt Butt 极小 dash 的 MSAA 亚像素灰列列为已知限制。

### P1 专项验证

- `odd-pattern-offset-9`：GX 与 Agg 前景像素 442/442，bbox 均为 `[100,239,537,241]`，MAE 0.0863。
- `short-runs-butt`：GX 与 Agg 前景像素 1600/1600，bbox 均为 `[10,81,25,479]`，MAE 0.3125；容量上界 12006，实际 body 4800。
- 双 prepare GPU 回归：`cargo test --release --locked -p matplotlib-gx-core --features gpu --lib render::offscreen::draw::tests::dash_ -- --ignored` → 5 passed（真实 DX12 绘制，逐字节对比直接绘制）。
- 覆盖：首次双 prepare；A→B→A offset；A→B→A pattern；A→B→A cap 扩容；A→B→C pattern+cap。A→B→A offset/pattern 断言 `dash_tessellations=0`，图像仍等于直接绘制 A。
- 状态机回归：`repeated_prepare_keeps_unencoded_compute_resident` 通过。

| 回归 | 逐字节结果 | 关键状态断言 |
|---|---|---|
| 首次双 prepare | 76800 B, diff 0, 522 ink, FNV `09d319fa491c93b5` | `tess=1, scan=2` |
| A→B→A offset | 76800 B, diff 0, 522 ink, FNV `09d319fa491c93b5` | `tess=0, scan=0` |
| A→B→A pattern | 76800 B, diff 0, 522 ink, FNV `09d319fa491c93b5` | `tess=0` |
| A→B→A cap 扩容 | 76800 B, diff 0, 522 ink, FNV `09d319fa491c93b5` | B `buffer_creations>0`; A `tess>=1` |
| A→B→C pattern+cap | 76800 B, diff 0, 932 ink, FNV `9d447fbe668a444d` | C `tess>=1` |

`diff=0` 是测试内的逐字节相等断言，同时要求图像非空；A→B→A 三组的 FNV 与直接绘制 A 相同。日志：`tmp/2026-11-11-dash-research/cache-regression-tests.log`。

## 8. 复现命令

```powershell
cargo accept plan --standard acceptance/standards/gpu-line-dash-v1.json
cargo accept run --standard acceptance/standards/gpu-line-dash-v1.json `
  --output '<new-dir>' --execute-tests --execute-images --execute-benchmarks
```

单元/契约：

```powershell
cargo test --release --locked -p matplotlib-gx-core --features gpu --lib
cargo test --release --locked -p matplotlib-gx-core --features gpu --test gpu_line_contract
```

## 9. 状态

- 工程：PASS
- 语义：PASS
- 图像：REVIEW_REQUIRED（无硬失败；阈值/Baseline/SSIM 未冻结）
- 资源：NOT_RUN（runner 未实现）
- 性能：REVIEW_REQUIRED（Baseline/预算未冻结；small-update 与部分 update 场景慢于 Agg）

没有 commit、push 或清理其他助手文件。
