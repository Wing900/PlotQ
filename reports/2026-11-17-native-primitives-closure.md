# Native Primitives Closure

- 任务 ID：`native-primitives-closure`
- 运行目录：`output/2026-11-17/native-primitives-closure-01/`
- 源码 HEAD：`c11b09020986a0d057f6256377c50bb4ce404ab0`
- 结论：**STATIC_CHECKED / RUNTIME_NOT_RUN**（上一版 `IMPLEMENTATION_COMPLETE` 已被 §8 撤回）

> 主负责人随后直接修正 Draw 参数、物理范围缓存、精度预算、空集合与 Uniform ABI。当前实现以 [主负责人修正报告](2026-11-17-native-primitives-root-fix.md) 为准；§8 的 DrawSlot 方案已撤除。未新增运行验收结论。

> **撤回声明（2026-11-17 复审后）**：本报告 §1–§7 是首次交付的原文，保留作为记录。
> 静态复审 `reports/2026-11-17-native-primitives-review.md` 判定 `REQUEST_CHANGES`，
> 指出 Marker 在静态追踪下不可用（R1–R6）。§8 记录返工与新的结论。
> 当前状态以 §8 为准。

## 1. 一句话结论

Fill、Image 两条产品链路已在源码中闭合（本轮补上三处真实缺陷）；Marker 从实验候选转成产品模块 `render/primitives/marker/`，接入 `gpu-marker` 特性、`SceneItem::Marker`、`SceneFrame`、`SceneResources`、两个后端与 `SceneReport`。全部静态检查通过；按用户长期约束“未经明确要求不启动测试”，运行时（测试、GPU、像素、测速）一项未执行，因此没有任何一行标 PASS。

## 2. 事实边界

| 项 | 事实 |
|---|---|
| Fill 产品实现 | 本轮开始前已存在；本轮只做核对与记录 |
| Image 产品实现 | 本轮开始前已存在；本轮修了 2 处 `src/` 缺陷 |
| Marker 产品实现 | 本轮新建；实验候选只作为设计与数值来源 |
| 运行时证据 | 无。所有 M / X / F / I 行状态为 `IMPLEMENTED_NOT_RUN` |
| 提交 | 未提交、未推送；改动留在工作区 |
| 二进制产物 | 未构建 |

## 3. 本轮改动

### 3.1 兼容性修复（与任务无关的既有静态破损）

| 文件 | 问题 | 处理 |
|---|---|---|
| `src-core/gx-engine/Cargo.toml` | `examples/image_product.rs`、`examples/image_bench.rs` 无条件编译，任何缺 `gpu-image` 的特性组合都报错 | 加 `[[example]]` + `required-features` |
| `src-core/gx-engine/src/render/backends/surface/mod.rs` | `mod text` 被 `all(gpu-text, experimental-depth)` 挡住 | 改为 `experimental-depth` |
| `src-core/gx-engine/src/render/backends/surface/text.rs` | `text_target_size`/`window_size`/`skipped_frames` 被 `gpu-text` 挡住，`surface_acquire` 测试 19 处报错 | 三个访问器改为无条件；`text_target_size` 在无 `gpu-text` 时返回 `None` |
| `src-core/gx-engine/src/render/core/memory/upload/mod.rs` | `max_staging_slot_bytes` 在无 `gpu-image` 时是死代码 | 门控改为 `any(gpu-image, gpu-marker)` |

### 3.2 Image 正确性修复

| 文件 | 缺陷 | 处理 |
|---|---|---|
| `render/primitives/image/prepare.rs` | `needs_rebuild` 分支插入新 resident 后，`bind_group` 只在 `is_none()` 时重建；重建纹理后绑定组仍指向旧 `TextureView`，会渲染陈旧像素 | 重建路径显式 `resident.bind_group = None` |
| `render/primitives/image/{prepare,resident,colors,scene}.rs` | `resident_lut != style_revision` 使每次样式变化（含只改 `vmin/vmax`）都重传 LUT | 新增 `LutSpec::same_bytes`；LUT 上传改为按字节比较；`commit(scene)` 发布实际暂存的 LUT 字节 |
| `render/primitives/image/resident.rs` | 文档注释有空反引号跨度 | 补成 `ImageResident::generation` |

