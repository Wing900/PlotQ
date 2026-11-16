# C05/C06 集成前性能基线（2026-11-16）

**结论状态：MEASURED（数据已测）/ REVIEW_REQUIRED（守门阈值）/ BLOCKED（两项缺口）**

本报告只读测量当前内核，不修改产品代码、不改算法与阈值、不改 WGSL。所有数字来自
`output/2026-11-16/pre-c05-c06/` 下的原始 JSON/CSV，未做择优筛选。

---

## 0. 一句话结论

| 问题 | 结论 |
|---|---|
| 当前稳定帧主要瓶颈 | **5000 条短线的 CPU encode/submit**（A3 static 11.8 ms，占整帧 99%）；1×16K 与 100×1K 的稳定帧在 0.08–0.27 ms |
| 当前更新帧主要瓶颈 | **A3 update 的 CPU encode（27.2 ms）+ 64 ms 完成等待**；A2 update 的 1.24 MB 上传把 encode 从 0.27 ms 推到 1.60 ms |
| 文字加入后增加多少 | 15 标签 +80 µs prepare；500 标签 +205 µs prepare；chart-like 相对纯曲线 **+220 µs CPU（+2.7×）**，GPU 无法归因（NOT_AVAILABLE） |
| C05/C06 守门指标 | 见 §7：8 条可执行阈值，全部以本报告 p50/p95 为基线 |

---

## 1. 身份与可复现性

### 1.1 源码身份

| 项 | 值 |
|---|---|
| git HEAD | `7b82daa823ae8c891e828e8a9ada6d63300a1894` |
| 构建树 | `output/build/perf-pristine`（HEAD 的独立 worktree，非共享工作区） |
| 构建树状态 | 干净 HEAD + 本实验目录（untracked） |
| 共享工作区状态 | **dirty**：并行 C05/C06 agent 正在修改 `solve/axes/**`、`render/primitives/text/**` |
| `Cargo.lock` SHA-256 | `192b8b31f52aac87…`（完整值见 `offscreen-run2/summary.json`） |
| 可执行文件 SHA-256 | 见 `summary.json.identity.executable_sha256` |

**为什么用独立 worktree**：测量开始时共享工作区因并行改动无法编译
（`LayoutKey` 新增 `y_label_side` 字段但初始化未同步）。为固定源码身份且不触碰他人
改动，在 HEAD 建了 detached worktree 构建。共享工作区的 dirty 状态**没有**进入被测二进制。

### 1.2 硬件与驱动

| 项 | 值 |
|---|---|
| CPU | 12th Gen Intel Core i9-12900H（14C/20T） |
| GPU | Intel Iris Xe Graphics（IntegratedGpu） |
| 驱动 | `31.0.101.4502`，2023-06-15 |
| 后端 | DX12（产品强制） |
| 目标格式 | `Rgba8UnormSrgb`，MSAA4 + GPU resolve |
| 分辨率 / DPI | 800×600 物理像素 / 100 DPI |
| OS | Windows 11 家庭中文版 10.0.22631 |
| Timestamp Query | **支持**（`TIMESTAMP_QUERY` + `INSIDE_ENCODERS`） |

### 1.3 字体身份

| 角色 | 家族 | SHA-256 | 字节 |
|---|---|---|---|
| Primary | DejaVu Sans | `3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22` | 756072 |
| Fallback | SimHei | `aa4560dd8fe5645745fed3ffa301c3ca4d6c03cbd738145b613303961ba733b8` | 9753388 |

`font_revision = 13406297372384133987`。标签字符串集合固定为 15 个 T2 刻度词汇
（含 unicode minus、科学计数、偏移标签），按索引循环填充到 15/100/500。

### 1.4 输入哈希

每个场景的 `input_sha256` 由点坐标 `f64` 小端字节流 + 标签串确定性生成，
记录在 `offscreen-run2/summary.json.cells[].input_sha256` 与 `surface.json.input_sha256`。

---

## 2. 端点定义（三者严格分离）

| 端点 | 定义 | 是否读回 |
|---|---|---|
| `cpu_submit` | prepare + encode + `queue.submit` 返回，CPU 墙钟 | 否 |
| `gpu` | Timestamp Query 包住 render pass，`repeat=16` 后除以 16 | 否 |
| `completion` | `wait_for_last_draw(10s)`，等精确 `SubmissionIndex` | 否 |
| `readback` | `OffscreenRenderer::readback()`，显式导出 | **是** |
| `surface` | `SurfaceRenderer::draw_frame_timed`，`PresentMode::Fifo` | **否** |

