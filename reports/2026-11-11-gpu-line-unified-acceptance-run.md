> **后续（2026-11-11）**：C03 基础版收尾复验最终运行 `output/2026-11-11/152403-accept-gpu-line-c03-canonical/`，源码 `77d852…`，exit 2，五闸门状态不变（工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN）。修复了 Agg 根身份 `case` 元数据与 CRLF/LF source/standard 哈希口径并重跑；候选/参考 PNG 与修复前一致。small p95 与 dense p95 仍退化，预算未冻结。详见 [C03 基础版收尾](2026-11-11-gpu-line-c03-closure.md)。下文保留首轮原始事实。

# GPU line 统一验收首轮完整执行

日期：2026-11-11。状态：**REVIEW_REQUIRED**（exit 2），不是完整验收 PASS。本文记录首次端到端执行、发现的问题、修复、图像审核与配对测速结果；产品实现与源码身份见当次证据。

## 1. 最终运行与五闸门

最终运行：

```text
output/2026-11-11/145111-accept-gpu-line-final/
```

命令：

```text
cargo accept run --standard acceptance/standards/gpu-line-v1.json \
  --output output/2026-11-11/145111-accept-gpu-line-final \
  --execute-tests --execute-images --execute-benchmarks
```

身份：

```text
standard_sha256  a81a86847670f100511eb491e1458d5bf595203c121d542c4b18e39716b622eb
source_sha256    9244521c624fa766ba4e54eeacf7f6e40840e048dac7147ee05b0de968f6ead8
exit             2
overall          REVIEW_REQUIRED
```

| 闸门 | 状态 | 证据支持什么 |
|---|---|---|
| Engineering | **PASS** | fmt、默认/GPU 构建、核心与验收工具严格 lint 的固定命令、源码/标准/日志哈希一致 |
| Semantics | **PASS** | 核心 45 个与验收工具 15 个测试实际执行且通过；receipt 绑定最终源码和标准 |
| Image | **REVIEW_REQUIRED** | 23 帧官方 Agg/GX 对照已重算，无硬失败；Baseline、阈值、SSIM 未批准 |
| Resources | **NOT_RUN** | 资源生命周期 runner 未实现，未伪造通过 |
| Performance | **REVIEW_REQUIRED** | 六组五轮配对已执行；速度目标、小图 p95 上限、内存预算未冻结 |

图像不是 FAIL：`hard_failures` 为空，空/单点场景为空白，gap ROI 前景为零。性能也不是 PASS：只有测量，没有已冻结的通过线。

## 2. 首轮发现与修复

### 2.1 语义闸门误判

首轮 `141946` 中测试命令 exit 0，日志包含 4 个 `test result: ok.` 和 45 个通过用例，但语义闸门返回 `NOT_RUN`。根因有两处：

1. Cargo 把 `Running ...tests/unit/*.rs` 写入 stderr；旧 checker 查找不存在的 target 二进制名。
2. `text.contains("0 passed; 0 failed")` 会误命中 `"10 passed; 0 failed"` 中的子串。

修复：

- 归一化路径分隔符，检查 `tests/unit/line2d.rs`、`axis_ticks.rs`、`gpu_line.rs` 三个冻结 target。
- 只拒绝 `test result: ok. 0 passed;`，保留 10/24/45 等非零通过数。
- 增加两个 evidence 单元回归，覆盖 Cargo Windows 日志和空摘要。

### 2.2 关键 ROI 漏检

首次图像审核发现：

- `miter-limited-bevel` 与 `sharp-miter` 的 ROI 右边界为 360，真实拐点在 x≈392；只看到进入拐点的线段，没看到连接差异。
- `large-offset` 的 `precision-path` 从 y=104 开始，漏掉 y=0 的峰值和右侧线段。

修复后的冻结 ROI：

```text
miter-limited-bevel/limited-join  [320, 192, 416, 288]
sharp-miter/sharp-join            [320, 192, 416, 288]
large-offset/precision-path       [48, 0, 592, 208]
```

