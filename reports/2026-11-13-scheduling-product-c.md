# 第三轮 C：产品独立验证（画质、测速、资源、可视化）

日期：2026-11-13
角色：C（独立验证最终产品）
起点：产品 HEAD `07631c9944717a4f14c964964088dc67147757ef`
状态：离屏采样、分析、可视化、资源采集、画质验证全部完成。Surface 深度路线仍被 A 的纹理 usage 缺失阻断。

## 0. 结论摘要

- 深度透明路线在产品上保留了数量级收益：同轮配对 `old-transparent-independent / depth-transparent-independent` 中位数 n500 9.73×（5.30–70.16）、n2000 39.48×（21.54–163.07）。
- 与 arena 组合后收益更高：`old-transparent-independent / depth-transparent-arena` 中位数 n500 11.02×（6.26–84.88）、n2000 46.16×（26.19–185.66）。
- arena 接入后 opaque 路线 1.15–1.33×（中位数），深度路线也受益于 arena：n5000 1.24×（1.17–1.36），小场景 0.93×（0.91–1.00）。
- arena 显著降低峰值 RSS：5000 artist 时约 1400 MiB → 340 MiB（4.1×），buffer 数 15000 → 6，bind group 5000 → 3。
- 旧透明路线在 5000 artist 全部 `rejected`（`composite plan exceeds 4096 artists`），8 轮共 32 次拒绝（筛选 12 + 确认 20）。
- 画质：arena 与独立资源路径在 7 个 workload 与 13 个探针上逐字节相同。深度路线与旧 composite 路线的差异全部位于 AA 边缘，量级随同像素重叠 artist 数增长：单 artist ≤ 1/255、2 artist 13/255、8 artist 58/255、2000 artist 最密处 85/255。机制为逐 sample 混合与旧 resolve-before-blend 的语义差，任务文档 §5.2 已声明该语义标签不同。
- Surface 深度路线当前 panic（`GX depth present bind group` 缺 `TEXTURE_BINDING`），已提交 `tmp/scheduling-product/shared/blocker-surface-depth-present-usage.md`，A 尚未修复。

## 1. 身份与构建

| 项 | 值 |
|---|---|
| 产品 HEAD | `07631c9944717a4f14c964964088dc67147757ef` |
| 采样时工作区树哈希 | `d64344bbcf6b9d0f1914545f96e9bfb76bc2351d77b6b45627d530d7f41caca8`（43 个文件） |
| `render/line/depth.rs` sha256 | `70d8b73b63e279fc19b47e5af580ac4af3049e56564ada71bc48d56f599a7a4c`（与 round-2 候选 A 相同） |
| `render/line/depth_fs.wgsl` sha256 | `875e47c63996131b645e41cb341b0faeec23e480054592b778be86863b2b9957`（与 round-2 候选 A 相同） |
| `render/depth/targets.rs` sha256 | `c57cd40244ec47c9c1ba482081d9b2a09c45f6d86ea14df233e821a42e8cdb77`（surface blocker 未修复） |
| 驱动构建 | `cargo build --release --features arena,depth --target-dir ../../output/build/scheduling-product/c-all`（3.10 s incremental） |
| 驱动二进制 | `output/build/scheduling-product/c-all/release/scheduling-product-verify.exe` |
| 契约测试 | ABI 8/8、policy 9/9，均在产品树通过 |
| 格式 | `cargo fmt -p matplotlib-gx-core -- --check` 干净 |

## 2. 支持/拒绝矩阵

（待补：A 的 `check_support` 未从 `render/mod.rs` 再导出，无 GPU 时无法覆盖纯函数分支）

## 3. 采样设计

- 3 轮交替筛选（round 1–3）+ 5 轮确认（round 4–8），共 8 轮、552 次运行。
- 每轮按 workload 轮转臂顺序，避免漂移集中在单一臂。
- 同输入、同 warmup（3 帧）/测量（20 帧）、同 `update → submission completion` 端点。
- 计时内无读回、无 PNG、无磁盘、无输入生成、无状态哈希。
- 全部样本保留，含慢帧；`rejected` 保留为 `rejected`，不填 0 ms。
- 证据：`scale-screening/`（207 次运行）与 `scale-confirmation/`（345 次运行）。

