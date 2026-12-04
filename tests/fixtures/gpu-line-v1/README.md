# GPU line v1 冻结输入

`cases.json` 为 20 场景/23 帧的共享输入序列。每个 `<case>-frame-<n>/input.json` 固定对应帧在候选 renderer 中的精确序列化字节；profile 记录 SHA-256、尺寸、DPI 和 ROI。

这些输入从已存在的确定性验证规格建立，不包含图像，也不批准历史候选或 Agg Baseline。候选程序仍按帧顺序更新同一对象，覆盖数据更新、视图更新和 Resize；验收重新检查每帧输入与冻结字节一致。

`empty` / `single` 为明确空白场景；其余拒绝全白。`miter-limited-bevel` 的 Agg/PlotQ miter-limit 口径存在已知差异，保留审核，不自动通过。

2026-11-11 首轮统一验收发现三个 ROI 未覆盖关键路径：`miter-limited-bevel` / `sharp-miter` 未包含 x≈392 的拐点，`large-offset` 未包含 y=0 的峰值。已将两个 join ROI 改为 `[320,192,416,288]`，将 `precision-path` 改为 `[48,0,592,208]`，并同步更新 `cases.json`、帧输入字节与标准哈希。

本目录同时被 `gpu-line-v1`（历史 CPU-readable-RGBA/导出）和 `gpu-line-v2`（当前主性能，render-target completion，无像素读回）引用；v2 复用同一图像输入和测速规格，但性能 raw 样本端点不兼容。更新输入、ROI 或语义范围须展示变更；不可为求绿色状态删除困难用例。新主标准为 `acceptance/standards/gpu-line-v2.json`。