### 3.3 Marker 产品模块（新建）

`src-core/gx-engine/src/render/primitives/marker/`：

| 文件 | 职责 |
|---|---|
| `mod.rs` | 文档、重导出、支持表 |
| `error.rs` | `MarkerError` 类型化错误（形状/尺寸/位置/样式/精度/上限/句柄/重复/空/管线） |
| `style.rs` | `MarkerColor`、`MarkerShape`（`o`/`s`/`^`）、`MarkerStyle`、sRGB→线性 |
| `scene.rs` | `MarkerScene` CPU 权威：数据坐标、四条独立 revision、槽位代际 |
| `precision.rs` | 包围盒锚点、`max_local * 2^-24`、0.01 px 预算、`size_px = sqrt(s)*dpi/72` |
| `descriptor.rs` | 64 B 集合描述符与 64 B 变换 uniform 的 ABI 与偏移断言 |
| `shape.rs` | 四边形半宽 `size*sqrt(2)/2 + edge/2 + aa`、圆 sagitta |
| `pipeline.rs` | 绑定组布局（描述符/uniform/点）、`LessEqual` + 深度写入、MSAA4、预乘混合 |
| `resources.rs` | 点/描述符/uniform 三缓冲、容量 checked 算术、帧内提交与中止 |
| `marker.wgsl` | 每集合一次实例化绘制；顶点从数据坐标经 uniform 变换到屏幕；SDF 覆盖 + 面/边叠加 |
| `NOTICE.md` | 来源说明（Rougier JCGT 2014 距离函数、Matplotlib 3.11.2 几何），无内嵌第三方源码 |

### 3.4 接线

| 文件 | 改动 |
|---|---|
| `src-core/gx-engine/Cargo.toml` | `gpu-marker = ["experimental-depth"]`；`[[test]] gpu_marker_contract` |
| `render/primitives/mod.rs` | `#[cfg(feature = "gpu-marker")] pub mod marker;` |
| `render/mod.rs` | `SceneFrame` 等重导出门控加 `gpu-marker`；`RenderError::Marker` + `From` |
| `render/backends/{,offscreen/,surface/}mod.rs`、`offscreen/renderer.rs` | `mod scene` 门控加 `gpu-marker` |
| `render/backends/offscreen/depth/{mod,route}.rs` | `SceneEncoding` 门控加 `gpu-marker` |
| `render/backends/scene/mod.rs` | `SceneItem::Marker`、`SceneFrame::{markers, marker_order, marker_draws}`、`SceneResources::marker`、`PreparedScene::marker`、`SceneReport::marker`、`Ordered::Marker`、barrier 分支、cfg 元组扩到三路 |
| `render/backends/offscreen/depth/scene.rs` | `SceneItem::Marker` 分支：断 fill 批次、按全局 rank 取深度、累计计数与 z 范围 |
| `render/backends/{offscreen,surface}/scene.rs` | 传入 marker、中止与提交、`SceneReport.marker` |
| `render/primitives/stroke/renderer{,/prepare}.rs` | `shared_uploads` 与 `prepare_frame_depth_ranked` 门控加 `gpu-marker` |
| `tests/unit/gpu_marker.rs` | 新建，CPU 契约 + 设备契约（全部 `#[ignore]`） |

## 4. 静态检查结果

工作目录 `D:/project_2/matplotlib-GX-dev/matplotlib-GX`，全部 `--locked --offline`。

### 4.1 `cargo check`