## 4. 8 轮结果

### 4.1 同轮配对（中位数，括号内为逐 workload 中位数范围）

| 配对 | n500 透明 | n2000 透明 | n5000 透明 | 小场景（16/32/1） | opaque |
|---|---|---|---|---|---|
| 旧透明 / 深度透明（独立资源） | 9.73×（5.30–70.16） | 39.48×（21.54–163.07） | —（旧路线 rejected） | 6.23×（1.54–13.74） | — |
| 旧透明 / 深度透明（arena） | 11.02×（6.26–84.88） | 46.16×（26.19–185.66） | —（旧路线 rejected） | 5.70×（1.52–13.62） | — |
| 独立资源 / arena（opaque） | — | — | 1.33×（1.28–1.44） | — | 1.15–1.23× |
| 深度透明（独立）/ 深度透明（arena） | 1.14×（1.01–1.24） | 1.17×（1.06–1.26） | 1.24×（1.17–1.36） | 0.93×（0.91–1.00） | — |

`old-transparent-independent` 在 4 个 n5000 透明 workload 上 8 轮全部 `rejected`，共 32 次（筛选 12 + 确认 20），原因均为 `composite plan exceeds 4096 artists`。

### 4.2 绝对耗时（8 轮 p50 中位数，ms）

| workload | 旧透明 | 深度透明/独立 | 深度透明/arena | opaque/独立 | opaque/arena |
|---|---|---|---|---|---|
| short-n500-transparent-static | 149.85 | 2.09 | 1.67 | — | — |
| short-n2000-transparent-static | 1367.90 | 8.27 | 8.24 | — | — |
| short-n5000-transparent-static | rejected | 26.67 | 19.02 | — | — |
| longsin-n500-transparent-static | 145.23 | 14.16 | 13.06 | — | — |
| longsin-n2000-transparent-static | 1627.46 | 28.54 | 24.48 | — | — |
| longsin-n5000-transparent-static | rejected | 54.40 | 47.01 | — | — |
| longsin-n2000-opaque-static | — | — | — | 9.90 | 7.16 |
| longsin-n5000-opaque-static | — | — | — | 32.17 | 24.03 |
| short-n5000-opaque-update | — | — | — | 136.36 | 116.22 |

### 4.3 资源（n5000，1 轮，新计数器接线后）

| 臂 | buffers | bind_groups | buffer_bytes | arena total_capacity_bytes | live_leases | growths | generation | 峰值 RSS |
|---|---|---|---|---|---|---|---|---|
| depth-transparent-arena（longsin） | 6 | 3 | 8976384 | 8960000 | 5000 | 2 | 3 | 340 MiB |
| depth-transparent-arena（short） | 6 | 3 | 1536384 | 1520000 | 5000 | 2 | 3 | 235 MiB |
| depth-transparent-independent（longsin） | 15000 | 5000 | 8080000 | — | — | — | — | 1400 MiB |
| depth-transparent-independent（short） | 15000 | 5000 | 2960000 | — | — | — | — | 1305 MiB |
| opaque-arena（longsin） | 6 | 3 | 8976384 | 8960000 | 5000 | 2 | 3 | 305 MiB |
| opaque-independent（longsin） | 15000 | 5000 | 8080000 | — | — | — | — | 1364 MiB |

`draws = 10000`（每 artist 2 次）对所有臂一致；arena 臂 `prepare_buffer_creations = 0`，独立臂 5000。独立臂请求 8.08 MB 但峰值 RSS 约 1400 MiB，主要来自 15000 buffer / 5000 bind group 的对象开销。

深度路线 arena 块（longsin-n5000-transparent-static）：
```
point_capacity 640000, point_capacity_bytes 5120000, run_id_capacity_bytes 2560000,
uniform_slots 5000, uniform_capacity_bytes 1280000, total_capacity_bytes 8960000,
live_point_bytes 5120000, live_uniform_bytes 1280000, free_slots 0, free_ranges 0,
retired_ranges 0, growths 2, growth_copy_commands 0, buffer_creations 6,
bind_group_creations 3, generation 3
```

