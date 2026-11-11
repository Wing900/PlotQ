# GPU line 统一验收接线交接

> **后续执行（2026-11-11 14:36）**：本报告记录的“未执行”为接线阶段状态。首轮完整运行已完成，最终目录 `output/2026-11-11/145111-accept-gpu-line-final/`，整体 `REVIEW_REQUIRED`（exit 2）：工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN。执行中发现并修复语义日志误判、三个关键 ROI 漏检、冻结输入 CRLF 身份问题及 evaluate 路径规范化问题。详见 [首轮完整执行](2026-11-11-gpu-line-unified-acceptance-run.md)。下文保留接线时的原始事实。

日期：2026-11-11。状态：实现、构建、严格 lint、只读 plan 校验完成；新增测试、GPU 图像与配对测速执行 NOT_RUN。未清理文件、未 stage、未 commit/push。

## 交付

- `acceptance/standards/gpu-line-v1.json`：五 required gates，固定 20 场景/23 帧输入、尺寸、DPI、ROI 与 SHA-256。
- `tests/fixtures/gpu-line-v1/`：共享 cases.json 与精确序列化 frame 输入；无 PNG，不批准历史 Baseline。
- `tests/fixtures/gpu-line-timing-v1/`：128/16384 点 × static/pan/update；10 帧预热、40 帧测量，至少五轮交替顺序串行配对。
- `tools/gx-acceptance/src/gpu_line/`：调度、图像和测速适配；复用既有 performance 预算判定和五闸聚合。
- `experiments/2026-11-11-gpu-line/src/bin/paired.rs`、`validation/paired_agg.py`：双方读取同一预生成坐标/视图。
- 新增输入篡改、隐藏上传、软件 adapter、样本缺失和 profile 未自批回归源码，未执行。

默认 run 只执行工程检查。image/benchmark 仅支持新 profile，退役 stroke profile 不恢复。`--execute-tests` 固定覆盖核心 gpu lib、line2d/axis/gpu_line 契约以及验收工具测试。没有恢复 lyon fallback。

## 判定与证据

image：Release build → GPU validation → 锁定官方 Agg → 差异图/指标。Rust 核查固定命令、日志哈希、当前源码/标准、每帧输入/PNG/官方与硬件身份，独立解码 PNG 重算全图和 ROI，不采信脚本自报通过。空/单点明确要求空白，其他拒绝全白，gap ROI 必须为空。

performance：Release build → 六工作量逐组五轮 baseline-first/candidate-first 交替，串行独立进程。核查文件完整清单、命令顺序、日志哈希和共享输入；aggregate 样本必须逐项等于 raw 样本。双方为 640×480、100DPI、黑色 2pt、Butt/Bevel；GX MSAA4，Agg AA 开启并关闭 simplify/snap/chunksize。使用 Bevel 避免 miter-limit 语义差异。

端点为 GPU 正常 draw + 显式读回 vs Agg draw + RGBA copy。初始化/输入生成/预热/文件 I/O 排除，update 数据复制与提交计入。无 timestamp 探针；结果不能当成无读回窗口显示性能。静态/视图更新验证点扫描、点/run-id 上传和稳态 buffer 创建均为零；update 核对扫描与上传，记录 12N 顶点和 draw 数。

Baseline、图像阈值、性能目标和内存预算保持 null。图像 approval promotion、SSIM 和资源生命周期 runner 未实现。资源 NOT_RUN，图像无硬性失败时 REVIEW_REQUIRED，性能预算缺失时 REVIEW_REQUIRED；首次审核和负例校准后续完成，禁止根据当前候选分数自动填阈值。

## 实际检查

以下 exit 0：

- `cargo build -p gx-acceptance -p gx-gpu-line --all-targets --locked`
- 最终 `cargo build --workspace --locked`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo fmt --all -- --check`
- `cargo accept plan --standard acceptance/standards/gpu-line-v1.json`：CONFIG_VALID，execution=NONE；含固定帧/ROI/哈希与六组规格校验。
- Git whitespace diff check；CRLF 转换提示不属于 whitespace 错误。

只读 evaluate 使用既有独立实验 `output/2026-11-11/135234-gpu-line-validation-r3`。结果 **NOT_RUN / exit 3**，符合预期：没有新固定 runner 回执，未升级为统一 PASS。plan.log 和只读评估报告位于 `output/2026-11-11/141345-gpu-line-acceptance-wiring/`。

未执行 cargo test/pytest、GPU 渲染、PNG 生成、benchmark 或统一 run；Clippy 编译测试 target 不算执行。新 Python worker 未运行，新执行链端到端行为仍待验证。

## 下一步与清理提交

明确授权对应测试/图像/测速后，用新目录执行：

```powershell
cargo accept run --standard acceptance/standards/gpu-line-v1.json --output '<NEW-dir>' --execute-tests --execute-images --execute-benchmarks
```

命令和证据布局见 `docx/10-unified-acceptance.md`。即使执行成功，未冻结项仍阻止整体 PASS，不要把 REVIEW_REQUIRED 写成通过。

随后核对工作树并清理/提交：

- 版本范围：新 GPU line 与许可证、axis、验收工具、实验源码、固定输入、当前文档、有效交接和旧 CPU 路线删除。
- output/tmp/环境/cache 不入库；关键原始证据另行备份，忽略规则不等于备份。
- 清理先列重复草稿与临时工具，不删除活跃助手文件、唯一失败证据或历史报告。
- 索引仍有初始暂存快照，必须重新审查 staged，避免只提交旧索引把 CPU 代码带回来。
- 建议提交主题：`Establish GPU-resident line rendering and versioned acceptance workflow`。提交描述分别记录实现、实际检查与待审核项。
