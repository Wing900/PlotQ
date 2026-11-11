# GPU 折线首版实现交接

日期：2026-11-11  
状态：**首版 2D GPU 折线已实现并编译通过；测试、渲染、图像对照、性能均未运行。构建与 Naga 通过只证明工程和 WGSL 静态结构成立，不证明图像正确或加速。**  
设计：`reports/2026-11-11-gpu-line-implementation-design.md`。后续验证：`reports/2026-11-11-gpu-line-validation.md`。  
授权：用户要求本轮只做实现与构建/Clippy/shader 验证；未授权测试、渲染实验或测速。未 commit/push。

## 1. 实际实现

### 产品代码

| 文件 | 实现 |
|---|---|
| `src-core/gx-engine/src/render/line/mod.rs` | `LineRenderer`、能力矩阵、Cap/Join、view/style/request、typed error、prepare/encode 边界、多线/多 run 统计、重复 LineId 拒绝 |
| `prepare.rs` | finite-run、相邻重复点折叠（f32 后）、f64 anchor、f32 local、data/view 失效分离、精度 guard、宽度 point→px 换算 |
| `resources.rs` | 点/run-id/uniform buffer、容量增长、bind group、resident data revision、64-byte uniform、fallible packing |
| `pipeline.rs` | 两条 triangle-strip pipeline、显式 bind group layout、shader 创建/验证、frame plan、stats |
| `line.wgsl` | 静态 2D segment/join strip；无 Python 模板、无 fragment alpha AA、无形状 discard |
| `LICENSE-pygfx.txt` / `NOTICE.md` | pygfx BSD-2-Clause 许可证、固定 commit 与修改说明 |

### 外层接入

- `render/mod.rs`：`RenderError` 保持 typed `Line` 包装；`OffscreenRenderer`/`SurfaceRenderer` 暴露 `last_line_stats`。
- `render/offscreen/`：`draw_line`、`draw_frame`、stamped repeat 路径；一次 render pass、单次 clear、MSAA resolve、submit。
- `render/surface/`：`draw_line`、`draw_frame`、`draw_frame_timed`；窗口 target 同样一次 clear、一次 present。
- 两个外层 renderer 提供 `remove_line`、`clear_line_resources`、`resident_line_count`，显式释放缓存；当前没有自动淘汰策略。
- `render/diagnostics/timestamps`：改为新 request/plan 路径，保留 timestamp 0/1 与 copy 2/3。
- `experiments/gx-window-demo`：每帧提交新 f64 数据并重绘；不再有未实现错误分支。
- `tools/gx-acceptance`：旧 image/benchmark target 仍不执行；错误信息改为“新 GPU line profile/runner 未接入”，不再声称绘制未实现。

### 回归与实验入口

- `tests/unit/gpu_line.rs`：finite run、重复点折叠、view/data 失效分离、精度拒绝、反向轴 signed scale、resource plan 计数、LineId 身份切换、join 参考数学（左右转、30°、150°+、hairpin）。
- `src-core/gx-engine/Cargo.toml`：新增 `gpu_line_contract` test target，`required-features = ["gpu"]`。
- `render/line/mod.rs` / `pipeline.rs` 内联测试：stale frame plan 拒绝、frame plan 携带 generation id。
- `experiments/2026-11-11-gpu-line/src/main.rs`：同帧画两条线（NaN 断线 + miter，bevel），MSAA4 离屏、显式读回、PNG create-new。
- `experiments/2026-11-11-gpu-line/Cargo.toml`：workspace 成员 `gx-gpu-line`。

## 2. 数学依据

### 顶点与三角形

每个 finite run 发两次 triangle-strip：

- **Segment strip**：每 node 6 顶点，`V0=end_left, V1=end_right, V2=V1, V3=start_left, V4=start_left, V5=start_right`；同 node 4 个三角形退化为点/线，跨 node T4/T5 形成段矩形。
- **Join strip**：`V0=V1=A, V2/V3=join 点, V4=V5=C`；同 node 只有 T1/T2 有效，跨 node 全部退化。
- Miter：`V2=M, V3=P`，T1/T2 = `A-M-P` + `M-P-C`。
- Bevel：`V2=P, V3=C`，T1 = `A-P-C`。
- Butt cap：run 首/末 node 的 join 全部为 `P`；段矩形端面即 Butt。
- 两个 strip 每个 node 各 6 顶点；每个 run 两次 draw。**合计 12N 顶点、2 draw/run**；先前讨论的 6N 只是单条 strip 的数量。首版收益必须重新测量，不能沿用 6N 假设。

### 方向与 join

```text
u = normalize(P - P_prev)
v = normalize(P_next - P)
turn = cross2(u, v)
sign = select(-1, 1, turn > 0)
n_prev_outer = normalize(vec2(u.y, -u.x) * sign)
n_next_outer = normalize(vec2(v.y, -v.x) * sign)
A = P + n_prev_outer * h
C = P + n_next_outer * h
M = A + cross2(C - A, v) / turn * u
miter_ratio = |M - P| / h
```

- `join_mode=0`、`miter_ratio <= miter_limit`：Miter。
- Bevel 选择或 miter 超限：Bevel 三角形 `A-P-C`。
- `|turn| <= 1e-6` 或 `dot(u,v) <= -0.999999`：折返/共线，join 退化为 `P`，保留两段 Butt 端。
- 重复点：CPU 在 f32 编码后折叠相邻同值；不足 2 点的 run 丢弃。
- NaN/Inf：CPU `finite_runs` 切分，非有限值不进入 GPU。

### 坐标与误差

