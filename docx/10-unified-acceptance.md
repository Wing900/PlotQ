# 统一验收入口：标准、执行与证据

2026-11-12 执行更新：C04已完成一次owner实际验收，含正式/GPU回归、新图像与负例、窗口、受控基础资源probe、透明合成资源复用观察及对称更新配对测速。总状态REVIEW_REQUIRED，不能以历史“runner未实现/未运行”描述替代当前状态。受控资源入口已实现为`cargo accept resources --execute`；未冻结预算仍不PASS。C04自身尚无覆盖所有项的统一profile，本次`acceptance-audit.json`是带原始证据的owner审计，不冒充cargo accept全闸门PASS。见 本次完整报告（历史记录已归档：`reports/2026-11-12-c04-owner-acceptance.md`）。

**整合补充：`gpu-line-square-v1` 为 Square（Matplotlib `projecting`）专项，26 帧图像与六组配对测速；专项运行工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN。`gpu-line-round-v2` 复用通用 runner，以 Round 自身的 cap/join 工作量配对官方 Agg；端点与基础线 v2 相同，为更新至 GPU 目标完成、无像素读回。图像 24 帧，其中两帧检查短线 Round join + Butt cap 的外溢。2026-11-11 最终运行 `185313` 为工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN。Round 内侧 join 三角与 short-butt ROI 已修复；cap stride 固定为 `3*N`，join stride 为 `3*ceil(N/2)+3`，CPU/WGSL/统计共用 `round_geometry.rs`。半圆 cap 与合并 cap draw 没有稳定收益，已撤销。见 stride 修复与优化结论（历史记录已归档：`reports/2026-11-11-round-cap-stride-verification.md`）。**

统一入口负责读取版本化标准、规划所需检查、按授权执行或评估既有证据，并产生一致的状态与摘要。验收范围始终绑定具体 profile；工程检查通过无法代表图像、语义、资源和性能同时通过。

Rust 工具位于 `tools/plotq-acceptance/`，提供 `plan`、`evaluate` 和固定命令 `run`。`engineering-v1` 用于工程检查；`gpu-line-v2` 是当前主性能 profile，端点为“更新开始 → render target 绘制实际完成”，双方均无 CPU 像素读回；`gpu-line-square-v1` 与 `gpu-line-round-v2` 是同端点专项 profile；`gpu-line-v1` 保留为历史 CPU-readable-RGBA/导出 profile。`stroke-gpu-v1` 已退役。 [标准说明](../acceptance/standards/README.md)

此前独立 GPU 折线验证保留其原始结果。新统一入口已于 2026-11-11 完成首轮五闸门执行：工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN，总状态 REVIEW_REQUIRED（exit 2）。首轮修复了语义日志误判、三个关键 ROI 漏检与 evaluate 路径规范化；图像 Baseline、阈值、性能目标仍待冻结，资源 runner 尚未实现，不宣称统一验收 PASS。旧证据不会自动变成新 profile 的执行证据。 首轮完整执行交接（历史记录已归档：`reports/2026-11-11-gpu-line-unified-acceptance-run.md`）

## 1. 两类标准与五个闸门

| 标准 | 文件 | 范围 |
|---|---|---|
| engineering-v1 | [engineering-v1.json](../acceptance/standards/engineering-v1.json) | 本 profile 的格式、构建和 lint 等工程检查；通过仅代表该工程范围 |
| `gpu-line-v2` | [gpu-line-v2.json](../acceptance/standards/gpu-line-v2.json) | **当前主性能 profile**；五闸门；端点 `update_and_draw_to_render_target_completion`，无像素读回；20 场景/23 帧、六组配对工作量 |
| `gpu-line-square-v1` | [gpu-line-square-v1.json](../acceptance/standards/gpu-line-square-v1.json) | Square（官方 `solid_capstyle="projecting"`）专项；26 帧图像、六组配对工作量；同端点无读回；Baseline/阈值待审核 |
| `gpu-line-v1` | [gpu-line-v1.json](../acceptance/standards/gpu-line-v1.json) | 历史 CPU-readable-RGBA/导出 profile；端点 `update_and_draw_to_completion`；仍可显式执行历史复验，不得用于新主性能判定 |
| `stroke-gpu-v1` | [stroke-gpu-v1.json](../acceptance/standards/stroke-gpu-v1.json) | **已退役**：曾针对已删除的 CPU/lyon 描边 mesh 与旧 GPU renderer；不适用于当前 GPU line，历史证据不能 PASS |

标准声明 required/optional 检查和版本身份。required 列表为空属于配置错误；required 任意项缺失、未运行、不支持或待审核时，整体无法 PASS。optional 的高分和通过数量无法补偿 required 缺项。标准版本、阈值、用例分母和支持范围的变化需要审查，不能通过改标准关闭实际回归。