## 5. 画质验证

### 5.1 arena 不改变画面

`depth-transparent-independent` 与 `depth-transparent-arena` 在全部 7 个 workload 与全部 13 个探针上逐字节相同（`pixels_differing = 0`、`alpha_max_delta = 0`）。arena 只改变存储组织。

### 5.2 深度路线 vs 旧 composite：逐 workload

| workload | 差异像素 | 位于 AA 边缘 | 平坦区 | 最大通道差 | >8 | >16 | >32 | >64 |
|---|---|---|---|---|---|---|---|---|
| cross-n16-transparent-static | 8311 | 95.8% | 349 | 26 | 16 | 4 | 0 | 0 |
| denseoverlap-n32-transparent-static | 2903 | 100% | 0 | 24 | 147 | 6 | 0 | 0 |
| self-n1-transparent-static | 3208 | 100% | 0 | 2 | 0 | 0 | 0 | 0 |
| short-n500-transparent-static | 20359 | 100% | 0 | 2 | 0 | 0 | 0 | 0 |
| short-n2000-transparent-static | 75458 | 100% | 0 | 16 | 1095 | 0 | 0 | 0 |
| longsin-n500-transparent-static | 217012 | 100% | 88 | 42 | 10866 | 501 | 4 | 0 |
| longsin-n2000-transparent-static | 261489 | 100% | 0 | 85 | 7233 | 926 | 305 | 11 |

背景（墨量 0–5）在所有 workload 上逐像素相同，最大差 0。alpha 通道全程逐字节相同（白底不透明，最终 alpha 恒为 255）。

### 5.3 机制：逐 sample 混合 vs resolve-before-blend

13 个受控探针（640×480、dpi 100、alpha 0.5、MSAA4、白底、线宽 2.0 pt、bevel join）定位到差异只出现在**多个 artist 在同一部分覆盖像素上重叠**时，且量级随重叠数增长：

| 探针 | 几何 | 最大通道差 | >8 像素 |
|---|---|---|---|
| probe-hline-butt | 1 artist 水平线，butt | 1 | 0 |
| probe-hline-square | 同上，square cap | 1 | 0 |
| probe-hline-round | 同上，round cap | 1 | 0 |
| probe-vline-butt | 1 artist 垂直线，butt | 1 | 0 |
| probe-vline-round | 同上，round cap | 1 | 0 |
| probe-hline-butt-off05 | 1 artist，y=240.5 | 0（逐字节相同） | 0 |
| probe-hline-2 | 2 artist 完全重合 | 13 | 880 |
| probe-hline-8 | 8 artist 完全重合 | 58 | 880 |
| probe-hline-2-off1 | 2 artist，y 差 1 px | 1 | 0 |
| probe-hline-2-off05 | 2 artist，y 差 0.5 px | 1 | 0 |
| probe-hline-2-off025 | 2 artist，y 差 0.25 px | 6 | 0 |
| probe-hline-2-shorten | 2 artist，第二条短 20 px | 13 | 840 |
| probe-hline-2-endcap | 2 artist，第二条反向 | 13 | 880 |

单 artist 时两条路线在 1/255 内一致，与手推一致：单 artist 的部分覆盖在两条路线上代数等价。差异只在多 artist 重叠时出现，且全部位于 AA 边缘像素。

旧 composite 路线把每个 artist 的覆盖先 resolve 成单值再混合，深度路线按 MSAA sample 逐点混合后统一 resolve。两者在部分覆盖像素上对同一组 artist 的合成顺序不同，差值随重叠 artist 数累积。任务文档 §5.2 明确要求"新逐 sample 与旧 resolve-before-blend 保持不同语义标签；密集边缘差异逐项解释"，本节的探针表即为逐项解释。

`longsin-n2000` 的 85/255 全部位于 x=9 与 x=630 两列——2000 条 stroke 的 butt cap 共同端点列，该处同像素重叠的 artist 数最多。`localize_diff.py` 的定位结果与探针结论一致。

