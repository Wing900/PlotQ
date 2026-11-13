# 上传与合成优化：主代理只读审查

日期：2026-11-13。用户要求汇报两位助手交付。本轮读取实际源码、报告和原始 JSON，未运行测试、benchmark 或 GPU 实验，未修改产品源码。

结论：两个调查均有实际产出，已写入产品工作区；加速证据成立于所测负载。当前不能关闭任务：A 有提交身份和有界资源两个问题；B 的预算回退缺端到端证据。尚未 commit/push。

## 发现

### P1：旧帧 commit 可以清空新帧的待上传数据

位置：`src-core/gx-engine/src/render/line/renderer/compute.rs:222`、`:235`；`src-core/gx-engine/src/render/upload/mod.rs:172`。

`ComputeSubmission::commit` 按 owner 校验并仅处理匹配 frame_id 的计算记录，允许同一 renderer 的旧帧迟到确认。但紧接着对 `FrameUploads::commit()` 的调用没有 frame_id，直接 reset 当前 arena/spans。

静态可推导序列：保留已提交 A 的 plan → prepare B，把 B 的数据放入 upload arena，同时更新资源缓存键 → 迟到调用 commit_compute(A) → B 的 arena 被清空 → encode B 时没有 upload，资源缓存却认为 B 的数据已经更新。可能输出旧数据或未初始化数据。

这违背该公开 API 已声明的“旧代确认不影响新代记录”契约。此次未启动 GPU 复现，结论来自明确控制流。

建议：上传事务显式绑定 renderer/frame token，commit/abort/flush 按所属事务处理；不能让不匹配的帧清空当前批次。补充旧帧迟到 commit 不丢新帧上传的设备无关状态回归和真实图像序列；保持同实例旧帧确认契约。

### P1：Lost staging 槽无限保留，8 槽上限没有限制总驻留

位置：`src-core/gx-engine/src/render/upload/mod.rs:176`、`:238`。

reissue 将原 flushed slot 标为 Lost；acquire 的 MAX_SLOTS 仅统计非 Lost 槽。Lost 对应 Buffer 仍保留在 slots Vec，直到 renderer drop。反复 encode → 丢弃 encoder → abort/retry 可以不断增加 Lost buffer；64 KiB 最小槽、8 MiB 单槽上限及“8 槽”均无法约束累计 Lost 驻留。

报告 A 已承认 abort 风暴风险。资源回收正是本次优化的职责，不宜把无界增长留给未来。

建议：设计有界的槽位/字节预算和 Lost 槽释放/替换机制，回调使用不会混淆复用槽的身份或 generation。验证反复取消后驻留达到平台，以及后续正常帧仍能复用并正确绘图。

### B：多 target 的预算回退缺实际帧验证

位置：`render/composite/frame/encode.rs` 的 fits → 单 target fallback 分支及 `render/coverage/gpu.rs`。

B 将 5 层的 render pass 从 11 减到 6，新增每层 coverage target，RSS 峰值约增加 9.3 MiB；alpha p95 中位数约增加 2.1%，报告未掩盖。不能把此优化概括为所有指标均改善。

预算不足时计划回到单 target 的旧布局，但交付明确未实际验证此路径。正式关闭前，需要强制触发预算回退，检查图像、计数、resize/重新进入 merged 路径和资源复用；不必只靠运行重型 4K 场景，也可在隔离实验中降低预算触发。该项当前属于验证缺口，未发现必然的像素错误。

## 已核对的收益与身份

| 交付 | 原实现 → 优化实现 | 证据范围 |
|---|---|---|
| A：共享 staging pool | geometry 各轮 p50 中位数约 3.932 → 2.508 ms，下降约 36% | 六轮；alpha-only 未获得明确收益 |
| B：合并 composite pass + uniform 一次上传 | alpha 约 1.97 → 1.43 ms；geometry 约 2.45 → 2.15 ms | alpha 五轮（四轮改善），geometry 三轮；before 已包含 A |

B 报告使用 nearest-rank 分位点，独立核对用 statistics.median，40 样本下数字略有不同，不改变结论。两项百分比不能直接相加，亦无同轮“原始整体 → A+B”基线证明累计速度比。

独立读取 A 两负载 before/after 的 frame_hashes，均为 45/45 一致；读取 B 的 before/product 两负载，也均为 45/45 RGBA 与 PNG 记录一致。此次核对的是产物里的逐帧哈希记录，未重新渲染或重新解码全部 PNG。

当前产品 `gx-engine/src` 共 110 文件，按 B 的 tree-hash 规则重新计算为：

`ae5d4179b5e43253cd85089be7a6c07733f5745613b7649862de5ee1dc9e056d`

与 B 最终交付一致。B 的完整 A/B 发生于两处 doc-only 编辑之前，最终构建另跑 smoke；不能描述为最终二进制完成了全部配对轮次。

原始来源：

- `reports/2026-11-13-upload-investigation-a.md`
- `reports/2026-11-13-composite-investigation-b.md`
- `output/2026-11-13/085902-upload-a-product/`
- `output/2026-11-13/0912-composite-b/`

后续应由 A 修复上传事务与回收边界，B 补预算回退和资源序列证据；完成后再统一审查。保持当前改动，未擅自回退任何助手文件。