| 闸门 | 检查内容 | 当前边界 |
|---|---|---|
| 工程 | 格式、指定构建与 lint 的真实命令、退出码、源码/配置身份 | 只认可绑定当前证据的检查；历史报告中的“构建通过”自述无法替代实际工程证据 |
| 语义 | 变换锚点、断段、退化输入、状态/错误及其他声明契约 | 固定 runner 执行 `line2d_contract` + `axis_ticks_contract` + `gpu_line_contract`（带 gpu feature）；当前执行核心 47 个与验收工具 19 个测试并通过。历史 43 个/8 个结果与已删除 stroke 用例不能计为当前通过 |
| GPU 图像 | 固定输入、官方 Agg、真实硬件 renderer、图像身份、ROI 与结构 | `gpu-line-v1/v2` 固定调用候选生成、官方 Agg、差异报告；23 帧无硬失败，miter 尖端与 large-offset 全路径 ROI 已修正；Baseline/阈值未批准时保持 REVIEW_REQUIRED |
| 资源 | 分配/释放、容量预算、持续更新、队列、设备和 session 生命周期 | 已实现受控基础probe与只读gate；本次7类基础资源场景实际执行、不变量满足，预算未冻结为REVIEW_REQUIRED。C04合成资源只有有限实测覆盖；没有证据的profile继续NOT_RUN |
| 性能 | 采集配对的绘制耗时，判定目标图提速、小图慢帧和峰值内存 | `gpu-line-v2` 完成六组五轮交替配对；static/pan 零扫描零上传，dense p50 为 2.43–4.24×，small-static/pan p50 为 1.22–1.94×，small-update p50 为 0.84×；small p95 仍退化 +128.88% 到 +505.25%。预算未冻结，保持 REVIEW_REQUIRED |

五闸门扩展 [质量与 Baseline](05-validation-and-baselines.md) 的语义/图像双闸门与性能/资源要求。工程 profile 可独立使用；GPU line 的资源、Baseline、阈值缺口仍会阻止五闸完整通过。

## 2. 固定命令接口

从 PlotQ 项目根目录调用以下命令。输出目录须使用新路径，其父目录须已存在。

`cargo accept` 是 Cargo alias，可能按需编译 CLI 工具本身。plan/evaluate 不会因此启动产品的验收构建、测试、绘图或 benchmark；工具引导编译与 profile 内的检查执行分别记录。

```text
cargo accept plan --standard <path>
cargo accept evaluate --standard <path> --evidence <dir> --output <NEW-dir>
cargo accept run --standard <path> --output <NEW-dir> [--execute-tests] [--execute-images] [--execute-benchmarks]
```

### plan：先看要验什么

`plan` 读取并校验标准，列出 required/optional 检查、证据需求、执行能力和待审核条件。退出 0 只表示配置有效；它没有执行验收，也没有授予测试或实验权限。

```powershell
cargo accept plan --standard acceptance/standards/engineering-v1.json
```

实现前先选 profile：纯工程变化用 `engineering-v1`，当前 GPU 折线主性能用 `gpu-line-v2`，Square 专项用 `gpu-line-square-v1`，Round 专项用 `gpu-line-round-v2`，历史导出/读回复验用 `gpu-line-v1`（仍可显式执行，不承担主性能判定）。GPU line profile 的 plan 额外检查冻结输入哈希、帧清单与测速规格，不启动 GPU 或测试。

### evaluate：只评估既有证据

`evaluate` 读取已经存在的一份证据目录，检查身份、结构和可判定条件，输出新的验收结果目录。它不重跑产品的构建、测试、绘图或 benchmark，不修改原证据，也不补造缺失产物。

```powershell
cargo accept evaluate --standard acceptance/standards/engineering-v1.json --evidence '<existing-evidence-dir>' --output '<new-acceptance-dir>'
```

证据目录与输出目录必须分别指定；`<NEW-dir>` 使用未存在的唯一运行目录，其父目录须已存在，evaluate 的输出必须位于 evidence 树之外，避免改写原证据。普通读取和文件身份检查可执行；任意发现的未知脚本均不能因位于 evidence 目录而自动启动。

### run：按能力和授权生成证据

`run` 默认只执行本 profile 的工程检查。它不会默认启动正式测试、绘图或性能测量；required 执行项未启用时按 NOT_RUN 记录，整体无法通过相应完整 profile。

当前固定工程序列为：workspace 格式检查；核心库默认与 gpu feature 构建；核心库默认与 gpu feature 严格 lint；验收工具库/CLI 二进制的严格 lint。工程序列本身不启动测试 target。标准 JSON 不包含任意可执行命令，run 只调度工具内固定入口并保存 stdout/stderr 与退出/超时状态。

```powershell
cargo accept run --standard acceptance/standards/engineering-v1.json --output '<new-engineering-acceptance-dir>'
```

| 标志 | 执行能力边界 | 授权要求 |
|---|---|---|
| `--execute-tests` | 核心带 gpu feature 的 lib、line2d/axis/gpu_line 契约，以及验收工具测试 | 用户须明确要求执行；编译测试 target 与执行测试分别记录 |
| `--execute-images` | `gpu-line-v1/v2`、`gpu-line-round-v1/v2`、`gpu-line-square-v1`、`gpu-line-dash-v1`：Release 候选、锁定 Agg、图像差异报告与 Rust 像素核查 | 需要用户授权图像实验；其他 profile 仍拒绝执行 |
| `--execute-benchmarks` | `gpu-line-v1/v2`、`gpu-line-round-v1/v2`、`gpu-line-square-v1`、`gpu-line-dash-v1`：六工作量、每组至少五轮、交替顺序串行配对。v2/Square/Round v2 在绘制提交后等待该次 submission；v1 含 CPU RGBA 读回 | 需要用户授权测速；不含窗口 present/vsync，不能当成显示帧率 |

