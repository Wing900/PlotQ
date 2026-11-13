# C04 透明帧集成（第四轮，DS 实现）

日期：2026-11-12。基点：`d663287`，工作区保留全部未提交改动。
工作目录：`D:/project_2/matplotlib-GX-dev/matplotlib-GX`。

**结论：透明帧链路已接通并有显式实验入口；复审 R1/R2/R3、Dash 对照单位、
9 个回归失败与恢复验证缺口均已处理；源码已编译、测试已执行。**
四阶段授权后已完成两轮设备执行、出图与对照：第二轮修复后阶段一 PASS
（377 通过 / 0 失败 / 6 忽略）、阶段二 PASS（已执行项）、阶段三
REVIEW_REQUIRED（Dash 周期已对齐）、阶段四 NOT_RUN；
详见第 9 节与 `reports/2026-11-12-c04-validation.md`。
普通 opaque 入口、单 pass 快路径和 WGSL 描边数学未改；窗口显示路径没有像素读回。
C04 仍未验收，任何“验收通过/正确/加速”结论都不成立。

## 1. 本轮完成的内容

```text
prepare_frame_experimental
  -> encode_compute_tracked
  -> FramePlan/SlotGeometry
  -> LineCoverageSource（同一 LineRenderer、resident buffers、原 slot/clip）
  -> TransparentFrameExecutor::encode_frame
  -> Surface present / explicit scene export
```

- `render/line/coverage.rs`：新增逐 slot 适配器 `LineCoverageSource`。它实现
  `composite::CoverageGeometry`，内部调用既有 `encode_slot_covered`，复用同一
  `LineRenderer`、`LineFramePlan`、frame-local `CoverageStages`、resident
  points/runs/dash/curve 缓冲和逐 slot clip；返回实际 draw 数。
- `render/composite/frame/wiring.rs`：设备无关的接线层。
  - `build_plan` 从 prepared frame 取 order、kind、clip、planned draws，把
    slot-keyed `LayerPaint` 转成 `CompositePlan`；没有 prepared geometry 的
    slot 明确计划为 `Paint::None`，不产生 pass。
  - `ensure_executor` 创建/复用执行器；`frame.has_dash()` 为真且执行器尚无
    dash coverage stage 时，用首次出现的 `dash_render_layout()` 重建
    `CoveragePipelines`。首帧无 Dash、后续首次加入 Dash 的行为因此已定义。
  - `coverage_sources` / `schedule_geometry` 为每个 frame-order 位置建立适配器
    和 `SlotGeometry`，drawable 与 skipped 一一对应。
- `render/line/frame.rs`：新增 `LineSlotKind`、`slot_kind`、
  `slot_planned_draws`、`has_dash`。kind 由 prepared item 决定，调用方无法把
  Dash 误标成实线；solid/Round/Dash/Curve 全部经过既有编码分支。
- `render/offscreen/composite.rs`：显式实验入口
  `OffscreenRenderer::draw_frame_composite` 与
  `OffscreenRenderer::export_composite_scene`。导出复制执行器 scene
  （`COPY_SRC`），等待 map，去掉 256-byte 行对齐，再走
  `export_straight_rgba`；透明背景在 encoded premultiplied 域反乘，alpha 0
  输出 `(0,0,0,0)`。
- `render/surface/composite.rs`：显式实验入口
  `SurfaceRenderer::draw_frame_composite`。同一 encoder 内 encode scene 和
  present，只 submit 一次；不读回像素。`resize` 丢弃执行器，下一帧按新尺寸
  重建，避免旧 scene。
- `render/composite/frame/executor.rs`：新增 crate-private
  `coverage_pipelines()` 与 `install_dash_coverage(...)`。后者替换失败时保留
  旧 pipeline 集。

## 2. 公共 API

