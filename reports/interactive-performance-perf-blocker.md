# 交互性能实验停线记录

状态：**BLOCKED_FOR_PROMOTION**。实验交付完成；候选未合入，停线未解除。

触发证据：

1. E5十万点A/B波动显著，static批2从20.525ms增至29.769ms，无法满足冻结门。
2. 探针D2发生GPU Figure busy，原始失败保留，D2-retry另目录完成。
3. 额外独立进程B0/100k/static预热失败，热样本0；计划36个，7完成、1失败、28按停线未启动，无候选重试。

复现卡在experiments/2026-12-05-gx-interaction-perf/phase5.ps1。
原始失败见output/interaction-perf-e5-isolated-B0-100000-static.log及同名目录cold.json、frames.jsonl；另见output/interaction-perf-paired-D2/manifest.json。
标准二维baseline已有Poll，根因尚未证明。atlas容量3，queue-v5观察async最多2、completion最多1，该诊断未复现busy。v4误名retained实际为pinned glyph keys，108不能当108帧排队；v5分列两个计数，v4保持原样。

候选刻度调用9→2，native相同；34个像素/语义场景、141项回归、27组窗口检查通过。大背景收益仍INCONCLUSIVE，正确性通过不足以解除性能停线。未引入裸指针跨帧缓存，未给正常draw加同步等待，未删慢帧。
解除条件：定位背压/调度失败，以相同输入完成三批AB/BA、正确性与旧快路复验。改善>10%且超过轮间波动，旧快路无可复现>5%回退。复验前保留独立wheel/patch，不合入、不发布；回滚选择原始wheel。

[实验报告](interactive-performance-perf-experiment.md) · [逐项审计](../output/interaction-perf-final-audit/results.json) · [证据索引](../output/interaction-perf-final-audit/manifest.json)