标志仅控制工具执行能力，不能替代用户授权。脚本包装、助手调用或加入日程均不会扩大授权。资源 runner 保持 NOT_RUN；空阈值无法产生性能 PASS。工程检查、正确性输出、性能计时分阶段；同机计时串行执行。

## GPU line 运行协议

```powershell
# 只读配置与输入校验，可随时使用
cargo accept plan --standard acceptance/standards/gpu-line-v2.json

# 以下仅在用户授权对应执行后运行；输出目录必须全新
cargo accept run --standard acceptance/standards/gpu-line-v2.json --output '<NEW-dir>' --execute-tests --execute-images --execute-benchmarks
cargo accept evaluate --standard acceptance/standards/gpu-line-v2.json --evidence '<run-dir>' --output '<NEW-evaluation-dir>'
```

输入：`tests/fixtures/gpu-line-v1/` 的共享 cases.json 与 23 份精确 frame 输入；测速规格在 `tests/fixtures/gpu-line-timing-v1/`，128/16384 点分别覆盖 static/pan/update，10 帧预热、40 帧测量、至少五轮配对。冻结输入从既有确定性规格建立，不包含或批准任何候选/官方 PNG。

输出：`images/` 保存原图/候选/差异/ROI；`benchmark-inputs/` 保存两端共读的预生成坐标和视图；`paired/` 保存每进程原始样本与工作量；`performance.json` 进入已有预算判定；`logs/` 和固定命令回执关联源码、标准及产物哈希。新增 JSON 输入/标准也参与源码身份，改动后旧回执失效。

测速使用 Butt/Bevel、2pt，避免 Agg 不公开 miter limit 带来的尖角语义差异。两端读取同一输入，数据更新成本计时；生成输入、初始化、预热和文件 I/O 排除。PlotQ 为正常 draw + 显式读回，Agg 为 draw + RGBA copy；没有 GPU timestamp 探针。报告仅代表 CPU 可读离屏输出，GPU kernel 与无读回显示另测。128 点组判 p95 回归，16384 点组判 p50 提速，全部组判峰值 RSS。目标与 Baseline identity 为 null 时保持 REVIEW_REQUIRED。

图像分数由 Rust 从 PNG 重算，脚本汇总不作为通过依据；空/单点场景验证空白，其他场景拒绝全白，断线 ROI 必须为空。`miter-limited-bevel` 保留为显式语义差异审核项，不因全图平均分低而自动接受。Baseline 哈希比对、SSIM 重算与图像 PASS promotion 已在 `gpu-line-close-v1` 上实现并执行；其余 profile 的首次 Baseline 审核、负例校准和资源生命周期仍待处理，图像 PASS promotion 对其保持关闭。

## 3. 统一状态与退出码

| 退出码 | 状态 | 含义 |
|---:|---|---|
| 0 | PASS | 当前 profile 的全部 required 判定通过；`plan` 的 0 单独表示配置有效 |
| 1 | FAIL | 存在明确失败或关键硬错误 |
| 2 | REVIEW_REQUIRED | 需要校准、Baseline/阈值审核或其他人工判定 |
| 3 | NOT_RUN | 必需执行/证据缺失或对应路径未运行 |
| 4 | UNSUPPORTED | 当前工具/设备无法执行 required 能力 |
| 64 | 配置错误 | 标准、路径、参数或 required 定义无效，未形成正常验收结论 |
| 70 | 工具错误 | 工具内部/运行错误，不能归为产品通过 |

required 闸门的聚合顺序为 FAIL → REVIEW_REQUIRED → NOT_RUN → UNSUPPORTED → PASS；NOT_RUN 与 UNSUPPORTED 同时存在时，整体为 NOT_RUN。每项检查的原始状态和原因都写入结果；整体状态不会抹掉其他闸门尚未运行的事实。例如图像因未校准而 REVIEW_REQUIRED、语义仍 NOT_RUN，应同时显示两个问题。optional 闸门仍可见，但不改变已冻结 required 范围的聚合。

工程 profile PASS 不向已退役的 stroke profile 或未来 GPU line profile 传播为完整 PASS。有效标准且没有足够证据时，状态应明确停留在缺失/待审；空 required、全 optional 或跳过检查不能生成一个伪完整通过。

## 4. 证据输入契约与身份检查

统一验收必须消费真实产物，不把 `metrics.json` 中已有的 PASS、人工填写的 build 字样或某一张截图直接当结论。至少按当前标准核对以下信息；runner 尚未记录的字段保留缺项原因。