| 目标 | 特性 | 退出码 | 日志 |
|---|---|---|---|
| lib | （默认） | 0 | `mx-lib-default.log` |
| lib | `gpu-fill` | 0 | `mx-lib-gpu-fill.log` |
| lib | `gpu-image` | 0 | `mx-lib-gpu-image.log` |
| lib | `gpu-marker` | 0 | `mx-lib-gpu-marker.log` |
| lib | `gpu-text` | 0 | `mx-lib-gpu-text.log` |
| lib | `experimental-depth` | 0 | `mx-lib-depth.log` |
| lib | `gpu-fill gpu-image` | 0 | `mx-lib-fill-image.log` |
| lib | `gpu-fill gpu-marker` | 0 | `mx-lib-fill-marker.log` |
| lib | `gpu-image gpu-marker` | 0 | `mx-lib-image-marker.log` |
| lib | `gpu-text gpu-fill gpu-image gpu-marker` | 0 | `mx-lib-all.log` |
| all-targets | （默认） | 0 | `mx-alltargets-default.log` |
| all-targets | `gpu-fill` | 0 | `mx-alltargets-fill.log` |
| all-targets | `gpu-image` | 0 | `mx-alltargets-image.log` |
| all-targets | `gpu-marker` | 0 | `mx-alltargets-marker.log` |
| all-targets | `gpu-text` | 0 | `mx-alltargets-text.log` |
| all-targets | `experimental-depth` | 0 | `mx-alltargets-depth.log` |
| all-targets | `gpu-fill gpu-image` | 0 | `mx-alltargets-fill-image.log` |
| all-targets | `gpu-fill gpu-marker` | 0 | `mx-alltargets-fill-marker.log` |
| all-targets | `gpu-image gpu-marker` | 0 | `mx-alltargets-image-marker.log` |
| all-targets | `gpu-text gpu-fill gpu-image gpu-marker` | 0 | `mx-alltargets-all.log` |

`gpu-text` 的 all-targets 日志仍有 3 条既有告警（`latin_only` 未使用、`unused_mut`、`unused variable: text`），全部在测试代码内，本轮未引入。

### 4.2 `cargo clippy -- -D warnings`

| 目标 | 特性 | 退出码 | 日志 |
|---|---|---|---|
| lib | `gpu-marker` | 0 | `mx-clippy-lib-marker.log` |
| lib | `gpu-fill gpu-marker` | 0 | `mx-clippy-lib-fill-marker.log` |
| lib | `gpu-image gpu-marker` | 0 | `mx-clippy-lib-image-marker.log` |
| lib | `gpu-text gpu-fill gpu-image gpu-marker` | 0 | `mx-clippy-lib-all.log` |
| test | `gpu_marker_contract` | 0 | `mx-clippy-test-marker.log` |
| all-targets | `gpu-marker` | 0 | `mx-clippy-marker-alltargets.log` |
| all-targets | `gpu-text gpu-fill gpu-image gpu-marker` | 101 | `mx-clippy-alltargets-all.log` |

all-targets 全特性下退出码 101，失败全部来自既有测试代码：`gpu_fill.rs` 的 6 处 `expect`、`gx_t3_text_render.rs` 的 `unused_mut`/`unused text`/3 处 `chunks_exact`、`c06_chart_text_adapter` 的 `latin_only`。`src/` 与 `tests/unit/gpu_marker.rs` 在 `-D warnings` 下干净。

### 4.3 其它

- `git diff --check` 退出码 0（仅 LF→CRLF 提示）。
- `git diff --stat`：21 个已跟踪文件，+315/−70；另有两个未跟踪路径（`primitives/marker/`、`tests/unit/gpu_marker.rs`）。

## 5. 未执行项

按用户长期约束，以下全部未执行，状态记为 `IMPLEMENTED_NOT_RUN`：

- 任何 `cargo test`（含 CPU 契约与 `#[ignore]` 设备契约）
- 任何 GPU 绘制、像素对照、Agg 对照
- 任何测速、基准、内存采样
- 任何二进制或示例构建