**GPU 时间为何要 repeat=16**：Iris Xe 的 timestamp tick 粒度约 1.5 ms，单次
pass 低于一个 tick，直接读会得到 0。产品已有诊断入口
`draw_completion_stamped_repeat`，clear 在循环外，所以 `ticks/16` 是一次绘制的 GPU 时间。
该入口的 CPU 编码是 16 倍工作量，**因此 CPU 列只取 plain arm，GPU 列只取 stamped arm**。

---

## 3. 场景 A：Stroke-only

### 3.1 Offscreen（无读回）

| 场景 | 模式 | CPU prepare | CPU encode+submit | GPU p50 | GPU p95 | 完成等待 | draw | 上传 B | copy |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| A1 1×16K | static | 0.0 µs | **80.2 µs** | 112.3 µs | 318.4 µs | 282.9 µs | 2 | 0 | 0 |
| A1 1×16K | pan | 0.0 µs | 67.6 µs | 112.3 µs | 315.6 µs | 271.2 µs | 2 | 0 | 0 |
| A1 1×16K | update | 0.0 µs | 250.4 µs | 113.5 µs | 312.7 µs | 307.1 µs | 2 | 196688 | 3 |
| A2 100×1K | static | 0.0 µs | 269.0 µs | 1005.4 µs | 1029.8 µs | 950.8 µs | 200 | 0 | 0 |
| A2 100×1K | pan | 0.0 µs | 279.9 µs | 1003.1 µs | 1032.3 µs | 952.1 µs | 200 | 0 | 0 |
| A2 100×1K | update | 0.0 µs | **1602.7 µs** | 1042.7 µs | 1083.5 µs | 2018.8 µs | 200 | 1236800 | 300 |
| A3 5000×2 | static | 0.1 µs | **11793.4 µs** | 3106.7 µs | 8520.7 µs | 4388.6 µs | 10000 | 0 | 0 |
| A3 5000×2 | pan | 0.0 µs | **11482.1 µs** | 3160.7 µs | 13073.5 µs | 4917.1 µs | 10000 | 0 | 0 |
| A3 5000×2 | update | 0.1 µs | **27173.0 µs** | 6850.2 µs | 8531.0 µs | **66415.7 µs** | 10000 | 520000 | 15000 |

`buffer_creations = 0`、`copy` 列只在 update 非零 —— 稳态缓存命中成立。

### 3.2 Surface（present，无读回）

| 场景 | 模式 | acquire | pack | submit | present | total |
|---|---|---:|---:|---:|---:|---:|
| A1 | static | 16053.3 µs | 14.2 µs | 360.3 µs | 189.4 µs | 16680.5 µs |
| A2 | static | 14734.3 µs | 182.5 µs | 1223.1 µs | 316.4 µs | 16671.7 µs |
| A3 | static | 22.7 µs | 5417.9 µs | 20592.6 µs | 202.7 µs | 28243.2 µs |
| A3 | update | 574.2 µs | 8822.1 µs | 47510.0 µs | 203.4 µs | 70184.3 µs |

A1/A2 的 `acquire ≈ 16.6 ms` 是 Fifo vsync 阻塞（60 Hz），**不是渲染成本**。
A3 因单帧超过一个刷新周期，`acquire` 不再阻塞，`submit` 直接反映 GPU 队列压力。
`pixel_readback_calls = 0`。

### 3.3 读回端点（单独，不混入任何帧）

A1 static 1.31 ms / A2 static 1.31 ms / A3 static 1.89 ms / A3 update 5.35 ms
（1920000 B，800×600 RGBA8）。这是导出端点，与 present 端点不可比。

---

## 4. 场景 B：Text-only

| 场景 | 标签 | Glyph | area | distinct buffer | CPU prepare | CPU encode | 完成等待 | 稳态整形次数 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| B1 | 15 | 51 | 15 | 15 | 80.8 µs | 68.2 µs | 153.5 µs | **0** |
| B2 | 100 | 336 | 100 | 15 | 108.9 µs | 67.1 µs | 193.9 µs | **0** |
| B3 | 500 | 1698 | 500 | 15 | 204.9 µs | 75.9 µs | 213.0 µs | **0** |

