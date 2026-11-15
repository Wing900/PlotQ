# C04 单主线最终接入计划

日期：2026-11-15。执行入口：工兵A、工兵B、唯一集成人。上游：`22-ordered-msaa-primary-and-composite-retirement.md`。

## 1. 本轮终点

二维描边以 Ordered MSAA 为唯一产品路线；文字、窗口、离屏与导出消费同一个最终颜色结果。通过完整集成验收后删除 Coverage/Composite 产品实现。

本轮包含透明背景、Paint语义、最终颜色目标、文字接入、默认配置和旧路线删除。Curve Dash、Fill、数学公式排版、旋转文字、数千动态标签优化继续独立排期，不阻塞本轮。已有明确拒绝必须保留。

不再要求新增 ArtistPaintTable：现有 LineStyle/Path Style 若能承担常规颜色与Alpha，就直接作为权威源。只有已存在的帧级Paint需求确实需要共享表时才引入，并记录必要性，避免制造新的逐Artist打包成本。

## 2. 已有证据与边界

- 5000短线 Instancing On：1 Draw、5000实例、零Legacy Draw，完成中位3.818ms；Legacy诊断17.316ms。
- 长折线、虚线、Round与曲线相对Composite的完成耗时提升约12–51倍，支持路线切换方向。
- 当前图像指标支持视觉近似；MAE非零应描述为近似一致，禁止称逐字节一致。
- Owner已接受本轮目视效果。正式图像阈值仍需按固定输入和负例校准保存，实验脚本中的4%与0.95不能自动升级为冻结标准。
- 当前比较器只读RGB；`alpha_diff`计算亮度差，不能作为Alpha证据。A必须使用RGBA原始通道补齐。
- 当前Agg参考采用逐Artist离屏层再用NumPy合成；它是辅助Oracle。正式外部基线应同时保留未经GX自定义合成的Agg canvas结果，通过官方Clip设置复现输入。GX Core Clip契约差异单列，不能修改参考图掩盖差异。
- B的T3 v3已分离Submit、Wait Tail、Frame Completion与Batch Drain。本轮沿用该端点。字体版本不匹配的Agg试比只作历史诊断。

## 3. 冻结接口契约

共同维护一份`tmp/ordered-route-final/interface.md`，先记录现有接口与颜色契约，再实现。颜色契约必须明确：

1. Stroke Resolve的Texture Format、RGB编码空间、Straight/Premultiplied Alpha。
2. FinalColorTarget的Format、Alpha和颜色编码。
3. Text Blend输入/输出约定；禁止重复sRGB编码或重复预乘。
4. Readback导出Straight RGBA时，在明确边界只做一次Unpremultiply；Alpha=0的RGB确定性归零。
5. Surface的CompositeAlphaMode；不支持透明窗口时报告明确能力，离屏透明导出仍需成立。

A负责Stroke颜色结果；B负责消费接口与Text/Present。保持现有不透明画面颜色契约。若需要额外Color Conversion Pass，记录Pass与带宽，比较直接消费和转换消费后选定一种，避免固定增加无用全屏Copy。

## 4. 并行所有权

| 角色 | 独占写入 | 交付边界 |
|---|---|---|
| A | `render/depth/{select,route,targets}.rs`、本轮透明/Paint实验与测试 | 正确的Stroke RGBA结果、透明支持判断、Paint迁移映射 |
| B | 新`render/output/`、`render/text/`、`render/depth/present.rs`与Present Shader、T3实验 | 最终颜色目标消费、Text Encode、Present与Readback接线补丁 |
| 集成人 | `render/mod.rs`、Offscreen/Surface全部入口、Cargo/lock、默认配置、最终删除 | 调用方迁移、单入口、统一事务与提交 |

A不写B目录，B不写A目录。共享文件的改动以`tmp/ordered-route-final/{a,b}/integration.patch`交付，由集成人应用。没有必要的补丁可用准确符号/调用清单替代。禁止并发覆盖同一文件、脚本回写他人文件或新建worktree。

## 5. A执行顺序

