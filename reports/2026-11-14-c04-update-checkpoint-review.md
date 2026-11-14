# C04 update 调度检查点审查

日期：2026-11-14。审查起点 HEAD：`e9d2784f78d92d60a2406503692b4b8808f653bb`。
范围：已停止写入的 A/B 交接、短线 instancing 产品接入、RendererConfig 迁移、上传批量实验。
本轮未运行 cargo test、pytest、GPU、窗口、图像对照或 benchmark。以下源码修复的运行验证全部 NOT_RUN。

## 结论与交付边界

本次保存为可继续开发的 Git 检查点；整体 REVIEW_REQUIRED。A 的短线批次已经进入产品，B 的上传合并没有进入产品。不得宣称 5000 线 update 已解决，或把旧源码性能/图像证据视作本次修复后的 PASS。

- 产品：统一 RendererConfig、共享 arena、depth 路线中的两点 Butt 实线 instancing、事务化 descriptor residency、修正后的统计与按需 trace。
- 实验：独立短线对照包、B 的 U0/U1/U2 上传规划与 replay 工具。
- 仍使用原路径的多点折线、Round、Dash、Curve 有独立能力职责，继续保留。当前 instancing 默认 Off。
- GX-E4 可从该检查点开展隔离探索；首轮建议一位负责人，先做驻留多点实线的 Vertex Pulling，复用几何公式并保留画家顺序。Round、GPU flatten、indirect 与 culling 分阶段验证。

## 审查发现与修复

### P1：instanced 深度公式使用了 OpenGL 映射

`render/line/instanced.wgsl` 曾输出 `1 - 2*(rank+1)/65536`，设计文档又假定 viewport 会应用 `(z+1)/2`。WebGPU clip 深度为 `0 <= z <= w`；w=1 时上述公式使 rank>=32768 变成负深度，并与 legacy 常量 viewport 深度不一致。

源码改为 `1 - (rank+1)/65536`，设计文档已纠正。参考 [WebGPU coordinate systems](https://www.w3.org/TR/webgpu/#coordinate-systems)。后续设备验证应覆盖 rank 0/32767/32768/65535、批次/legacy 交错与相同 sample 重叠。历史混合图像相等结果不能替代新 shader 的验证。

### P1：被中止上传仍可能覆盖旧 descriptor

`FrameUploads` 可以重新发出放弃帧的上传。若 stage B 后 abort B 仍将 A 认作 resident，后续 A 可能跳过上传，实际 buffer 却收到 B。

新增设备无关的 `instanced/resources/ledger.rs`，stage 改变内容时立即使旧 residency 失效；commit/abort 仅接受自身 token。原测试复制的 StageLedger 已删除，回归源码直接调用产品 DescriptorLedger；打包回归调用真实 64 B descriptor packer。新增 aborted replacement 回归源码，未执行。

### P1：B 的真实 trace replay 没有保留原字节

原 `Payload::Bytes` 被折叠成 seed，再生成另一组数据，无法证明真实上传 byte-exact。现通过 `Write::from_bytes` 保存原始 payload；检查长度、容量与溢出，同一 target 类出现多个 buffer identity/generation 时明确拒绝，避免混成一张虚构 buffer。

设备比较器此前顺序执行 U0/U2，共用已被上一臂修改的 buffer；drain 不会恢复内容。现两臂都恢复同一非零 prior frame 后再执行。设备检查依然 NOT_RUN；修复前 host/replay 结果不覆盖新源码。

### P2：诊断路径影响常规帧与资源回收

trace_ids 曾长期保存 buffer handle；uniform 诊断每帧记录 80 B 并复制 GPU handle。

现 buffer identity 仅在单次 capture 内有效，take/begin 释放旧身份表；payload 随 capture 释放。uniform write/consumption 仅在 trace 开启时记录。generation=0 代表当前采集器没有生产者 generation，不能当作全生命周期身份。

短线驱动原将 trace payload/JSON 开销混入最后一帧测量。现额外采集诊断帧，先结束计时与图像 capture；trace 文件写到指定输出目录的 traces/。trace 反映 CPU 交给上传器的字节，未证明 GPU buffer 已执行写入。

### P2：feature 组合与设备限制

仅启用 gpu 时，测试模块引用了 experimental-depth 专属函数/字段，导致 all-targets 编译失败；已补齐 cfg 门控。descriptor buffer 增长现在受 max_buffer_size / max_storage_buffer_binding_size 限制，超限返回 typed error，移除对应 expect 路径。严格 lint 发现的借用、枚举迭代和浮点判定等问题已修正。

## A/B 证据如何解读

A 的 n2000 static 记录为 20 帧累计 80000 → 20 draw，即每帧 4000 → 1；候选早期 line_draws=0 属于漏计，已修正。约 6.485 → 2.158 ms 属于助手先前源码/设备记录，不能作为主审修复后性能。

B 在已知 padding 内容的模型中得到 15001 → 5003 copy，额外 119976 B。真实 trace 的 padding 内容没有建立所有权，保守规划仍为 15001 → 15001，故无可合入的 bulk 实现。

真实 trace 的旧 19 帧聚合 On/Off 约 75.70/86.24 ms，只能说明那次运行的表现；它没有证明新的上传合并收益，也不能与历史 110 ms 直接相减归因。wait 包含 GPU copy、绘制、驱动和同步影响，不能将 encode+submit 视为优化收益的数学上限。先前 staging 只打包 payload，并不自动持有目标槽位空洞内容。

后续上传方案需明确 shadow/padding ownership、写入顺序、扩容/释放/重用、提交与中止；再进行同输入同构建的控制/A-only/B-only/A+B 配对实验。

## 本轮检查

日志：`output/2026-11-14/root-review-checks/`。

- workspace build、core all-features lib build：通过。
- 严格 Clippy all-targets：workspace、core gpu、experimental-depth、experimental-composite、all-features 均通过；仅编译测试 target，未执行用例。
- B 独立实验严格 all-targets Clippy：通过。
- 短线独立实验严格 Clippy：未通过，现有实验 harness 有 10 项 lint（嵌套分支、参数数量、chunks 等）；不据此宣称实验零警告。普通编译与格式检查结果见检查日志。
- 所有运行时验证：NOT_RUN。没有生成新的性能、图像或验收 PASS。

## 文件与继续开发

审查前 95 个待处理文件已保存到 `output/2026-11-14/pre-root-c04-review/workspace-before-review.zip`，manifest 记录原 HEAD、文件数量与 ZIP SHA-256。保留 tmp 交接和原始 output；未清除唯一证据。

旧 RenderOptions/new_with_arena 产品接口与活跃 Rust 调用已迁移为 RendererConfig；新增的 instanced 上传/编码协调已从约 934 行 renderer.rs 移入 renderer/instancing.rs；新的 ABI、classify、resources/ledger、pipeline 各有职责，产品不依赖实验目录。文档保留历史数字并增加本审查优先说明，避免将实验模型与当前产品状态混用。

下一步先由授权执行者验证本次正确性修复；E4 同时可在独立实验目录研究，不覆盖当前内核或自行放宽图像阈值。C04 的更新性能与完整验收继续保持待办。