```text
screen = (local + anchor_offset) * scale
scale  = viewport / span          (signed, reverse axis supported)
ndc    = (2*screen/viewport - 1)
```

CPU 在 data revision 变化时计算 `local = f32(p - anchor)` 与 `max_abs_local`；view 变化时只用 `max_abs_local`、`anchor_offset`、`scale` 做 O(1) 误差复核：

```text
estimated_error_px = (|local_span_px| + |anchor_offset_px|) * f32::EPSILON
```

默认预算 0.01 px；超限返回 `LineError::PrecisionBudgetExceeded`。宽度 f32 量化也限制 0.01 px。该预算不覆盖 shader 运算、顶点展开、光栅化或驱动差异。

## 3. Buffer / uniform / pipeline

- `points: array<vec2<f32>>`，stride 8；`run_ids: array<u32>`，stride 4。
- uniform 64 bytes：`anchor_offset/scale/viewport`、`half_width/miter_limit`、linear RGBA、`point_count/join_mode/cap_mode/pad`。
- bind group：0 uniform (VERTEX|FRAGMENT)，1 points storage (VERTEX)，2 run_ids storage (VERTEX)。
- pipeline：triangle strip，`cull_mode=None`，MSAA count 与 target 一致，`BlendState::REPLACE`，无 depth。
- 数据 revision 变化才写 points/run_ids；视图/样式/目标尺寸变化只写 64B uniform。
- 多线/多 run 在同一 pass 中顺序编码；外层只 clear 一次。

## 4. 来源与许可证

- 算法参考：pygfx `pygfx/renderers/wgpu/wgsl/line.wgsl`，commit `ef3907c3c7e8767b9028318b0be8cde63358ea9e`，BSD-2-Clause。
- 许可证全文：`src-core/gx-engine/src/render/line/LICENSE-pygfx.txt`。
- 修改说明：`src-core/gx-engine/src/render/line/NOTICE.md`。
- GX 使用独立静态 WGSL、两条 strip、显式 outer normal、miter 交点、bevel 三角形；不使用 pygfx Python 模板、运行时或自动生成的 Varyings/FragmentOutput。

## 5. 检查结果

实际执行，全部成功：

```text
cargo fmt --all -- --check
cargo build --workspace --locked
cargo build -p matplotlib-gx-core --lib --locked
cargo build -p matplotlib-gx-core --lib --features gpu --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p matplotlib-gx-core --all-targets --features gpu --locked -- -D warnings
```

额外 shader 检查（临时工具 `tmp/gpu-line-wgsl-check/`，非产品依赖）：

```text
naga 30.0.1 parse + validate line.wgsl
WGSL_OK entry_points=3 globals=3
struct Uniforms span=64
```

Rust uniform layout 测试验证 64-byte offset 表；`LineResourcePlan` 测试覆盖 2 runs 的 point/run/vertex/draw 计数。测试源码已编译，未执行。

## 5.1 复审修正

- **LinePreparer 身份缓存**：`LinePreparer` 现在保存 `LineId`。身份变化时清空 prepared/data/view/precision 缓存并重建，避免两条 data Revision 相同的线错误复用。新增回归 `preparer_identity_change_does_not_reuse_another_line`。
- **帧计划代号**：`LineRenderer` 维护单调 `frame_id`，`LineFramePlan` 携带准备时的代号。`encode` 先校验 plan 代号与 renderer 当前代号；旧 A 计划在准备 B 后编码会返回 `LineError::StaleFramePlan`。`remove_line`/`clear` 也会推进代号，使旧计划失效。新增 `stale_frame_plan_is_rejected`、`frame_plan_carries_generation_id` 回归源码。
- **12N 性能事实**：segment strip 与 join strip 各 6 顶点/node，合计 **12N 顶点、每 run 2 draw**。旧“总共 6N”仅指单条 strip，不能作为性能假设；首版收益需要重新测量。

## 6. 已知限制

- Miter 超限显式退化为 Bevel；精确 180°/近折返退化为两段 Butt 端，无 join。
- 单 anchor 精度超预算直接报错；未实现 chunk/LOD、深度缩放自适应。
- 不支持 dash、半透明、Round cap/join、曲线、clip、逐点颜色/宽度、3D。
- 未实现设备丢失恢复、多线 arena、自动缓存淘汰、GPU timestamp 分阶段统计；`buffer_creations` 统计为每次重建计 1。
- `OffscreenRenderer`/`SurfaceRenderer` 的 `write` timing 目前为 0；prepare 时间计入 `pack`。
- 未验证 shader 在真实设备上的创建/光栅化、图像正确性、多线视觉结果或性能。

## 7. 未执行验证与后续命令

本轮明确未执行：

- `cargo test` / `pytest` / 任何测试 target；
- 窗口渲染、离屏渲染、PNG 生成、官方 Agg 对照；
- benchmark、性能/内存测量；
- `cargo accept run/evaluate`；
- 设备探针或 shader 运行时创建。

后续命令（需用户单独授权）：

```powershell
cargo test -p matplotlib-gx-core --features gpu --test gpu_line_contract --locked
cargo run -p gx-gpu-line --locked -- output/YYYY-MM-DD/HHMMSS-gpu-line/frame.png
cargo run -p gx-window-demo --locked
```

验收注意：

- 旧 `stroke-gpu-v1` 仍是退役 profile；新 GPU line profile/runner 未创建。
- `--execute-images` / `--execute-benchmarks` 仍返回 unsupported，不能产生 PASS。
- 历史 CPU/GPU 图像、43/43 测试和测速不能用于证明新管线。
