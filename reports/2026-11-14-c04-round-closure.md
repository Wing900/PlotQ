# C04 本轮收工：批量更新检查点与阶段边界

日期：2026-11-14。起点HEAD：70d9d8a。本轮收工由用户明确要求，允许Git检查点提交；未push。
当前提交性质：experimental检查点，功能已实现但C04整体未验收，不将暂存/提交等同PASS。

## 当前能够说明什么

- 产品已有GPU-resident折线、ordered MSAA透明路径、共享arena、两点短线instancing与批量point shadow；不是每帧CPU光栅出图。
- 5000短线更新的候选在最新A短样本中为1 draw、2 copy，p50 8.49–9.45 ms，prepare均值约5.03–5.86 ms；只有30帧筛选，不能声明稳定五轮性能或完整2 ms目标通过。
- A v3固定输入的A/B/A2跨控制/候选SHA一致；助手记录了定向CPU/GPU回归。主审未重新启动测试。
- B最终r9/r10修正业务端点与GPU区间，冻结探针无观测完整帧10.11–11.33 ms，驻留render约1.54–1.77 ms、更新render约1.88–3.18 ms、实际flush约28–45 µs。B冻结版与A产品不同，禁止拼接阶段数字或宣称A的GPU成本已被测完。
- 先前错误控制臂、重复wait、混入query读回及错误驱动归因保留在历史报告，最新审查修订优先。

## 本轮收口动作

1. 保留所有助手产品改动、独立实验源码与原始报告；修正普通gpu feature下descriptor_bytes的unused_mut门控。
2. cargo fmt整理当前workspace；严格Clippy all-targets对workspace、core gpu、gpu+experimental-depth、all-features均exit0，编译测试target而不执行测试。
3. 独立bulk实验按自己的manifest做格式与严格all-targets Clippy，exit0；workspace build与core all-features lib build、workspace fmt --check也均exit0。没有启动正式测试或GPU运行。
4. README、开发手册索引、月计划与批量更新计划同步到本轮实际状态；撤回计划顶部错误的“PASSED/15000→2/0.2124归因”。
5. 正式阶段边界见 `docx/17-c04-exit-and-next-slice.md`。不改已冻结acceptance阈值，不伪造runner或基线批准。

## 尚未关闭的产品问题

- 实际路由：skip目前按FrameAlphaMode::Experimental门控；composite也可能使用该alpha准备模式。需由不可变frame consumer/route证明该slot实际被instancing编码，否则本帧legacy数据可能被漏准备。Opaque修复不等于覆盖全部入口。
- Shadow：运行中重建后只恢复claim、不恢复payload；稀疏更新跨未填充的live区域时可能上传零。需要恢复或明确阻断未就绪区间，覆盖开关、扩容、复用与abort。
- 资源/结构：每帧pending Vec、run范围复制、frame plan重建、buffer clone和厚resources文件仍有优化/拆分空间；不以代码行数代替行为证据。2 ms专项继续保留。
- 负载身份：当前实验仍无条件alternate style，Dense/Static/Sparse名称不足以表达真实更新。需修正并重新冻结输入，再正式配对。
- 验收：该C04批量/透明切片没有完整接入独立版本化统一profile；图像、资源、性能预算/runner按原规则收口，缺失项保持NOT_RUN或REVIEW_REQUIRED。

## 归档与复现

本地归档位于 `output/2026-11-14/c04-round-closure/`：
- workspace-before-closure.zip：收口前38个待处理文件。
- e5-handoffs-and-b-probe.zip：A/B交接、B冻结源码与探针等187个角色材料及共用任务书，不含target构建缓存。
- archive-manifest.json：起点HEAD、文件列表、ZIP SHA256。本地归档不等于异地备份。

A最新可复核产物：output/2026-11-14/e5-a-v3；B最终：e5-b-r9/e5-b-r10。原tmp/output保留，未删除唯一副本。B探针只在归档/实验材料中，不被复制为第二套产品renderer。

构建/静态日志与最终提交记录写入同一closure目录。C04公开性能不可从归档动作、Clippy或Git干净状态推导通过。
