# Round 与无读回主测速整合

日期：2026-11-11。范围：代码审查、冲突整合、静态检查、清理与本地提交；未执行测试、GPU 图像或测速，未 push。

## 整合来源与结果

- `c93f48d` 保存原主工作树的无读回主测速变更，基于 `7987ffa`。
- 合并 `round-cap-join` 的 `ca7eb8b`（实现提交 `2e70d2a`），保留分支与 worktree。
- 解决共享 runner/profile 路由、paired worker 统计与端点、环境身份和文档冲突；删除重复的 `is_gpu_line_profile` 定义。
- 保留 v1 历史读回口径；基础线 `gpu-line-v2` 和新增 `gpu-line-round-v2` 使用相同的“更新到本次 submission 绘制完成，无像素读回”端点。
- Round 有独立的 Round/Agg 工作量，不用 Butt/Bevel 冒充相同样式。新 Round v2 固定 24 帧，六测速规格；尚未执行。

所有旧测试/图像/测速仅支持其生产提交。合并改变源码，旧回执不能宣称当前树通过。新的 Round fan 也改变图像，必须重新对照。

## 审查发现和处理

ds1017 只读审查固定 Round 提交，完整报告见 [专项审查](2026-11-11-round-audit-ds1017.md)。开始 16:00:18，结束 16:07:14，用时约七分钟。

1. **Round 不是 pygfx 成品移植**：节点展开和 join 思路有参考，完整圆盘 fan 是 GX 自己选择的实现。不存在“照搬成熟 Round 算法即可保证正确/高效”的证据。
2. **短线正确性缺口**：旧内部完整圆盘可能越过很近的 Butt 起止端点；报告的并集证明忽略了段长。当前 shader 内部 join 改为由 incoming/outgoing 的 signed turn 决定的外侧圆扇区；端点 cap 保留圆盘。加入左右转两帧短 Butt-ended run 和外溢 empty ROI。源码修正已通过 Naga，实际光栅与 Agg 对照 NOT_RUN，不能宣布缺陷已通过验证。
3. **性能成本**：16,384 点、2pt 时旧 Round/Round 491,520 顶点，base 196,608，2.5 倍；静态/视图无逐点 CPU 重建。旧 Round/base 数据同读回端点、分开运行并池化，不是交替配对，不能将整帧倍率直接归因纯 GPU。当前仍保留相同 fan 顶点预算；外侧扇区修正不宣称降低顶点数或解决性能。
4. **弦高上限**：`N<=32` 时，0.2px 目标仅在半宽约 41.53px 内可满足；旧报告约 51.8px 的数值错误。本轮明确限制，未自行宣称极粗线已达标。后续需选择显式拒绝、增加细分或换覆盖算法，并验证边缘质量。

Round 保持 experimental。接下来先在同一新端点测 Round 专项和 base，按实际阶段定位顶点/片元/提交/等待成本，再比较外侧圆弧 fan 与解析覆盖。未冻结预算和 Baseline 不自动 PASS。

## 实际检查

- `cargo build --workspace --locked` 成功。
- 严格 workspace/all-targets Clippy 成功；仅编译测试 target，不执行。
- fmt 检查。
- Naga 30.0.1：`WGSL_OK entry_points=4 globals=3`，Uniforms 64 bytes。只做静态解析/验证，未创建真实设备管线。
- `gpu-line-v2` 和 `gpu-line-round-v2` 的只读 plan：CONFIG_VALID，execution=NONE；输入/ROI/hash/六工作量校验通过。

本轮没有 cargo test/pytest、GPU 渲染、图像生成、性能实验或历史回执升级。最终构建/静态检查不能替代未来的合并后回归。

## 清理

移除三个只用于历史验收的 detached checkout：`tmp/c03-final-head-worktree`、`tmp/c03-final-worktree`、`tmp/c03-head-worktree`。删除前检查绝对路径、未跟踪文件和忽略内容；只有构建缓存与一个主 baseline 环境 junction。该 junction 先单独解除，主 `.venv-baseline` 保留。所有 tracked 差异和原 HEAD 记录归档到 `tmp/round-integration/retired-checkouts/`，然后用 Git worktree remove 正常移除。

保留：Round 独立 checkout/分支、主 output 原始证据、所有历史报告、其他 tmp 与环境。未运行全局 clean/reset，未批量删除草稿。主项目 Git 工作树在本次 merge commit 后应为空；忽略的证据/缓存仍在。

## 后续范围

遵照用户决定：完整 C03 优先，下一阶段仍是 Round 边界验证/性能、Square、dash pattern/offset/相位、二次/三次 Bezier、闭合路径及其退化/精度与专项对照。C04 裁剪、C05 轴线不抢在完整 C03 前面。C03 未完成，不能以本次合并替代完整能力交付。

---

## 2026-11-11 复验补充

合并后已完成最终复验，先前“待执行”状态到此结束：

- `gpu-line-v2`：`output/2026-11-11/165452-final-gpu-line-v2/`，源码 `570be9e7…`，工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN。
- `gpu-line-round-v2`：`output/2026-11-11/164521-optimized-round-v2/`，同源码，工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN。
- 修复：Round 内部 join 补上内侧三角；short-butt 反例 ROI 从 Agg 内侧 join 区域移到完整圆盘才会误画的对面象限。旧失败证据保留。
- 优化：cap 完整圆盘、join 外侧半圆扇区加内侧三角；dense Round/Round 顶点 540,672 → 344,082，GPU/pass 微基准 0.2866 → 0.1841 ms。10 轮 GX-vs-GX A/B 中 dense-pan/update 有有限 p50 收益，small 与 p95 慢帧无稳定改善。
- Round 仍 experimental；图像阈值、性能预算、SSIM、资源 runner 均未完成。完整证据见 [复验与优化报告](2026-11-11-round-verification-optimization.md)。
