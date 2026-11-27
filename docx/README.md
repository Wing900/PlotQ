# GX 开发手册

**当前入口：C09与C10原生首版已结项，下一阶段为C07 Python产品接入。** 见 [C09结项](../reports/c09-native3d-closure.md)、[C10结项审计](../reports/c10-native-interaction-closure.md)、[C10协议/支持域](32-c10-native-interaction.md)。C10包含百万点、最终真实OS矩阵及资源证据；跨DPI硬件/GPU时间缺测、性能边界和GPU lint旧债显式保留。下方阶段记录为历史。

**原生二维图元底座已收口：[31：原生二维图元底座收口](31-native-primitives-closure.md)。** 执行任务书见 [原生二维图元底座执行任务书](../tmp/native-primitives-closure/task.md)，本轮结果见 [收口报告](../reports/2026-11-17-native-primitives-closure.md)。状态为 **STATIC_CHECKED / RUNTIME_NOT_RUN**：静态复审判定首次交付的 Marker 不可用，已按 R1–R6 返工，协议文档为 `output/2026-11-17/native-primitives-closure-01/marker-contract.md`。C07 后置，玩具停止投入；旧文档的默认运行授权不覆盖用户最新“未经要求不启动测试”的约束。

本目录使用 Markdown，名称 `docx/` 按项目约定保留。面向第一次接手项目的开发者，也作为每日开发入口。

2026-11-16 下一阶段：[Fill / Marker / Image 算法调研情境](25-fill-marker-image-research-context.md)。该文说明现有调度原理、三类图元的研究问题及后续三路实验设计。后续派发计划默认允许任务相关测试、GPU 对照与测速，授权规则见 [开发流程](03-development-workflow.md)。

## 必读顺序

三路执行协议：[26：Primitive Spike 计划与机械自检](26-primitive-spike-execution-contract.md)。分发任务在 `tmp/primitive-spikes/a-fill.md`、`b-marker.md`、`c-image.md`；统一自检入口 `tools/gx-spike-audit/audit.py`。

**当前路线优先阅读：[GPU 折线主路线与 lyon 退出计划](12-gpu-line-primary-route.md)。** 2026-11-11 已实际删除旧 CPU/lyon mesh 链路；新 `render/line/` 的首版 2D GPU 折线已落地：prepare、静态 WGSL、Surface/离屏同帧接入。旧 CPU mesh 文档（09）仅作历史说明。

1. [项目目标与假设](01-project-and-hypotheses.md)：为什么开发、哪些已经确定、哪些仍待证明。
2. [目录与模块边界](02-architecture-and-modules.md)：代码放哪里、模块如何依赖、何时需要修改 Matplotlib。
3. [每日开发流程](03-development-workflow.md)：开工、实现、实验、正式测试、验收、提交、交接。
4. [性能代码规范](04-performance-code-standard.md)：性能异味、解耦与第 3.2 节上传/缓存/帧调度要求；新热路径开工前填写每帧工作表，交付核对整帧成本与资源边界。
5. [质量与 Baseline 验收](05-validation-and-baselines.md)：如何证明图表正确，如何证明加速真实。
6. [工作模板](06-work-templates.md)：任务卡、模块说明、实验报告、验收与每日交接模板。
7. [首个 Line2D 模块](07-line2d-first-module.md)：当前代码契约、更新失效、错误、实验和后续边界。
8. [一个月实施计划](08-one-month-delivery-plan.md)：70% 提议分母、四周里程碑、助手分工/时间盒、风险调整与月底交付。
9. [已退役：显示空间几何生成器](09-stroke-generator.md)：旧 CPU/lyon Mesh 契约的历史记录；当前实现已删除，替代入口为 `render/line/`。
10. [统一验收入口](10-unified-acceptance.md)：标准 profile、命令、授权、五闸门、状态与机器证据输出。
11. [线性坐标轴刻度](11-linear-axis-ticks.md)：Locator/Formatter 分离、显式 Axis 输入、支持范围与待验证项。
12. [GPU 折线主路线与 lyon 退出计划](12-gpu-line-primary-route.md)：当前主路线、已删除旧链路、render/line 骨架、精度/删除/验收边界。
13. [必做 C09：原生三维投影兼容计划](13-native-3d-compatibility-plan.md)：用户选择 Rust/GPU 相机、投影与排序；三维折线、散点、曲面、轴/交互/API 的必做阶段、目录和验收。
14. [渲染调度实验计划](14-render-scheduling-experiment-plan.md)：深度去重透明直绘、共享 GPU arena、独立 oracle 与规模验证；已进入产品接入阶段，最新修复和待运行项见第14节及产品收尾记录。
15. [单人短线 instancing 实验](15-short-line-instancing-experiment.md)：历史实验计划；产品接入及当前缺口以最近审查为准。
16. [批量更新详细计划（E4-U）](16-bulk-update-and-e4-foundation-plan.md)：本轮已保存1 draw/2 copy与A/B证据，完整2 ms目标未达，当前状态以收工记录为准。
17. [C04退出条件与完整2D切片](17-c04-exit-and-next-slice.md)：退出条件保留，横向优先排程已被用户最新决定覆盖。
18. [GX-E6 CPU Prepare极限优化](18-cached-dense-batch-prepare-plan.md)：性能专项目标继续开放；稳定资源索引、逻辑布局缓存与融合准备，prepare≤1 ms目标、分阶段实验和产品接入。

