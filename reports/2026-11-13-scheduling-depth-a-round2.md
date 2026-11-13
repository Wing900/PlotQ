# 第二轮 A：冻结 workload 适配、生命周期收尾与同宽重测

日期：2026-11-13
环境：Windows / Intel Iris Xe / Dx12 / 驱动 31.0.101.4502 / IntegratedGpu；rustc 1.99.1、wgpu 30.0.1、matplotlib 3.11.2（Agg 参考）
状态：实验候选，C 独立验证尚未完成；未进产品，不写 PASS。

## 结论

- 冻结 workload 适配器已可用：16/16 透明语义输入跑通，`workload_sha256` 全部匹配，static 全帧哈希恒定、update 逐帧交替，Python 独立 FNV 重算无差异。
- 同宽 2.0 pt（2.78 px）口径下，depth 六配置 p50 为 2.26–77.87 ms，Agg 为 14.29–997.58 ms（depth 快 4.22–12.81×），旧 composite 为 133–2156 ms；旧路径 n5000 两宽度均拒绝。
- lifecycle 四项通过：dash/rank 拒绝后 abort+retry 与干净 renderer 哈希相同，半 clip/空 clip 正确，resize 后与新 renderer 哈希相同。
- 未闭环：Dash 图像、clip 专项图像、RSS/显存、10 个 opaque 输入、C 的独立 oracle；因此当前只主张适配器与量级，不主张替换产品默认路径。

## 1. 交付包与身份

| 项 | 值 |
|---|---|
| 二进制 | `output/build/render-scheduling/depth-a/release/gx-depth-a.exe` |
| 二进制 sha256 | `e85b99e604d63d4f1410a78142f512c2d5b0eb81c21f541cc4ed13f236bef5bb` |
| producer | `depth-a` / `gx-depth-a 0.1.0` |
| 源码快照 | `output/2026-11-13/164500-scheduling-depth-a-round2/source-snapshot/`（18 个文件 + `SHA256SUMS.txt`） |
| source_sha256 | `ea95207e192d08cf301e0e8ff76e26d53e432607fdbfff08ca587b6e835c15a4` |
| capability | `output/2026-11-13/164500-scheduling-depth-a-round2/capability.json` |
| 独立校验 | `output/2026-11-13/164500-scheduling-depth-a-round2/round2-summary.csv`（`problems: none`） |
| 证据根 | `output/2026-11-13/164500-scheduling-depth-a-round2/` |
| 基线 | `output/2026-11-13/scheduling-experiment-baseline/base-be8e235.zip` |

`source_sha256` 是 `source-snapshot/SHA256SUMS.txt` 去掉 bin 行后的文本哈希；`capability.json` 由 `analysis/make_capability.py` 从同一份 `SHA256SUMS.txt` 生成，二进制 sha 与快照 bin 行逐位一致。快照内 18 个源码/脚本哈希已对活动副本复核，无漂移。

适配器入口（`contract/a-interface.md` 第 7 节）：

```text
gx-depth-a workload --input <gx.scheduling.workload/1>.json --out <dir>
                    [--run-id <id>] [--measured-frames K] [--warmup-frames K] [--inked]
gx-depth-a lifecycle --out <dir>
gx-depth-a micro --out <dir> [--mutate ...]
gx-depth-a scale --mode depth|old --n N --points 2|128 --reps R --out <dir>
```

## 2. 对首轮复审四条的回应

