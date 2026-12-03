# 机器可读验收标准

**当前：`gpu-line-v2` 为基础线无读回主测速；`gpu-line-round-v2` 为 Round 专项无读回测速与 24 帧图像入口；`gpu-line-square-v1` 为 Square（Matplotlib `projecting`）专项 26 帧图像与六组配对测速入口；`gpu-line-dash-v1` 为 Dash 专项 52 帧图像与六组配对测速入口；`gpu-line-curve-v1` 为曲线专项 15 帧图像与八组配对测速入口；`gpu-line-close-v1` 为闭合路径专项 33 帧图像与八组配对测速入口。Round v1 保留 22 帧/读回历史身份。新 profile 未执行时不得复用旧数据宣称通过。**

本目录存放可版本管理的验收 profile。标准定义范围、必需闸门、固定输入身份和待校准指标；执行证据留在 output。标准自身不代表检查已执行，也不自动授权测试、绘图或 benchmark。

| Profile | 必需闸门 | 输入 | 能说明什么 |
|---|---|---|---|
| `engineering-v1.json` | engineering | 无场景 | 仅工程检查范围；局部 PASS 不代表图像、语义、资源、性能或项目验收 |
| `ordered-msaa4-v1.json` | engineering / semantics（另含强制的 `double_gate` 证据恒定闸门） | `experiments/2026-11-15-ordered-final-a/scenes/alpha-matrix.json` 10 场景；`output/2026-11-15/ordered-final-a/alpha-matrix-verified2/` 五份冻结证据 | **MSAA4 透明度双闸门冻结 profile**：冻结 A 的 17 项语义阈值、7 族 AA 带宽预算（`STRONG_DELTA=24`）、18 个必须被拒绝的合成负例与 2 条空帧不适适用记录及全部证据文件 SHA-256。`double_gate` 闸门在 `evaluate` 时仅核对证据恒定性与记录结论（哈希比对 + 负例登记表复核），不执行任何 gate 脚本、实验或 GPU 工作；证据被改动即 FAIL。engineering/semantics 需要 Owner 授权的 runner 回执才能 PASS，否则 NOT_RUN |
| `gpu-line-v2.json` | engineering / semantics / image / resources / performance | 20 场景、23 帧；128/16384 点 × static/pan/update 六测速规格 | **当前主性能 profile**；端点 `update_and_draw_to_render_target_completion`，无像素读回；Baseline/阈值待审核，资源 runner 尚未实现 |
| `gpu-line-square-v1.json` | engineering / semantics / image / resources / performance | `tests/fixtures/gpu-line-square-v1` 22 场景/26 帧；`tests/fixtures/gpu-line-square-timing-v1` 六测速规格 | Square（官方 `solid_capstyle="projecting"`）专项；端点同 v2，无像素读回；Baseline/阈值待审核 |
| `gpu-line-dash-v1.json` | engineering / semantics / image / resources / performance | `tests/fixtures/gpu-line-dash-v1` 52 帧；`tests/fixtures/gpu-line-dash-timing-v1` 六测速规格 | Dash（pattern/offset/cap/join、NaN/Inf、缩放/DPI）专项；端点同 v2，无像素读回；Baseline/阈值待审核 |
| `gpu-line-curve-v1.json` | engineering / semantics / image / resources / performance | `tests/fixtures/gpu-line-curve-v1` 15 帧；`tests/fixtures/gpu-line-curve-timing-v1` 八测速规格（24/192 曲线 × static/pan/scale/update） | 曲线（`Path2D` QuadTo/CubicTo、GPU count→scan→emit 展开、0.25 px 屏幕空间容差）专项；端点同 v2，无像素读回；Baseline/阈值待审核 |
| `gpu-line-close-v1.json` | engineering / semantics / image / resources / performance | `tests/fixtures/gpu-line-close-v1` 33 帧；`tests/fixtures/gpu-line-close-timing-v1` 八测速规格（24/192 条闭合曲线 × static/pan/scale/update） | 闭合路径（`Path2D` CLOSEPOLY、接缝 join 无 cap、多开放/闭合子路径、退化与重复端点）专项；端点同 v2，无像素读回；Baseline/阈值已冻结（33 帧哈希 + SSIM 重算），图像可判 PASS |
| `gpu-line-v1.json` | engineering / semantics / image / resources / performance | 同上（共享 fixtures） | 历史 CPU-readable-RGBA/导出 profile；端点 `update_and_draw_to_completion`；不得用于新主性能判定 |
| `stroke-gpu-v1.json` | 已退役（历史 profile） | `tests/fixtures/stroke-v1` 四场景（历史输入） | 曾针对已删除的 CPU/lyon stroke mesh 与 wgpu 离屏绘制；**不适用于当前 GPU line 路线** |