19. [C04接入交接](19-c04-integration-handoff.md)：夜间工程收口、当前验收边界、明早C05/C06职责与共享调度消费契约。

20. [GX-T文字与增量布局实施规格](20-gx-t-text-and-layout-plan.md)：用户任务书的T1–T6阶段闸门、模块所有权、A/B共享布局、Atlas/旋转/计时补充及工兵任务。

21. [C04统一验收与交接](21-c04-unified-acceptance.md)：固定命令、Surface生命周期、17帧官方对照、对称配对测速和内容回执。
22. [Ordered MSAA 主线及 Coverage/Composite 退役计划](22-ordered-msaa-primary-and-composite-retirement.md)：路线 1 能力闭合、正确性与性能闸门、最终颜色目标接线，以及路线 2 的冻结和整套删除清单。

23. [C04单主线最终接入计划](23-ordered-route-final-integration.md)：A/B职责、透明背景、Paint、FinalColorTarget、文字与窗口接入，以及路线2最终删除。

24. [Render Core / Primitives 解耦计划](24-render-core-primitives-decoupling.md)：旧路线删除后的目标目录、Core/Primitive/Backend 单向依赖、Frame Transaction 与 Target Contract、分批迁移和代码规模闸门。

## 文档职责

27. [Fill 产品共享调度接入](27-fill-product-integration.md)：共享资源、混合顺序、事务、冷/热测速端点与待验收项。
28. [Image 产品接入](28-image-product-integration.md)：纹理事务、Scene 排序、Offscreen/Surface 出口与待验收项。
29. [C05/C06 基础切片收尾任务书](29-c05-c06-closure-execution.md)：联合验收表、执行入口、静态检查与交接要求；本轮结果见 [收尾报告](../reports/2026-11-17-c05-c06-closure.md)。
30. [Kernel 性能实验交接](30-kernel-performance-experiment-handoff.md)：实验候选与产品接入的边界。
31. [原生二维图元底座收口](31-native-primitives-closure.md)：Fill/Image/Marker 三条产品链路的支持表、Marker 的数据坐标与视图解耦、三条独立 revision、失败边界与未执行项；结果见 [收口报告](../reports/2026-11-17-native-primitives-closure.md)。

- `docx/`：当前有效的设计、规则、流程；随项目演进更新。
- `reports/`：带日期的实验事实、失败结论、验收、ADR 和交接；历史结论追加修订。
- `tests/`：机器可执行的验证规格与经审核的 Baseline。
- `output/`：脚本生成的原始证据，通过运行 ID 与报告关联。
- `experiments/`：实验驱动程序、场景、原型与诊断探针。
- `acceptance/standards/`：版本化验收标准；变更阈值和 required 范围需要审核。
- `tools/gx-acceptance/`：统一计划、执行与证据评估入口。
- `tmp/<task-id>/`：临时提示词、指令、脚本与草稿；正式结论和唯一证据需归位后再按授权清理。

规则冲突时以用户最新指令为准。未经用户要求不启动测试；本文描述的验证流程本身不构成运行授权。文档中的目标、示例字段与建议模块均不得当作已实现能力。
