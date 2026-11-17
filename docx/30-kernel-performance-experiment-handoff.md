# 内核性能：实验执行者固定指令

> 排程更新：用户已决定停止玩具投入。本任务暂不执行；当前工作按 [31：原生二维图元底座](31-native-primitive-foundation-execution.md) 推进。保留以下指令作为历史，不自动启动窗口或测速。

目的：确认相同工作量下，时间消耗位于数据生成、文字准备、Stroke Prepare、编码、Acquire/Submit/Present 的哪一段。内核代码由主负责人维护。

## 范围

本任务只允许简单窗口性能实验与记录。用户已要求让实验执行者跑简单实验；这不扩展为全仓测试、GPU 回归矩阵或长期性能任务。本任务不允许修改 `src-core/**`、Shader、Feature 默认值和验收阈值。

工作目录：`D:\project_2\matplotlib-GX-dev\matplotlib-GX`。先读 `reports/2026-11-17-kernel-finalization.md`。

## 先检查

1. 保存实际 HEAD、Git 状态，以及 `scene.rs`、`interactive.rs`、`frame_profile.rs` 和相关内核文件的 SHA-256；脏工作树必须保留文件身份，单写 HEAD 不够。
2. 固定 Release Binary；Debug 结果不与 Release 混用。
3. 创建全新 RUN 目录。每个 JSONL 使用新路径；`GX_FRAME_PROFILE` 已存在时启动会报错，禁止覆盖历史输出。
4. 不启用 `GX_SF01_TRACE`，它会引入额外逐帧日志成本。先记录环境，不能并行跑其他 GPU 实验。

构建命令（只构建一次）：

```powershell
cargo build --release --locked --manifest-path experiments/2026-11-16-chart-frame/Cargo.toml --bin interactive
```

核对 Cargo 实际 target-dir，使用该构建产生的可执行文件；禁止误用另一个目录的旧二进制。

## 固定两档工作量

| 档位 | GX_CURVES | GX_POINTS | 原始采样点/帧 |
|---|---:|---:|---:|
| A | 24 | 1200 | 28,800 |
| B | 96 | 1536 | 147,456 |

两档都测静态与动态；保持窗口物理尺寸、字体、DPI、Alpha、线宽、AA 和 Present Mode 一致。曲线有 NaN 分段，原始采样点数与可绘制 Segment 数分别记录，禁止混称 GPU 顶点数。

设置示例：

```powershell
$env:GX_CURVES = '96'
$env:GX_POINTS = '1536'
$env:GX_FRAME_PROFILE = '<RUN 的绝对路径>/b-frame-profile.jsonl'
cargo run --release --locked --manifest-path experiments/2026-11-16-chart-frame/Cargo.toml --bin interactive
```

依次执行 A/B，各自：

1. 初始静止至少 5 秒，不拖动、不缩放。
2. 按 Space 启动动画，运行至少 10 秒。
3. 再按 Space 停止动画，静止至少 5 秒。
4. Esc 关闭，保留 stderr 和原始 JSONL。

本任务不要求为了跑更多规模修改采样函数。窗口存在实际 Resize 或其他中断时单独标记，不能把它们混入稳定区间。

## 输出什么

按 `workload.animated` 分区间，每次状态切换丢弃前 20 帧；`layout_changed=true` 的帧单列。每档每种模式至少 120 个有效样本，不足就如实写样本不足。

逐阶段计算 p50/p95：

- `layout`、`data`、`text`。
- `acquire`、`stroke_prepare`、`encode`、`submit`、`present`。
- `total`；并报告 total 与已列阶段之和的剩余开销。

同时给出 Upload Bytes、Planned Draws、Shaping Calls 累计值/Delta、实际 Present Mode 和实际完成的样本数。可选日志写入位于帧端点外，但仍会影响进程吞吐；必要时关闭日志再做标题观察，单列为观察值。

所有阶段均为 CPU Wall Time。Acquire/Submit/Present 中的等待可能来自 GPU/驱动背压；未采 GPU Timestamp 时填写 `GPU_TIME_NOT_MEASURED`，不下“GPU 无瓶颈”结论。

## 必须检查的失效协议

- 稳定动画帧 `layout_changed=false`，Layout 耗时为零；Shaping Calls 不应持续增加。
- 动态曲线有真实数据变化，Data Revision 必须更新；静态家具无需跟着更新。
- 静止帧 Upload Bytes 应与产品缓存协议一致，记录实际数值；非零就提供原始帧，禁止在实验层屏蔽上传。
- 每帧调用 glyphon Prepare 是当前 T3 事实，不允许私自缓存 Transaction、跳过 Prepare 或重复使用已消费 Transaction。
- 帧时间超预算时保留原始负载。不能从 B 改回 A 后宣布问题关闭。

## 给主负责人的交付

输出 `summary.md`、`samples.jsonl` 原始文件、`identity.json`、`stderr.log`，再用一张表说明 A/B 静态/动态的阶段 p50/p95。只列观察与可复现输入，不自行改内核。

另外更正旧实验交接：perf 当前只有汇总、没有真实冷帧；Matrix restore 当前每次新建 Renderer。补这两个实验入口时沿用现有目录，先把变更方案写出来，禁止据旧汇总宣称 T3 完整验收通过。