```rust
#[cfg(feature = "experimental-composite")]
pub struct LayerPaint {
    pub slot: u32,
    pub paint: Paint,
    pub alpha: Option<f32>,
}

#[cfg(feature = "experimental-composite")]
impl OffscreenRenderer {
    pub fn draw_frame_composite(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        layers: &[LayerPaint],
        background: Background,
    ) -> Result<FrameReport, RenderError>;

    pub fn export_composite_scene(&mut self) -> Result<RenderImage, RenderError>;
    pub fn last_composite_report(&self) -> Option<FrameReport>;
}

#[cfg(feature = "experimental-composite")]
impl SurfaceRenderer<'_> {
    pub fn draw_frame_composite(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        layers: &[LayerPaint],
    ) -> Result<PresentOutcome, RenderError>;

    pub fn last_composite_report(&self) -> Option<FrameReport>;
}

pub enum LineSlotKind { Line, Dash, Curve }

impl LineFramePlan {
    pub fn slot_kind(&self, slot: u32) -> Option<LineSlotKind>;
    pub fn slot_planned_draws(&self, slot: u32) -> Option<u32>;
    pub fn has_dash(&self) -> bool;
}

impl render::line::LineRenderer {
    pub fn commit_compute(&mut self, plan: &LineFramePlan) -> Result<(), LineError>;
    pub fn abort_compute(&mut self, plan: &LineFramePlan) -> Result<(), LineError>;
}
```

`encode_compute_tracked` 的提交责任：编码只把本帧 Dash/Curve compute 记为
pending；`Queue::submit` 后调用 `commit_compute`，encoder 被丢弃时调用
`abort_compute` 恢复同一 revision。两者都先校验 plan 的 renderer instance：
外来 plan 返回 `PlanInstanceMismatch`，不改 pending、computed 或 resident；
同实例的旧 generation 仍可确认/中止，只按 frame id 处理自己的记录。
`encode_compute` 保留旧的立即提交语义。未确认的记录会在下一次 tracked
encode 前自动作废。

默认入口未改：`draw_frame`, `draw_frame_ordered`, `draw_frame_with_paths`
仍只接受 opaque style，仍走单 pass + 一次 clear；透明请求仍被
`prepare_frame_unified` 拒绝。`SurfaceRenderer::new` 仍拒绝透明背景。

## 3. 实现 / 编译 / 运行状态

| 项 | 状态 | 依据 |
|---|---|---|
| resident geometry adapter、实线/Round/Dash/Curve 接线 | 已实现 | 源码；`encode_slot_covered` 既有分支被复用 |
| 首帧无 Dash、后续首次 Dash 的 layout 更新 | 已实现 | `ensure_executor` + `install_dash_coverage` |
| Offscreen draw/export、Surface draw/present 入口 | 已实现 | 新模块，`experimental-composite` 门控 |
| compute 提交/中止协议（R1 + 身份校验） | 已实现 | `ComputeSubmission`；公开 `commit_compute`/`abort_compute` 校验 renderer instance；opaque 与 composite 内部走已验证入口 |
| 导出绑定 submitted scene（R2） | 已实现 | `SceneSubmission`；导出要求当前 generation 已提交 |
| present 就绪检查与重试（R3） | 已实现 | `present_ready(format)`；不再用 `created` 代替 |
| 默认 opaque 快路径、窗口无读回 | 保持 | 默认入口未改；surface 复合路径只 submit/present |
| workspace check/clippy/fmt | **已编译** | 第 4 节命令，exit 0 |
| 复审回归源码（Dash/Curve/Scene/Present/身份校验） | **已编译** | 第 5 节；未执行 |
| 独立 alpha crate check/clippy | **已编译** | 第 4 节命令，exit 0 |
| 设备创建、透明帧 GPU 执行 | **NOT_RUN** | 本任务禁止启动 |
| PNG/图像比较/负例 | **NOT_RUN** | 本任务禁止出图 |
| benchmark、accept run/evaluate、资源探针 | **NOT_RUN** | 本任务禁止测速与资源实验 |
| alpha 实验 `--run` | **仍拒绝** | 未创建设备，exit 2；公共入口已存在，运行需单独授权 |

