# 工作区整理与下一轮实验基线

用户要求先整理工作区，再准备透明调度实验计划，由用户安排工兵执行。本轮不启动测试、GPU实验、benchmark或助手，不 push。

## 整理内容

- 整理前 HEAD：`d6632875f603fb08002d4449da7655cc1d91ed57`。
- 整理前169个待保存文件已保存于 `output/2026-11-13/workspace-checkpoint-pre-clean/`：tracked binary diff、pending-files.zip、逐文件大小与SHA-256、原始status。
- 根目录空文件 `0` 移到 `tmp/workspace-checkpoint-20261113/quarantine/root-zero-file`，保留备份，未删除独有内容。
- 删除 line README 末尾多余空行。产品源码没有随此次整理进行算法重写。
- 产品/正式回归/工具/实验驱动/手册/报告按既有职责入库；tmp与output继续被忽略，环境、构建和运行证据不混入源码提交。
- 历史实验与日志暂不删除、不搬动，避免破坏报告引用。整理结果通过版本检查点固定，无需为“干净”丢弃待审工作。

## 检查点性质

该检查点保存当前实验性实现，包含C04协议、coverage/composite、上传池、Atlas、C05轴求解/对照设施与文档；保存不等于这些能力全部accepted。已有报告保留其原始源码身份，不能换算成此次检查点的新执行结果。

保留的已知项：

- 多Artist透明路径的全幅coverage与sequential fallback规模问题：2000条约4001个render pass；5000透明Artist触发4096上限。
- 每Artist独立GPU资源与RSS增长；需要共享arena实验证明具体改善。
- Atlas公开CoverageGeometry接口的默认tile方法安全选路问题，见 `2026-11-13-atlas-integration-review.md`。
- upload budget测试中的纯常量断言导致all-targets严格Clippy报告失败；此次整理没有擅自将其写成通过。
- C05完整集成、文字、完整图表、3D及正式图像/资源/性能验收仍按各自任务推进。

## 验证与后续

本轮仅做文件归位、备份、差异与文档检查；未启动测试或新的性能实验。新实验计划写入docx固定文档，任务书集中tmp，工兵由用户自行安排。实验使用指定提交的不可变源码副本，避免与其他助手相互覆盖。

Git检查点与计划提交的实际hash由最终交接报告或 `git log` 查阅；不为把提交hash写回正文再次制造未提交改动。
