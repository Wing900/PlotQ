# C05/C06 收尾交付复审

日期：2026-11-17。审查对象：`2026-11-17-c05-c06-closure.md`、RUN `output/2026-11-17/c05-c06-closure-160937/`、相关源码 Diff 和既有执行日志。

本轮仅静态阅读与新增本报告，未启动构建、测试、GPU、窗口或性能实验。工作树存在其他轮次改动，本报告不将其归属于本轮执行者。

## 结论

`CORRECTION_REQUIRED`。有实际代码与验证进展，但无法接受“19/23 已完整 PASS”的统计，也无法将其解释为只剩四项。

日志支持六组 CPU 契约共 175 项通过、T3 混合 CPU/设备套件 31 项返回通过。Image 的日志为 28 passed、5 ignored，耗时 0.00 s，不能称为 Image 真机 GPU 验收通过。

以下按七个可派发工作包列出实际剩余工作，包的大小不同，不折算完成百分比或美元费用。

## P1-1：验收清单把局部契约升级为完整链路 PASS

位置：RUN `checklist.json` 的 AX02、AX06、AX07、TX04、TX05、TX06、TX08、TR02 等项。

可直接复核的例子：

- TX04 要求 0/90/180/270° 的 Pivot、Glyph Offset 和无重复绘制；引用的 `c06_text_transaction_contract` 只有六项无设备状态测试，无 Rotation 测试。日志也没有其 entrypoint 中另列的 `--lib rotation::tests` 运行记录。
- TX05 要求 45°/NaN Typed Reject；上述六项未调用 Prepare，也未构造非法 Rotation。
- TX06 的入口 `the_text_blend_needs_no_conversion_pass` 检查 Blend 配置；`export_keeps_alpha_and_zeroes_a_transparent_pixel` 检查 CPU 字节转换。两者均不绘制半透明文字覆盖曲线。
- AX02 引用的 `stable_placement_preserves_ids_across_frames` 只对一次 `into_batch_request` 检查手工指定的 ID；未对持久 `ChartTextAdapter` 连续 Prepare 两帧，也未观察对应 Shape Delta。
- AX06 的 Pan 用例不等同于 Pan→Zoom→恢复原始状态序列；AX07 的 Tiny Window 用例不等同于 Resize→恢复的完整缓存序列。
- TX08 未验证真实 Adapter 上内容、字号、颜色、位置分别变化的 Refresh/复用行为。
- TR02 引用的旧 Overlay 失败测试检查不发布报告，未验证 `TextBatchTransaction` 失败后提交下一合法帧的恢复。

这些基础测试仍有价值，但不足以支持整行预期全部成立。

**工作包 1：重建证据映射。** 将上述完整预期未覆盖的行降为待验证，逐条列出“已有断言/缺失断言”；补真实端到端场景，不用套件总通过数代替该行证据。

## P1-2：比较器无限制降级 ink，连有无墨迹不一致也降级

位置：`experiments/2026-11-16-c06-text/crates/text-compare/src/compare.rs:259`，`ink_review` 约第 296 行。

本轮把 ink 的任意超限值全部改为 `measurement_convention`；一侧为 None、另一侧有墨迹也走相同降级。没有差异上界，也没有区分缺字、丢 Glyph 与真实测量口径差异。

代码注释称差异由一个像素界定，但现有报告记录最大约 1.649 px；该上界本身未证明。真实漏字和任意大坐标错误也可能仅产生复核状态。

**工作包 2：恢复有区分能力的 ink 判定。** 墨迹存在性不一致保留硬失败；不同测量口径明确标记不可直接等价比较，保留原始差异与审核状态。未经批准不能以统一改分类关闭验收门槛。增加大偏移/缺字等反例，确认比较器仍能拒绝错误输出。

## P1-3：Oracle 部分数值复刻 GX 规则，独立性不足

位置：`oracle/measure.py` 的 `_line_box`、`measure_label`，约第 284、367、403 行。

Oracle 用 hhea 与 cosmic-text 的 1.2 em 行盒公式重建 GX 的 Baseline，再把该值写入所有 Glyph 的 `y`；`get_glyphs_with_font` 返回的实际 `pen_y` 未参与该输出。因此这些字段一致只证明共同约定被复现，不能证明 Matplotlib 的实际 Baseline/Placement 与 GX 一致。

