# Fill 返工复审 R2

审查对象：`reports/2026-11-16-fill-rework.md` 与 `output/2026-11-16/fill-rework-final/` 对应源码。只读检查，重跑 manifest audit；未启动测试、GPU、benchmark。

结论：REQUEST_CHANGES。audit 当前 READY_FOR_REVIEW，30 文件源码指纹匹配；独立 Agg 透明参考、逐 Artist bind group、空附件探针删除及 main 拆分有实际改善。以下问题仍阻止产品接入及性能结论采信。

## P1-1：Benchmark 绑定和写入了两个不同的 uniform buffer

`src/bench.rs:338` 创建独立 uniforms，`:565` 将它传给 resources.prepare，bind group 因此引用这个 buffer。`src/driver/device.rs:216–220` 的 draw_frame 却传入 `self.uniform_buffer` 给 encode_frame，后者把本帧数据写进驱动自己的 buffer。

F2（bench.rs:623、666）与规模矩阵（:753、770）存在同样问题。候选 bind group 引用的独立 buffer 没有收到对应 uniform 写入，不能确认所测帧执行了预期可见填充；不能采信当前 F2、规模矩阵及其 GPU 完成性能解释。

修复：统一 FrameContext 中的 uniform buffer 身份、容量与 slot 布局，避免 prepare/encode 各自选择 buffer。各 benchmark 臂在计时外读回一次，要求非空、颜色/位置正确、与正确性驱动相同输入一致，再测速。修复后重新生成证据。

## P1-2：Data 两臂更新的几何不同，View 缩放没有传递到驻留 local

`src/bench.rs:521–541`：data 更新写入 artist.data_points；只有 baseline 重建 mesh，candidate 随后仍从未更新的 mesh.points 生成 display。两臂未绘制相同的数据更新，11.92→6.14 ms 不能作为等价 A/B 的加速结论。

view 分支更新 scale 并重算 display，但 resources.prepare 的 local 点上传仅由 data revision 触发（`src/candidate/resources.rs`）。transform-only 时只换了新 display 的中心 anchor，旧 local 点不缩放。Shader（fill.wgsl:84–86）仅执行 local + anchor，没有 scale。结果能移动中心，不能实现声明的完整缩放。

修复：将权威几何更新与三角化分开，两臂使用同一组最新点；candidate 只复用经过合法性证明的索引。View 使用常驻局部几何加显式视图变换，或承认现阶段需要重新上传。必须对真实 Pan/Zoom、Data A→B→A 与每帧冷重建做出图比较，不能仅检查零上传计数。

## P1-3：Uniform 打包依赖 slot 升序，顺序反转负例也被污染

`src/candidate/encode.rs:114–137` 按 artists.len() 估容量，却按 uniform_slot 写入；写入采用 Vec 尾部追加，target 小于当前长度时未覆盖目标位置。

例如资源顺序为 slot 1、slot 0：先 padding 到 256 写 slot 1，随后 slot 0 的数据追加到尾部，offset 0 保持零。`correctness.rs:598–600` 恰好把资源列表 reverse 后调用此编码。此时负例同时改变顺序与 uniform 数据，检测成功无法单独证明顺序错误可检测。

修复：按最高有效 slot 计算所需范围并检查容量；每块写入准确的 `[offset..offset+64]`，或在帧规划阶段统一重分配 slot 并刷新绑定。用稀疏 slot、乱序 slot、非零起点验证。顺序负例必须只改变画家顺序及相应 rank，保持每个 Artist 的几何/颜色参数正确，核对重叠区解析预期。

## P1-4：F2 仍未比较硬件 Indexed Draw，Expanded 臂与 Shader 不匹配

`encode.rs` 的两臂都调用普通 draw，shader 始终读取 `index_words[vertex_index]`。所谓 Indexed 是 shader 手动索引的 Vertex Pulling；所谓 VertexPull 是 CPU 展开点，但 shader 仍按原 mesh indices 读取它。展开点列表的下标语义已经变化，继续读取原索引无法保证绘制同一几何。

修复：明确两条真实路线：

- Hardware Indexed：set_index_buffer + draw_indexed；vertex shader 直接 points[vertex_index]。
- Storage Pulling：普通 draw；vertex shader 读取 indices[vertex_index] 后取点。

可另留 Expanded 作为第三实验臂，shader 直接 points[vertex_index]。先对同一非对称凹形 Mesh 检查图像，再比较。禁止将双重应用索引的错误归结为 draw_indexed 不可用。当前 37% 性能差与路线选择结论撤回。

## P1-5：Commit/Abort 仍未覆盖真实提交事务

`bench.rs:577` 在 draw_frame/queue.submit 之前调用 commit，正确性驱动也有同类顺序。prepare 已 queue.write_buffer；abort 只清 pending，无法撤销安排在 Queue 的写入。

已提交 A → prepare B → abort B → prepare A 时，resident_data 仍标 A，可能跳过 A 重上传；下一次 submit 仍会执行 B 的 Queue 写入。新增“首次 prepare 后 abort 再重试”测试不能覆盖这个回到旧 resident 的情形。prepare 也直接修改 uniform、anchor、draw counts，不能仅用两个 revision 字段代表事务完成。

修复：CPU prepare 与实际上传编码分离，尽量复用产品事务边界；提交成功后才发布对应版本。至少补已提交 A→B→abort→A、连续 prepare、扩容后 abort、提交前失败的真实图像回归，并与冷重建逐字节比较。

## 报告口径与收口

1. `primitive-spike-fill.md` 仍保留旧路线及旧 PASS，应顶部醒目标为历史失效，并链接最终报告；integration-patch.md 仍未更新。
2. 0.2 ms 假设针对 CPU Prepare；scale.json 的 frame_p50 是包含完成等待的帧端点，两者不能计算为“超预算 6–11 倍”。补 CPU prepare 字段后再判预算。
3. F2 实际代码只做两帧预热、每臂 30 样本，未按报告宣称执行五轮交替；scale 每格十样本。明确标为筛选数据，或按协议重跑。
4. encode_ns 与 cpu_submit_ns 几乎包围同一次 draw_frame，未分离 encode/submit，报告不可将两者相加。
5. 修复优先级：先统一资源身份和同输入基准，再修状态与寻址；正确性闭环后测速。当前先不追加批处理优化，不修改产品共享文件。

保留现有证据并标记 superseded；禁止通过改 manifest 哈希冒充重新验证。最终源码冻结后重新运行 audit，再交主审。
