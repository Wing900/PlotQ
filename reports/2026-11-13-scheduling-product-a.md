# 第三轮 A：深度透明路线产品接入（接口冻结 + 可构建最小路径）

日期：2026-11-13
角色：A（深度透明路线接入内核，公共接口与接线 owner）
起点：产品 HEAD `07631c9944717a4f14c964964088dc67147757ef`；工作区含 B/C 未跟踪文件，A 未触碰
状态：接口冻结 rev3 已发布；深度路线与 B 的 arena 补丁均已接线并通过定向 GPU 验证；未 commit、未 push、未改正式 Baseline/阈值

## 0. 结论

- 深度路线以 `Option<DepthRoute>` 挂在现有 `OffscreenRenderer` / `SurfaceRenderer` 上，复用同一 device/queue/`LineRenderer`，没有第二套设备或生命周期。
- 80 B line uniform + `has_dynamic_offset` ABI 已落到产品：offset 64 为 `point_base`，WGSL 两侧逐字段一致。
- 三条公开入口已实现：`depth_capability`（无副作用判定）、`draw_frame_depth`（强制路线）、`draw_frame_transparent`（策略路线，仅 depth+composite 组合构建）。
- 双 feature 构建、all-targets、clippy 全部通过；A 拥有的文件 rustfmt clean（C 的 `tests/unit/scheduling/*` 尚有 3 处格式差异，A 未改 C 文件）。
- 定向验证：2 个深度 GPU 用例、11 个 opaque GPU 回归、2 个策略选路用例全部通过；C 的 17 个独立契约用例（ABI 8 + policy 9）也全部通过。
- 未跑 Surface 深度窗口 smoke（需要宿主窗口）。
- B 的 `patch-for-a-round3.patch` 已逐段并入产品：arena 走 `Option<BufferArena>`，`new()` 默认关闭，`new_with_arena(..., true)` 显式启用；`point_base` 非零路径已在 opaque 与深度两条路线上验证为逐字节一致。
- 新证据：`output/2026-11-13/213758-scheduling-product-a-arena/`。

## 1. 交付物

### 1.1 新增文件

| 文件 | 职责 |
|---|---|
| `src-core/gx-engine/src/render/depth/mod.rs` | 模块边界、`RANK_CAP=65536`、`TransparentStrategy/Route/FrameResult` |
| `src-core/gx-engine/src/render/depth/select.rs` | 纯能力判定：sample_count / 背景 alpha / artist 上限 / dash / slot 数 / LayerPaint 覆盖；含单元测试 |
| `src-core/gx-engine/src/render/depth/targets.rs` | MSAA4 `Rgba8Unorm` 颜色 + MSAA4 `Depth32Float` + 单采样 resolve；36 B/px；显式诊断 readback |
| `src-core/gx-engine/src/render/depth/route.rs` | `DepthRoute`：懒创建、resize、单 pass 有序编码、`abort_compute_validated` 语义、`DepthFrameReport` |
| `src-core/gx-engine/src/render/depth/present.rs` | Surface 全屏 bridge；`fs_srgb`/`fs_linear` 按 swapchain 格式选择；1 pass 1 draw |
| `src-core/gx-engine/src/render/depth/depth_present.wgsl` | `textureLoad` 像素坐标、无过滤、无采样数学 |
| `src-core/gx-engine/src/render/line/depth.rs` | 深度管线：`Less`+write、MSAA4、premultiplied blend、复用 `line.wgsl` 顶点与现有 bind-group layout |
| `src-core/gx-engine/src/render/line/depth_fs.wgsl` | 编码 sRGB 预乘 fragment；`Uniforms` 与 `line.wgsl` 一致 |
| `src-core/gx-engine/src/render/offscreen/depth.rs` | Offscreen 策略入口、强制入口、报告、`readback_depth` |
| `src-core/gx-engine/src/render/surface/depth_route.rs` | Surface 深度帧、bridge、resize 重建、策略入口 |
| `tests/unit/depth_route.rs` | 产品级 GPU 契约（混合数值、拒绝路径、策略选路、arena 等价） |
| `tmp/scheduling-product/shared/product-abi.md` | 冻结契约 rev3 |