| 复审问题 | 本轮处理 | 证据 | 残余 |
|---|---|---|---|
| 1. 跨 Agg 工作量不一致（2 px vs 2.78 px），`line_width_points` 元数据错误 | `scale` 的 `Line2D` 改走 `style_points(color, 2.0)`，真实 2.0 pt = 2.78 px @100 dpi；`workload` 直接消费输入文件的 `width_points`，不再经像素转换；首轮跨 Agg 表在 §6 标为失配历史数据 | `scale-*.json` 全部写 `line_width_points: 2.0`；`proto/src/main.rs` 的 `style_points` | 旧报告保留原文，读者需按 §6 排除其比值 |
| 2. 未消费 C 冻结输入 | 新增 `workload` 子命令，直接吃 `gx.scheduling.workload/1`，输出 `gx.scheduling.result/1` + RGBA + image.json；rank 稠密、zorder/insertion 与 rank 一致性在 prepare 前校验 | 16 个透明语义输入全部跑通，workload sha 16/16 匹配 | 27 个输入中的 10 个 opaque 变体本轮未跑（GPU 已交接给 C，见 §12） |
| 3. prepare/compute 后失败未 abort；Dash/clip/resize/取消重试未测 | 渲染编码包进闭包，任一错误先 `abort_compute_validated(&plan)` 再返回；新增 `lifecycle` 四组证据 | `lifecycle.json`：dash abort+retry、rank abort+retry、半 clip/空 clip、resize 与全新 renderer 哈希一致 | Dash 仍显式拒绝，无 dash 图像；clip 只有 ink 计数，无专项图像；RSS/显存未测 |
| 4. 密集交叉差异不得用单一容差概括 | 覆盖语义与颜色/量化分开归因（§9）；`--inked` 只证明逐 Artist 有可见像素，不作像素等价声明 | `*-transparent-static.image.json` 的 `artists_inked`；首轮 alpha=1 诊断 | 本轮未重做像素差矩阵；逐像素等价留给 C 的独立 oracle |

## 3. 适配器契约

输入消费：

- `frame.width/height/dpi/background`、`sample_count`、`alpha`
- 每 Artist：`rank`、`zorder`、`insertion_index`、`color`、`width_points`、`cap/join/miter_limit`、`points/alt_points`、`clip`、`dash`
- `mode=static|update`：update 模式奇数帧提交 `alt_points`；`warmup_frames`/`measured_frames` 来自输入文件
- `clip` 的 `x,y,width,height` 映射为产品 `ClipRect::from_display_pixels(x, y, x+width, y+height)`（显示像素、左下原点）

拒绝规则（拒绝也写 result JSON，不生成图像）：

| 条件 | 结果 |
|---|---|
| `dash != null` | `status=unsupported`，`dash coverage pipeline` |
| `sample_count != 4` | `status=unsupported` |
| 背景 alpha < 255 | `status=unsupported` |
| Artist 数 > 65536 或 rank ≥ 65536 | `status=unsupported`，`depth rank` |
| rank 非唯一稠密 0..N-1 | `status=invalid` |
| `zorder`/`insertion_index` 排序与 rank 不一致 | `status=invalid` |
| 几何/颜色/宽度越界 | `status=invalid` |

计时口径：`update_ns`（提交 A/B 数据）、`draw_ns`（编码 + submit）、`wait_ns`（完成等待）、`total_ns`（update 起点到完成端点）。`state_hash` 按 C 的 FNV-1a 64 定义在计时区间外计算。

计数诚实性：`upload_calls`、`bind_groups`、`buffer_bytes`、`peak_rss_bytes` 一律 `null`；`compute_*` 是产品 call-level 计数，非 dispatch 数；本轮 16 个输入均为折线/多段线，`compute_calls` 全为 0。

## 4. workload 矩阵（C 冻结输入，官方 33D 重跑）

同 640×480、MSAA4、透明背景、alpha 0.5；`short` 每线 2 点，`longsin` 每线 128 点；p50/p95 为含 wait 的整帧 wall time。

