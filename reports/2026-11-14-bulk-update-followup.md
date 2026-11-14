# 短线完整更新帧：实现与复测结论

日期：2026-11-14
场景：`short-n5000-transparent-dense`，5000 条透明两点短线，每帧全量更新，640×480、100 DPI、MSAA4、同 clip。
端点：模型更新开始 → prepare/上传/绘制 → 等待本次 submission 完成。排除输入生成、预热、trace、图片读回与磁盘写入。

## 结论

2 ms 目标未达成。候选臂 u3（丢弃 per-artist uniform 写 + 合并 arena 点写）在五轮配对中的中位轮 p50 为 15.14 ms、p95 为 17.55 ms，最好轮 p50 为 10.49 ms。控制臂 c0 的中位轮 p50 为 98.64 ms。候选相对控制快 6.5 倍（中位轮）、9.0 倍（最好轮）。

| 指标 | c0 | u3 | 变化 |
|---|---:|---:|---|
| total p50 中位轮 | 98.64 ms | 15.14 ms | 6.5× |
| total p50 最好轮 | 94.62 ms | 10.49 ms | 9.0× |
| total p95 中位轮 | 124.81 ms | 17.55 ms | 7.1× |
| copies / 帧 | 15001 | 2 | 7500× |
| 上传字节 / 帧 | 840000 | 479984 | 1.75× |
| draws / instanced slots | 1 / 5000 | 1 / 5000 | 一致 |

## 控制臂修正

上一轮的控制臂在 `skip_legacy_uniforms` 关闭时根本不构建实例，退回逐 artist 绘制，任何性能差都无法归因到上传。本轮把 `build_instances()` 移出该条件，四臂都构建同一批 descriptor，skip 只决定是否丢弃 per-artist 的 uniform 与 run-id 写。

修正后的四臂在决定性场景上全部 1 draw、5000 instanced slots、0 legacy slots。图像 SHA-256 逐字节一致：

| 状态 | 四个臂 |
|---|---|
| state-a | `3b75479b2391b97d…` |
| state-a2 | `3b75479b2391b97d…`（回到 A） |
| state-b | `1c2fdec23ede3277…` |

A→B→A2 回到与 A 相同的字节，覆盖了 residency 失效、shadow 重建后活跃 lease 恢复、以及 On/Off 切换三条路径。

## 各臂稳态计数

| 臂 | copies | writes | merged spans | skipped bytes | copied bytes |
|---|---:|---:|---:|---:|---:|
| c0 | 15001 | 15001 | 0 | 0 | 840000 |
| u1 | 5001 | 5001 | 0 | 440000 | 400000 |
| u2 | 10002 | 10002 | 1 | 0 | 919984 |
| u3 | 2 | 2 | 1 | 440000 | 479984 |

u2 的 copied_bytes 高于 c0：合并把 5000 条线之间的 owned padding 一并上传，点字节 400000 加间隙约 520 KB。单独合并点写会放大字节数，只有同时丢掉 uniform/run-id 才净收益。

## 分段耗时

五轮配对中位轮，单位 ms：

| 臂 | update | prepare | encode | submit | wait | total p50 |
|---|---:|---:|---:|---:|---:|---:|
| c0 | 0.40 | 6.02 | 3.08 | 10.67 | 77.41 | 98.64 |
| u3 | 0.38 | 6.54 | 0.46 | 0.35 | 6.97 | 15.14 |

encode、submit、wait 都随 copy 命令数线性变化，跨四个数量级保持一致：

| copies | encode | submit | wait |
|---:|---:|---:|---:|
| 2 | 0.45 | 0.35 | 7.3 |
| 5001 | 1.48 | 3.38 | 25.6 |
| 10002 | 2.52 | 7.14 | 49.7 |
| 15001 | 3.07 | 10.38 | 74.0 |

这一关系说明上传命令数才是完整帧的主驱动，而不是线数本身。

## 剩余瓶颈

1. **prepare 6.5 ms**。逐线调用 `LineResources::update`，5000 次调用中约 4.1 ms 在这一层，`plan.push` 约 0.6 ms，点合并 0.04 ms。单次 update 约 0.8 µs，属于固定开销，需要批量化。
2. **wait 中位 6.97 ms、最小 1.41 ms**。最小值说明 GPU 端实际执行约 1.4 ms，中位与最小值的差来自 submission 完成回调的调度抖动，产品代码无法直接控制。
3. **上传字节 479984**。点合并把相邻线之间的 owned padding 一并上传。继续压缩需要改变 arena 的空间布局。

## 已落盘的改动

### 产品

| 文件 | 改动 |
|---|---|
| `render/line/renderer/prepare.rs` | `build_instances()` 移出 skip 条件；对丢弃了写的线调 `invalidate_legacy_residency()`；merged span 改用借用访问器 |
| `render/line/resources/mod.rs` | 新增 `resident_run_ids`（feature gate）与 `invalidate_legacy_residency()`；arena 路径把 point 与 run-id 重传判定拆开 |
| `render/line/frame.rs` | 新增 `instanced_line_ids()`；`prepare_instances` 与它都复用 plan 上的 scratch |
| `render/buffer_arena/shadow.rs` | `note_dirty` 纯 push；`merge_dirty` 先排序再规范化重叠；去掉末尾多余 clone |
| `render/buffer_arena/mod.rs` | 新增 `live_leases`，`rebuild_shadow` 后重新 claim 全部活跃 lease；借用式 `for_each_merged_point_span` |
| `render/upload/mod.rs` | `drop_writes` 改排序 + 二分；新增 `UploadSource::sort_key()` |

### 实验

`Sparse(every)` 只提交 `index % every == 0` 的线；`alt_style` 真正改变颜色与宽度；`FrameCounters` 新增 `models_changed`。

## 验证

| 检查 | 结果 |
|---|---|
| gx-engine 构建（含 / 不含 `experimental-depth`） | 通过 |
| gx-engine 测试（含 feature） | 138 + 24 + 30 + 13 + 13 + 14 + 20 + 1 + 23 + 18 + 8 + 8 + 9 通过 |
| gx-engine clippy `-D warnings` all-targets（两种 feature 组合） | 零告警 |
| gx-engine `cargo fmt --check` | 干净 |
| 实验包测试 / clippy / fmt | 14 通过、零告警、干净 |
| 四臂图像 SHA-256 | 逐字节一致 |
| 五轮配对（60 帧预热 + 200 帧采样） | 完成 |

构建目录 `output/build/c04-update-b`。

## 证据

- `tmp/e4-bulk-update/correctness-{c0,u1,u2,u3}/`：四臂正确性矩阵、图像与计数
- `tmp/e4-bulk-update/perf-r{1..5}-{c0,u1,u2,u3}/`：四臂五轮配对
- `tmp/e4-bulk-update/final-r{1..5}-{c0,u3}/`：移除 profiling 代码后的最终配对
- `tmp/e4-bulk-update/next-handoff.md`：交接

## 下一步

prepare 是唯一仍在产品代码控制下的 6.5 ms。要接近 2 ms，需要把逐线 `update` 改成批处理：先统一分类，再对 instanced 子集只做点合并与 descriptor 生成，跳过 uniform 编码与 residency 判定。这一改动触及 `LineResources::update` 的职责边界，需要单独一轮设计。

新结果使用新 run_id，`tmp/c04-update-batching/` 与 `output/` 里的旧证据保持不变。