`render/surface/mod.rs` 的深度实现放在 `depth_route.rs`，避免与 `render::depth` 同名遮蔽。

### 1.2 修改文件

| 文件 | 改动 |
|---|---|
| `render/line/resources/mod.rs` | `UNIFORM_BYTES` 64→80；`LineUniformInput.point_base` |
| `render/line/resources/encoding.rs` | offset 64 写入 `point_base`；布局测试补 offset 64/68/76 |
| `render/line/curve/resources.rs` | curve uniform `point_base=0`；line layout bind group 传 `&[0]` |
| `render/line/renderer.rs` | independent 绑定改 `&[0]`；新增 `create_depth_stages` / `encode_slot_depth` |
| `render/line/pipeline.rs` | binding 0：`has_dynamic_offset=true`、`min_binding_size=80` |
| `render/line/line.wgsl` | `Uniforms` 加 `point_base` + 3 padding；`point_at`/`run_at` 访问器；全部索引改走访问器 |
| `render/line/mod.rs` | `mod depth` 与 `DepthStages/DepthPipelineConfig` 导出 |
| `render/line/renderer/prepare.rs` | `prepare_frame_experimental` 门控扩为 `any(composite, depth)` |
| `render/line/tests.rs` | shader 文本契约改用 `run_at(...)` / `point_at(neighbours...)` |
| `render/mod.rs` | `pub mod depth`、re-export、`RenderError::{DepthUnsupported, NoDepthFrame}`、三个字段 |
| `render/offscreen/mod.rs` | 深度模块注册、构造初始化、`background_srgb8` |
| `render/surface/mod.rs` | 深度/桥/报告/策略字段；`background_srgb8` 改为无条件；`resize` 重建深度目标并 rebind |
| `src-core/gx-engine/Cargo.toml` | `experimental-depth = ["gpu"]`；注册 `depth_route_contract` 测试 target |

### 1.3 关键修复（回归发现）

批量把 `points[` 换成 `point_at(` 之后，WGSL 出现两类残缺：残留 `]`（`run_at(node]`）和嵌套调用少一个 `)`（`screen_point(point_at(node);`）。产品的 shader 文本契约测试 `closed_seam_join_wraps_to_the_next_node_of_the_run_start` 捕获了它，已逐处修正，并把该测试的期望文本同步为访问器形式。这类错误在构建期不可见，只有创建管线时才会暴露，因此 shader 文本契约必须跟着改。

### 1.4 B 补丁合并（第三轮）

`tmp/scheduling-product/b/patch-for-a-round3.patch`（21 文件、2412 行）在 HEAD 纯净树上 `git apply` 成功后，A 用三方合并（ours=产品工作区、base=HEAD、theirs=补丁）逐文件并入：

- 无冲突直接并入：`line/frame.rs`（`upload_calls`/`copy_commands`、`set_upload_counts`）、`line/curve/buffers.rs`、`line/dash/buffers.rs`、`line/resources/buffers.rs`（binding size 锁定 80 B）、`offscreen/draw.rs`（encode 后回填 `copy_commands`、`after_submit`）、`offscreen/upload_tests.rs`（4 个 arena 事务用例）、`upload/mod.rs`（`write_count`/`copy_count`）、`offscreen/mod.rs`（`new_with_arena`）、`render/mod.rs`（模块注册 + 三个 arena 入口）、`line/mod.rs`、`line/renderer/prepare.rs`（帧前 `reserve`）。
- 冲突手工裁决：`line/pipeline.rs` 保留 A 的 `min_binding_size=80` 并采纳 B 的注释；`line/renderer.rs` 采纳 `LineBinding::Independent/Arena` 分支；`line/resources/encoding.rs` 保留 A 的 80 B 布局与 68/76 padding 断言；`line/resources/mod.rs` 采纳 B 的 arena 分支并保留 `point_base`。
- `line.wgsl` 只采纳语义、拒绝命名：保留 `padding0/1/2` 与访问器参数 `index`，因为 C 的 `abi_contract.rs` 按 `name.starts_with("padding")` 和 `points[u.point_base + index]` 断言。
- B 的三个新文件（`buffer_arena/mod.rs` 535 行、`buffer_arena/tests.rs` 282 行、`counters.rs` 54 行）与补丁逐字节一致，补丁版本即落盘版本。
- A 另外补了 Surface 侧平价接口：`SurfaceRenderer::new_with_arena`、`arena_stats`、`uses_arena`、`clear_line_resources_with_arena_reset`。