- **稳态零整形**：`steady_state_reshapes = 0`，即 400 个测量帧内一次 cosmic 整形都没有。
  进程累计 `shaping_calls = 30`（15 个标签 × 2 个 arm 各预热一次），全部发生在预热。
- 15 个 distinct buffer 覆盖 500 个标签：字符串集合只有 15 个，缓存按 `(text, style)` 命中。
- **冷缓存首帧**：未单独测量（见 §8 未运行项）。B 列全部是稳定热帧。

---

## 5. 场景 C：Chart-like

当前正式接口**没有**图表组装器，`solve/axes` 的 T2 布局与 `render` 之间没有
公开的帧协调入口。因此按现有接口构造最接近的场景：

- 1 条 16K 点曲线（16436 点含轴线）
- 4 条轴线（spine）
- 20 条 tick 短线（10 x + 10 y）
- 15 个刻度标签 + 1 个标题（共 16 个 area）
- 54 个 draw call

| 模式 | CPU prepare | CPU encode | CPU submit total | GPU | 完成等待 | 上传 B | submits |
|---|---:|---:|---:|---:|---:|---:|---:|
| static | 104.4 µs | 191.6 µs | **300.9 µs** | NOT_AVAILABLE | 520.9 µs | 0 | **2** |
| pan | 103.7 µs | 193.9 µs | 310.5 µs | NOT_AVAILABLE | 600.2 µs | 0 | 2 |
| update | 106.0 µs | 423.2 µs | **536.7 µs** | NOT_AVAILABLE | 758.6 µs | 199392 | 2 |

### 5.1 明确缺口（不修改产品接口）

1. **`submits_per_frame = 2`**：offscreen 后端没有「把 stroke pass 与 text pass 编进
   同一个 encoder」的公开入口。`draw_frame_ordered` 自己 submit，
   `draw_text_overlay` 再 submit 一次。Surface 侧有 `draw_frame_depth_with_text`
   单提交入口，但它是 `experimental-depth` 路由且只接受 depth 目标。
2. **GPU 时间 NOT_AVAILABLE**：`draw_completion_stamped*` 只接受
   `&[LineRenderRequest]`，没有文本参数。文本 pass 无 timestamp 写入点。
3. **Tick 标签位置**：T2 布局算出的锚点未接入本实验，标签放在确定性网格上。
   标签**数量与字形数**真实，**位置**非真实布局结果。

---

## 6. Agg 3.11.2 参考（同输入量级）

| 场景 | 模式 | GX CPU submit total | Agg draw only | 端点差异 |
|---|---|---:|---:|---|
| A1 | static | 80.3 µs | 12749.9 µs | Agg 无 GPU/上传/完成等待 |
| A2 | static | 269.0 µs | 42804.1 µs | 同上 |
| A3 | static | 11793.6 µs | 273431.5 µs | 同上 |
| B1 | static | 149.9 µs | 15585.2 µs | Agg 无 glyphon 图集 |
| B3 | static | 284.7 µs | 598587.5 µs | 同上 |
| C1 | static | 300.9 µs | 28734.3 µs | GX 少一次提交合并 |

**必须说明的差异**：Agg 是纯 CPU 光栅器，`canvas.draw()` 内含栅格化、无 GPU 提交、
无 timestamp、无完成等待、无上传。GX 的 `cpu_submit` 只是把命令交给 GPU，真正的
像素生成在 `gpu` 与 `completion` 列。**两者数字不可直接相除得出加速比**；
这里只用于确认输入量级一致（同一 16K 点、同一 5000 段、同一 500 标签）。

Agg 读回 `buffer_rgba()` 为 2.6–7.3 µs（内存拷贝），与 GX 的 1.3–5.4 ms 读回
是不同机制：GX 读回包含 GPU→CPU 映射等待。

---

## 7. 四项必答结论

### 7.1 稳定帧主要瓶颈

**A3（5000 条两点短线）的 CPU encode/submit，11.8 ms，占该帧 99%。**
10000 个 draw call 逐条编码，GPU 只需 3.1 ms。A1/A2 的稳定帧分别是 80 µs / 269 µs，
瓶颈都在 CPU encode，GPU 分别为 112 µs / 1005 µs。

结论：稳定帧的瓶颈是**每条 artist 一次 draw 的编码开销**，不是 GPU 填充率。

