# 内核合入门｜验证流程与报告模板

[返回总纲](2026-12-04-interactive-math-charter-draft.md)。适用于 Rust core、GPU shader/上传/调度、native bridge 和改变这些边界的 frontend 变更。每个内核合入批次一个 `reports/<task>-merge.md` 和可追溯证据；纯文档变更只检查引用、分母、差异与授权范围。

## 必经顺序

1. **立卡**：写用户场景、支持/拒绝范围、官方依据、触及层、输入所有权、应失效/不应失效的资源、旧版本对照与验收门槛。涉及性能时按[停线协议](2026-12-04-math-engine-performance.md)建场景卡。未经授权不启动 GPU/桌面验收。
2. **先复现**：旧提交／旧真实 wheel 跑精确行为用例或性能基准；记实际执行的方法、分母、跳过项和失败原因。基础重构用前后相同输出对照。工具启动失败不算产品红灯。
3. **验证改动**：触及 Rust 执行定向 CPU、相关 feature 最小组合、workspace all-features/all-targets、touched-file fmt 和作用域 lint。每个 cargo 命令设 `CARGO_INCREMENTAL=0`、可用时 `--locked --offline`。旧 lint 债要同 feature、同工具链、干净基线逐诊断对照。
4. **按变更加门**：几何/混色/裁剪/顺序改动跑 sample1/4 真实 GPU 像素、旧图元回归及失败后重试；上传／缓存跑 stable、restyle、view、resize、remove/reuse 的字节与扫描计数；事件/窗口跑真实窗口、最终 release、取消/迟到确认、close/空闲；bridge/API 跑 fresh wheel 的标准创建、Getter/Setter、错误原子性和生命周期。跨层改动取并集，不以模拟调用替代真实路径。
5. **同条件性能对照**：每个热路径改动附旧/新原始测量；CPU 或产品外的冷路径若不适用，逐项写理由。提交/完成/显示分列；GPU 不可测时明确缺测。普通 draw 不等完成也不读回。指标触发停线，暂缓合入；不删除失败样本、不临时放宽容差。
6. **封存、审核、合入**：保留原始日志，归档若只规范尾空白/末尾空行/LF，披露并保留两类 hash。记录 precommit HEAD+dirty、touched sources、wheel/native/Python 文件 hash、构建 flags、环境 inventory。固定 build venv locked/offline maturin；baseline venv 通过隔离 PYTHONPATH 读解包 wheel，不安装升级。选择性暂存，无关 untracked 不动。执行者自审与独立审查明确区分；未做视觉或设备审查不写通过。

## 最小报告（逐项填，不适用写依据）

| 字段 | 要交的内容 |
|---|---|
| 身份／目标 | task、父提交及 dirty 状态、目标场景、关联模块、官方依据、范围外项 |
| 改动／风险 | 数据与状态权威、算法或 ABI 变化、每帧开销、异常路径、回滚方法 |
| 解耦复核（每次合入必填） | 按[模块解耦规范](../../../docx/24-render-core-primitives-decoupling.md)对照待合入差异，记录新增或改变的依赖方向及验证证据，无变化也须注明。检查 model／interaction 能否脱离 Python、窗口与 GPU 独立验证；图元之间无直接依赖，提交和读回归 backend；离屏绘制无需创建窗口。违反边界则阻断合入；合入后用实际提交号复核并归档结论。 |
| 红／绿回执 | 命令、feature、wheel 来源、测试方法与实际数量、skip/ignored、旧/新结果、原始日志路径和 hash |
| 正确性 | 官方数值／返回值、像素 ROI 与容差、画质、事件序列、所有权及生命周期；哪些人审过哪些图 |
| 性能 | 硬件、驱动、窗口/画质、负载、轮次、端点、P50/P95/P99、帧预算、超预算比例、上传/扫描/draw/pass/submit，冷/热/空闲分别列 |
| 决定 | PASS / BLOCKED / REVIEW_REQUIRED；未测、既有债务与风险负责人；下一批编号；变更和证据文件列表 |

**放行规则**：必做门缺测、零测试筛选、跳过必测方法、来源不明、性能停线未解除、图或公开语义不正确，一律不标 PASS。可保存 WIP 与失败报告，不能当作发布验收。新功能须能按报告回退至父提交或隔离分支；发现旧快路回退先止损再扩面。
