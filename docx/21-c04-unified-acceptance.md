# C04 统一验收与交接

本入口验证当前 C04 切片：顺序、裁剪、透明合成、Surface 生命周期、共享资源和配对完成时间。它不代表填充、文字、Python API 或完整 Matplotlib 兼容验收。实现位于 `tools/plotq-acceptance/src/c04/`，标准为 `acceptance/standards/c04-frame-v1.json`。

## 使用方式

仓库根下检查配置，命令不会启动设备或测试：

```powershell
cargo accept c04 plan --standard acceptance/standards/c04-frame-v1.json
```

明确要求执行验证后，使用新输出目录：

```powershell
cargo accept c04 run --standard acceptance/standards/c04-frame-v1.json --output output/YYYY-MM-DD/c04-run-unique --execute-tests --execute-surface --execute-images --execute-resources --execute-benchmarks
```

各 `--execute-*` 选项独立控制阶段，缺失阶段为 NOT_RUN。`run` 始终执行格式、默认核心构建与严格核心 lint；只有 `--execute-tests` 才启动测试 target。图像、资源、窗口及测速也需要各自选项。遵守用户禁止自动启动测试的要求。

事后只读重算：

```powershell
cargo accept c04 evaluate --standard acceptance/standards/c04-frame-v1.json --evidence output/YYYY-MM-DD/c04-run-unique --output output/YYYY-MM-DD/c04-evaluate-unique
```

`evaluate` 不启动设备、不修改原始证据；要求当前源码、标准、日志和产物仍与执行回执相符。源码改变后应重新执行，不能沿用旧 PASS。输出目录必须尚不存在。

## 环境与并发

- Windows / DX12、可用 GPU、固定 Rust 工具链及已锁定的 Cargo 依赖。
- 图像和配对测速使用 `.venv-baseline/Scripts/python.exe`，锁定 Matplotlib 3.11.2 / Agg。先按 `environments/baseline/README.md` 恢复环境。
- Surface 使用真实原生窗口，默认隐藏；不覆盖人工拖动、遮挡、换显示器或设备丢失恢复。
- 所有 GPU 阶段串行执行，入口独占 `tmp/performance-investigation-tasks/gpu-benchmark.lock`。锁占用时退出，不删除其他任务的锁。
- 测速时停止其他 GPU 实验及高负载进程。保留所有轮次与慢帧，不择优汇报。

## 六个必需闸门

| 闸门 | 实际工作 | 判定 |
|---|---|---|
| engineering | 格式、默认核心构建、核心全 feature 严格 Clippy；按选项构建实验驱动 | 固定命令全部成功 |
| semantics | 五组定向命令：核心 lib、C04 契约、ignored GPU、depth GPU、line/curve 回归 | 每组有非零通过测试；失败或超时为 FAIL |
| surface | 真实 Surface 20 阶段，resize/suspend/restore、路由切换、删除复用、回收 | 显式核对阶段、提交/present、静态扫描与最终 leases |
| images | order 10 帧、composite 7 帧，官方 Agg 对照、ROI 与负对照，Rust 重算 PNG 指标 | 硬不变量失败为 FAIL；未审核图集/阈值为 REVIEW_REQUIRED |
| resources | 执行既有共享资源 profile，并重新校验其封存证据 | 生命周期失败为 FAIL；预算为空为 REVIEW_REQUIRED |
| performance | alpha/geometry 两负载，各至少五轮交替配对；更新动作一致 | 无有效样本为 FAIL；基线身份或速度/内存预算未批准为 REVIEW_REQUIRED |

图像列表还含一个 `image:false` 的逻辑场景。验收器依照冻结输入单独检查其 NOT_APPLICABLE 身份，不将其计入 17 帧。该条历史逻辑元数据不证明 GPU 行为；当前行为由 semantics 中实际执行的契约覆盖。

资源 profile 采用 PerLine 验证共享核心生命周期；arena 路由与回收同时由设备契约及 Surface 探针覆盖。该组合未建立所有负载的 arena 内存预算。

## 端点与统计

配对端点固定为 `update_and_draw_to_render_target_completion`：双方执行相同预声明模型更新、准备、绘制及目标完成等待。像素读回为零，不计 PNG 编码、磁盘或进程启动。该结果与历史 CPU RGBA 读回端点分开记录。

每轮从原始 samples 重算 p50 与 p95，报告轮次中位倍数、改善轮数和候选峰值 RSS。图像与正式计时分离。Surface 的显式 drain 仅服务生命周期断言，不替代精确帧完成端点。

Atlas 已合并 composite pass。测速断言仍要求五层全部绘制、五次 composite draw、coverage 计数与计划一致、一次 clear；pass 数依照 merged 标志核对，不能强制逐层开 pass。

## 回执与模块职责

`commands.rs` 唯一定义阶段命令；`collect.rs` 执行与持锁；`receipt.rs` 校验源码清单、固定命令、日志和产物哈希；`assess.rs` 汇总。`image_inventory.rs` 管理冻结帧身份；`images.rs` 与 `performance.rs` 分别复算结果；`profile.rs` 管理范围和待审预算。测试使用明确标注的合成回执验证拒绝行为，不将合成回执发布成执行证据。

`c04-receipt.json` 记录完整源码内容身份及执行前后是否一致。Git commit label 仅为定位辅助；未提交代码的事实由内容清单保留。`acceptance.json` 与 `acceptance.md` 保存评估结论。

## 关闭条件

固定输入、执行接线和可复算证据完成后，可以继续消费稳定接口开发文字/布局。C04 标为 accepted 仍需要审核参考图集及图像阈值、Agg 基线身份、速度和内存预算。禁止将空预算改成无穷大，或仅因工程测试通过给出整体 PASS。

1 ms prepare / 2 ms 完整帧继续单列为性能专项目标。本入口接线完成不表示目标达到。
