# 机器可读验收标准

**当前：`gpu-line-v2` 为基础线无读回主测速；`gpu-line-round-v2` 为 Round 专项无读回测速与 24 帧图像入口。Round v1 保留 22 帧/读回历史身份。新 Round v2 未执行，不复用旧数据宣称通过。**

本目录存放可版本管理的验收 profile。标准定义范围、必需闸门、固定输入身份和待校准指标；执行证据留在 output。标准自身不代表检查已执行，也不自动授权测试、绘图或 benchmark。

| Profile | 必需闸门 | 输入 | 能说明什么 |
|---|---|---|---|
| `engineering-v1.json` | engineering | 无场景 | 仅工程检查范围；局部 PASS 不代表图像、语义、资源、性能或项目验收 |
| `gpu-line-v2.json` | engineering / semantics / image / resources / performance | 20 场景、23 帧；128/16384 点 × static/pan/update 六测速规格 | **当前主性能 profile**；端点 `update_and_draw_to_render_target_completion`，无像素读回；Baseline/阈值待审核，资源 runner 尚未实现 |
| `gpu-line-v1.json` | engineering / semantics / image / resources / performance | 同上（共享 fixtures） | 历史 CPU-readable-RGBA/导出 profile；端点 `update_and_draw_to_completion`；不得用于新主性能判定 |
| `stroke-gpu-v1.json` | 已退役（历史 profile） | `tests/fixtures/stroke-v1` 四场景（历史输入） | 曾针对已删除的 CPU/lyon stroke mesh 与 wgpu 离屏绘制；**不适用于当前 GPU line 路线** |

`stroke-gpu-v1` 于 2026-11-11 退役，旧 CPU/lyon producer 已删除；历史证据保留。当前主性能使用 `gpu-line-v2`：图像输入位于 `tests/fixtures/gpu-line-v1/`，测速规格位于 `tests/fixtures/gpu-line-timing-v1/`。`gpu-line-v1` 保留并可显式执行，用于历史读回/导出复验；它不承担主性能判定。独立实验结果不会自动转成统一回执。

image/benchmark 执行支持 `gpu-line-v1/v2`，其他 profile 明确拒绝。2026-11-11 主端点干净运行 `output/2026-11-11/153036-accept-gpu-line-v2-clean/` 为工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN，整体 REVIEW_REQUIRED（exit 2）。新端点无 CPU 像素读回；small p95 仍退化。详细证据见 [主端点交接](../../reports/2026-11-11-gpu-line-render-completion-baseline.md)。

## 当前未完成的判定条件

各 profile 共用 schema_version 1。当前 `baseline_manifest` 为 null、`thresholds_calibrated` 为 false，图像阈值和性能目标为 null，内存预算未冻结。图像审批 promotion 与 SSIM 尚未实现；资源 runner NOT_RUN。缺失证据、空阈值、缺参考图集均不能解释为默认通过。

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