### 5.4 微证据可迁移性

`render/line/depth.rs` 与 `render/line/depth_fs.wgsl` 的 sha256 与 round-2 候选 A 完全一致，round-2 的 9 个微用例与 4 个变异结果无需重跑即可迁移。产品没有 micro-case 渲染路径，本轮以源码同一性替代运行时复现。

## 6. Surface 窗口 smoke

| 策略 | 结果 |
|---|---|
| `composite` | 通过：`resize_events=3`、`resize_effective=2`、`readback_on_display_path=false` |
| `ordered-msaa` | panic：`GX depth present bind group` 缺 `TEXTURE_BINDING` |
| `auto` | panic：同上 |

根因与最小修复见 `tmp/scheduling-product/shared/blocker-surface-depth-present-usage.md`。C 未修改 A 的文件。`render/depth/targets.rs` 的 sha256 仍为 `c57cd402...`，A 未修复。

## 7. 契约与静态检查

| 检查 | 结果 |
|---|---|
| `scheduling_abi_contract` | 8/8 |
| `scheduling_policy_contract` | 9/9 |
| `cargo fmt -p matplotlib-gx-core -- --check` | 干净 |
| 驱动默认构建 | 通过（2 臂） |
| 驱动 `--features depth` | 通过（3 臂） |
| 驱动 `--features arena` | 通过（2 臂） |
| 驱动 `--features arena,depth` | 通过（5 臂） |

## 8. 未完成 / 边界

- Surface 深度路线 smoke 被 A 的纹理 usage 缺失阻断，需 A 修复后重跑。
- `render/depth::check_support` 未从 `render/mod.rs` 再导出，C 的能力/拒绝矩阵纯函数分支无法在无 GPU 时覆盖。
- 深度路线的 `buffer_creations` 只含 prepare 期间创建，深度目标/管线创建计在首帧之前。
- `counters::snapshot()` 的接线在采样完成后才加入驱动，筛选/确认数据中的 `buffers`/`bind_groups` 为旧语义（per-frame prepare 创建数，通常 0）。资源结论以 `resource-capture/` 的新计数器与 `peak_rss_bytes` 为准。
- 深度路线的画质差异是已声明的语义差，不是缺陷；正式阈值不在本轮冻结。
- 未修改正式 Baseline/阈值；未 commit/push。

## 9. 证据索引

| 内容 | 路径 |
|---|---|
| 筛选原始结果（207 次） | `output/2026-11-13/213800-scheduling-product-c/scale-screening/` |
| 确认原始结果（345 次） | `output/2026-11-13/213800-scheduling-product-c/scale-confirmation/` |
| 8 轮合并分析 | `output/2026-11-13/213800-scheduling-product-c/scale-analysis-all/` |
| 筛选分析（3 轮） | `output/2026-11-13/213800-scheduling-product-c/scale-analysis-screening/` |
| 8 轮合并图表 | `output/2026-11-13/213800-scheduling-product-c/figures-all/` |
| 筛选图表 | `output/2026-11-13/213800-scheduling-product-c/figures-screening/` |
| 资源计数器采集（20 次） | `output/2026-11-13/213800-scheduling-product-c/resource-capture/` |
| 画质对比（7 workload × 3 臂） | `output/2026-11-13/213800-scheduling-product-c/image-verify/` |
| 差异定位 | `output/2026-11-13/213800-scheduling-product-c/image-verify/localize-longsin-n2000-transparent-static.json` |
| 受控探针（13 个） | `output/2026-11-13/213800-scheduling-product-c/probe-verify/` |
| 探针 workload | `tmp/render-scheduling-experiments/validation-c/probes/` |
| Surface smoke | `output/2026-11-13/213800-scheduling-product-c/surface/` |
| 构建 | `output/build/scheduling-product/c-all/` |
| 清单 | `tmp/scheduling-product/shared/verification-checklist-c.md` |
| Surface blocker | `tmp/scheduling-product/shared/blocker-surface-depth-present-usage.md` |