## 2. 统一 ABI（冻结 rev3）

| offset | 字段 | 类型 |
|---:|---|---|
| 0 | `anchor_offset` | vec2<f32> |
| 8 | `scale` | vec2<f32> |
| 16 | `viewport` | vec2<f32> |
| 24 | `half_width` | f32 |
| 28 | `miter_limit` | f32 |
| 32 | `color` | vec4<f32>（linear） |
| 48 | `point_count` | u32 |
| 52 | `join_mode` | u32 |
| 56 | `cap_mode` | u32 |
| 60 | `arc_segments` | u32 |
| 64 | `point_base` | u32 |
| 68..80 | padding | 3×u32 |

- binding 0：`has_dynamic_offset=true`、`min_binding_size=80`；independent 路径传 `&[0]`，arena slot 按 256 B 对齐。
- 访问器：`points[u.point_base + index]`、`run_ids[u.point_base + index]`（参数名冻结为 `index`）；curve 与 independent 恒为 0，arena 为租约起点。
- dash 仍是独立 96 B layout，本轮未改；`depth_fs.wgsl` 与 `line.wgsl` 的 `Uniforms` 必须同步漂移检查。
- arena：points 8 B/pt、run_ids 4 B/pt、uniform slot 256 B；`LineArena::uniform_offset(slot) = slot * 256`；`point_base = lease.point_offset`。

## 3. 策略 API

```rust
pub enum TransparentStrategy { Composite, OrderedMsaa, Auto } // Default = Composite
pub enum TransparentRoute { Composite, OrderedMsaa }

impl OffscreenRenderer {
    pub fn set_transparent_strategy(&mut self, strategy: TransparentStrategy);
    pub fn transparent_strategy(&self) -> TransparentStrategy;
    pub fn depth_capability(&self, lines, paths, slots) -> Result<(), DepthUnsupported>;
    pub fn draw_frame_depth(&mut self, lines, paths, slots) -> Result<DepthFrameReport, RenderError>;
    #[cfg(feature = "experimental-composite")]
    pub fn draw_frame_transparent(&mut self, lines, paths, slots, layers)
        -> Result<TransparentFrameResult, RenderError>;
    pub fn last_depth_report(&self) -> Option<DepthFrameReport>;
    pub fn readback_depth(&self) -> Result<RenderImage, RenderError>;
}

impl SurfaceRenderer<'_> {
    pub fn depth_capability(&self, lines, paths, slots) -> Result<(), DepthUnsupported>;
    pub fn draw_frame_depth(&mut self, lines, paths, slots)
        -> Result<(PresentOutcome, Option<DepthFrameReport>), RenderError>;
    #[cfg(feature = "experimental-composite")]
    pub fn draw_frame_transparent(&mut self, lines, paths, slots, layers)
        -> Result<(PresentOutcome, Option<TransparentFrameResult>), RenderError>;
    pub fn last_depth_report(&self) -> Option<DepthFrameReport>;
}
```

- 背景是 renderer 构造属性：两条路线共用 `RenderOptions.background_srgb8` 的 clear。
- `None` 报告表示该帧在提交前被跳过（suspended/outdated/occluded），不是空帧。
- `Auto` 在 prepare 之前完成判定；拒绝原因写入 `fallback`，`Composite` 策略不判定、直接走旧路线。
- `LayerPaint` 只属于 composite 路线；非空列表在 depth 判定为 `LayerOverride`。

拒绝矩阵：

| 条件 | Composite | OrderedMsaa | Auto |
|---|---|---|---|
| sample_count == 4、背景 alpha 255 | 支持 | 支持 | depth |
| sample_count != 4 | 支持 | `SampleCount` | composite |
| 背景 alpha < 255 | 支持 | `TransparentBackground` | composite |
| 任一 Artist dash | 支持 | `Dash` | composite |
| 可见 Artist+path > 65536 | 旧 4096 限制 | `ArtistLimit` | composite |
| slot 数 != artist 数 | 支持 | `SlotCount` | composite |
| `LayerPaint` 覆盖非空 | 支持 | `LayerOverride` | composite |