1. **源码与命令**：源文件/配置清单哈希、Cargo.lock、实际命令、退出码和日志；有 Git 时加 commit/dirty，无 Git 时保留可复原源码清单或快照。历史构建报告只能作背景。
2. **输入身份**：scene/case/frame_id、输入规格与数据哈希、尺寸/DPI/样式。两端必须来自相同冻结输入；输入路径存在无法替代内容身份检查。
3. **官方运行身份**：真实 Matplotlib 3.11.2 import 路径、Python/依赖/字体、Agg、rcParams、颜色/Alpha 和输出哈希；只读源码 tag 与 wheel 身份分别记录。
4. **真实 GPU renderer 身份**：检查证据根目录的 `gpu-render.json`，及实际硬件 adapter/backend、产品 renderer/提交/读回路径和对应候选图。`metrics.scope` 可能沿用 CPU 诊断标签，不能单靠该字段判断真实 GPU 输出；需要与实际 renderer 元数据、命令和图像身份交叉核对。缺失或自相矛盾的身份不能正常通过，CPU 网格诊断不能代替 GPU candidate。
5. **图像文件**：官方/候选存在、可解码、尺寸/通道正确、文件哈希与记录对应，预期有图元的场景不能全白/空白；错误 frame 或候选来自别次运行应拒绝。
6. **ROI 与结构**：ROI 来自冻结场景，核对曲线、端点/连接、断点、裁剪边界与其他关键对象。全图平均差很小仍可能缺线、错位或跨 NaN 连线，结构检查必须能揭露这些错误。

输入集合 `tests/fixtures/stroke-v1/` 只定义输入、期望语义与区域等场景规格，**不批准任何参考图**。用户批准 Baseline、阈值和例外后才可建立对应冻结版本。工具和指标升级必须记录实现身份，不能回写原证据伪装为原始测量。

当前 evaluate 会重新解码原始 PNG，独立计算全图及冻结 ROI 的 RGB MAE/RMSE、变化像素比例、前景计数/包围盒与 Alpha 一致性，再核对既有 metrics 中记录的值，无法只改 metrics 状态或数值求通过。它检查原始输入/fixture 哈希、图像哈希、官方运行身份、根 GPU renderer 元数据和 ROI 库存/断段空隙等硬不变量；没有实现通用图像语义理解，负例校准与人工审核仍需完成。

输出的 `source_files` 是评估时当前工作区相关代码/配置清单；`evidence_files` 是本次读取的证据文件身份，两者分别记录。不能用当前源码清单反推历史 GPU 图片必然来自这份源码。工程/核心语义 PASS 还要求匹配当前标准与源码哈希的固定 runner receipt、准确命令及对应日志哈希；缺少这些时为 NOT_RUN。receipt 是内容关联的本地记录，不能当作经过认证的执行签名。图像来源还需要结合其 run.json 与原始运行交接审核。

## 5. 当前 null 阈值与人工校准

当前除 `gpu-line-close-v1` 外的标准中，图像阈值、性能目标和内存预算均为 null，表示尚未校准；不能自动套用旧文档中的候选值。`gpu-line-close-v1` 的阈值来自它自己 33 帧的实测分布（MAE 6.0、RMSE 22.0、变化像素比 0.14、bbox 边差 3.0、SSIM 下限 0.98），并随标准哈希固定。`min_paired_rounds: 5` 仅为测量协议的起步要求，无法单独判定性能通过。SSIM 已实现为闸门内的独立重算（luma、8×8 非重叠块、`C1=(0.01·255)²`、`C2=(0.03·255)²`），生产者上报值只作信息字段；禁止用其他指标冒充 SSIM，也不得在输出中补示意值。

审批 manifest 非空本身不构成审批；`gpu-line-close-v1` 的 `baseline_manifest` 已由逐帧 `reference_sha256` 比对核验：profile id、帧清单长度、帧 id 唯一性与每帧参考哈希都必须一致，任一不符即 FAIL，候选运行无法刷新自己的 oracle。`baseline_manifest` 为 null 时保持 REVIEW_REQUIRED；非空但未被验证的批准 manifest 同样不能晋升。反向对照记录在 闭合路径报告（历史记录已归档：`reports/2026-11-12-gpu-line-close.md`）：抬高 `min_ssim` 触发 SSIM 失败，篡改清单哈希触发 Baseline 失败。

在批准 Baseline、阈值和校准方法之前，合法图像证据保持 REVIEW_REQUIRED；缺图、预期非空场景全白、输入/图像身份错误、已明确的缺线/错位/错误 NaN 桥接等硬错误直接 FAIL。人工审核无法把机器已确认的实质错误解释为抗锯齿容差。

首次校准流程：

1. 用户或明确受托维护者检查官方输入、画面、字体和关键区域，批准首份 Baseline 身份。
2. 重复生成同条件官方输出，了解稳定性；建立错误移位、缺线、全白、NaN 桥接等负例及应被拒绝的理由。
3. 验证指标/ROI/结构规则能检出负例，再确定真实阈值和可接受的边缘差异。
4. 将校准证据、批准人、版本和时间写入新标准/Baseline 记录，保留旧 null 标准历史。
5. 对 PlotQ 重新评估；首次冻结后，满足全部机器条件且无关键异常的旧场景可自动回归。

边缘带分析可帮助定位 MSAA/Agg 的抗锯齿差异；它不能成为通行证。禁止把偏移、线宽变化、错误连接或缺失像素统一归入“边缘”，也禁止自动平移、模糊或裁切候选提高指标。

### 5.1 历史记录：已退役 stroke 测速（不适用于当前实现）

> **RETIRED 2026-11-11.** 以下命令、数据和阶段归因属于已删除的 CPU/lyon mesh 路径。旧 target 已移除，`--execute-benchmarks` 现在返回明确 unsupported；这些结果不得用于证明 GPU line 正确或更快。