## 6. 已知缺口

| 编号 | 缺口 | 影响 |
|---|---|---|
| G1 | 全部设备契约未运行 | M03、X01–X05 的正确性只有静态论证 |
| G2 | `resources.rs` 717 行、`scene.rs` 522 行，超过 500 行结构复核阈值 | 需在下一轮拆分（建议 `resources/{buffers,layout}.rs`） |
| G3 | `image/resources/mod.rs` 的纹理 `Generation` 仍未参与绑定组判定 | 正确性由重建路径显式清空 `bind_group` 保证，语义上仍不完整 |
| G4 | `image/scene.rs` 697 行、`tests/unit/gpu_image.rs` 764 行 | 既有超限，本轮未处理 |
| G5 | `image/scene.rs:235-237` 的 `dirty.clear()` 是死代码 | 无行为影响 |
| G6 | `image/pipeline.rs:304` 测试名 `params_layout_is_64_bytes` 断言 80 字节 | 命名与事实不符 |
| G7 | `fill/resources/mod.rs:302` `drawable` 未按 ordinal 校验，fill 计数不匹配会 panic | 与 Image 的类型化拒绝不一致 |
| G8 | `backends/offscreen/depth/scene.rs` 的 `image_slots` 用 `filter_map` 构造，缺槽位会静默缩短 | 与类型化拒绝不一致 |
| G9 | Marker 未接入 `chart` 层与 `solve/axes`，目前只能通过 `SceneFrame` 直接使用 | 属 C09 范围 |
| G10 | Marker 的 `set_positions` 触发整集合重传该集合的点范围，未做区间差分 | 数据变更路径的成本高于必要值 |

## 7. 下一动作

1. 取得运行授权后，先跑 `cargo test -p matplotlib-gx-core --features gpu-marker --test gpu_marker_contract --locked`（CPU 契约），再跑 `-- --ignored`（设备契约）。
2. 授权后按 `runbook.md` 的顺序补齐 M03 的逐像素期望色断言与 X01 的六段交错用例。
3. 结构复核：拆分 `marker/resources.rs` 与 `marker/scene.rs`。

## 8. 返工（回应 R1–R6）

复审报告：`reports/2026-11-17-native-primitives-review.md`，判定
`REQUEST_CHANGES / MARKER_NOT_FUNCTIONAL_BY_STATIC_TRACE`。
返工任务书：`tmp/native-primitives-closure/correction-task.md`。
协议先行文档：`output/2026-11-17/native-primitives-closure-01/marker-contract.md`。

### 8.1 根因

上一版先写了 per-collection 的 `prepare_one`，它伸手去读全局布局、全部 resident key、
全部 descriptor/uniform，然后才在局部补条件。索引协议、坐标协议、事务协议三件事
都没有先定义，于是各自被写成了补丁。返工的顺序因此是：先写协议，再做一次性的
帧布局，再做事务，再修索引，最后拆文件。

### 8.2 逐条处置

