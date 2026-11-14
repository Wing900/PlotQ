# E4-U 批量短线上传 · 实验报告

日期：2026-11-14 · 基线：Git `70d9d8a` + 工作区改动 · 原始数据：`output/2026-11-14/bulk-short-line-update-20261114-130000/`

## 1. 结论

| 闸门 | 判据 | 结果 |
|---|---|---|
| Dense copy 数 | 5000 行稠密帧 ≤4 | **2**（c0 为 15000），PASS |
| Dense 图像一致 | 四臂 `state-a` SHA 相同 | 全部 `3b75479b…6235`，PASS |
| 确定性 | 同臂 `state-a` == `state-a2` | 全部一致，PASS |
| 主 GO | u3/c0 p50 比值中位数 ≤0.50 且 p95 ≤1.05 | **0.2124 / 0.2050**，PASS |
| 回归 | 其余场景 p50、p95 比值中位数 ≤1.10 | 10/11 场景 PASS，n=1 为 0.9600 / 1.0246（也在 ≤1.10 内） |

决定性场景 `short-n5000-transparent-dense`：**131.5 ms → 26.8 ms**（同批次对照），copy 15000 → 2，图像逐字节一致。

## 2. 四臂消融（决定性场景，5 轮交替配对）

| 臂 | copy 数 | p50 比值 | p95 比值 | 说明 |
|---|---:|---:|---:|---|
| c0 | 15000 | 1.0000 | 1.0000 | 对照：arena + instancing，每行一次 copy |
| u1 | 5001 | 0.5634 | 0.7560 | 丢弃被 batch 取代的 uniform + run-id 写 |
| u2 | 10001 | 0.7473 | 0.7971 | point 写合并为 1 段 |
| u3 | **2** | **0.2124** | **0.2050** | 两者叠加 |

单机制各降约 25–35%，叠加后降 74%，说明两个成本项独立且都真实存在。

## 3. 阶段分解（决定性场景，5 轮中位数，ms）

| 臂 | prepare | encode | submit | wait | total |
|---|---:|---:|---:|---:|---:|
| c0 | 6.36 | 5.16 | 18.15 | 99.21 | 131.46 |
| u1 | 32.33 | 1.67 | 3.40 | 33.44 | 73.09 |
| u2 | 6.46 | 4.63 | 15.14 | 68.01 | 97.33 |
| u3 | 20.31 | 0.54 | 0.37 | 5.50 | 26.78 |

u3 的 `submit` 从 18.15 ms 降到 0.37 ms，`wait` 从 99.21 ms 降到 5.50 ms：15000 条 copy 命令的编码与驱动提交成本消失。`prepare` 从 6.36 ms 升到 20.31 ms，是 shadow 写入与合并的代价，被下游收益覆盖。

`drop_writes` 已从"重建 staging arena"改为"标记删除"，代价从 O(存活 span × 字节) 降到 O(span 数)。u1 的 `prepare` 仍是 32.33 ms，因为它保留了 5000 条独立 point 写，staging arena 本身就大。

`encode + submit + wait` 合计：c0 87.0 ms → u3 3.9 ms。

## 4. 规模与回归（u3/c0 比值中位数）

| 场景 | p50 | p95 |
|---|---:|---:|
| n=1 dense | 0.9857 | 1.0246 |
| n=128 dense | 0.1712 | 0.7294 |
| n=500 dense | 0.1008 | 0.4232 |
| n=2000 dense | 0.1486 | 0.1996 |
| n=5000 dense | 0.2124 | 0.2631 |
| n=500 sparse10 | 0.0768 | 0.4037 |
| n=5000 sparse10 | 0.2310 | 0.2099 |
| n=5000 sparse100 | 0.2464 | 0.2141 |
| n=5000 static | 0.4084 | 0.5285 |
| n=500 view | 0.1617 | 0.6112 |
| n=500 style | 0.3593 | 0.7146 |

n=1 的 0.99 是固定成本主导：单行帧的 prepare 只有几百纳秒，两种机制的开销与收益同量级。它仍在回归闸门内。

## 5. 字节账（决定性场景单帧）

| 项 | c0 | u3 |
|---|---:|---:|
| 请求字节 | 520000 | 520000 |
| 实际上传 | 520000 | 520000 |
| 被 batch 取代 | 0 | 440000 |
| 合并段数 | 0 | 1 |

两臂请求字节相同：u3 省掉的是**命令条数**，字节总量由输入决定。u3 另有 320000 B descriptor（instanced 路径的固定成本，走独立 buffer）。

## 6. 实现要点

- **U1**：`prepare_instances` 在请求循环后返回被 batch 取代的 uniform 与 run-id 写，`FrameUploads::drop_writes` 按 `(source, offset)` 精确删除并重建 staging arena。
- **U2**：`PointShadow` 维护逐字节所有权（Payload/Padding/Unowned），只有全区间已拥有的 dirty window 才合并。
- **开关**：`set_merge_points`、`set_skip_legacy_uniforms` 默认关闭，c0 与历史路径逐字节一致。

## 7. 未覆盖

- 混合 frame（Dash/Round/Curve/clip 变化）、路由切换（On↔Off、depth↔composite/opaque）、事务 A/B/A、精度边界：**未跑**。
- GPU copy/render timestamp：产品 depth 路由不暴露，NOT_AVAILABLE。
- 本报告只覆盖透明 MSAA4 depth 路由；opaque 路由未跑。

## 8. 产物

- `runs/*.json`：每场景每臂每轮一条，含原始 `samples_ns`、阶段计时、计数器、identity、图像 SHA。
- `images/*.png|rgba`：四臂三状态图。
- `summary.json`：配对比值。
- `charts/{stage-time,copies,upload-bytes,sweep}.svg`。
