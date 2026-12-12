# 验收配置

| 配置 | 输入与执行工具 |
| --- | --- |
| engineering-v1 | 工作区构建约束 |
| gpu-line 系列 | [图像与计时输入](../../tests/fixtures/) 和 [折线驱动](../gpu-line/) |
| c04-shared-resources-v1 | [生命周期规格](../../tests/fixtures/resources/) 和 [资源驱动](../resources/) |
| ordered-msaa4-v1 | [冻结场景与阈值脚本](../../tests/fixtures/ordered/) |

[验收工具](../../tools/plotq-acceptance/)通过 `cargo accept` 调用。plan 只解析配置。缺少证据或阈值时不能判定通过。
旧的 `cargo accept c04` 依赖已退役的合成管线，保留在 Git 历史中。共享资源配置仍由 resources 子命令处理。