静态检查只证明对应目标可编译，不证明 shader 在设备上正确执行。

上表的 NOT_RUN 是该轮实现任务的执行边界。四阶段授权后的实际执行结果：
设备创建、透明帧 GPU 执行、窗口直显、PNG 生成、官方图像对照与负例都已
执行（阶段一 FAIL、阶段二 PASS、阶段三 REVIEW_REQUIRED），性能仍为
NOT_RUN。见第 9 节与 `reports/2026-11-12-c04-validation.md`。

## 4. 实际命令与退出码

```text
cargo check --workspace --all-targets --all-features --locked --offline
  exit 0
cargo check -p matplotlib-gx-core --features gpu --all-targets --locked --offline
  exit 0
cargo check -p matplotlib-gx-core --features experimental-composite --all-targets --locked --offline
  exit 0
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
  exit 0
cargo clippy -p matplotlib-gx-core --features experimental-composite --all-targets --locked --offline -- -D warnings
  exit 0
cargo check --manifest-path experiments/2026-11-12-c04-alpha/Cargo.toml --offline
  exit 0
cargo clippy --manifest-path experiments/2026-11-12-c04-alpha/Cargo.toml --all-targets --locked --offline -- -D warnings
  exit 0
cargo fmt --all -- --check
  exit 0
python -c "ast.parse(...)" experiments/2026-11-12-c04-order-clip/reference/{agg_image_reference,check_scenes}.py
  exit 0（只解析，不 import、不执行）
```

以上命令在文档与测试源码修改后重跑一遍，退出码不变；复审 R1/R2/R3 修复后
再次全量重跑，仍全部 exit 0。逐条日志在 `tmp/c04-finish/integration-ds/`
（`fix-*.log`，退出码汇总在 `fix-exits.txt` 与 `exits.txt`）。

未运行 `cargo test`、`pytest`、设备探针、PNG 生成、图像比较、benchmark、
`cargo accept run/evaluate`。

## 5. 回归源码

- `render/line/frame/tests.rs`：新增 unprepared slot 无 kind/draws；prepared
  solid/dash/curve 的 `slot_kind`、`slot_planned_draws`、`has_dash`。
- `render/composite/frame/wiring.rs`：新增 slot-keyed `LayerPaint` 索引、
  hole/unknown/duplicate 拒绝、`ExecutorTarget` 背景身份。
- `render/line/dash/resources.rs`：`aborted_compute_is_encoded_again_on_the_same_revision`
  覆盖首帧、更新帧、encode 后未 submit、同 revision 重试、resident phase 保留。
- `render/line/curve/resources.rs`：`aborted_expansion_is_encoded_again_on_the_same_revision`
  与 `aborted_args_pass_keeps_the_resident_expansion` 覆盖首帧/更新帧/重试。
- `render/composite/frame/scene.rs`：首次失败拒绝导出、成功提交只导出本代
  scene、重建 scene 不继承旧提交、release 后拒绝。
- `render/composite/frame/executor.rs`：present 新建/配置失败/重试成功/resize
  后重新配置的设备无关状态。
- 既有 `tests/unit/c04_composite.rs` 与 `c04_frame.rs` 保留；全部只编译。

## 6. 剩余缺口

1. **GPU 验证**：MSAA resolve 后的 coverage 与 Agg 面积覆盖偏差、sRGB
   present 字节一致性、Dash/Curve 实际 draw 数、首帧无 Dash 后首次 Dash 的
   pipeline 替换，均未在设备上执行。
2. **图像与性能证据**：没有透明帧 PNG、官方 Agg 对照、差图/ROI 或配对测速；
   不能批准图像阈值、性能或 RSS 预算。
3. **alpha 实验**：`--run` 仍显式拒绝；公共入口存在，但执行需用户单独授权。
4. **绑定层**：`LayerPaint` 需要调用方把模型 `LineStyle.color` 转成 straight
   sRGB8（round 到字节）并保留 alpha；本轮未新增 Python/模型侧转换。