| workload | artists | pts | mode | p50 ms | p95 ms | update p50 ms | draws/帧 | upload B/帧 |
|---|---|---|---|---|---|---|---|---|
| cross-n16-transparent-static | 16 | 2 | static | 0.501 | 0.572 | — | 32 | 0 |
| self-n1-transparent-static | 1 | 256 | static | 0.589 | 0.673 | — | 2 | 0 |
| denseoverlap-n32-transparent-static | 32 | 2 | static | 0.515 | 0.700 | — | 64 | 0 |
| short-n500-opaque-static | 500 | 2 | static | 3.888 | 10.065 | — | 1000 | 0 |
| short-n500-transparent-static | 500 | 2 | static | 2.423 | 5.419 | — | 1000 | 0 |
| short-n500-transparent-update | 500 | 2 | update | 12.176 | 13.760 | 0.046 | 1000 | 44,000 |
| short-n2000-transparent-static | 2000 | 2 | static | 8.545 | 13.954 | — | 4000 | 0 |
| short-n2000-transparent-update | 2000 | 2 | update | 40.484 | 46.308 | 0.177 | 4000 | 176,000 |
| short-n5000-transparent-static | 5000 | 2 | static | 25.937 | 29.413 | — | 10000 | 0 |
| short-n5000-transparent-update | 5000 | 2 | update | 145.257 | 158.547 | 1.172 | 10000 | 440,000 |
| longsin-n500-transparent-static | 500 | 128 | static | 11.667 | 16.356 | — | 1000 | 0 |
| longsin-n500-transparent-update | 500 | 128 | update | 26.050 | 33.298 | 0.266 | 1000 | 800,000 |
| longsin-n2000-transparent-static | 2000 | 128 | static | 28.796 | 34.631 | — | 4000 | 0 |
| longsin-n2000-transparent-update | 2000 | 128 | update | 84.624 | 92.008 | 1.660 | 4000 | 3,200,000 |
| longsin-n5000-transparent-static | 5000 | 128 | static | 50.634 | 61.927 | — | 10000 | 0 |
| longsin-n5000-transparent-update | 5000 | 128 | update | 191.228 | 206.653 | 3.642 | 10000 | 8,000,000 |

`upload B/帧` 为引擎 `upload_bytes` 在 measured 帧的均值，含顶点与布局开销，非原始坐标字节数。

校验结论（`summarize_round2.py`，`problems: none`）：

- 16/16 `workload_sha256` 与 C 输入文件逐位匹配；帧数 = warmup + measured；样本数 = measured。
- static 模式全帧 `state_hash` 恒定；update 模式逐帧交替且无相邻重复。
- Python 独立重算 FNV-1a 64 与 Rust 每帧哈希逐一相等（脚本不复用 Rust 的 expected）。
- `*-static.image.json` 的 `rgba_sha256` 与 `.rgba` 文件哈希一致；`mode=straight`。
- `--inked` 逐 Artist 可见像素：cross 16/16 在 1002–2240，denseoverlap 32/32 在 271–320，self-n1 为 11164；每个 Artist 都有 ink。
- 每帧固定 1 color pass / 1 resolve / 1 submit；2 draw/Artist（round cap 场景 4）。首个 warmup 帧创建 N 个 buffer，n5000 首帧总耗时 1.75–1.95 s；measured 帧 `buffer_creations=0`。
- 早期二进制留下的 3 组同名产物已移入 `stale-pre-final-binary/`，排除在统计外；16 个官方结果共享二进制 sha `e85b99e6...`。

## 5. 同宽 scale A/B（2.0 pt，三轮重复）

每格是三次独立 pass 的 p50 中位数，括号为该 p50 的 pass 间范围；depth 每 pass 3–10 reps，old 每 pass 3–5 reps，原始样本在 `scale-*.json`、`repeat/`、`repeat3/`。

| 配置 | depth p50 (range) | old composite p50 (range) | Agg p50 | old/depth | Agg/depth |
|---|---|---|---|---|---|
| n500 p2 | 2.26 (1.78–2.38) | 133.35 (132.28–151.69) | 14.292 | 59.0× | 6.32× |
| n2000 p2 | 10.75 (8.73–11.49) | 2155.89 (1658.56–2298.33) | 52.926 | 200.5× | 4.92× |
| n5000 p2 | 26.91 (25.14–31.49) | 拒绝 `exceeds 4096 artists` | 137.282 | 不可比 | 5.10× |
| n500 p128 | 24.39 (23.63–26.55) | 140.91 (134.22–166.92) | 102.903 | 5.78× | 4.22× |
| n2000 p128 | 41.71 (39.54–42.30) | 1499.63 (1326.78–1967.65) | 412.344 | 35.95× | 9.89× |
| n5000 p128 | 77.87 (75.45–104.84) | 拒绝 `exceeds 4096 artists` | 997.584 | 不可比 | 12.81× |