### 7.2 更新帧主要瓶颈

**A3 update：CPU encode 27.2 ms + 完成等待 66.4 ms。**
上传 520000 B、15000 条 copy command，`wait` 从 4.4 ms 涨到 66.4 ms。
**A2 update**：上传 1.24 MB / 300 copy，encode 从 269 µs 涨到 1603 µs（5.96×），
`wait` 从 951 µs 涨到 2019 µs。

结论：更新帧的瓶颈是**全量数据上传 + 逐 span copy**，且 A3 的 copy 数（15000）
与 draw 数同阶，说明 copy 没有合并。

### 7.3 文字加入后增加多少

以 A1 static（80.3 µs）为纯曲线基准：

| 增量场景 | CPU 增量 | 倍数 |
|---|---:|---:|
| +15 标签（B1） | +69.6 µs | 1.87× |
| +100 标签（B2） | +97.0 µs | 2.21× |
| +500 标签（B3） | +204.4 µs | 3.55× |
| chart-like（曲线+轴线+刻度+16 标签） | +220.6 µs | 3.75× |

- 文字 prepare 是主要增量（80.8 → 204.9 µs，15 → 500 标签），线性度良好。
- 文字 encode 稳定在 67–76 µs，与标签数几乎无关（图集已驻留）。
- **GPU 增量：NOT_AVAILABLE**。文本 pass 无 timestamp 入口，无法给出 GPU 时间增量。
  这是本报告最重要的缺口。

### 7.4 C05/C06 守门指标建议

以下阈值以本轮 p50 为基线，建议作为集成后回归门（**REVIEW_REQUIRED**，需产品负责人确认）：

| # | 指标 | 基线 | 建议阈值 | 理由 |
|---|---|---:|---|---|
| 1 | A1 static CPU submit p50 | 80.3 µs | ≤ 100 µs | 16K 点单曲线不得回退 >25% |
| 2 | A2 static CPU submit p50 | 269.0 µs | ≤ 340 µs | 100 曲线 |
| 3 | A3 static CPU submit p50 | 11793.6 µs | ≤ 14000 µs | 5000 短线，当前最大瓶颈 |
| 4 | A2 update 上传字节 | 1236800 B | ≤ 1.3 MB | 全量更新不得额外放大 |
| 5 | A3 update copy command | 15000 | ≤ 15000 | 不得增加 copy 数 |
| 6 | 稳态 `buffer_creations` | 0 | = 0 | 稳态不得新建 buffer/bind group |
| 7 | 稳态 `steady_state_reshapes` | 0 | = 0 | 稳态不得重新整形 |
| 8 | C1 static submits/frame | 2 | ≤ 2 | 集成后应降到 1，不得高于 2 |

**不建议**把 GPU 时间写入守门：当前文本路径无法测 GPU，且单 pass 低于 tick 粒度。

---

## 8. 未运行 / 未测量项

| 项 | 状态 | 原因 |
|---|---|---|
| 文字冷缓存首帧 | **NOT_RUN** | 本轮全部为稳定热帧；冷帧需清空两级缓存后单帧计时 |
| 全部位置变化（文字） | **NOT_RUN** | 文本 spec 位置固定，未做每帧全量位移 |
| 10% 文字变化 | **NOT_RUN** | 未实现部分标签替换的变体 |
| C 场景真实 tick 位置 | **NOT_RUN** | T2 布局未接入，标签在网格上 |
| 文字 GPU 时间 | **NOT_AVAILABLE** | 无 timestamp 入口 |
| Surface 文字路径 | **NOT_RUN** | Surface 无 text overlay 公开入口 |
| 全量测试 | **NOT_RUN** | 按要求不执行无关全量测试 |
| 后台负载记录 | **部分** | 并行 C05/C06 agent 在测量期间修改源码（CPU 侧），GPU 侧无其他负载 |

---

## 9. 复现命令

