# 第三轮产品接入：主审静态审查

日期：2026-11-13。起点 HEAD：07631c9944717a4f14c964964088dc67147757ef。

后续状态：用户指定主代理自行收尾，四项P1已完成源码修复；新增回归仅编译，GPU/窗口仍未重跑。当前状态以 [收尾记录](2026-11-13-scheduling-product-closure.md) 为准。下文保留修复前发现及其依据。

结论：深度路线与共享 arena 已进入产品源树，离屏性能和等价证据有实际价值；本轮仍需修改，暂不关闭产品接入任务。当前工作区有三人未提交改动。本审查未修改产品、未启动构建、测试、GPU、窗口或测速，也未 commit/push。

## 已取得的结果

以下数值来自 C 的产品独立验证报告，属于其已运行证据，主审本轮未重新运行。

| 场景 | 深度/独立资源 | 深度/arena |
|---|---:|---:|
| 5000 透明短线 static | 26.67 ms | 19.02 ms |
| 5000 透明长线 static | 54.40 ms | 47.01 ms |
| 2000 透明长线 static | 28.54 ms | 24.48 ms |

5000 长线资源采集：RSS 约 1400 MiB → 340 MiB，统计内 buffer 创建数 15000 → 6、bind group 5000 → 3。arena 与独立资源在 C 的 7 个 workload 和 13 个探针上逐字节一致。所有臂仍有约 10000 draw；本轮没有完成 instancing 合批。

## P1-1：Surface 深度呈现必需的纹理 usage 缺失

位置：`src-core/gx-engine/src/render/depth/targets.rs:47`，`render/depth/present.rs::rebind`。

resolve 纹理只有 RENDER_ATTACHMENT | COPY_SRC，present bridge 将其用作 sampled texture。C 的 ordered-msaa 与 auto 窗口均出现 wgpu validation panic，源码仍保留该错误。

处理：A 明确 resolve 目标的呈现/诊断用途，补齐 TEXTURE_BINDING，确保 resize 创建的目标遵循同一契约；C 在获用户测试授权后复核两条深度窗口策略、实际 resize 和无读回显示。复核前保留当前失败证据。

## P1-2：arena 完成通知只接到一个离屏入口

位置：`render/line/renderer.rs::after_submit`；`render/offscreen/depth.rs:244`；`render/surface/depth_route.rs:264`；`render/surface/mod.rs:457`；两端 composite 提交入口；离屏 stamped 入口。

全树调用检索显示，产品提交路径只有 `offscreen/draw.rs:210` 调用了 `line.after_submit`。`commit_compute_validated` 只确认 compute/upload，没有 arena 完成通知。其他入口即使等待 GPU，也不会推进 arena 的 completed_frame。

后果：只使用深度、窗口或 composite 的调用者删除/替换 Artist 后，正 frame id 的 retired lease 无法回收；后续重复增删会继续申请范围和 slot，最终扩容或触及资源上限。现有 5000 churn 走普通离屏入口，无法证明这些入口的回收有效。

另一个边界：公开 `after_submit` 未校验 plan owner。外来高 frame id 的 plan 可错误推进本实例完成水位，破坏 retired lease 的安全回收条件。

处理：A 建立统一的提交确认边界，将 compute/upload 确认与 arena 完成通知组合，审计每个实际 queue.submit 调用点，明确公开 API 的 owner 检查以及外部提交契约；避免逐入口复制易漏的调用序列。B 补深度与窗口适配层可复用的生命周期验证方案。禁止用每帧 wait 掩盖通知缺失。

验证目标：深度/arena 连续多轮 add → submit → remove → completed → empty/rebuild 后 retired 收敛、容量有界；外来 plan 不改变完成水位；失败/未提交帧不冒充完成。

## P1-3：实线 arena → 虚线 independent 切换未使数据驻留状态失效

位置：`render/line/resources/mod.rs:198-224,335-395,480-512`。

