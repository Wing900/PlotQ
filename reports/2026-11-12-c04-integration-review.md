# C03/C04 四人交付：集成审查与当前边界

日期：2026-11-12。四位助手均已完成本轮交接并停止写入。用户要求继续审查、清理工作区并汇报 C04 是否完成。本轮未启动 cargo test、pytest、设备创建、GPU 渲染、官方出图、benchmark 或完整 accept run/evaluate。

**C04 尚未完成。** 统一顺序和矩形裁剪已经接到真实 opaque 渲染路径；Alpha 的基础模块可编译、主要设计错误已修正，尚缺完整帧接线和真实 GPU/图像/性能/资源验收。C03 也没有因资源 adapter 入库而自动关闭。

## 1. 四份交付的处理

| 人员 | 已审查并保存 | 状态 |
|---|---|---|
| A | closed-path 资源 probe、只读资源 gate、支持矩阵/预算草案/缺项交接 | 集成 gate 后修复确定的计数错误；未执行 probe，未批准预算 |
| B | draw/frame、统一 slot/target/order/clip、LineRenderer 与窗口/离屏入口 | 可构建，真实设备行为待验证 |
| C | clip slot 防错、纯逻辑跨模块规格、8 个中立场景、官方 GC/clip 记录入口 | 已登记真实测试目标；尚无候选 PNG/完整 Agg 图像对照 |
| D | Alpha override、逐样本 mask union、共享 clip、encoded-byte 合成、单采样 scene 契约、Dash coverage pipeline | 实验 feature 可编译；完整透明帧仍未接入 |

没有修改现有 line/dash/curve 的 WGSL 描边数学。默认透明输入继续返回 typed rejection。没有放宽已冻结图像阈值或将旧证据改写成当前源码结果。

## 2. 集成 owner 修复的问题

### 资源 gate 的三个必然误判

1. 原 cold 判据要求 `curve_command_count == path_count`。实际每条路径有多条编码记录；改为足够容纳每条路径的非空命令计数，不再将两个概念等同。
2. 原 update 判据要求 `curve_expansions == 1`，但 probe 同时更新全部五条路径；改为每条更新路径一次，即 frozen path_count。
3. probe 的 rebuild 阶段保留了缓存，紧接着 churn 首轮却要求重新分配；现先 clear，再开始每轮冷启动 churn。

同时拒绝缺失/截短的 churn 数组，核验 hardware GPU/sRGB/MSAA4 身份；检查原始和更新两组 spec 坐标与容差；活跃路径状态不干净或点数不足时 probe 失败。测试 fixture 改用多命令/多路径更新，新增空数组、CPU 身份、错误展开计数的回归源码，未执行。

churn 的 working-set 起点移到 warm-up/rebuild 之后，终点在最后提交完成后采样，避免把冷启动 cache 和在途工作混入 churn 增长。

原 standalone `gate` 把 envelope 自带的身份当成“预期当前身份”，并且打印 FAIL 后仍退出 0。现在 expected source/standard 是独立参数，退出码与判定对应。`seal` 仍是本地记录，不证明执行真实性；正式自动执行/受控回执是后续集成工作。

### Alpha 资源发布

原 `CoverageTargets::ensure` 在 GPU 资源创建前修改 pool 状态，而且 `create_texture` 未捕获设备错误。现在先检查预算，在 Validation/OutOfMemory error scope 中构建替代资源，成功后提交 pool/key；失败时保留旧分配。计数仅代表逻辑驻留，不能当成真实 VRAM 峰值，新旧 generation 在替换期间可能共存。

Composite uniform ring 也检查实际设备 alignment。保持 typed capacity/slot 拒绝，不取模、不静默 clamp。

### 模块结构

A 的 resources/mod.rs 达 863 行，混合 schema、spec 校验、判定与测试。已拆为 `mod.rs`、`types.rs`、`spec.rs`、`assess.rs`、`tests.rs`，独立 probe 与正式 gate 继续编译同一实现，未复制算法。

## 3. 已接入的入口

- `draw::frame::plan_frame`：明确的 FrameSlot、Line/Path 目标、排序和 resolved clip。
- `LineRenderer::prepare_frame_unified`、`OffscreenRenderer::draw_frame_ordered`、`SurfaceRenderer::draw_frame_ordered`：按统一 slot 编码；每 Artist 的 body/join/cap 连续，opaque 帧仍单次 clear/pass/resolve。
- 真实 test target：c04_frame_contract、c04_order_clip_contract；order/clip 两个原 target 保留。
- `experimental-composite` feature：显式编译 coverage/composite building blocks 及 c04_composite_contract；不会放开 LineRenderer 的透明拒绝。
- `Standard.resources` 可选配置与 `resource_gate`：读取已有资源 spec/result/envelope。缺配置/缺证据保持 NOT_RUN，预算未冻结保持 REVIEW_REQUIRED。

现有正式 standards 未新增 resources 配置，也未执行新资源 probe。因此“资源 runner 已全面验收”“C03 已 PASS”等说法均不成立。当前 probe 只有 closed/mixed Path2D 资源序列，缺少 Line2D/Dash、增长/缩小、多 Figure 等完整覆盖。

## 4. 已运行的检查

- 工作区全 feature build。
- 工作区 `clippy --all-targets --all-features --locked -- -D warnings`。
- C03 resources 独立包 `clippy --all-targets --locked --offline -- -D warnings`。
- C04 order/clip 独立包同等严格 Clippy。
- 工作区 fmt check 和资源 probe 源文件 rustfmt check。
- `cargo accept plan --standard acceptance/standards/gpu-line-close-v1.json`：仅 CONFIG_VALID、execution=NONE。

上列 build/Clippy 包含测试目标的编译，没有执行测试。Rust 编译中的 WGSL 是字符串，不能据此宣称设备已接受 shader。

审查产物/原始交接/命令日志归档至 `output/2026-11-12/round2-c04-integration-review/`。临时 diff 和修复辅助材料在 `tmp/c04-final-review/`。未清理旧 Baseline、output 运行、参考 checkout 或助手原始交接。

## 5. C04 剩余工作

1. **顺序/clip 设备验证**：当前 8 场景入口只记录官方 Artist/GC 和派生 clip，没有输出 Agg PNG；需 GX 候选驱动、真实遮挡/边缘/空帧差图和回归执行。
2. **Alpha 完整帧**：coverage scratch→单采样 encoded scene→呈现/导出尚未接好。复用描边需安全的逐 slot coverage 编码接口；混合透明/不透明 Artist 顺序不可破坏，默认 opaque 快路径保留。
3. **帧归属防错**：当前计划验证 generation/target，尚无 renderer 实例身份；来自另一实例且代号/尺寸恰好一致的计划未被显式拒绝。公开低层 API 的多 renderer 回归应补齐。
4. **统计口径**：`draw_calls` 等仍主要是 prepare 时统计的计划成本；Empty clip 会跳过绘制但仍可能执行 compute/准备上传。后续需区分 prepared/encoded/skipped，不能把现有计数直接叫实际发出的 draw。
5. **资源与性能**：Alpha 多 pass、scratch/scene/binding 的复用与释放，普通小图及 mixed 场景的完整端点 paired 测速；资源证据与性能预算均未形成 accepted 结论。

下一阶段应围绕上述集成和验证工作，暂不再扩展无关图元。执行测试/设备实验需要用户明确要求；“四人交付完成”和“继续”不改写已有测试执行规则。