## 4. 已运行验证

证据目录：`output/2026-11-13/212558-scheduling-product-a/`（rev2 深度路线）与 `output/2026-11-13/213758-scheduling-product-a-arena/`（rev3 arena 合并后全量复跑）
构建目录：`output/build/scheduling-product/a/`

| 检查 | 命令 | 结果 | 证据 |
|---|---|---|---|
| depth-only 构建 | `cargo build -p matplotlib-gx-core --features experimental-depth --offline --target-dir output/build/scheduling-product/a` | exit 0 | `build-depth.txt` |
| depth+composite 构建 | 同上，`--features experimental-depth,experimental-composite` | exit 0 | `build-both.txt` |
| 格式 | `rustfmt --edition 2024 --check`（30 个改动/新增文件） | 0 unformatted | `fmt-check.txt` |
| clippy | `cargo clippy -p matplotlib-gx-core --features experimental-depth[,experimental-composite] --all-targets` | 0 error；仅 3 条既有 `upload/budget/tests.rs` 与 C 测试文件的既有 `expect_used` 警告 | `clippy-depth.txt` / `clippy-both.txt` |
| CPU/契约测试 | `cargo test -p matplotlib-gx-core --features experimental-depth --lib --test depth_route_contract --test scheduling_*` | lib 94 passed / 16 ignored；深度契约 1 passed；C 契约 8 + 9 passed | `test-cpu.txt`、`test-c-contracts.txt` |
| GPU 回归 + arena | `cargo test ... --lib -- --ignored` | 16 passed（dash A/B/A、upload 4 组、`buffer_arena::churn_5000_artists_converges_and_recovers`、4 个 arena upload 变体） | `test-gpu-lib.txt` |
| 深度 GPU 契约 | `cargo test ... --test depth_route_contract -- --ignored` | 4 passed（含 arena opaque 等价与 arena 深度等价） | `test-depth-gpu.txt` |
| 策略 GPU 契约 | 加 `experimental-composite` 后同上 | 6 passed | `test-strategy-gpu.txt` |
| all-targets | `cargo test --features experimental-depth,experimental-composite --all-targets --no-run` | exit 0 | `all-targets-both.txt` |
| `gpu`-only 配置 | `cargo check -p matplotlib-gx-core --features gpu` | 1 条既有 dead-code 警告（`abort_compute_validated`）；`background_srgb8` 已改为 `any(composite, depth)` 门控，不再告警 | 见正文说明 |

深度帧数值（160×120、MSAA4、白底、alpha 0.5、红横线先画、蓝竖线后画）：

| 采样点 | 期望（编码字节） | 实测 |
|---|---|---|
| 背景 | 255,255,255,255 | 通过（±1） |
| 仅红线覆盖 | 255,128,128,255 | 通过（±3） |
| 红蓝交叉 | 128,64,191,255 | 通过（±4） |

同时断言 `color_passes=1`、`resolves=1`、`submits=1`、`present_passes=0`、`slots_total=2`、`slots_drawn=2`、`target_bytes=160*120*36`、`z_min<z_max`。

arena 等价（新增两个 GPU 用例）：

- `arena_and_independent_opaque_frames_match_exactly`：同一 3 点折线 + 2 点直线，`new()` 与 `new_with_arena(..., true)` 的 `readback()` RGBA 字节全等；并断言 `live_leases=2`、`uniform_slots>=2`、`free_slots=0`。
- `arena_depth_route_matches_the_independent_route`：同一两条 alpha 0.5 交叉线走 `draw_frame_depth`，两条路线的 `readback_depth()` 字节全等；`slots_drawn=2`、`live_leases=2`。

## 5. 未完成 / 边界