`stroke-gpu-v1` 于 2026-11-11 退役，旧 CPU/lyon producer 已删除；历史证据保留。当前主性能使用 `gpu-line-v2`：图像输入位于 `tests/fixtures/gpu-line-v1/`，测速规格位于 `tests/fixtures/gpu-line-timing-v1/`。`gpu-line-v1` 保留并可显式执行，用于历史读回/导出复验；它不承担主性能判定。独立实验结果不会自动转成统一回执。

`ordered-msaa4-v1` 是 2026-11-15 集成返工新增的冻结 profile，依据 `reports/2026-11-15-ordered-route-ab-closure-review.md` 的 P1 项。它的语义/AA 阈值与负例全部取自 `experiments/2026-11-15-ordered-final-a/tools/`（`semantic_gate.py`、`aa_band_gate.py`）与 `alpha-matrix-verified2/calibration.json` 的已验证结果，逐字冻结，任何数值修改都改变 `standard_sha256` 并要求在全新目录重跑实验后重新冻结。`double_gate` 是 `Standard` 的可选字段（schema 1 内追加）：旧 profile 不含该键，行为与解析结果完全不变。评估命令：`cargo accept evaluate --standard acceptance/standards/ordered-msaa4-v1.json --evidence output/2026-11-15/ordered-final-a/alpha-matrix-verified2 --output <NEW-dir>`；输出目录必须不存在，禁止覆盖旧证据。

`double_gate.scripts`（修正轮新增）冻结两条 gate 脚本的路径与 SHA-256，并把阈值常量逐字声明为常量表（17 语义 + `STRONG_DELTA` + 7 族 × 3 预算字段 = 39 条）。评估与 `plan` 三层核对：脚本 bytes 哈希、常量从脚本文本重新提取比对（数值相等口径；族预算用 `family.field` 命名空间绑定）、gates.json 每场景记录的 budget 与冻结族预算逐字段相等；同时 `validate()` 强制 `semantic.*`、`aa.strong_delta` 与 `family_budgets` 与脚本常量表逐字段一致（任何一侧单独修改即 CONFIG_ERROR），`honest_maxima` 与 calibration 记录逐族逐字段相等。任一核对失败即 FAIL，禁止双侧分叉。T3 实验的 `run.json`（产物清单）写入程序自测的 `executable_sha256`/`cargo_lock_sha256`/`content_tree_sha256`；`source_commit_trust` 三态：未提供 `UNTRUSTED`、手工提供 `DECLARED`（仅声明，未验证）、固定 Runner 回执 `TRUSTED`（唯一可信来源）。UNTRUSTED/DECLARED 证据禁止进入冻结 Baseline。当前参考评估为 `output/2026-11-15/ordered-route-final/accept-eval-ordered-msaa4-v3/`（`standard_sha256 = 914cfcb2…`，double-gate PASS；更早的 v1/v2 目录属历史标准，仅作保留）。

