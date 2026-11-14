# E4-U 批量更新结果主审

日期：2026-11-14。基线 HEAD：`70d9d8a`，审查包含当前未提交改动。
范围：助手报告/交接、120 份原始 JSON、dense 的 60 个 RGBA 文件及相关源码。
本轮只读取证据、重算已有样本并检查源码，未执行测试、GPU、构建、窗口或 benchmark，未修改产品代码。

## 判断

**方向乐观，有真实机制收益；暂不接受“实验全部通过、可直接产品化”的结论。**

- 候选 U3 记录到每帧 2 个 copy、1 个 draw；5000 线全量更新的五轮 p50 为 26.47/23.79/32.69/26.19/31.91 ms，各轮 p50 的中位数约 26.47 ms。
- U1 与 U3 同为 1 个 draw，copy 从 5001 降到 2；配对 p50 比值中位数约 0.348835，即约 2.87 倍改善。这是本轮支持 point 批量上传收益的更干净证据。
- dense 四臂所有轮次的 A/B/A2，分别对应的图像 SHA 一致；60 个实际 RGBA 文件只有 A/B 两种 SHA，与结果文件对应。该固定负载图像证据成立。
- 产品源码已有候选实现与 Offscreen 开关，默认关闭，尚未完成完整产品接入验收。报告所谓“待收编”需要说明这部分已修改产品源码。
- 没有追回此前约 6.5 ms 的快实验更新成绩；候选 prepare 约 20 ms，存在具体可修的 CPU 算法问题。

## P1-1：控制臂丢失 instancing，性能 GO 归因不成立

位置：`src-core/gx-engine/src/render/line/renderer/prepare.rs:227`。

`plan.build_instances()` 被放入 `self.skip_legacy_uniforms` 条件内；该开关关闭时，即使配置 instancing On，描述符列表也不构建。因此 c0/u2 的 instancing 实际关闭，u1/u3 才开启。

原始记录证实：

| 臂 | draw/帧 | copy/帧 | descriptor/帧 |
|---|---:|---:|---:|
| c0 | 10000 | 15000 | 0 B |
| u1 | 1 | 5001 | 320000 B |
| u2 | 10000 | 10001 | 0 B |
| u3 | 1 | 2 | 320000 B |

所以 u3/c0=0.2124 混合了已完成的 draw 合批与本次上传改造。当前 c0 不能代表 70d9d8a 中正确开启 instancing 的历史控制臂，也不能据此宣布 U1/U2 完整消融通过。

修复：将实例构建与 skip 开关分离，在全部 line/path 请求准备后完成 frame 级构建；skip 仅决定删除何种上传。先验证四臂决定性场景全部 1 draw、5000 instanced slots，再复测。新控制臂 copy 可能恢复 15001，以实际记录为准。

## P1-2：乱序 dirty windows 可丢失更新

位置：`src-core/gx-engine/src/render/buffer_arena/shadow.rs:272`，`gap_is_owned:313`。

merge_dirty 按写入顺序遍历，未按 offset 排序；gap_is_owned 在 end<=start 时返回 true。若先写 offset=32,len=16，再写 offset=0,len=16，合并将 last.len 设为 `(16-32).saturating_sub` 对应的 0，导致前后更新都无法正确发出。

请求重排、释放后 lease 重用均可产生非单调 offset；默认顺序 dense 场景不会触发。必须先排序/规范化区间，对重叠取 max(end)，从最终 shadow 取字节，并补逆序/重叠/复用回归源码。

## P1-3：被删除的 uniform/run 仍被当作 GPU 有效

位置：`line/resources/mod.rs:356,398`、`line/frame.rs::prepare_instances`、`upload/mod.rs::drop_writes`。

prepare 在写入时提前更新 uniform_key 和 arena_upload_generation，之后 skip 删除真实写入，但没有使该类 GPU residency 失效。下一帧 On→Off 或换 opaque/composite、数据与 key 不变时，可跳过补传，legacy encoder 读取旧值。当前 switch setter 只修改 bool，无法完成修复。