授权测速后，从 PlotQ 根目录执行：

```powershell
$date = Get-Date -Format yyyy-MM-dd
New-Item -ItemType Directory -Force -Path "output/$date" | Out-Null
$run = "output/$date/" + (Get-Date -Format HHmmss) + '-stroke-timing'
cargo accept run --standard acceptance/standards/stroke-gpu-v1.json --output $run --execute-benchmarks
```

Windows 采集器为 128 点与 16,384 点场景各运行五对独立进程，轮流让原版或 PlotQ 先跑。每个进程预热 10 帧，再测 40 帧。两边使用同一组交替更新的点，采集器核对实际生成坐标的 SHA-256。画布为 640×480、100 DPI、白底黑线，PlotQ 使用 DX12 和 4× MSAA，原版使用 Agg 抗锯齿。

计时包含数据替换、准备、绘制以及把 RGBA 结果交到 CPU 内存的成本。GPU 读回与 Agg 图像复制均计入。初始化、预热、PNG 编码和磁盘写入在计时范围之外。当前结果只覆盖离屏实线。轴、文字、窗口显示与 PlotQ Python 接入尚未纳入。

窗口直显将另设场景，以相同视图和输入序列测量事件到提交显示的延迟、帧间隔及最终状态。取得可靠的呈现反馈后再报告事件到实际呈现的延迟。首轮离屏数据继续作为导出路径的参考，窗口基准由最小宿主实跑建立。

首轮记录在 `output/2026-11-11/091326-stroke-timing/`。以下每项为五轮各自统计值的中位数，单位为毫秒。

| 场景 | Agg p50 | PlotQ p50 | Agg p95 | PlotQ p95 |
|---|---:|---:|---:|---:|
| 128 点 | 1.003 | 0.940 | 1.146 | 3.911 |
| 16,384 点 | 3.180 | 3.337 | 3.595 | 6.350 |

当前性能结果为 `REVIEW_REQUIRED`，性能预算尚未冻结。小图典型帧的差异小于轮次波动，两个场景的 PlotQ p95 均偏高。用这轮作为改动前的参考，单独采集几何准备、打包与提交、GPU 完成与读回阶段的数据。运行耗时和阶段归因应分开采集。

分段诊断在 `output/2026-11-11/091950-stroke-stages/`。每个场景由三个 Release 进程各采 40 帧。按总耗时挑出最慢 10% 的帧，小图的读回等待中位数从其余帧的 0.311 ms 上升至 4.065 ms，密集线条从 0.656 ms 上升至 4.699 ms。CPU 像素复制中位数保持约 0.23 ms。等待区间包含此前的 GPU 绘制、纹理复制和映射完成，需进一步区分原因。密集线条典型帧的几何生成约 0.90 ms，打包上传与提交约 1.10 ms。诊断探针与首轮原版配对测速独立运行。

读回缓冲复用对照在 `output/2026-11-11/092318-readback-reuse/`。每个场景交替运行五对 Release 进程，计时后两帧像素哈希逐对一致。复用使读回准备时间中位数减少约 0.08 ms。小图 p95 中位数从 3.922 增至 4.197 ms，密集线条从 6.922 降至 6.498 ms。结果尚不足以把慢帧归因于缓冲分配，复用保留为实验选项。下一步区分绘制完成与复制、映射等待。

同条件对照在 `output/2026-11-11/103519-surface-compare/`：同一 1000×700 画布、同一 mesh，旧离屏 readback（测试基线）对新 present；240 点旧总时间 p50/p95 3.764/6.215 ms、新 CPU 活跃 1.312/2.713 ms，16,384 点 3.870/6.895 ms 对 3.077/4.553 ms。旧路径的 readback 等待 p50/p95 为 1.551/4.362 ms 与 1.073/2.981 ms；新路径不含该等待，`acquire` 的 vsync 等待单独记录。

窗口 present 路径首轮诊断在 `output/2026-11-11/101059-surface-present/`。1000×700、4× MSAA、Fifo；240 点与 16,384 点各两轮、每轮 300 帧。应用不做 CPU 回读。外部屏幕捕获确认出图、动画、resize、最小化恢复。观察 FPS 为 60.00 与 60.13；`acquire` 中位 15.194 / 11.739 ms 是 Fifo 等 vsync。CPU 活跃段（update + geometry + pack + write + submit + present，不含 acquire）p50 为 1.245 / 4.518 ms，p95 为 3.085 / 7.702 ms，均低于 16.7 ms 显示间隔。该结果与离屏 readback 路径不是严格同画布 A/B；Fifo 将可观察 FPS 限制在刷新率。窗口路径的正式测试、同网格对照和 GPU timestamp 仍为 NOT_RUN。

### 5.2 2026-11-11 首轮完整执行（当前 GPU line）

运行 `output/2026-11-11/145111-accept-gpu-line-final/`，标准哈希 `a81a8684…`，源码哈希 `9244521c…`，exit 2。只读相对路径 evaluate 复验为 `output/2026-11-11/145214-accept-gpu-line-evaluate-final/`。五闸门：

