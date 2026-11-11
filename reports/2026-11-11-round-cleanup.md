# Round 修复版整理与旧 worktree 清理

日期：2026-11-11。保留 Round cap stride 修复、cap/join 范围单一来源和已实际验证的行为；两个没有稳定收益的局部优化不保留。未 push。

## 代码与检查

纳入本地版本：`round_geometry.rs`、相关 WGSL/调度/统计修复、回归源码、Round 多 run 与阶段诊断入口、算法选型/验证报告和固定 ROI 修订。没有扩展基础折线管线，没有新增 CPU fallback。

整理前逐文件核对最终 Round 运行 `185313-final-round-correctness` 的 176 项源码身份，全部匹配。助手此前实际执行的测试与图像结论支持该生产身份；基础线行为复验 `185759` 的性能为 NOT_RUN，不能称为重新完成基础线测速。

本轮执行 fmt、workspace 构建和严格 workspace/all-targets Clippy。发现并整理两处测试代码 lint：冗余 `u32` cast、测试辅助返回类型复杂度。没有改动生产算法；这两处文本变化使完整源码身份与原回执不同，原测试结果仍属于原生产快照。本轮不执行 cargo test/pytest、GPU 图像或测速，不伪称新回执。

图像仍 REVIEW_REQUIRED、资源 NOT_RUN、性能预算未冻结；无稳定优化收益不等于修复任务无结果。下一 C03 能力为 Square cap，随后虚线和路径曲线，完整 C03 尚未结束。

## 旧 Round checkout

原路径：`D:/project_2/matplotlib-GX-dev/matplotlib-GX-round`，HEAD `ca7eb8b`。移除前检查无未提交源码、无未合入提交，`round-cap-join` 已是 main 祖先。保留分支历史。

独有的八轮实验目录、任务文件和夹具生成草稿归档到：

```text
output/2026-11-11/round-worktree-ca7eb8b/
  evidence/                 原 output/2026-11-11 的内容
  task-files/               原临时任务和生成脚本
  archive-manifest.json     原路径、commit 与逐文件 SHA-256
```

归档前后逐文件核对原始数据 SHA-256。旧 receipts 中绝对 producer 路径保留为历史记录，移动归档不是新验证。原主环境 junction 单独解除，主 `.venv-baseline/Scripts/python.exe` 完好。Git 已注销 worktree，构建缓存移除。

最终空目录被仍在 Pane 16 运行的 Pi 占用。Windows 返回 Permission denied；Pebrel 关闭请求返回 `confirmation_required`，原文为 “pi is still running; refusing to close it without user confirmation”。未强制终止，空目录需关闭该 Pi 后再删除。代码、证据、环境不受影响。