采样条件与离散度：

- 官方 33D pass（`round2-summary.csv` 同源）之外，`repeat/`（第二 pass，5 reps）在四个轻配置上更快 6–25%，在 n5000 p2/p128 两格更慢 17%/35%；`repeat3/` 回到第一 pass 水平。三 pass 中位数因此作为报告口径，单 pass 数值保留在 JSON。
- old composite 的 pass 间漂移更大：n2000 p128 从 1326.78 升到 1967.65（+48%），n2000 p2 在 1658.56–2298.33 之间。old/depth 比值只作量级参考，不冻结为阈值。
- depth 最重的一格 n5000 p128 出现 75.45 / 104.84 / 77.87 三值，属于热/时钟状态敏感；三 pass 中位数 77.87 ms，范围已标明。
- Agg 列来自同轮 5 reps，n2000 p2 与首轮 60.357 ms 不同（52.926 ms），说明 Agg 也有机器状态差；跨报告不直接相减。
- 旧路径两格拒绝保留 `error` 字段与空样本，不以 0 ms 充当样本。

## 6. 首轮跨 Agg 数据：失配历史

首轮报告 `reports/2026-11-13-scheduling-depth-a.md` 的跨 Agg 表保留作历史，不作本轮结论：

- 驱动实际传入 1.44 pt（2 px），Agg 为 2.0 pt（约 2.78 px），同时元数据写成 `line_width_points=2.0`。
- 首轮采样无 GPU 锁，A/C 并行，p50/p95 含并行干扰。
- 因此首轮 "vs Agg 3.0–13.9×" 与画面差异归因中的宽度解释全部失效；本轮 §5 的 4.22–12.81× 才是同宽口径。

## 7. lifecycle 证据

`lifecycle.json` 四项全通过：

| 项 | 结果 |
|---|---|
| `cancel_retry` | dash 请求被拒 `GPU line: invalid GPU line configuration: dash coverage pipeline`；同一 renderer 重试普通帧，`retry_sha256=af71ae7e71d06d201964fb8de8cc86557b0797e8706393703122c1847a14e2a3`，与干净 renderer 的 `clean_sha256` 相同 |
| `rank_abort_retry` | `rank_cap=4` + 5 slot 被拒 `depth rank`；4 slot 重试 `retry_sha256=6c83120f261e1af78746566db0d6034b35362c072bab8790ae36a378f53c376b`，与干净 renderer 相同 |
| `clip` | 左半 clip ink 196、右半 0、零尺寸 clip 0；左右互补，空 clip 跳过 |
| `resize` | 64×48 → 96×48，readback 96×48；`resized_sha256=5af1b5ce181db8bf6449ac94b64ad5f01290672543ad72c24557e841e03f1858`，与全新 96×48 renderer 相同 |

abort 语义在引擎内：`draw_depth_ordered_with_paths` 把渲染编码包进闭包，`prepare_frame_experimental`/`encode_compute_tracked` 之后的任一错误先 `abort_compute_validated(&plan)` 再返回，驱动层只触发与比对。

## 8. pass 口径纠正

- 旧透明路径每帧总 render pass = scene + coverage = `2N+1`（每个 Artist 一次 scene、一次 coverage，末尾一次 scene）；N=2000 时为 4001。首轮表内的 `N+1` 只统计了 scene passes，不能当总 pass。
- 深度路径每帧 1 个 color pass、1 次 MSAA resolve、1 次 submit，与 N 无关；draw 数固定 2/Artist（segment + join），round cap 为 4。
- MSAA4 理论 coverage 档位为 0、1/4、1/2、3/4、1。特定水平线只出现部分档位属于几何对齐结果，不能据此推断硬件只有三档。

## 9. 覆盖语义与颜色/量化分开归因

沿用首轮逐像素分析，结论按两类拆分：

