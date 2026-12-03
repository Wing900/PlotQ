# 原目录清理说明

2026-12-03，用户要求保留核心代码、近期结果及仍有价值的验证路径。

- 清理前保存点：`archive/before-original-cleanup-20261203`，指向 `08f3e35`。
- 从当前树移除 780 个文件，约 5.74 MB：721 个报告/中间证据、45 个已结束或
  停用的执行计划、14 个旧排期/实验计划/交接文档。
- 保留 68 个结果与直接引用证据文件，另新增本清理说明及报告索引。
- 核心 Rust/Python 代码、示例、构建配置、验收标准和验证入口保持不变。
  静态核对了 1,312 个非 Markdown 文件的 Git 内容，未运行任何测试。
- `tests/fixtures` 约 13 MB，现有数据组仍被验证代码或固定标准引用，因此保留，
  不为减少文件数而破坏可复现路径。已移除的报告目录含大量历史中间验证数据。
- README 改为当前能力、缺口、构建和验证入口；保留文档指向已删除记录的链接
  改为明确的历史归档引用，未伪造新证据。

移除文件还单独压缩在工作区上层
`archives/migration-retired-20261203/original-retired-documents.zip`。
同目录 `original-cleanup-plan.json` 与 `original-cleanup-result.json` 保存完整路径、
删除原因及保存点。若后续需要某项历史证据，按路径从该压缩包或 Git 分支取回。

随后按用户要求继续清理本地目录：原项目的可重建输出、Python 缓存已通过限定
路径的 Git 清理移除；剩余嵌套历史源码副本与上层 `_spec_tmp`、`tmp`、`output`、
迁移基线目录、文件列表移到工作区 `archives/local-artifacts-retired-20261203/`。
这是集中归档，不表示所有历史产物已经物理删除。此前通用目录删除操作被自动审批
拒绝，未改用其他工具绕过删除；此轮使用限定范围的 Git 清理和归档移动。

两个迁移工作树经压缩包 SHA-256 和保存 HEAD 核对后，使用 Git 工作树移除命令
移除展开目录；分支与历史仍在。原项目 `output` 和 `tmp` 仅保留占位文件。
保留的梯度下降示例从 `tmp/gradient-descent` 移至 `examples/gradient-descent`，
未修改示例代码内容；移除已结束的 native-primitives 任务文件。

Python 构建/对照环境、有效验证输入、被文档引用的官方 Matplotlib 参考源码、
pygfx 参考源码及 `.crush`/`.rpi` 工具设置保留。没有运行测试或继续迁移开发。