5. **既有后续项**：GX image driver 的完整 source-content inventory、真实
   renderer stale/foreign 回归、同实例 resize/DPI 覆盖仍属下一任务。
6. **统计边界**：`FrameReport` 的 byte 字段仍是目标尺寸与 scissor 的算术预算，
   不是实测 VRAM/带宽。

## 7. 约束遵守

- 未 reset/restore/stash/clean，未建 worktree，未提交、未 push。
- 未启动测试、GPU 实验、出图或测速。
- 未改 WGSL 描边算法；coverage fragment 仍只返回常量 1.0。
- 默认 opaque 路径、`prepare_frame_unified` 的透明拒绝和窗口无读回保持不变。

## 8. 复审修复（R1/R2/R3）

### R1 丢弃 encoder 后缓存提前提交

统一边界：`encode_compute_tracked` 记录本帧实际编码的 Dash/Curve compute
（`PendingCompute`，按 frame id 归属）。成功编码后由调用方在
`Queue::submit` 后 `commit_compute`；任何失败或 encoder 丢弃则
`abort_compute`，只把本帧编码过的请求恢复为 pending。编码过程本身失败时
在返回错误前恢复已记录的请求。下一次 tracked encode 会先作废更早的未确认
记录，因此即使调用方漏掉 abort，也不会复用未执行的 compute。正常成功帧
不做任何 invalidation；之前已提交的 resident 在 abort 时不进入记录。

两个 composite 入口把 `build_plan`、`ensure_executor`、present 配置放在
compute 编码之前；compute 之后的 `coverage_stages`/`schedule_geometry`/
`encode_frame`/`present` 任一失败都走同一个 abort 分支。`encode_compute`
保留旧的立即提交语义；opaque 的 tracked 路径在 submit 后补
`commit_compute`，绘制与像素路径不变。

#### R1 后续 P2：公开 commit/abort 的 renderer 身份校验

frame id 是每个 renderer 自己的计数，两个实例很容易撞号，所以仅比较
frame id 会让 `A.commit_compute(B 的 plan)` 丢弃 A 的 pending，
`A.abort_compute(B 的 plan)` 错误失效 A 的 resident。修复把归属判断抽成
`frame::check_plan_owner`（`check_plan_binding` 也先走它），并让
`commit_compute`/`abort_compute` 返回 `Result`：外来 plan 在任何状态修改前
返回 `PlanInstanceMismatch`。校验只看 owner、不看 generation，因此同实例
的旧 generation 仍可确认/中止，frame id 只决定处理哪条记录。pending 与
computed 的簿记集中到设备无关的 `ComputeSubmission`；opaque 与 composite
入口在 plan 刚通过 `validate_plan`/tracked encode 后调用已验证入口，避免
重复检查。

### R2 导出没有 submitted scene 身份

`TransparentFrameExecutor` 记录成功提交过的 scene generation
（`SceneSubmission`）。`export_composite_scene` 同时要求 executor 存在、
当前 `scene_texture` 存在、且该 generation 已被提交；三者任一不满足返回
`NoCompositeFrame`。重建、resize、release、失败后替换 scene 都会清空身份。
如果失败发生在复用 executor 的帧上，旧 scene 的已提交内容保留，仍可导出
旧帧；如果失败前 scene 已被替换，则拒绝导出而不是返回空白图。

### R3 present 初始化失败后重试跳过初始化

`ensure_executor` 不再返回 `created`。窗口入口用
`executor.present_ready(format)` 判断 adapter 是否真的以当前 surface format
发布；失败时 `configure_present` 不发布 adapter，下一次自然重试。resize
仍丢弃整个 executor，新 executor 从“未配置”开始。

### 未执行项

阶段一至三已按授权执行两轮。第二轮后阶段一全绿，阶段一失败这一性能阻断
已解除；阶段四仍因复合路径没有配对 bench 入口、本轮授权不含新基准实验而
未启动。执行证据、逐项判定与缺陷复现见
`reports/2026-11-12-c04-validation.md`。