| 编号 | 复审结论 | 处置 |
|---|---|---|
| R1 | 首个非空集合 `point_count=0`，布局按 0 计，点 buffer 不分配，绑定失败 | 布局改为从本帧**真实点数**一次性规划（`resources/layout.rs`），`FrameLayout::plan(&[3])` 得到 `point_bytes == 24`、`point_base == 0`、`point_count == 3` |
| R2 | `instances[instance_index]` 与点索引混用，多集合越界 | 新增 binding 3 顶点 uniform `DrawSlot { slot }`，每次 draw 前写入当前集合索引；`instance_index` 只索引该集合的点。`marker.wgsl` 改为 `instances[draw.slot]` + `points[point_base + instance_index]`。禁止逐点复制 descriptor |
| R3 | 数据原点被减两次、集合中心加两次、视图变化后失配 | 坐标协议改为数据空间稳定 anchor：`local = point - stable_data_anchor`（f32），`display_anchor = transform.map(anchor)`（f64 计算后窄化），GPU `centre = display_anchor + local * scale`。uniform 删除 `data_origin` 字段（64 B 重排：`display_anchor/scale/viewport/depth/aa_px/half_extent_px/pad0/pad1`）。anchor 与视图无关，所以平移不重传点 |
| R4 | `data_revision` 在比较前就被写回，等长更新不上传；`needs_descriptor` 结果被丢弃 | 事务协议：`Facts { committed, pending }`，上传判定只对比 **committed**，`stage` 写 pending，`commit(token)` 才发布，`abort(token)` 清 pending 并作废 committed。token 不匹配的迟到 commit/abort 静默忽略 |
| R5 | 热帧仍逐点 CPU 映射并分配临时 Vec，per-collection 重复全局重排 | `Entry` 在 `insert`/`set_positions` 时缓存 `anchor` 与 `max_local`；视图变化只读缓存，不遍历点。布局每帧只算一次。新增 `MarkerStats::points_scanned`，视图变化帧必须为 0 |
| R6 | `SceneItem::Marker(_)` 忽略 handle，可把 A 画成 B | 协调器保存 `Ordered::Marker(handle, ordinal, rank, barrier)`，在**任何上传之前**比对 `marker_order[ordinal]`，不等则 `MarkerError::OrderMismatch`；数量不等则 `MarkerError::OrderLength` |

### 8.3 结构拆分

`marker/resources.rs`（717 行）拆为：

| 文件 | 行数 | 职责 |
|---|---|---|
| `resources/mod.rs` | 478 | `MarkerRenderer` 门面、`MarkerStats`、一次性 `prepare`、`encode`、`commit`、`abort` |
| `resources/layout.rs` | 200 | `FrameLayout`、`CollectionSlot`、checked 算术、设备上限校验 |
| `resources/resident.rs` | 208 | `CommittedFacts`、`Facts`、`Ledger`，全部 token 校验 |
| `resources/upload.rs` | 338 | 四个 buffer（点/descriptor/uniform/draw slot）、`reserve`、`stage_*`、bind group |
| `resources/encode.rs` | 121 | `PreparedCollection`、单次 draw |

`marker/scene.rs` 从 522 行降到 466 行，测试移入 `marker/scene/tests.rs`（114 行）。
可见性保持 `pub(crate)`/`pub(super)`，没有为了绕开私有状态新增 `pub`。

### 8.4 新增契约用例

`tests/unit/gpu_marker.rs` 增加返工任务书表格里的十项输入（CPU 可判定的部分全部为
非 `#[ignore]` 用例）：

| 输入 | 用例 |
|---|---|
| 单集合 3 点 | `one_collection_draws_one_instanced_pass`（设备，`#[ignore]`）断言 `point_bytes >= 24`、`points_scanned == 3`、`layout_rebuilds == 1`；CPU 侧 `the_draw_slot_carries_the_collection_index_only` |
| 2 点 + 3 点两集合、交换绘制顺序 | `two_collections_of_different_sizes_keep_separate_descriptors` |
| 非零世界原点 X=[100,110]，中心 105 | `a_non_zero_world_origin_maps_to_the_view_centre` |
| 1e12 大偏移小跨度 | `a_large_offset_with_a_small_span_is_decided_by_the_local_budget` |
| A→Pan→Zoom→A | `a_view_change_reads_the_cached_anchor_and_never_the_points`；设备侧 `static_frame_uploads_zero_bytes_and_view_rewrites_only_the_uniform` 断言 `points_scanned == 0` |
| 等长全点位移 | `an_equal_length_data_change_advances_the_data_revision`；设备侧同一用例断言 `point_bytes > 0` 且 `points_scanned > 0` |
| 多集合增删复用 | `a_reused_slot_reports_a_new_generation`、`a_length_change_recomputes_the_anchor` |
| Prepare→Abort→合法 Prepare | `abort_then_retry_matches_a_cold_renderer`（设备）；`resident.rs` 单测 `abort_drops_pending_and_distrusts_committed`、`a_late_abort_does_not_touch_a_newer_frame` |
| SceneItem A / marker_order B | `a_scene_item_and_an_order_list_that_disagree_are_typed_rejects`（CPU 构造 + 错误文本断言） |
| 空→非空→空 | `empty_then_non_empty_then_empty_is_two_real_changes` |