```powershell
# 1. 在 HEAD 建独立 worktree（共享工作区 dirty 时必需）
git worktree add --detach output/build/perf-pristine 7b82daa823ae8c891e828e8a9ada6d63300a1894
Copy-Item -Recurse experiments/2026-11-16-pre-c05-c06-baseline output/build/perf-pristine/experiments/

# 2. 构建（Release）
cd output/build/perf-pristine
cargo build --release --manifest-path experiments/2026-11-16-pre-c05-c06-baseline/Cargo.toml --target-dir output/build/cargo
cargo build --release --manifest-path experiments/2026-11-16-pre-c05-c06-baseline/surface/Cargo.toml --target-dir output/build/cargo-surface

# 3. Offscreen 端点（A/B/C，5 轮配对，6000 样本）
cd D:/project_2/matplotlib-GX-dev/matplotlib-GX
output/build/perf-pristine/output/build/cargo/release/gx-pre-c05-c06-baseline.exe output/2026-11-16/pre-c05-c06/offscreen-run2

# 4. Surface 端点（隐藏窗口，零读回）
output/build/perf-pristine/output/build/cargo-surface/release/gx-pre-c05-c06-surface.exe output/2026-11-16/pre-c05-c06/surface.json

# 5. Agg 参考
.venv-baseline/Scripts/python.exe experiments/2026-11-16-pre-c05-c06-baseline/agg_reference.py output/2026-11-16/pre-c05-c06/agg

# 6. 图表
.venv-baseline/Scripts/python.exe experiments/2026-11-16-pre-c05-c06-baseline/make_figures.py output/2026-11-16/pre-c05-c06
```

---

## 10. 原始数据与图表

```
output/2026-11-16/pre-c05-c06/
├── offscreen-run2/
│   ├── summary.json      15 cells + identity + readbacks
│   ├── samples.csv       6000 条逐帧原始样本
│   └── cells.csv         15 行聚合
├── offscreen/            首次运行（identity 字段有误，保留为协议记录）
├── surface.json          9 cells，零读回
├── agg/agg_summary.json  Agg 3.11.2 参考
└── figures/
    ├── cpu-split.png     CPU 分解（prepare / encode+submit / wait）
    ├── gpu-split.png     GPU vs CPU
    ├── scale-curve.png   规模曲线（GX vs Agg）
    └── upload-draws.png  上传字节与 draw 数
```

---

## 11. 修改文件清单

**产品代码：零修改。** `src-core/gx-engine/src/` 与 WGSL 均未改动。

新增（全部在允许目录内）：

```
experiments/2026-11-16-pre-c05-c06-baseline/
├── Cargo.toml
├── src/main.rs          offscreen 端点驱动
├── src/scene.rs         固定场景与输入哈希
├── surface/Cargo.toml   Surface 端点
├── surface/src/main.rs  Surface 端点驱动
├── agg_reference.py     Agg 3.11.2 参考
└── make_figures.py      四张图
tmp/perf-before-c05-c06/handoff.md
reports/2026-11-16-pre-c05-c06-performance.md
```

`git diff --stat`（产品代码，全部来自并行 C05/C06 agent，**非本任务**）：

```
 src-core/gx-engine/Cargo.toml                      | 10 +++
 src-core/gx-engine/src/render/primitives/mod.rs    |  2 +-
 .../gx-engine/src/render/primitives/text/encode.rs |  7 +-
 .../gx-engine/src/render/primitives/text/layout.rs |  9 ++-
 .../gx-engine/src/render/primitives/text/mod.rs    |  7 +-
 .../src/render/primitives/text/resources.rs        | 11 ++--
 .../gx-engine/src/solve/axes/layout/axis_work.rs   | 77 ++++++++++++++++++++--
 .../src/solve/axes/layout/dependencies.rs          |  1 +
 .../gx-engine/src/solve/axes/layout/mod.rs         |  2 +
 .../gx-engine/src/solve/axes/layout/state.rs       |  6 ++
 .../gx-engine/src/solve/axes/mod.rs                |  8 +++
 .../gx-engine/src/solve/axes/placement.rs          | 52 +++++++++++----
 .../gx-engine/src/solve/axes/request.rs            | 23 +++++++
 13 files changed, 186 insertions(+), 29 deletions(-)
```

本任务自身对产品树的 diff 为空。

---

## 12. 状态

- **MEASURED**：§3 §4 §5 §6 的全部 CPU / GPU / 完成等待 / draw / 上传 / copy / 缓存指标。
- **REVIEW_REQUIRED**：§7.4 的 8 条守门阈值需产品负责人确认后才可写入验收标准。
- **BLOCKED**：文字 GPU 时间（无 timestamp 入口）、C 场景单提交（无 offscreen 合并入口）。
  这两项需要产品接口变更，本任务按约束不修改接口。
- **不宣布 PASS。**