- Surface 深度窗口 smoke 未跑：需要宿主窗口与事件循环，按任务分工归 C；代码路径只做了编译与 `resize` 逻辑审阅。
- B 的 `buffer_arena/` 与 `counters.rs` 已注册进 `render/mod.rs`；A 只改了 `line.wgsl` 的命名（保留 `padding0/1/2`、`index`），其余 B 语义原样并入。`counters::snapshot()` 已可读，但尚未写进 `DepthFrameReport`（报告里的 `buffer_creations` 仍只统计 prepare 期间）。
- `point_base` 非零路径已由 arena 用例覆盖（opaque 与 depth 各一）；`point_base=0` 仍覆盖 independent 与 curve。
- 5000 artist 上限由 B 的 `churn_5000_artists_converges_and_recovers` 覆盖（GPU，通过）；rank 65536 边界与 Surface bridge 的 sRGB/线性双入口只做了编译与静态审阅，未做图像级验证。
- clippy 的 3 条 `assertions_on_constants` 来自 `render/upload/budget/tests.rs`，是本轮之前的基线，未修。

## 6. 交接

### B

- ABI rev3 已冻结：80 B、offset 64 `point_base`、`has_dynamic_offset=true`、`min_binding_size=80`。arena slot 按 256 B 对齐，`LineBinding::{Independent(&[0]), Arena{uniform_offset}}` 已在 line/curve/independent 路径统一。
- `counters.rs` 已接到 `line/resources/buffers.rs`、`line/curve/buffers.rs`、`line/dash/buffers.rs` 的创建函数；depth targets 尚未接入。
- dash 的 96 B layout 未动；dash 路线不在深度能力内，也不进 arena（`use_arena && input.dash.is_none()`）。
- 请确认 `line.wgsl` 命名回退（`padding0/1/2`、`index`）不影响你的后续补丁；若你要改回 `_pad*`，需要先改 C 的 `abi_contract.rs`。

### C

- `depth_route_contract` 测试 target 已由 A 注册（`required-features = ["experimental-depth"]`），GPU 用例默认 `#[ignore]`。
- `tests/unit/scheduling/abi_contract.rs` 与 `policy_contract.rs` 已由 A 注册为 `scheduling_abi_contract` / `scheduling_policy_contract`；后者 `required-features = ["experimental-depth"]`。两组共 17 个用例在本产品树上全部通过，见 `test-c-contracts.txt`。arena 合入后 ABI 命名保持 `padding0/1/2`、`index`，C 的断言无需改动。
- C 的两个文件仍有 3 处 rustfmt 差异（`abi_contract.rs` 两处链式调用、`policy_contract.rs` 一处元组换行）；A 未改 C 的文件，请 C 自行 `cargo fmt`。
- `experiments/2026-11-13-scheduling-product/` 是独立 `[workspace]` 包，不参与产品 workspace 构建；B 的 arena 已进产品，C 可以把 arena 组加入对照矩阵（`new_with_arena(..., true)`，并用 `arena_stats()` 记录 live/free/growth）。
- 建议 Surface smoke 用 `set_transparent_strategy(Auto)` + `draw_frame_transparent`，记录实际尺寸、帧数、`PresentOutcome::Skipped` 次数、是否读回；`last_depth_report()` 的 `None` 只代表该帧被跳过。
- 分离/组合矩阵以 rev2 签名为准：`depth_capability` 与 `draw_frame_transparent` 不再接收 per-frame background。

## 7. 风险

- Surface bridge 只验证了管线创建路径的编译；swapchain 格式选择与 sRGB 解码的图像级正确性依赖 C 的窗口 smoke。
- 深度路线与 opaque 路线写不同目标（`Rgba8Unorm` resolve vs `Rgba8UnormSrgb` resolved），同一 renderer 交替调用时 `last_frame_stats` 会清空，`last_depth_report` 只由深度帧更新；调用方不能把两者混读。
- `DepthFrameReport.buffer_creations` 目前只含 prepare 期间的创建，深度目标/管线创建计在首帧之前，未单独计数；全局计数请用 `counters::snapshot()` 取差。
- arena 与 independent 的 buffer 生命周期不同：arena 只在 `clear_line_resources_with_arena_reset()` 或增长时重建，`clear_line_resources()` 保留 arena 容量；对比 RSS 时要把这一点写进采样说明。