同时更新 `cases.json`、三份 frame `input.json` 与标准中的输入哈希，并增加 ROI 覆盖回归。冻结输入必须保持 LF 字节；一次中间运行 `143404` 因 Windows 写回产生 CRLF，被图像闸门以 `rendered input differs from frozen fixture` 正确拒绝，随后恢复 LF 并重算哈希。

### 2.3 miter limit 差异的定性

`miter-limited-bevel` 的差异不是 GX 未执行 miter limit，而是官方对照口径限制：

- GX 在 `miter_limit=1.2` 时按预算退化为 bevel；像素上尖端止于 x≈384。
- Matplotlib `Line2D` 不暴露 stroke miter-limit 控制；官方 Agg 仍输出 miter 尖端到 x≈392。

因此该帧继续作为显式语义审核项，不能通过改官方图、放宽容差或删除场景来消除。`sharp-miter` 在 `miter_limit=4.0` 时两侧都是 miter，差异仅为边缘 AA。

### 2.4 evaluate 路径身份误报

在最终运行后的只读 `evaluate` 中，合法回执被报为 `missing, unexpected or failed execution: generate-images`。根因是 CLI 把 `run` 的输出规范化为绝对路径写入命令参数，但 `evaluate` 只把 evidence 的规范化结果保存在局部变量，随后传入了未规范化的路径。修复统一了 run/evaluate 的绝对路径处理；相对 evidence 的 `evaluate` 现已复验为 REVIEW_REQUIRED（exit 2），见 `output/2026-11-11/145214-accept-gpu-line-evaluate-final/`。

## 3. 测试与工程检查

最终统一语义命令实际输出：

```text
core lib                3 passed
axis_ticks_contract    24 passed
gpu_line_contract      10 passed
line2d_contract         8 passed
                       ---------
core total             45 passed
```

验收工具：

```text
gx-acceptance lib       5 passed
acceptance_contract    10 passed
                       ---------
acceptance total       15 passed
```

提交前另外执行：

```text
cargo fmt --all -- --check
cargo build --workspace --locked
cargo build -p matplotlib-gx-core --features gpu --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p matplotlib-gx-core --features gpu --all-targets --locked -- -D warnings
cargo test --workspace --all-features --locked
```

结果：全部通过；workspace 全 feature 测试 **60/60**。旧 `lyon_tessellation`、`StrokeGenerator`、`StrokeMesh`、`render::stroke`、`geometry::stroke` 在产品源码、测试或实验中的引用为零。日志见最终运行的 `post-run-checks.log`。

## 4. 图像审核

23 帧全部重新生成官方 Agg 与真实 GPU 候选；图像身份、PNG 哈希、尺寸、ROI 指标由 Rust 独立重算。

关键结果：

| case | whole MAE | whole RMSE | max | ROI 结论 |
|---|---:|---:|---:|---|
| horizontal | 0.0433 | 0.7506 | 13 | 两端 cap 均存在，仅抗锯齿边缘差 |
| diagonal | 0.2129 | 3.8754 | 96 | 无断线；1–2 px 边缘覆盖差 |
| nan-break | 0.0325 | 0.6500 | 13 | gap ROI 前景 0，无跨断点桥接 |
| inf-break | 0.0325 | 0.6500 | 13 | gap ROI 前景 0 |
| multi-line | 0.4382 | 5.1162 | 96 | 中心覆盖 ROI 无裂缝/错序 |
| large-offset | 0.1581 | 2.9341 | 93 | 修正 ROI 覆盖整条精度路径，无缺段 |
| miter-limited-bevel | 0.2372 | 4.5098 | 255 | 拐点已覆盖；GX bevel 对 Agg miter，显式语义审核 |
| sharp-miter | 0.2117 | 3.7883 | 131 | 拐点已覆盖；miter 形状一致，边缘差 |
| empty / single | 0 | 0 | 0 | 均为空白，无伪描边 |

视觉检查了 23 帧原图、候选、差异，以及修正后的 4×–5× 关键区域裁剪：

- 未发现断线桥接、裂缝、缺线、错误覆盖或跨 NaN/Inf 连线。
- 平面科研绘图目标成立；没有额外高光、阴影或塑料质感。
- 大量 `reference_foreground_pixels` 与 `candidate_foreground_pixels` 差异来自 Agg AA 与 MSAA4 的边缘覆盖；不是整段缺失。全图 bbox 个别差 1–2 px，已保留审核，不据此自动认可。

