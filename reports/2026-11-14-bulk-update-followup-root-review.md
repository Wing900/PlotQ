# E4-U 第二轮主审：真实提速，2 ms 未达

日期：2026-11-14。审查当前未提交源码、next-handoff、followup 报告、correctness 四臂和 final-r1..5 的已有 JSON/RGBA。未运行构建、测试、GPU 或 benchmark；只重算已有数据和文件 SHA。未修改产品代码，未 commit/push。

## 已确认的进展

- 控制臂实例构建已移出 skip 条件。正确性四臂全部 1 draw、5000 instanced slots、0 legacy slots；copy 分别 15001/5001/10002/2。
- 嵌套 any 搜索改为排序加二分，原 O(S×D) 已消除；dirty windows 已先排序并按 max(end) 合并重叠，原逆序丢更新问题得到源码修正。
- 增加 legacy run residency 与失效钩子、活跃 lease reclaim、借用 shadow 字节访问等修复；这些改动有价值，但不能将固定 A/B/A 图像自动扩展为完整生命周期通过。
- final 五轮各 200 样本；按 samples_ns 的中位数，C0 p50 约 106.67/94.75/98.76/105.72/95.07 ms，U3 约 15.51/10.51/10.81/15.14/16.30 ms。
- 各轮 p50 的中位数约 98.76 → 15.14 ms。按原计划配对比值中位数为 0.143206，即约 6.98 倍改善。报告 6.5 倍来自另一种聚合，勿混用。
- 对最终十份运行对应的三状态原始 RGBA 重新计算 SHA，A/B/A2 分别跨臂跨轮一致；A 与 A2 相同。此固定负载的图像证据成立。
- U3 真实 recorded copied bytes 为 479984：80000 B point payload + 79984 B owned padding + 320000 B descriptor。U2 的 919984 B 还包含 400000 B uniform、40000 B run；报告“400000 点字节、约520 KB间隙”错误。

判定：固定负载上传优化已有可信收益，2 ms 冲刺未完成，完整产品验收保持 REVIEW_REQUIRED。没有理由推倒描边公式。

## P1：任务要求的“无用上传不生成”仍未实现

位置：`line/resources/mod.rs`、`line/renderer/prepare.rs`、`upload/mod.rs::drop_writes`。

候选仍逐线创建 uniform/run 上传，再构建删除表过滤。失效钩子每帧清 uniform_key/resident_run_ids，还会使下一帧继续生成这些随后被删除的内容。drop_writes 每次构建 keys Vec，shadow merge 仍有 take/new/clone，稳态复用未完成。

因此 prepare 约 6.54 ms 不能简单归为不可避免的函数调用固定成本。优先按 frame 实际消费者选择准备路径，使准入 slot 不进入 legacy uniform/run 编码，复用批量 scratch。维持后续切回其他入口时的补传契约。

## P1：声明的生命周期覆盖超出实际实验

capture 仅在同一 renderer、同一组开关下依次绘制数据 A/B/A，没有调用 set_instancing 切换、触发扩容或中止。runner 仅初始化时设置 merge/skip。

所以“A/B/A 一致覆盖 On/Off、shadow 重建、活跃 lease 恢复”的结论不成立；它证明的是该数据/样式序列的回访一致。需要独立操作序列与产物才能关闭这些项。

shadow 的 live lease reclaim 还存在风险：set_merge_points/rebuild_shadow 将活跃 payload 清为零并标为 Padding，但没有恢复原 payload，也未强制所有活跃 line 重填。运行中开启 merge 后，两个 dirty 范围之间夹着未更新的 live line，合法所有权检查可能将零 shadow 当有效字节合并覆盖 GPU 原内容。必须恢复 shadow payload 或使相关区域在填充前不可合并；不能只恢复 claim。

prepare 仍以 instancing On 而非不可变的实际编码路由判定删除。opaque/composite 或公开 per-artist encode 能否消费被删资源还需明确约束。源码失效标记只影响后续 prepare，不能补救本帧已删上传。

## P2：工作负载修复引入了额外样式更新

位置：实验 `runner.rs::build_models/set_frame`。

alt_style 改为不同颜色、1.5 倍宽度，但 set_frame 对所有 Update 类型都按 alternate 切换 style。因此 dense 实际同时更新几何和样式；Static 也更新样式；Sparse 的所有 line 都改样式，models_changed 无法表示稀疏数据修改数量。

当前 C0/U3 同一输入比较仍支持该负载的改善；但不得将它解释为纯坐标 dense、真正热静态或纯稀疏更新。应仅在 Style 或显式 GeometryAndStyle 场景切换 style；其他场景保持样式不变，分别记录 data_changed_count/style_changed_count。

## P2：wait 的归因没有证明

实际 `OffscreenRenderer::wait_for_last_draw` 调用 `device.poll(PollType::Wait { submission_index: Some(...), ... })`，并非通过实验中的完成回调接收器计时。wait 最小 1.4 ms 只是某帧 submit 返回后的剩余等待，不能证明 GPU 执行时间为 1.4 ms，也不能把中位与最小的差全部归为 OS 回调抖动。

报告“prepare 是唯一可控成本”“wait 不受产品控制”应撤回。当前无 GPU timestamp，上传/绘制、队列、CPU/GPU 重叠与驱动完成等待尚未分离。继续保留完整完成端点；可另加 GPU timestamp 和正确等待方式的隔离诊断，不通过删等待宣称 2 ms。

四臂 copy 数不同，但线数固定为5000；四个 copy 数值不足以推出“耗时随 copy 线性、与线数无关”。应作为局部关联记录，继续用规模实验与阶段时间验证。

## 后续执行顺序

1. 保留本轮有效数据，修正报告中过度归因与字节账；证据从 tmp 归档到 output 并补 source/lock/executable manifest，保留原路径映射。
2. 修复真实消费者选择与 shadow 重建，改为不生成无用资源；移除热帧临时分配。
3. 修正各工作负载身份，补齐混合、切换、扩容、abort、稀疏与静态证据。
4. 授权后小矩阵正确性先行，再做同端点五轮性能。2 ms 仍是目标；当前可核实成绩约15 ms，最好轮约10.5 ms。

本轮未重新执行助手声称的测试/lint，不能替其背书；最终源码与测量二进制身份仍需完整 manifest 支撑。当前审查确认的是已存在证据的数值、图像一致及可从源码定位的实现状况。