### 8.5 静态检查（本轮，全部 `--locked --offline`）

| 目标 | 特性 | 退出码 | 日志 |
|---|---|---|---|
| check lib | （默认） | 0 | `rw-check-default.log` |
| check lib | `gpu-marker` | 0 | `rw-check-marker.log` |
| check lib | `gpu-fill gpu-marker` | 0 | `rw-check-fill-marker.log` |
| check lib | `gpu-image gpu-marker` | 0 | `rw-check-image-marker.log` |
| check lib | `gpu-text gpu-marker` | 0 | `rw-check-text-marker.log` |
| check lib | `experimental-depth gpu-marker` | 0 | `rw-check-depth-marker.log` |
| check lib | `gpu-text gpu-fill gpu-image gpu-marker` | 0 | `rw-check-all.log` |
| check tests | `gpu-marker` | 0 | `rw-check-marker-targets.log` |
| check all-targets | `gpu-marker` | 0 | `rw-check-marker-all-targets.log` |
| check all-targets | `gpu-text gpu-fill gpu-image gpu-marker` | 0 | `rw-check-all-targets.log` |
| clippy lib `-D warnings` | `gpu-marker` | 0 | `rw-clippy-marker.log` |
| clippy lib `-D warnings` | `gpu-fill gpu-marker` | 0 | `rw-clippy-fill-marker.log` |
| clippy lib `-D warnings` | `gpu-image gpu-marker` | 0 | `rw-clippy-image-marker.log` |
| clippy lib `-D warnings` | `gpu-text gpu-marker` | 0 | `rw-clippy-text-marker.log` |
| clippy lib `-D warnings` | `experimental-depth gpu-marker` | 0 | `rw-clippy-depth-marker.log` |
| clippy lib `-D warnings` | 全特性 | 0 | `rw-clippy-all.log` |
| clippy lib+all-targets `-D warnings` | `gpu-marker` | 0 | `rw-clippy-marker-targets.log` |
| clippy test `-D warnings` | `gpu_marker_contract` | 0 | `rw-clippy-marker-test.log` |
| `git diff --check` | — | 0 | `rw-diff-check.log` |

`git diff --stat`（`rw-diff-stat.log`）：23 个已跟踪文件，+372/−72；另有未跟踪的
`src-core/gx-engine/src/render/primitives/marker/`、`tests/unit/gpu_marker.rs`、
`reports/*`、`docx/31-*.md`。

`cargo test` 未执行：用户长期约束“未经明确要求不启动测试”，返工任务书 §10 再次重申。

### 8.6 结论

- 代码与静态检查：完成。
- 运行时（测试、GPU、像素、测速）：未执行，无证据。
- 交付状态：**STATIC_CHECKED / RUNTIME_NOT_RUN**。
- 行为缺口：§6 的 G1、G3–G10 仍在；G2 已由 §8.3 关闭。
  设备侧十项输入的正确性目前只有静态论证，没有任何一行可以标 PASS。

### 8.7 对 §3.2 Image 结论的更正

§3.2 把 `resident.bind_group = None` 写成“修复了陈旧绑定”。复审指出 `Resident::create`
本来就把 `bind_group` 初始化为 `None`，因此该行没有证明存在真实的陈旧绑定路径。
本报告降级该条为“防御性显式化”：它不改变可观察行为，正确性由重建路径重新创建
bind group 保证。Image 的 LUT 按字节比较上传保持不变，该条复审已接受。