| 闸门 | 结果 | 说明 |
|---|---|---|
| Engineering | PASS | fmt、默认/GPU 构建、严格 lint 与 receipt 身份一致 |
| Semantics | PASS | 当时核心 45/45、验收工具 15/15；日志 target 与空摘要检查已修复 |
| Image | REVIEW_REQUIRED | 23 帧无硬失败；空/单点空白、gap ROI 为空；阈值未冻结 |
| Resources | NOT_RUN | 资源 runner 未实现 |
| Performance | REVIEW_REQUIRED | 六组五轮配对完成；预算未冻结 |

首轮发现并修复：

- 语义 gate 查找不存在的 target 名称，且 `"0 passed; 0 failed"` 会误命中 `"10 passed; 0 failed"`。现按归一化的 `tests/unit/*.rs` 与 `test result: ok. 0 passed;` 判定，并有单元回归。
- `miter-limited-bevel` / `sharp-miter` ROI 右边界 360 未覆盖 x≈392 拐点；`large-offset` ROI 从 y=104 开始漏掉峰值。现分别改为 `[320,192,416,288]` 与 `[48,0,592,208]`，冻结输入哈希同步更新，并加 ROI 覆盖测试。
- 一次中间运行因 Windows 写回 CRLF 被图像身份闸门拒绝；恢复冻结输入 LF 后重跑。失败目录保留。
- 只读 evaluate 曾把合法回执误报为 `missing execution`：run 保存绝对参数，evaluate 却传入未规范化的 evidence。统一绝对路径后，相对路径 evaluate 已复验为 REVIEW_REQUIRED。

`miter-limited-bevel` 的差异为已知口径差：PlotQ 按 `miter_limit=1.2` 退化为 bevel；Matplotlib `Line2D` 不暴露该参数，官方 Agg 仍为 miter。该帧保留语义审核，不通过改官方图或放宽阈值消除。

性能只代表离屏 CPU 可读 RGBA 端点：static/pan 的扫描、点上传、run-id 上传与 buffer 创建均为 0；dense 为 12N 顶点、2 draw/run；small p95 仍显著慢于 Agg，dense p50 虽快但 p95 亦退化。完整细节见 首轮交接（历史记录已归档：`reports/2026-11-11-gpu-line-unified-acceptance-run.md`）。

### 5.3 2026-11-11 C03 基础版收尾复验

最终运行 `output/2026-11-11/152403-accept-gpu-line-c03-canonical/`，源码哈希 `77d852…`，标准哈希 `a81a8684…`，exit 2。五闸门状态与首轮一致：工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN。

最终六组五轮配对：small-static / small-pan / small-update 的最低 p50 提速为 1.0831× / 1.1182× / 0.7442×，最差 p95 变化为 +272.37% / +192.11% / +250.16%；dense-static / dense-pan / dense-update 的最低 p50 提速为 3.4339× / 3.0035× / 2.1084×，最差 p95 变化为 -2.90% / -3.01% / +14.15%；峰值 RSS 约 115–119 MB。静态/视图更新的扫描、点上传、run-id 上传和 buffer 创建为 0；全量更新按设计扫描/上传全部点。端点包含离屏读回，不能当作窗口显示性能。

同一份证据的只读 evaluate 为 `REVIEW_REQUIRED`（`152837`），`same_source_runner_receipt=true`。图像根身份 `case` 元数据缺陷与 CRLF/LF 源身份哈希缺陷已修复并重跑；候选/参考 PNG 与修复前逐文件哈希一致。C04 矩形裁剪不在本轮范围；Round cap/join 已另立 `gpu-line-round-v1` 标准与证据。详细交接见 C03 基础版收尾（历史记录已归档：`reports/2026-11-11-gpu-line-c03-closure.md`）。

### 5.4 2026-11-11 主性能端点：更新到绘制完成

新的主 profile 为 `gpu-line-v2`，端点 ID 为 `update_and_draw_to_render_target_completion`。官方 Agg 侧从数据/视图更新前开始，到 `canvas.draw()` 返回停止，不调用 `buffer_rgba()`/`bytes()`。PlotQ 侧同样从更新前开始，包含 prepare、上传、编码、`Queue::submit`，再用 `Device::poll(PollType::Wait { submission_index: Some(本次索引), timeout })` 等待本次 submission 完成；只接受 `WaitSucceeded/QueueEmpty`，不执行纹理复制或 `map_async`。

最终干净运行 `output/2026-11-11/153036-accept-gpu-line-v2-clean/`，标准哈希 `452093a5…`，源码哈希 `14733fe9…`，exit 2；只读复验 `153405` 同样为 `REVIEW_REQUIRED`。五闸门：工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN。

60 个 paired raw 记录的 `endpoint` 均为新值，`pixel_readback_bytes=0`、`readback_calls=0`。static/pan 仍为零扫描零上传；update 保持设计内扫描/上传；12N 顶点、2 draw/run。

| 场景 | 最低 p50（Agg/PlotQ） | 最差 p95 变化 | 峰值 RSS |
|---|---:|---:|---:|
| small-static | 1.9409× | +142.29% | 111,312,896 B |
| small-pan | 1.2182× | +128.88% | 111,316,992 B |
| small-update | 0.8383× | +505.25% | 111,546,368 B |
| dense-static | 4.2415× | −11.53% | 114,614,272 B |
| dense-pan | 3.9056× | +4.12% | 114,683,904 B |
| dense-update | 2.4339× | +30.18% | 115,359,744 B |