- **完全覆盖像素**：两路径的差异来自多层 0.5 alpha 在 unorm8 上的逐层舍入累积；Short 主体像素覆盖 1.0，差异随重叠层数增加（N=2000 时最大 15 个通道值）。
- **部分覆盖像素**：旧路径逐 Artist 渲染 R8Unorm MSAA4 coverage、resolve 成 `k/4`，再在单采样场景上 Source-over；深度路径在 MSAA4 颜色目标内逐 sample 做 Source-over，再一次 resolve。单 Artist 等价，多 Artist 在同像素不同 sample 上重叠时语义不同，密集 500 曲线峰值行可达 68（alpha 0.5）与 111（alpha 1.0 诊断）。
- **alpha=1 诊断**：LongSin 500/128 在 alpha=1.0 下两路径非白像素数完全相同（208460），几何一致；像素差 mean 12.3、max 111，且差异与 alpha 取值无关，排除透明度因素。
- `--inked` 只证明每个 Artist 在最终图像中留下可见像素，不证明像素值等价；密集交叉不能用单一 ±3 容差覆盖，C 应把 coverage mask 与颜色量化分开比对。

## 10. 未测项

- Dash 图像级验证（当前为显式拒绝）、渐变/纹理透明/逐点颜色（输入模型拒绝）。
- clip 专项图像（只有 ink 计数）、resize 以外的目标重建组合。
- RSS、显存峰值、`upload_calls`/`bind_groups`/`buffer_bytes`（未 instrument，保持 null）。
- submit 与 wait 的分离计时；当前 `draw_ns` 含编码 + submit，`wait_ns` 单列。
- 大 N 的 `--inked`（限制 ≤256 Artist）。
- 27 个冻结输入中的 10 个 opaque 变体（`short`/`longsin` 的 n2000、n5000，及 `longsin` n500 的 static/update）；代码路径与已跑的 opaque 相同，留给 C 的统一排他轮次。
- C 的独立 oracle、micro/负例与图像比对；A 的自查不替代独立验证。

## 11. 证据索引

```text
output/2026-11-13/164500-scheduling-depth-a-round2/
  lifecycle.json
  depth-a-<workload-id>.json / .rgba / .image.json   # 16 个 workload
  scale-n{500,2000,5000}-p{2,128}.json               # 官方 pass
  old-n{500,2000,5000}-p{2,128}.json
  agg-n{500,2000,5000}-p{2,128}.json / .png
  round2-summary.csv
  repeat/  repeat3/                                  # 重复性 pass
  scale-raw/                                         # 直通 RGBA
  logs/                                              # 逐项退出码与 stdout
  stale-pre-final-binary/                            # 早期二进制产物，已排除
  source-snapshot/ + SHA256SUMS.txt
  capability.json
```

自查 micro/mutation 的入口是 `gx-depth-a micro --out <dir> [--mutate less-equal|no-depth-write|rank-collision|reverse-order]`。归档结果在 `output/2026-11-13/161512-scheduling-depth-a/micro-*.json`，`micro-check.json` 汇总了 `none` 全 PASS 与四个 mutation 均被比较器识别；这批证据来自首轮二进制，第二轮未重建，C 应使用本报告交付的二进制重跑。

## 12. GPU 锁与协作状态

A 的 `scheduling-depth-a` 锁已在 C 取得排他锁前释放（`gpu_lock.py` 的 O_EXCL 语义要求文件不存在）。撰写本报告时锁内记录为：

```text
task=scheduling-validation-c-round2
pid=30292
acquired=2026-11-13T18:26:00
evidence=output/2026-11-13/round2-scheduling-validation-c
```

该 pid 在当前进程表中已不存在，锁文件仍保留；A 未删除他人锁。C 恢复时应先 `gpu_lock.py status`，确认后自行 `release scheduling-validation-c-round2` 再重取。A 在锁交接后没有启动新的 GPU 运行，§4/§5 的结果全部来自锁内 pass。

C 用同一 `capability.json` + `source-snapshot/SHA256SUMS.txt` + `contract/a-interface.md` 第 7 节即可复现；在 C 交出独立结果前，本报告只主张"适配器可用、生命周期收尾、同宽量级"，不主张产品替换。