image/benchmark 执行支持 `gpu-line-v1/v2`、`gpu-line-round-v1/v2`、`gpu-line-square-v1`、`gpu-line-dash-v1`、`gpu-line-curve-v1` 与 `gpu-line-close-v1`，其他 profile 明确拒绝。曲线与闭合路径 profile 的 workloads 由 `curve-chain-v1`/`curve-closed-v1` 生成器产出（单条 C1 三次曲线链，闭合变体在末尾追加一条 CLOSEPOLY，`curves`/`curvature`/`scale` 字段），`validate_inputs` 要求 8 组规格并交叉核对生成器与 profile 类型。2026-11-11 主端点干净运行 `output/2026-11-11/153036-accept-gpu-line-v2-clean/` 为工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN，整体 REVIEW_REQUIRED（exit 2）。新端点无 CPU 像素读回；small p95 仍退化。详细证据见 主端点交接（历史记录已归档：`reports/2026-11-11-gpu-line-render-completion-baseline.md`）。Square 专项证据见 Square cap（历史记录已归档：`reports/2026-11-11-gpu-line-square-cap.md`）；Dash 专项证据见 Dash（历史记录已归档：`reports/2026-11-11-gpu-line-dash.md`）；曲线专项最新运行 `output/2026-11-12/000600-accept-gpu-line-curve-p1-fix/` 为工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN；其 `semantic-tests` 显式带 `GX_GPU_TESTS=1`，日志含 `gx-gpu-tests=on ... msaa=4`，缺该标记时 semantics 按 NOT_RUN 处理。闭合路径专项冻结后运行 `output/2026-11-12/084902-accept-gpu-line-close-approved/` 为工程/语义/**图像 PASS**、性能 REVIEW_REQUIRED、资源 NOT_RUN，整体 REVIEW_REQUIRED（exit 2）；它把 `close-degenerate-single` 与 `close-degenerate-all-duplicate` 明确列为冻结空帧，其余帧要求参考与候选两侧均有前景，并逐帧比对 `tests/baseline/gpu-line-close-v1/manifest.json` 的参考哈希、从像素重算 SSIM。证据见 曲线（历史记录已归档：`reports/2026-11-11-gpu-line-curve.md`） 与 闭合路径（历史记录已归档：`reports/2026-11-12-gpu-line-close.md`）。接缝修复后按新源码重跑：`output/2026-11-12/100431-accept-close-seam-fix-final/`（闭合路径，图像 PASS 重新覆盖 33 帧）与 `output/2026-11-12/100736-accept-curve-seam-fix-final/`（曲线），两者 `evidence_source.image_source_relation` 均为 `same_source_content`。

## 当前未完成的判定条件

2026-11-12 的接缝修复（末段曲线回起点的 join、退化闭合 run 的 cap 端点）改动了 `render/line` 的源码身份，并已有对应测试：`cargo test -p matplotlib-gx-core --features gpu --lib` 为 54 passed / 5 ignored，`gpu_curve_contract`（`GX_GPU_TESTS=1`）为 23 passed / 0 failed。两个 profile 已按新源码重跑：`output/2026-11-12/100431-accept-close-seam-fix-final/` 为工程/语义/图像 PASS、性能 REVIEW_REQUIRED、资源 NOT_RUN，`output/2026-11-12/100736-accept-curve-seam-fix-final/` 为工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN，二者的 `evidence_source` 都是 `same_source_content`。`000600`（曲线）与 `084902`（闭合路径，含 33 帧图像 PASS）仍只作为修复前的历史证据；两条修复后运行的性能与曲线图像阈值仍未冻结，C03 不因重跑而闭环。

各 profile 共用 schema_version 1。`gpu-line-close-v1` 已冻结 `baseline_manifest`、`thresholds_calibrated: true` 与五项图像阈值（含 `min_ssim`）；其余 profile 的 `baseline_manifest` 仍为 null、`thresholds_calibrated` 为 false，图像阈值和性能目标为 null，内存预算未冻结。图像 Baseline 比对与 SSIM 重算已实现（仅闭合路径 profile 启用）；资源 runner NOT_RUN。缺失证据、空阈值、缺参考图集均不能解释为默认通过。

闭合路径的图像阈值取自本机 33 帧的实测分布并留余量（最大 MAE 4.8752 → 6.0，最大 RMSE 18.798 → 22.0，最大变化像素比 0.114749 → 0.14，bbox 边差 1 → 3.0，最低 SSIM 0.981347 → 0.98）。这是观测导出的预算，独立评审仍未进行；改动这些数值会改变 `standard_sha256`，必须重跑并重新冻结证据。

`engineering-v1` 没有图像/性能场景。它仅在自己的 engineering 范围内判定；其中保留的空图像/性能字段不为该 profile 增加闸门，也不把其他闸门标为通过。

`performance.endpoint` 是新字段：`update_and_draw_to_completion` 表示历史 CPU RGBA 读回端点，`update_and_draw_to_render_target_completion` 表示绘制 completion、无像素读回。标准未声明时按历史 v1 端点解释；v2 必须显式声明新端点。不同端点的原始样本不能混用。

`required_gates` 采用显式字符串集合；每个结果应同时记录 profile ID、标准文件 SHA-256、实际源码身份和所用证据。调用方必须显示该范围，禁止只输出不带范围的 PASS。

## Schema 1 字段契约

- `schema_version`：当前固定为 1。
- `id` / `scope`：标准身份和可解释范围；输出保留原文。
- `required_gates`：本 profile 必需的闸门。不能把可运行的子集替代整个列表。
- `fixture_root`：相对 GX 项目根的中立输入目录；无场景 profile 为 null。运行器从该目录读取输入，无需访问历史 output。
- `expected_renderer`：GPU 标准固定为 wgpu；仅工程标准为 null。
- `baseline_manifest`：审核冻结的参考清单路径；当前缺失，后续须单独审核。
- `thresholds_calibrated`：只有图像/性能口径与对应规则完成评审才可修订为 true，禁止根据一次候选结果自动置位。
- `image_thresholds`：RGB MAE/RMSE、变化像素比例、bbox 边差、SSIM 下限。null 表示尚无已批准数值，禁止转成无限宽松阈值或省略必要检查。
- `performance`：配对轮次下限、速度目标、小场景 p95 回归上限和内存预算。当前只有 `min_paired_rounds: 5`，它是测量协议要求，无法单独证明收益。
- `cases`：固定场景 ID、输入文件 SHA-256、像素尺寸、DPI 和预声明 ROI。空列表仅用于无场景 profile，禁止从 GPU profile 删除困难场景获得通过。
- `rois[].bounds`：原始图像像素坐标 `[left, top, right, bottom]`，左上原点，right/bottom 为开区间。
- `rois[].invariant`：`compare` 表示需要局部对照；`empty` 表示断线空隙必须保持无描边。当前 `gap-must-stay-empty` 采用 empty，其他 ROI 采用 compare。全图分数无法覆盖 ROI 不变量失败。背景、覆盖和像素容差需要随验收协议审核，不能从历史报告的描述性 cutoff 擅自推导。

## 性能与资源协议

正式性能证据应逐场景独立配对，固定输入、帧序列、画布、DPI、字体和质量，记录真正的完整链路端点。至少五轮配对是起始要求；统计稳定性、样本数量与尾延迟口径仍需说明。正确性归因探针与无探针计时分开；同一机器上的性能任务串行执行。

GPU kernel 时间、CPU 三角化时间、吞吐或 buffer-clear 探针不能代替包含提交、准备、上传与绘制的完整链路收益。缺少有效配对、速度目标或预算时记录 NOT_RUN / REVIEW_REQUIRED，禁止编造倍数、帧率和内存门槛。资源闸门还需要生命周期、队列和释放证据，单个内存数值无法覆盖全部资源正确性。

## 修改与审核

输入、标准范围、闸门集合、ROI、阈值、参考图集和性能口径的变更必须单独展示及审核。显著语义变化使用新版本 ID，保留旧标准与历史证据的关联；schema 结构变化也需要版本化。

禁止为了获得绿色状态删除失败场景、放宽阈值、改写参考图、增加容易计分项或改变完成度分母。候选图像不进入输入 fixtures，也不能自动成为官方 Baseline。首次参考图集和阈值校准仍需显式审核。


## C04共享资源专项（2026-11-15）

`c04-shared-resources-v1.json` 已配置既有 `cargo accept resources --execute` 入口，固定schema-2 spec、2条曲线+2条线、6轮churn。探针显式采用PerLine，验证共享核心的独立资源生命周期；arena/depth由当前定向图像探针补充，不能互相冒充。

最终执行见 `output/2026-11-14/e6-night-final/resources/`：7类场景齐全，生命周期不变量满足，两项资源预算为null，REVIEW_REQUIRED（exit 2）。这不批准C04图像、速度或整体验收。详情见夜间报告（历史记录已归档：`reports/2026-11-15-c04-night-handoff.md`）。旧段落的资源NOT_RUN仅描述当时未配置的历史profile。

## C04完整切片入口（2026-11-15）

`c04-frame-v1.json` 使用专属 `cargo accept c04 plan/run/evaluate`，复用共同状态、源码身份、命令回执与资源评估器；独立schema不交给原line profile解析器。固定order 10帧、composite 7帧、Surface 20阶段及两个五轮配对负载。图集、图像阈值和性能预算为空时保持REVIEW_REQUIRED；资源预算由引用的资源profile管理。详见[使用说明](../../docx/21-c04-unified-acceptance.md)。