small p95 与 dense-update p95 仍退化，slow-frame 问题存在。CPU 完成通知等待属于墙钟端点；该结果不是纯 GPU kernel 时间，也不是实际上屏延迟。运行 `152725` 与另一条 C03 canonical 测速重叠，保留为无效争用证据，不进入结论；`153036` 是 GPU 空闲后的干净重跑。完整交接见 主端点交接（历史记录已归档：`reports/2026-11-11-gpu-line-render-completion-baseline.md`）。

`evaluate` 从证据目录读取 `performance.json`。缺少测速数据时性能为 `NOT_RUN`。数据对应旧标准或旧源码时也为 `NOT_RUN`。标准尚未指定参考版本、场景和预算时为 `REVIEW_REQUIRED`。格式错误、样本不足、输入身份不符或超出预算时为 `FAIL`。

在标准的 `performance` 中锁定 `baseline_sha256`、三项预算及 `workloads`。每个场景指定 `id`、`input_sha256`、`frames_per_round` 和 `small`。至少配置一个小图场景和一个目标场景。场景哈希覆盖输入、帧序列和绘制条件。

`performance.json` 使用 `schema_version: 1`，包含 `standard_sha256`、`source_sha256`、`baseline_sha256`、`environment_sha256` 和标准声明的 `endpoint`。`gpu-line-v1` 使用 `update_and_draw_to_completion`（含 CPU RGBA 读回）；`gpu-line-v2` 使用 `update_and_draw_to_render_target_completion`（PlotQ 等待本次 submission，无像素读回）。前两个哈希对应验收结果的标准身份和 `evidence_source.current_source_sha256`。验收工具核对同目录 `performance-baseline.json` 和 `performance-environment.json` 的文件哈希。每个进程的原始样本放在 `benchmark/`。

`workloads` 中每项包含 `id`、`input_sha256` 和 `rounds`。每轮记录唯一 `id`、`order`（`baseline_first` 或 `candidate_first`）、`baseline_ns` 与 `candidate_ns` 正整数数组、`candidate_peak_rss_bytes`。每个场景至少五轮，两种顺序均须出现。每侧每轮至少 20 个正式帧，帧数与标准一致。预热不计入数组。端点为收到更新开始至本帧绘制完成，比较双方采用同一可观测终点和绘制条件。

| 条件 | 比较规则 |
|---|---|
| 目标场景 `min_speedup` | 每轮原版 p50 ÷ PlotQ p50，取最小值，与提速下限比较 |
| 小图 `max_small_case_p95_regression_fraction` | 每轮 PlotQ p95 ÷ 原版 p95 − 1，取最大值，与退化上限比较 |
| `max_memory_bytes` | 每个场景取所有轮次的 PlotQ 进程峰值驻留内存最大值 |

p50 取中位数，p95 取排序后第 `ceil(0.95 × 样本数)` 个值。所有场景满足各自耗时及内存预算时，性能闸门为 `PASS`。现有标准先输出实测比值与峰值，等首轮数据形成可审查的预算后再冻结通过线。其他必需闸门独立汇总。

### 5.5 2026-11-11 Round 整合复验与扇区优化

最终基础 v2 运行 `output/2026-11-11/165452-final-gpu-line-v2/`，源码 `570be9e7…`，标准 `452093a5…`，exit 2。最终 Round v2 运行 `output/2026-11-11/164521-optimized-round-v2/`，同一源码，标准 `7d4b11c5…`，exit 2。两次只读 evaluate 分别为 `165559-evaluate-final-v2` 与 `165559-evaluate-final-round-v2`，`same_source_runner_receipt=true`。

| 闸门 | 基础 v2 | Round v2 | 说明 |
|---|---|---|---|
| Engineering | PASS | PASS | fmt、构建、严格 lint、日志/源码身份一致 |
| Semantics | PASS | PASS | 核心契约 52 个、验收工具 19 个测试通过 |
| Image | REVIEW_REQUIRED | REVIEW_REQUIRED | 23/24 帧无硬失败；阈值/Baseline/SSIM 未冻结 |
| Resources | NOT_RUN | NOT_RUN | runner 未实现；属于未运行，不是产品失败 |
| Performance | REVIEW_REQUIRED | REVIEW_REQUIRED | 六组五轮完成；预算未冻结 |

Round 复验发现并修复：

- 内部 Round join 缺少 Agg 会绘制的内侧 join 三角；short-butt 反例中候选比参考少 307 个前景像素。现在 join 提交外侧弧扇区加内侧三角，正常长度下内侧三角被段矩形覆盖。
- short-butt 反例 ROI 原位于 Agg 内侧 join 区域，与“必空”不变量矛盾；现移到完整圆盘才会误画的对面象限。修复后两帧 ROI 均为 0 前景、bbox 边差不超过 1 px。输入/标准哈希已更新，旧失败目录保留。
- 优化：cap 保留完整圆盘，join 使用 `ceil(N/2)` 个扇区加内侧三角。dense 2 pt Round/Round 顶点 540,672 → 344,082，GPU/pass 微基准 0.2866 → 0.1841 ms；Round/Round 每 run 4 draw。10 轮 GX-vs-GX 交替 A/B 中，dense-pan 配对中位 p50 约 1.17×、dense-update 约 1.11×，95% CI 排除 1×；dense-static 约 1.11× 但 CI 跨 1×；small 组无稳定收益，p95 慢帧仍存在。