1. 核对当前Encoded Premultiplied颜色机制，写清背景Alpha清屏与Source-over公式。
2. 解除透明背景拒绝，补齐Alpha=0/部分透明/不透明背景。保留Painter Rank、同Artist去重、Clip和MSAA4契约。
3. 普通常规Paint从Line/Path Style消费；梳理LayerPaint调用并给出迁移表，避免引入双重Alpha相乘。
4. 准备透明RGBA图像矩阵：空帧、自交、两Artist交叉、Dash、Curve、Round、Clip、背景Alpha、黑/白底回合成。用真实Alpha通道与预乘不变量检查。
5. 输出集成补丁需求、实验身份、结果和未完成项。保持Composite只读Oracle。

## 6. B执行顺序

1. 以现有DepthTargets/DepthPresent为起点梳理资源所有权。`render/output/`只承载可复用颜色目标/转换/消费契约，不复制另一套Renderer。
2. 将Text准备与Encode/Submit拆分：Text Encode接受目标与Encoder，提交权归帧协调层；便捷入口可委托同一实现。
3. 实现Text在Stroke最终结果之上的Overlay；若Frame有文字，Readback与Present必须得到含文字的同一帧。
4. 复用现有Present机制，提供Surface/Offscreen共享接线补丁。热帧零目标创建、Resize只刷新必要资源与绑定。
5. 记录T2 Y轴Anchor修正所需接口与最小复现，由集成人安排单独串行修复；禁止T3硬编码位置补偿。
6. 输出无文字、文字、透明底文字的颜色/Alpha检查方案与真实完成端点计时。

## 7. 验证与运行纪律

本计划授权实现和静态检查。测试、GPU实验、窗口运行与测速遵守Owner的明确运行指令；历史助手授权记录不作为本轮新运行授权。

运行时GPU串行，源码冻结并记录内容哈希。A/B分别交付可执行命令，不得用`NOT_RUN`推导PASS。

统一验收至少覆盖：

- 图像：既有18个支持场景、透明背景矩阵、文字叠加、黑白底回合成、零Clip和透明交叉ROI。
- 状态：首次Dash、连续Prepare、Abort/Retry、A→B→A、Remove/Clear、Resize、扩容、On/Off历史迁移、异Renderer Plan拒绝。
- 资源：稳定帧零Buffer/BindGroup创建，零点上传，Resize后无旧View绑定，在途资源安全。
- 显示：Surface真实上屏，无CPU像素读回；窗口失败/恢复遵守现有契约。
- 性能：Release、固定设备与输入、5轮配对、每轮足够样本计算p50/p95，保留冷帧与慢帧；Frame Completion含模型更新、Prepare、Encode、Submit和Wait，Readback单列。
- 短线机制：5000同Clip合格短线必须1 Instanced Draw、5000实例、零Legacy Draw；透明/不透明、静态/更新均记录。
- 回归目标：相对本轮接入前Ordered快照，主场景p50不退化超过5%、p95不超过10%；先固定测量条件与阈值。若存在必要Pass成本，量化后由Owner决定预算，禁止自改阈值。

## 8. 集成与删除次序

1. A/B停止写入，集成人审查并应用共享接线；冻结本轮有效输入、基线与源码。
2. 修复T2 Anchor；验证共享颜色、Alpha、Text与Surface。
3. 通过后将Ordered设为默认唯一产品入口，合格短线自动Instancing。诊断开关收进实验或内部接口，移除公共路线选择。
4. 删除`experimental-composite`、`render/composite/`、`render/coverage/`、LayerPaint、TransparentStrategy/Auto/Fallback与旧专属资源。迁移仍有价值的契约测试，历史证据由Git和报告保存。
5. 搜索所有调用方与feature依赖，更新活跃标准、README、目录图和交接。
6. 在删除后源码上执行Owner授权的最终验收，创建可回退的独立Git提交；不Push。

## 9. 停止扩张与交付定义

A/B各有一个明确终点：A交付透明Stroke与Paint契约，B交付共享Output与Text消费。卡住时交付最小失败、定位证据和接口需求；不得改做Dash加速、E4、完整文字Atlas或Fill。

每人交付`handoff.md`、文件职责表、改动清单、静态检查、运行证据/NOT_RUN、共享接线需求。大文件按状态owner和生命周期拆分；测试按语义场景拆分，禁止单文件持续追加。集成人负责路线2删除与C04最终关闭。