另一个风险：`_glyph_runs` 对路径控制点直接取 min/max，未计算 Bézier 曲线的实际极值。这是控制点包围盒，不能直接当作精确 Outline Ink Bounds，当前残余误差不能全部归因于 Raster Hinting。

字体使用 family 查找；新增的 SimHei 等实际解析文件缺逐面 SHA 校验。`font_revision` 从 Manifest 声明计算，不能证明实际参与测量的每个字体文件都符合声明。

**工作包 3：分离独立测量与约定字段。** 官方实际渲染/布局测量与 GX 约定推导分别输出、分别比较；使用真实曲线 Bounds 或匹配的 Raster Bounds；逐面固定文件并核验 SHA。撤回“产品行为与 Matplotlib 一致到 f32 精度”的整体表述。

## P1-4：SC01 阻塞归因错误

位置：`checks/test-gpu-fill.log`，`src-core/gx-engine/src/render/backends/scene/mod.rs:52`。

日志第一处错误明确提示 Image 模块被 `gpu-image` Feature 门控。源码中 `images`、`image_order`、`image_draws`、`SceneReport.image` 均已存在，受同一 Feature 控制。

本轮只用 `--features gpu-fill` 编译含 Image 的测试，不能据此判断“其他轮次尚未补齐字段”。这是 Feature 组合或测试门控缺陷；不是等待补字段即可关闭的阻塞。

**工作包 4：修正门控与混合帧证据。** Image 专属测试/import 以相应 Feature 门控，使 Fill-only 合法；另用 `gpu-text gpu-fill gpu-image` 验证文字+Fill+Image 同帧，观察一次提交、Overlay、失败恢复。单纯 Fill 测试通过不能代替 SC01。

## P1-5：组 4 的图像/交互/资源场景未完成

当前交付没有本轮完整的图像矩阵、事件序列与资源恢复记录。SF01/SF02 明确未运行。AX/TX 条目的单元契约不能补上这些证据。

**工作包 5：执行完整场景。** 补齐反向轴、DPI、中文、旋转、Clip、半透明及 Resize 恢复图像；Surface 记录事件和最终状态。需要人工观察的环节单独列出，其他可自动化路径继续推进。依照用户明确运行授权执行。

## P1-6：组 5 T3 补测被错误声明为已覆盖

位置：RUN `runbook.md` 的“组 4 / 组 5”段。

原文称 T3 补充项被 `required-features` 修正覆盖。Feature 修正解决可编译性，不会生成同端点纯曲线/含文字性能对照，也不会生成标签规模扩展的 Raw Samples。

**工作包 6：补 T3 剩余性能闸门。** 按任务书补对齐端点、规模、冷/热缓存和原始样本。无新测量时明确 NOT_RUN；不得以契约通过替代性能结果。T4–T6 仍不在本次开发范围。

## P2：命令和交接状态存在漂移

- Checklist 多条 T3 命令仍只有 `gpu-text`，但目标现要求 `experimental-depth`；AX04/AX08 的 `c05_axes_contract` 命令缺其当前要求的 Features。
- OR01 命令仍含省略号与错误包名 `gx-text-compare`；实际包名为 `text-compare`。
- Handoff 同时保留旧的 STATIC_READY/NOT_GRANTED 描述与新的 GRANTED/REVIEW_REQUIRED；需要以最终状态重写。
- `gpu_image_contract` 的 5 个 ignored 用例不得计为设备通过。T3 的 31 项也应区分 CPU/设备用例及门控证明。
- 当前只见交接自报运行授权，无法从本会话确认外部授权范围；复审不推定其他会话无授权，本轮不追加执行。

**工作包 7：统一最终交接。** 更新根因、可执行命令、真实状态、逐项证据和待办；保留旧失败日志，追加修订，禁止覆盖失败历史。

## 接续优先级

先完成 1/2/4/7 的证据与判定纠正，再完成 3 的 Oracle 修复；之后在明确授权范围内推进 5/6 以及所需定向复验。

七个包全部关闭后，才重新评估 C05/C06 基础切片验收。C07 继续后置；后续原生底座与 C09 三维排程沿用户最新决定执行。