最终 Round 对 Agg 的典型 p50：dense-static 0.797 对 2.778 ms、dense-pan 0.760 对 3.087 ms、dense-update 2.346 对 3.016 ms；small-static/pan/update 分别 0.662/0.880/1.105 对 0.641/0.814/0.740 ms。最低单轮 p50 与 p95 仍受慢帧影响，不能据此宣布性能 PASS。Round 相对基础 Butt/Bevel 的额外成本在 dense-static 约 1.31×、dense-pan 约 1.21×、dense-update 约 1.00×；这是不同样式的成本比较。完整表格、诊断、限制与复现命令见 复验与优化报告（历史记录已归档：`reports/2026-11-11-round-verification-optimization.md`）。

## 6. 每次统一输出什么

每次 evaluate/run 使用新的 output 目录，统一生成：

```text
output/YYYY-MM-DD/HHMMSS-accept-<profile>/
├── acceptance.json     # profile/标准身份、逐项状态、原因、证据索引、整体状态
├── summary.md          # 面向人的简明结果与下一步
└── ...                 # 实际生成的命令日志/证据；目录结构以工具实现为准
```

工具应保留标准/源码/输入/图像身份，以及真实执行与评估范围。缺失日志、未执行项和异常不会被成功摘要隐藏。evaluate 输出只索引既有证据，不修改原输入；run 输出绑定本次命令产生的证据。

后续日常交接只引用 run_id、`acceptance.json`、`summary.md` 和需要人决定的问题，避免每次再手写一份重复的验收报告。设计取舍、范围变更、根因分析和有价值的实验结论仍进入 reports；它们与机器验收结果相互引用。

## 7. 纳入每日开发流程

```text
开工选能力与 profile → plan 看 required/能力/证据需求
             ↓
助手实现模块与独立对照入口，主代理审查接口
             ↓
按已有授权 run，或 evaluate 已有证据
             ↓
读取 acceptance.json / summary.md，报告真实状态
             ↓
修复 / 待审核 / 保存未运行进度 → 收工索引与交接
```

代码审查仍检查模块职责、所有权、错误、依赖和 [性能代码异味](04-performance-code-standard.md)。新增模块、FFI 边界、资源策略、并发、标准/阈值变更尤其需要审查；指标和统一 CLI 无法代替整套代码审查，也无法证明任意未来输入都正确。

只有相应标准所需证据齐全、required 全通过且必要人工审核关闭，能力才能按范围晋升 accepted。计划里的 70% 分母仍待用户确认；统一工具不会自动修改分母或填入 accepted 得分。

## 8. 临时材料、正式文档与证据分开保存

任务提示词、执行指令、临时方案和一次性命令脚本集中在 `tmp/<task-id>/`，例如 `task.md`、`commands.ps1`、`dispatch.json`。统一 CLI 的中间草稿与准备命令也使用该任务自己的 tmp 子目录，不散落根目录、docx 或 reports。

正式规范留在 docx，已采纳决策和有价值结论留在 reports；实际源码/配置/命令日志、输入、图像、指标与验收结果留在 output，不能仅保存在 tmp。现有任务卡与历史文档无须为新约定批量搬迁或删除。

清理 tmp 前检查活动写入和引用，确认独有信息已进入正式文档或运行证据；保留仍在执行的任务和未交接材料。不得按年龄自动删除，不触碰仍在使用的 ds 任务。本次文档整合不执行历史清理、迁移或删除。

## 9. 2026-11-12：资源证据 adapter 已接入，自动执行仍待建设

`Standard.resources` 是可选配置，包含工作区相对的 `spec`、证据目录相对的 `result`/`envelope`、`probe { spec_sha256, path_count, rounds }` 与 `budget { max_peak_rss_bytes, max_churn_growth_bytes }`。未配置或缺结果时为 NOT_RUN；预算缺项时为 REVIEW_REQUIRED；身份/不变量/预算失败按实际规则返回 FAIL 或旧证据 NOT_RUN。现有正式 profile 尚未配置资源证据，不能把 adapter 入库当作资源通过。

独立 probe 位于 `experiments/2026-11-12-c03-resources/`，当前仅覆盖 closed/mixed Path2D。`probe` 会实际使用 GPU，只能在用户明确要求后运行；统一 CLI 尚不会自动执行它。`gate` 的 expected standard/source 必须来自调用方的独立当前身份，不能从待核对的 envelope 反取；退出码为 PASS=0、FAIL=1、REVIEW_REQUIRED=2、NOT_RUN=3。具体命令形状、范围与局限见该实验 README 和 四人交付审查（历史记录已归档：`reports/2026-11-12-c04-integration-review.md`）。

本轮只做编译/静态检查，没有资源实测或预算冻结。RSS 是进程内存，资源条目/逻辑容量也不能等同于物理 VRAM 释放；完整 C03 资源验收仍需补齐其他图元、容量增长和多会话序列。
