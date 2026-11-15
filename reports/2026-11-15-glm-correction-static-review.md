# GLM 修正轮静态复审

日期：2026-11-15。主审未启动测试、Benchmark 或 GPU 实验。

## 判定

整体质量：`8.5/10`。上一轮 P0 已闭合；产品集成可进入授权验证。Acceptance 仍有两个 P1 证据身份问题，删除 Composite/Coverage 前需要处理或在新 Runner Receipt 中闭合。

## 已通过静态审查

1. `double_gate()` 的非适用负例分支使用 `continue`，不再提前成功。
2. 第 3 条与最后一条负例篡改均能触发失败，覆盖循环首尾。
3. Gate Script SHA-256 被冻结并复核。
4. 21 个阈值常量从冻结脚本重新提取并比较。
5. AA Family Budget 与 `gates.json` 逐字段比较。
6. T3 运行末尾生成 Create-New `run.json`，包含完整产物清单。
7. 缺省 Source Commit 显式标为 `UNTRUSTED`。
8. `ColorRepresentation` 已移到 Leaf Contract，Depth/Output 概念环解除。
9. 旧评估目录保留，新标准生成独立 v2 评估目录。

## P1：Semantic 常量存在两个真源

Standard 同时保存：

- `double_gate.semantic.*`
- `double_gate.scripts[].constants`

Evaluator 重新提取并比较 `scripts[].constants`，没有把这些值与 `double_gate.semantic.*` 逐字段比较。当前 JSON 两者一致；未来人工编辑可能产生分叉。

建议二选一：

1. 删除 `SemanticGateConstants` 重复字段，脚本常量表成为唯一真源。
2. 增加显式映射并逐字段比较。

AA 的 `strong_delta` 也应采用相同规则。

## P1：T3 Source Identity 仍是声明式

`source_commit_trust = "TRUSTED"` 只表示调用者传入了字符串。程序没有验证：

- 字符串是否为当前 Git HEAD。
- 工作区是否 Dirty。
- 核心渲染源码与可执行文件 Hash。
- Cargo.lock / Shader 输入身份。

`run.json` 的产物 Inventory 完整，Source Inventory 只含 `main.rs` 与 `png.rs`。正式冻结 Baseline 时应由统一 Runner 写入当前 Content-Tree Hash、Cargo.lock Hash、Executable Hash 与 Dirty 状态。手工 `--source-commit` 建议命名为 `DECLARED`，避免形成已验证的语义。

## P2：Honest Maxima 只校验结构

Standard 要求每个 Family 恰有一条 `honest_maxima`，Evaluator 没有将其数值与 Calibration 文件逐字段比较。该字段目前不参与 PASS 计算。建议补齐比较，或移出强制标准字段。

## 最终状态

```text
Product Contract       PASS_STATIC
Frame Transaction      PASS_STATIC
Feature Matrix Code    PASS_STATIC
Double-Gate Loop       PASS_STATIC
Threshold Binding      CONDITIONAL_PASS
T3 Runtime             NOT_RUN
Current-source Receipt NOT_RUN
```

下一步可由 Owner 授权运行固定验证。若新 Runner Receipt 绑定当前 Content Tree，并让 `honest_maxima` 与重复常量问题在删除任务前解决，则可以进入 Composite/Coverage 退役审查。

## 最终复审补记

GLM 后续已经闭合上述三个项目：Typed Threshold 与 Script Constant 显式映射、`honest_maxima` 与 Calibration 逐字段比较、T3 Content-Tree/Executable/Cargo.lock 身份。

主审静态检查发现 T3 Workspace 定位使用 `CARGO_MANIFEST_DIR.ancestors().nth(1)`，实际得到 `workspace/experiments`，真实运行会找不到 `src-core` 与根 `Cargo.lock`。主审已完成局部收尾：改为向上查找同时含根 `Cargo.toml` 与 `Cargo.lock` 的祖先，并把根 Manifest、Engine Manifest、Experiment Manifest 和 Lock File 全部纳入 Content-Tree Identity。

该修复未运行。最终状态：产品与验收代码 `PASS_STATIC`；T3/GPU/Runner Receipt 仍为 `NOT_RUN`。