## 9. 四阶段验收状态

状态口径取 `docx/10-unified-acceptance.md`：PASS=0、FAIL=1、
REVIEW_REQUIRED=2、NOT_RUN=3，聚合顺序 FAIL → REVIEW_REQUIRED →
NOT_RUN → UNSUPPORTED → PASS。四阶段已于 2026-11-12 执行，完整记录在
`reports/2026-11-12-c04-validation.md`。

| 阶段 | 状态 | 执行结果 | 阻断/推进条件 |
|---|---|---|---|
| 一、正式回归 | **PASS** | `cargo test --workspace --all-targets --all-features --locked --offline --no-fail-fast --jobs 2` exit 0：31 个目标、**377 通过、0 失败、6 忽略**；`--ignored` 的 6 个 DX12 用例（5 个 dash 驻留 + 1 个 abort/retry）exit 0。9 个失败已按契约处置：产品修复 2、fixture 修复 5、期望修正 2 | 无；present 设备失败注入仍为 NOT_RUN |
| 二、真实 GPU 验证 | **PASS**（已执行项） | 离屏：`--run` exit 0，适配器 `Intel(R) Iris(R) Xe Graphics`/DX12/4x MSAA；覆盖 solid/Round/Dash/Curve、透明交错、空帧、alpha=0、裁剪、Resize、首帧无 Dash、同 revision 重试。窗口：`gx-window-demo --composite 8` 连续 8 帧直显，`readback=no` | present 失败注入的设备级重试仍为 NOT_RUN |
| 三、官方图像对照 | **REVIEW_REQUIRED** | 不透明 `203553-c04-order-clip-final`（10 图 + 11 负例）、透明复合 `203553-c04-composite-final`（7 图 + 3 负例）；两侧 `hard_failures=[]`、`thresholds=null`；Dash 口径统一后最差 Dash 帧 MAE 2.7546 → 0.0990 | 基线、ROI 与阈值需 owner 批准；本轮不转 PASS |
| 四、性能 | **NOT_RUN** | 未采集任何配对样本 | 复合路径无配对 bench 入口；本轮授权不含新基准实验 |

第二轮复审修复的对应关系：Dash 对照单位（参考侧回到官方默认
`lines.scale_dashes=True`，身份记录 `dash_units`）；9 个回归失败（见
`reports/2026-11-12-c04-validation.md` 第 3.2 节）；恢复验证（真实入口的
post-compute/pre-submit abort 探针 + DX12 内容比对用例）；来源身份
（`source_identity` 四项哈希 + 前后核验，比较入口强制校验）。

身份与证据：

- 基点 `d663287`，工作区保留全部未提交改动；本轮未新增 commit。
- 工具链 cargo 1.99.1、rustc 1.99.1、rustfmt 1.10.0-stable、edition 2024；
  `wgpu = "=30.0.1"`、`pollster = "=0.4.0"`，DX12。
- 回归必须在 `--jobs 2` 下重跑：默认并行度会触发 `E0786` 页面文件不足，属
  环境限制，不是产品缺陷。
- 运行目录（本轮）：`output/2026-11-12/203553-c04-order-clip-final/`、
  `output/2026-11-12/203553-c04-composite-final/`；第一轮目录保留为历史。
  日志在 `tmp/c04-validation/logs/`。
- 候选身份：`candidate/run.json` 的 `source_identity.kind=content-tree/1`
  记录产品树 104 文件、驱动树 8 文件、lockfile 与输入的前后哈希，
  `verified=unchanged`；`d663287` 只是人工标签，不代表当前未提交实现。
- 记录 schema：候选 `/2`、参考 `/2`、`state-checks` `/2`；历史目录不覆盖。
- 整体状态按 REVIEW_REQUIRED 聚合：阶段一无 FAIL，阶段三未被批准，阶段四
  NOT_RUN。