图像整体仍为 `REVIEW_REQUIRED`：没有批准的 Baseline、阈值、负例校准或 SSIM。

## 5. 配对测速

端点：`update_and_draw_to_completion`，GX 为正常 draw + 显式 RGBA 读回；Agg 为 draw + RGBA copy。640×480、100 DPI、黑线 2pt、Butt/Bevel，GX MSAA4，Agg AA 开启。每场景 5 轮、40 帧/轮、10 帧预热，双方交替先跑。初始化和输入生成排除，数据更新计入。

| 场景 | 最低 p50 提速 | 最差 p95 变化 | GX 峰值 RSS |
|---|---:|---:|---:|
| small-static | 0.9529× | +265.38% | 115,060,736 B |
| small-pan | 1.1277× | +205.01% | 115,261,440 B |
| small-update | 0.6185× | +336.91% | 115,269,632 B |
| dense-static | 2.9602× | +17.32% | 118,321,152 B |
| dense-pan | 2.6476× | +39.23% | 118,697,984 B |
| dense-update | 1.8085× | +34.36% | 119,283,712 B |

数据不变时的工作计数：

- small static/pan：1536 顶点，2 draw/run，0 次点扫描、0 点上传、0 run-id 上传、0 buffer 创建。
- dense static/pan：196608 顶点，2 draw/run，其余同上为零。
- small update：扫描 128 点，上传点 1024 B + run-id 512 B，1536 顶点，2 draw/run。
- dense update：扫描 16384 点，上传点 131072 B + run-id 65536 B，196608 顶点，2 draw/run。

`12N` 顶点与 `2 draw/run` 与实现声明一致。small 组 p50 接近持平或明显偏慢，p95 为基线的约 3.1–4.4 倍；dense 组 p50 有 1.81–2.96 倍提升，但 p95 仍退化约 17–39%。在速度目标、小图 p95 上限与内存预算冻结前，不能宣称加速或完整性能通过。该入口包含 CPU 可读 RGBA，不代表无读回窗口显示性能；窗口路径需单独测量。

## 6. 清理

已删除的生成物：

- `experiments/2026-11-11-gpu-line/validation/__pycache__/` 两个 `.pyc`。
- `tmp/linear-axis-ticks/` 下 5 个 probe `.exe` 与 5 个 `.pdb`；保留对应 `.rs`、任务卡和命令。
- `tmp/ds-draw-readback-split/`、`tmp/ds-wait-paired/smoke-run/` 下无引用的批量 JSON 与 smoke/reanalysis 生成目录；保留 `task.md` / `commands.ps1`。
- 收尾临时路径指针 `tmp/current-gpu-line-accept-run.txt`。

保留：

- acceptance 运行与失败证据，包括预建目录拒绝 (`141933`)、语义误判/ROI 漏检 (`141946`)、CRLF 身份失败 (`143404`)、evaluate 路径误报 (`144912`/`145039`)；最终运行 (`145111`) 与相对路径 evaluate (`145214`) 未被覆盖。
- `output/` 下图像、原始 paired 样本、日志、环境与回执。
- `tmp/ds-*` 的任务卡/命令、`tmp/gpu-line-research/` 参考源码、`tmp/gpu-line-wgsl-check/`、窗口截图与线性轴 probe 源码。

## 7. 未解决限制与下一步

1. 冻结图像 Baseline、阈值、负例校准和 SSIM；在此之前图像不得 PASS。
2. 实现资源生命周期 runner；当前 Resources 保持 NOT_RUN。
3. 审核 `miter-limited-bevel` 的 Agg 口径差异，记录批准或排除理由；不能改官方图。
4. 为 small 组 p95 的 3 ms 级尾延迟做阶段归因；当前数据只说明完整离屏读回端点慢，不说明 GPU 内核慢。
5. 冻结性能目标、小图 p95 上限、峰值 RSS 预算；当前只有测量。
6. 窗口显示路径和无读回性能另测；本次结果不能替代。
7. 完整图表仍需轴、刻度文字、布局与文字光栅化接入。
