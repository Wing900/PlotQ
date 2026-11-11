# 2026-11-10 交接：Rust-first 开发手册与目录整理

## 问题

原 README 强制所有新代码先写入 exp，无法表达“直接写模块、实验调用、正式回归”的开发方式；产品、实验、验证和报告散在工作区外层。需要形成开发者每天可执行的流程和质量证据链。

## 假设

集中项目根、明确模块职责和区分 Draft/accepted，有助于接续开发与审查。本文无性能改善主张。

## 方法

根据用户讨论选择：图像语义双闸门；docx 文件夹存 Markdown；核心、算法原型与实验使用 Rust，Python 仅兼容和官方对照薄层。取消强制 Exp 先行，允许模块优先与探索优先两条路径。

## 环境

工作区 D:/project_2/matplotlib-GX-dev，PowerShell。当前 GX 未初始化 Git。没有重新检测工具链或运行 Baseline。

## 命令

使用 Get-Content、rg、Get-ChildItem 阅读，apply_patch/Set-Content 编辑；Move-Item 迁移前检查源绝对路径属于工作区、目标属于 GX、目标不存在，使用同一 PowerShell 执行移动。官方源码未修改。文档检查命令与结果在本报告末尾追加。

## 原始数据路径

本轮无实验和 benchmark 产物。交付为 README、docx/ 手册与本报告。目录迁移是维护操作，未创建运行 run.json。

## 结果表

| 项目 | 状态 |
|---|---|
| 目标与假设登记 | 已写入 docx/01 |
| Rust 模块、薄层、依赖与状态契约 | 已写入 docx/02 |
| 每日流程、两条开发路径、验收提交交接 | 已写入 docx/03 |
| 性能异味与审查规范 | 已写入 docx/04 |
| 官方 Baseline、语义/图像/性能/资源验收 | 已写入 docx/05 |
| 任务、报告、提交、交接模板 | 已写入 docx/06 |
| 目录整理 | 外层 exp、test-GX、test、report、output 分别迁入 experiments、tests、tests/upstream、reports、output |
| GX 实现或渲染实验成果 | 无 |
| 测试、实验、构建、服务 | 未运行 |
| Git commit/push | 未执行 |

## 结论

从模块开发、实验调用、正式回归到验收提交的流程已文档化。目录迁移只涉及本工作区已有记录、占位目录与工具链 smoke 源文件，未迁入旧项目实现。旧研究仅供参考，停止沿用旧 Python 热路径补丁方案。

## 局限

IR/FrameProgram、Rust 状态权威仍为待验证架构。当前没有实现 Runner、基准图集、构建配置、正式测试或 Rust 引擎。SSIM 等初始目标需要经真实 case 校准，无法直接宣称图表已正确或整体已加速。

## 下一步

建立 Cargo workspace、gx-engine 和 gx-python 构建边界；定义 Line2D 数据/更新/错误契约；用 Rust 实验驱动调用 Rust 模块。建立官方隔离环境与中立场景规格。用户明确要求后运行验证，生成首批 Baseline 与候选对照，不沿用历史环境声明冒充真实版本。

历史文件内容保留原文；旧路径使用 README 迁移表查找。后续从 docx/03 与本节开始，不重新执行旧项目实验。

## 追加：文档检查结果

通过 PowerShell 读取 README 与 docx/ 下 Markdown，解析本地 Markdown 链接并用 Test-Path 核对文件存在；共检查 8 份入口/手册，断开的本地链接为 0。通过 rg 检查 Rust-first、模块优先、无 GX 渲染成果和待验证措辞；确认工作区主要目录已收敛为 matplotlib 与 matplotlib-GX。

本项是文档与文件结构检查，未导入产品、未运行测试/实验/绘制/构建。无法替代未来代码验收。