可达序列：同一 LineId、同一数据 revision，先用 arena 绘制实线，再为请求设置 dash。后一次进入 independent 分支，释放 arena lease、创建新的独立 points/run_ids/uniform，但 resident_data_revision 和 uniform_key 仍来自 arena。`data_changed` 在分支切换前已算为 false；新 buffer 仅创建，数据和 uniform 上传分别被 `if data_changed`、`if self.uniform_key != Some(key)` 跳过。dash 读取未填充的新缓冲区，结果可能为空或错误。

`ensure_buffers` 未重置这些驻留 key，因此创建行为本身不会修复该问题。即使同帧改变 appearance 导致 uniform 更新，points/run_ids 仍有缺口。

处理：B 给出存储后端迁移协议和补丁，A 接入公共资源状态。以实际 buffer/后端身份管理驻留状态：新存储必须重新上传 points、run_ids、uniform，不能单靠数据 revision 判定。覆盖 solid → dash → solid、重复切换、同 revision、prepare 后放弃重试，并与全新 independent 控制渲染对照。

## P1-4：原任务要求的 legacy CoverageGeometry Atlas 安全边界未补

位置：`render/composite/frame/schedule.rs:59`，`render/composite/frame/encode.rs:89`。

公开 trait 的 encode_coverage_at 默认忽略 tile_y；Atlas 自动选择仍只看纹理尺寸/预算。只实现旧 encode_coverage 的调用方会被自动放进 Atlas，多层几何可能落到相同 tile。内置 LineCoverageSource 的 override 不能替所有 trait 实现提供保证。

这是此前已有风险，本轮任务明确要求修复，目前相关源文件未改。

处理：A 增加默认关闭的 tile 能力声明或等价的显式强制接口；自动 Atlas 仅接受能力完整的源，其余安全回旧策略。C 提供只实现 legacy 方法的源验证回退，并检查混合源帧。

## P2：检查和报告闭环

- 严格 clippy 仍有 upload/budget/tests.rs 的三条 assertions_on_constants 与 C 的 abi_contract.rs expect_used；B 的 `-A dead_code` 检查不等同无豁免严格检查。删除无行为价值的常量运行时测试或替换成边界行为检查，按仓库规范处理 expect。
- C 报告称 check_support 无法从公共 API 访问；当前 `pub mod depth` 和 `pub use select::{..., check_support}` 已提供 `render::depth::check_support`。纯能力矩阵可用此入口补齐，无需初始化 GPU，也无需新增重复 API。
- C 摘要称差异全部位于 AA 边缘，表格却列 cross 的 349 个平坦区像素及 longsin 的 88 个平坦区像素；需解释分类定义或修正文案。两个 shader 哈希一致只能证明 shader 身份，无法替代完整产品接线、uniform 与顺序的验证。
- B 报告的 arena 只覆盖 opaque 描述已过时，A/C 已验证 depth+arena。同步支持矩阵；计数区分创建累计、存活对象、容量和 prepare 增量。
- `LineArena::acquire` 每次调用 recycle，后者会排序/合并 free list；报告中的“每帧排序”未准确描述最坏调用次数。作为后续 CPU 合批调查项记录，当前不据此宣称已定位主要瓶颈。

## 给三人的收尾分工

本节列出后续修复与验证目标；本审查本身不发出启动测试指令。按用户要求，启动任何测试前须取得明确授权。

- A：P1-1、统一提交确认/owner 边界（P1-2）、Atlas 安全边界（P1-4），接收 B 的资源迁移补丁，修正自身严格检查遗留项。维持公共文件单 owner。
- B：P1-3 的状态迁移修复设计与定向补丁，协助 A 核查 lease 完成/回收语义。公共文件通过 A 合入，补充各入口 churn 验证材料。
- C：更新能力矩阵与报告矛盾，待修复冻结后，向用户列明并请求需要运行的定向测试/窗口 smoke；经授权再验证修复触发场景、arena/independent 等价与受影响性能。保留旧失败结果，不复用旧哈希声称新源码通过。

先收上述缺口，再启动短线 instancing 专项。下一轮的优化目标是降低 draw、绑定和 CPU 编码成本；当前19 ms/47 ms作为产品阶段观测值，最终可用对照应在修复后冻结源码上记录。
