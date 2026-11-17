# 工作区清理与下一阶段检查点

日期：2026-11-17。目的：保存混合开发现场，让下一位执行者从可定位版本接续。Checkpoint 不代表功能正式验收。

## 本轮整理

- 全部现有源码、实验源程序、锁文件、测试源码与历史报告保留，纳入本地 Checkpoint。
- `experiments/**/output/` 与 `experiments/**/target/` 加入忽略规则。生成图片/数据留在原地，无删除和移动。
- Marker 本地旧产物清单与 SHA 保存于 `output/workspace-checkpoint-2026-11-17/preserved-marker-evidence.json`。
- 清理前 tracked Diff 备份于同目录 `tracked-before.patch`，Git 状态与旧 HEAD 也已保存。
- 未使用 reset/clean/stash；未启动测试/GPU/窗口/测速，未推送远端。

## 改动分区

| 分区 | 包含 | 当前边界 |
|---|---|---|
| C05/C06 | 布局、文字、契约、Oracle、交接报告 | 基础实现接通，OR01 与最新内核运行验证仍开放 |
| 内核修正 | 可见标签、Rotation 错误、Surface Abort/回执、阶段计时 | 静态构建与组合 Clippy 通过；见 kernel-finalization 报告 |
| Fill/Image 产品 | Primitive、共享上传、Scene、两个 Backend、正式验证源码 | 已有产品实现，待完整联合验收；不可从零重建 |
| Primitive Spike | Fill/Image/Marker 实验及锁文件 | 算法参考；产品不得导入实验实现 |
| Chart 玩具 | 既有交互/矩阵/性能源程序 | 保存历史，按用户要求停止投入 |
| 其他旧改动 | GPU Line rejection 示例等 | 原样保存；Checkpoint 不额外授予验收状态 |

## 当前有效入口

下一阶段唯一执行入口：[原生二维图元底座任务书](../tmp/native-primitives-closure/task.md)。任务书位于 `tmp/`，设计与事实报告分别保留在 `docx/` 和 `reports/`。

优先级：Fill/Image 产品缺口 → Marker 机制与产品接入 → 统一帧/资源契约 → C09 前置交接。C07 后置；T4–T6 独立；玩具与 30 号性能实验任务当前暂停投入，不是本轮主线。

提交说明与 `git log -1` 用于定位清理 Checkpoint；工作树应在本轮完成时为空。后续开始前仍需重查 Git 状态，以免覆盖其他人在交接后的改动。