必须分开 CPU prepared、point resident、legacy uniform/run resident 和 descriptor resident；与 frame route/submit/abort 生命周期绑定。frame 中“有 instanced 候选”也不足以证明公开编码入口必然按该路径消费。尚未跑的路线切换/混合帧属于必要正确性验证。

## P1-4：shadow 重建后缺少活跃 lease 恢复

位置：`buffer_arena/mod.rs::set_merge_points/rebuild_shadow/grow_points`。

重建把所有 point owner 清为 Unowned；仅 acquire 会 claim。已有 lease 在扩容后通常继续复用，shadow_write 要求已拥有，可能直接拒绝。运行中打开 merge 时，既有数据还可能由于 generation/key 未变而不重传，后续修改触发未拥有错误。

需要恢复活跃 lease 的所有权并明确 GPU 全量重建/dirty 策略；不得仅清空 shadow 并假设下一次 acquire 自然修复。相关错误目前被 rebuild_shadow 吞掉，也应改为显式传播或有契约的禁用。

## P2-1：剩余约 20 ms prepare 存在 O(N²) 实现

位置：`upload/mod.rs:324-335`。

每个 span 遍历 drops.iter().any，复杂度 O(span_count × drop_count)。5000 线下删除表约 10000 项，候选本身仍遍历上万 spans；这与 prepare 从约 6 ms 增至约 20 ms 的现象相容，准确占比仍须分段测量。

应优先在实际消费者确定后不生成无用写入；过渡过滤使用具有真实 buffer 身份/generation 的索引、集合或稳定有序归并，避免全表嵌套搜索。当前 `(source,offset)` 无 buffer identity 的删除协议也需要收紧。dropped 数据仍保留于 staging arena，flush 会将整个 arena memcpy 到 staging；“被删除的字节未进 staging”的文档描述不成立。

shadow 的 take/clone/to_vec 还在每帧分配，尚未满足计划的稳态 scratch 复用目标。不要将全部 prepare 成本归于 shadow，也不能提前承诺修复后达到指定毫秒数。

## P2-2：Sparse/Style 场景未真正执行声明的负载

位置：`experiments/2026-11-14-bulk-short-line-update/src/runner.rs::build_models/set_frame`。

- Sparse 使用 touches_data 布尔值后遍历更新全部 model，没有按 every 选择子集。5000 sparse10/sparse100 的 point 字节均为 80000，与 dense 相同。
- alt_style=base_style，Style 的 is_static=true，实际上不产生样式更新。原始 Style 场景 descriptor 上传为 0 B。

因此相应“稀疏/样式回归通过”不成立。应给每种负载加入实际修改数量和上传行为不变量，先证明场景被执行，再评价比值。

## P2-3：报告、机器验收与身份材料不闭环

- pair.py 的 GO 只检查 p50<=0.50；不强制五轮完整、4/5 改善、p95、图像、copy、资源等闸门，不能作为完整自动准入。
- 各 JSON identity 只有输入/设备等信息，缺 source/lock/executable manifest，输出根未找到 run.json/source-manifest；无法凭该证据核对当前改动是否等于测量源码。
- 部分报告 p95/阶段相加/字节表与原始 JSON 不一致。U3 dense 实际 uploaded_bytes=479984、requested_bytes=840000、skipped_bytes=440000；requested-skipped=400000，差 79984 B 来自 point padding。直接用 uploaded-requested 估算 over-upload 会被 skipped 抵消而误报 0。
- 临时 handoff 首段称已跑，后文仍称所有 GPU/benchmark NOT_RUN，交接口径需要统一。

## 下一步命令范围

同一负责人先修上述 P1 与二次复杂度，补真实 Sparse/Style 与机器闸门。保持旧证据，生成新的 run_id 与源身份材料。先做小矩阵正确性，运行须用户明确要求；再用全部为 1 draw 的四臂做五轮配对。产品与 Surface 共用、生命周期验证通过后再删除被替代实现。

此次无需推倒描边数学，也无需寻找新论文。已经查到具体调度问题，优先将现有批量设计正确、高效地实现。主审未替助手执行测试或更改产品代码，未 commit/push。
