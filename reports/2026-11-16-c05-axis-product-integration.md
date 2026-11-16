# C05 坐标轴产品组装 — 交付报告

> 2026-11-16 主审 R3 补充：`AxisRoundWork` 现保留每个 Tick 的 GX Display-Space Baseline Anchor，`LaidOutTick::label_anchor()` 将其公开给文字适配器；Product Cache Miss 在联合收敛后针对最终 `plot_rect` 执行一次 Finalize Placement，统一重建 Segment、Anchor、Ink Box 与 Visibility。Stable Hit 仍在构造 Round Work 前返回 Resident `Arc<ChartLayout>`。本轮主审只执行定向 `rustfmt --check` 与 `git diff --check`；因 C06 工兵仍在并发写共享 Feature 图，未启动 Cargo Build 或测试。

日期：2026-11-16
范围：`solve/axes/**`、`tests/unit/c05_chart_layout.rs`、本报告。
基线 commit：`7b82daa`（document D7 render responsibility split），未 commit、未 push。

## 1. 任务与产出

把 `solve/axis/` + `solve/axes/` 的既有求解能力与 GX-T2 `AxisLayoutCache` 装配为一个统一、设备无关的二维坐标轴产品输出 `ChartLayout`：一个消费者值类型同时携带最终 plot rect、四条 spine、双轴稳定 tick 身份、每标签锚点/墨盒/可见性、title 与轴名槽位。

**核心产品类型**（`src-core/gx-engine/src/solve/axes/chart.rs`，全部 `#[cfg(feature = "text")]`）：

| 类型 | 职责 |
|---|---|
| `ChartLayout` | 产品根：`plot_rect`、`Spines`、`spine_visibility [bool;4]` + `spine_visible(side)`、`x_axis()/y_axis()`、`title_slot()`、`solve_revision`、`x_revisions()/y_revisions()`、`plot_axes_rect()`、`label_draw_count()` |
| `ChartAxisLayout` | 单轴：`ticks()`（全部，含隐藏标签）、`drawable_ticks()`（仅进 draw list 的）、`offset_text()`、`y_label_side()`、`axis_name_slot()` |
| `LaidOutTick` | 单 tick：`identity`、`label`、`segment`（几何可见时恒有）、`label_box`、对齐、`rotation_degrees`、`clip`、`visibility`、`in_label_draw_list()` |
| `TickIdentity` | `(value, step, segments)`：value 优先，step 上量化位置次之；pan/zoom 不变 |
| `TickVisibility` | 三字段分离：`geometry_visible` / `label_visible` / `label_hidden_reason`；禁止单布尔合用 |
| `TitleSlot` / `AxisNameSlot` | 家具槽位，空文本合法（`is_empty()`），Y 轴名默认 90° |

**装配编排**（`src-core/gx-engine/src/solve/axes/layout/assembly.rs`）：

| 项 | 说明 |
|---|---|
| `ChartRequest::new(axes_request, x_text, y_text, y_label_side)` | 输入束；无颜色、无曲线数据 → 结构上不可因它们失效 |
| `ChartLayoutSolver` | 常驻双 `AxisLayoutCache` + solve_revision + 每轴常驻文本 artifacts |
| `TickStepHint { x, y }` | 调用方传入的 locator 步长提示；`NONE` 退化为 value-only 身份；`from_ticks` 从已定位序列推导 |
| `layout_chart_once` | 一次性便捷求解 |

## 2. 四个产品缺陷的闭合方式

### 2.1 Y 轴标签横向锚点（T3 报告 §4.1 根因）

T3 消费 `label_boxes()` 时拿到的是"收敛中间轮、基于更大中间 rect"的盒子——装配层缺口。闭合分两层：

1. **单一几何来源**：`ChartLayoutSolver::layout` 在合并两轴 margins、`shrink` 出最终 rect 后，对每轴**再跑一次 `place()`**，产物只携带基于最终 rect 的几何，消费者不存在第二套矩形可拿错。这是"对最终 rect 每轴再跑一次 place"的根因修复。
2. **镜像**：`placement::tick_geometry_side(axis, y_side, …)` 以 `outward_sign` 乘 tick 长度与 anchor pad，`Left→Right/Right→Left` 对齐翻转。契约（测试断言）：左 Y 标签墨盒 `max_x ≤ plot_rect.left`，右 Y `min_x ≥ plot_rect.right`。glyphon 侧禁止补偏移。

### 2.2 VisibilityMask 回写

`assemble_axis` 把收敛产出的 `VisibilityMask` 按 tick 索引回写进每个 `LaidOutTick`：隐藏标签保留身份、留在 `ticks()`、被 `drawable_ticks()` 过滤，`label_draw_count()` 与两轴 drawable 计数对账。隐藏必带 `HideReason`（OutsideView / Collision / DensityReduced）。

### 2.3 稳定 Tick 身份

`TickIdentity::new(value, step)`：value 优先；step > 0 时把 `value/step` 量化到 2^19 网格（整数运算，`value*2^19 < 2^53` 内精确）。step 未知（hint 0）时 segments=0，身份退化为 value-only，跨 pan 仍稳定（测试覆盖）。数组索引永不参与身份。

### 2.4 右 Y 镜像

`YLabelSide::Left/Right`（`request.rs`）贯穿：margin 侧（`label_side()`）、布局键（`LayoutKey.y_label_side` tag）、失效表（与 rotation 同分支：Margins/Placements/Visibility）、放置镜像、轴名槽位镜像。同视图换侧只重算 Y 几何态，X 六态保持（测试断言 `x_revisions` 不变）。

### 2.5 退化输入

入口：`AxesRequest` 已拒绝 NaN/Inf/零 span/越界 nbins。装配层 `fallback_of`：margins 超出可用区时 cap inset 至 25%，保正矩形；24×14 小窗求解成功且 `plot_rect` 为正（测试覆盖）。

## 3. 本轮发现并修复的实现 bug

1. **`step_of` 的 `.min(0.0)`**：把任意正 gap 钳为 0，`TickStepHint::from_ticks` 恒返回 NONE。已改为"无穷大 fold 后有限性判定"，空/单 tick 返回 0。
2. **cache-hit 帧空产物**（新测试抓到）：命中帧不跑 convergence，`work.located()/labels()/offset_text()` 为空，最终 place 轮产出零 tick。修复：solver 常驻每轴 `AxisArtifacts`（located/labels/offset_text/两个家具高度），仅从真实收敛帧收割，命中帧复用；部分命中（X 命中 Y 重算）路径同样正确。
3. **density-reduce 后标签错位**（同轮发现）：convergence 可能在 locate 与 format 之间删减 tick，`AxisRoundWork::format` 现在先 `self.located = values.to_vec()` 同步，保证 located/labels/boxes/segments 索引一致。
4. **左 Y InOut 段端点顺序**（既有测试抓到）：镜像公式初版把 `(base-half*outward, base+half*outward)` 写反，`c05_axes_contract::tick_direction_moves_the_mark_and_changes_the_label_pad` 以 4.86px 偏差暴露。已修为 `(base+half*outward, base-half*outward)`（start 在外、end 在内，与基线逐字节一致）。

## 4. 验证

用户本轮明确授权全部测试执行（覆盖任务书第 6 节"本轮未授权启动测试"的限制）。图像渲染与 GPU 对照门槛仍属 C06/集成范围，保持 NOT_RUN。

### 4.1 编译矩阵（全绿）

```
cargo check -p matplotlib-gx-core --lib                    # 默认
cargo check -p matplotlib-gx-core --features text --lib
cargo check -p matplotlib-gx-core --features gpu --lib
cargo check -p matplotlib-gx-core --features gpu-text --lib
```

### 4.2 测试（全绿，135 用例）

```
cargo test -p matplotlib-gx-core --features text \
  --test c05_chart_layout_contract   # 新增 14（见 §4.3）
  --test gx_t2_layout_contract       # 45（回归）
  --test gx_t1_text_contract        # 32（回归）
  --test c05_axes_contract           # 20（回归，含修过的 direction 用例）
  --test axis_ticks_contract         # 24（回归）
```

### 4.3 新契约 `c05_chart_layout.rs` 用例清单

1. `left_y_labels_stay_left_of_the_plot_rectangle` — 左 Y 墨盒 `max_x ≤ plot_left`
2. `right_y_labels_mirror_to_the_right_side` — 右 Y `min_x ≥ plot_right` + side 回显
3. `hidden_labels_stay_in_ticks_but_out_of_the_draw_list` — 隐藏留 ticks、drawable 对账、必带 reason
4. `every_visible_label_has_geometry_when_segments_exist` — 几何可见 ⟹ segment 存在
5. `stable_frame_recomputes_no_axis_state` — 二次同请求双 cache 命中、solve_revision 不变、产物逐 tick 相等
6. `y_label_side_flip_invalidates_geometry_on_the_y_axis` — X 六态不变、Y 增长
7. `resize_invalidates_margins_and_placements_only_for_geometry` — TickSet/FormattedLabels 不失效
8. `tick_identities_survive_a_pan` — pan 后共享 value 身份相等
9. `identity_quantizes_grid_position_stably` — 同格相等、异格不等、零 step 退化
10. `tiny_window_keeps_a_positive_plot_rectangle` — 24×14 正矩形、`plot_axes_rect()` 有效
11. `furniture_slots_carry_content_state` — title 高于 plot、X 名低于 bottom、Y 名 90° 在左
12. `empty_furniture_keeps_reports_slots` — 空文本槽位仍上报
13. `negative_and_offset_views_solve_consistently` — 负值 + 1e6 offset 场景
14. `reversed_limits_solve_to_the_same_frame_shape` — 反向 limits 求解一致

### 4.4 静态检查

```
cargo clippy -p matplotlib-gx-core --features text --lib --tests -- -D warnings
cargo clippy -p matplotlib-gx-core --lib --tests -- -D warnings
cargo clippy -p matplotlib-gx-core --features gpu-text --lib -- -D warnings
```

全部通过。`cargo fmt --check` 对本轮新增/修改的全部文件 clean；`render/**` 与 `gx_t3_text_render.rs` 存在**基线既有**的 fmt 漂移（git status 未列为本轮修改，属他人所有权，未触碰）。

## 5. 修改清单

| 文件 | 变更 |
|---|---|
| `solve/axes/chart.rs` | 新建，产品类型 ~540 行 |
| `solve/axes/layout/assembly.rs` | 新建，装配编排 ~530 行 |
| `solve/axes/placement.rs` | `tick_geometry` → `tick_geometry_side`（+y_side 镜像），旧名保留为 Left 包装 |
| `solve/axes/request.rs` | 新增 `YLabelSide` + `as_tag()` |
| `solve/axes/layout/state.rs` | `LayoutKey.y_label_side: u8` |
| `solve/axes/layout/dependencies.rs` | y_label_side 并入 rotation 失效分支 |
| `solve/axes/layout/axis_work.rs` | `y_label_side`/align getters/`tick_segments`/家具高度 getter/`format` 同步 located |
| `solve/axes/mod.rs`、`layout/mod.rs` | 模块挂载与 re-export（`#[cfg(feature="text")]`） |
| `gx-engine/Cargo.toml` | 注册 `c05_chart_layout_contract` 测试目标 |
| `tests/unit/c05_chart_layout.rs` | 新建，14 用例 |

`git diff --stat`（跟踪文件）：8 files changed, 158 insertions(+), 16 deletions(-)，另有三个新建源文件与一个新建测试。

## 6. 遗留项（写入 review-notes，供集成人决策）

1. **单侧 Spine 可见**：`spine_visibility` 恒 `[true;4]`。本 slice 以数据契约表达（flags + `spine_visible(side)` 查询，类型已就绪），求解侧开关留给后续。
2. **`TickStepHint` 由调用方传入**：不做自动步长推断，避免与 locator 权威冲突；`0` 即 value-only 身份，仍是稳定身份的合格降级。
3. **`ChartLayoutSolver::cache_stats` 已暴露**，`last_cost` 未透出；如集成人需要逐帧 cost，追加 getter 即可（类型已存在）。
4. render/** 的 fmt 漂移为基线既有，建议由 render 所有权人处理。

## 7. 未运行项

- 图像渲染对照（需 C06/集成管线）
- GPU 门槛与性能对照（属 C06 范围）
- `experimental-depth` 相关测试（与坐标轴无关）

---

# R2 返工 — 2026-11-16

上游评审（`reports/2026-11-16-c05-c06-parallel-static-review.md`）判 C05 首轮交付 `PARTIAL / CORRECTION_REQUIRED`。本轮保留 `ChartLayout` 骨架与既有契约，按返工任务书（`tmp/c05-c06-parallel/c05/correction-task.md`）闭合 2 个 P0 + 3 个 P1，未扩展新功能。逐条对主审意见的回应见 `tmp/c05-c06-parallel/c05/review-response.md`，消费侧变更见 `tmp/c05-c06-parallel/c05/handoff-r2.md`。

## R2.1 修复项与代码位置

### P0-1 X/Y 联合收敛（新建 `layout/chart_convergence.rs`）

X/Y 独立收敛后合并 Margin 再重放 `place()` 的旧流程已整体移除。新 owner `chart_convergence::converge(...)` 驱动双轴在同一候选矩形上联合循环：

```text
available_rect
  -> candidate_rect
  -> [ X: locate(candidate_rect) -> format -> place(candidate_rect)
     ‖ Y: 同轮、同一 candidate_rect ]
  -> margins = x.margins ⊔ y.margins    （Margins::max_with 逐边取 max，单调增）
  -> next_rect = shrink(available, margins)
  -> 稳定检查：rect delta < 0.5px
     且双轴 located / labels / visibility 逐元素相等
     且 margins 不动
  -> 收敛则停止；否则最多 3 轮（沿用 convergence::MAX_ROUNDS
     与 CONVERGENCE_TOLERANCE_PX，无新魔法常数）
```

某一轮 shrink 失败（无正矩形）时：共享 density_stride 翻倍（上限 `MAX_STRIDE = 16`，与 per-axis 循环上限一致）后重跑；stride 达上限仍失败则走 `fallback_four_sided`（P1-3）按四边独立 cap 生成正矩形并接受该轮。`ChartConvergenceOutcome` 携带最终稳定轮的 `plot_rect`、每轴 `AxisOutcome{located, labels, boxes, margins, visibility}`、`rounds`、`density_stride`、`degradation` 与双轴 `RecomputeCounts`。产品只取自最后稳定轮：该轮的 placement 本就基于循环收敛矩形，单一几何来源，无需任何重放。

契约落点：`RoundWork` trait 未改动（其 `locate`/`place` 已接 rect 参数，天然支持联合循环）；density 只降（stride 单调，双轴共享）；无 locator/formatter 复制；无 glyphon/renderer 补偿路径。

### P0-2 产品缓存（新建 `layout/product_cache.rs`）

稳定帧零调用改由最外层 `ChartProductKey` 承担。字段：`x: LayoutKey`、`y: LayoutKey`、`step_hint_x_bits` / `step_hint_y_bits`（canonical bits，-0.0 归一）、`y_label_side: u8`。LayoutKey 本身已携带 canvas/DPI/axes rect/limits/rotation/tick 样式/formatter 全参数/轴名/标题文本，故 key 覆盖任务书列出的全部产品输入；key 相等即稳定帧定义。最终产品以 `Arc<ChartLayout>` 常驻（solver 内双驻留：`last` 与 product cache）。

命中路径（`assembly.rs` `layout()`）：构造双轴 work 与 key → `product_cache.resolve(&key)` 命中即返回 resident Arc clone。measurer 结构性零接触：resolve 发生在 miss 分支的任何 convergence/place 之前，hit 帧根本不进入求解路径；hit 成本 = 一次引用计数递增。实测证据：`stable_frame_calls_no_measurer_and_returns_the_resident_arc` 断言 measurer calls delta == 0 且 hits == 1；`stable_frame_recomputes_no_axis_state` 断言 (hits, misses) == (1, 1)。

Hash 为手写：LayoutKey 含 `Arc<str>` 家具文本、无 Hash derive，`mod layout_key_hash` 逐字段哈希与 PartialEq 比较的字段一一对应（含 two per-axis keys 指向的文本内容）。`x_changed_only(previous)` 提供部分失效证据：只有 x 输入变化时，y 侧 artifacts 作 warm start，联合循环把 y 的 placement/visibility 重新确认后才接受产品。

curve/color 结构性不可达：`ChartRequest` 只装 validated `AxesRequest` + 家具文本 + y_label_side + rotation，类型上就没有 color/curve 字段——看不见的输入无法使 key 失效。任务书四条部分失效要求全部覆盖（`x_only_change_keeps_y_tick_set_and_labels_cached` 断言 x-only 改动后 y 的 TickSet/FormattedLabels 修订不变）。

### P1-1 TickKey（`chart.rs`，替代 TickIdentity）

字段：`axis: AxisName`、`grid_index: i64`、`step_identity: u64`、`value_bits_canonical: u64`、`degraded: bool`，derive `Debug, Clone, Copy, PartialEq, Eq, Hash`。`TickKey::new(axis, value, step)`：step 有限且 > 0 时 `grid_index = (value/step).round()` 先做 `i64::MIN..=i64::MAX` 边界检查再转换（无回绕，负数安全）；超范围置 `degraded = true` 降级为 value-only 身份；`canonical_bits` 把 -0.0 归一为 0.0；NaN/Inf 由请求入口拒绝 + `debug_assert` 双保险；数组位置不参与身份。

**量化常数声明**：未引入任何经验缩放常数（首轮 2^19 量化已删）。约束：`solve/axis/**` 只读，locator 内部的 step 与整数索引均为私有。故直接取 `q = round(value/step)` i64 化——step 不变则 index 恒定；canonical value bits 作身份第二分量，step_identity（step 的 raw bits）同时入键，同 grid 不同 step 的 tick 不会碰撞。

### P1-2 长度不变量 + Typed Error（新建 `layout/error.rs` + assembly 严格化）

`pub enum LayoutError { Measure{reason}, InternalInvariant{axis, stage, expected, actual} }`，构造器 `LayoutError::measure()` / `internal_invariant()`，Display 含轴名与两个长度。`measure.rs` 的 `MeasureError` 改为指向 LayoutError 的类型别名——单错误通道、公共错误类型名不变，消费者 match 臂写法 `MeasureError::InternalInvariant{..}` 照常工作（测试已演示）。

`assemble_axis` 首行 `check_lengths` 四联检查 located/labels/boxes/segments/visibility；随后全部 `ok_or_else` 严格取值。`unwrap_or(0.0)`、零面积伪 LabelBox 与静默缺段降级全部删除。

该守卫在 R2 测试开发期抓到并修复了一个真实联合循环 bug：stride 翻倍的 `continue` 在最后一轮耗尽预算时会让 outcome 留在 default（空序列）而 round work 中残留该轮数据，装配时以 `InternalInvariant{axis: X, stage: "segments", expected: 0, actual: 1}` 报警。修复：`stride < MAX_STRIDE && round + 1 < MAX_ROUNDS` 才 continue，超限走 fallback 接受当前轮。

### P1-3 四边 Fallback（`chart_convergence.rs` `fallback_four_sided`）

每边独立 `min(margin, FALLBACK_SIDE_CAP × 垂直维)`（`FALLBACK_SIDE_CAP = 0.25`），所得宽高再 clamp ≥ 1.0 保正矩形，规则确定。优先级书面化于常量 doc：先 density 降级（stride 翻倍至 16）再 reshape rect；家具（标题、右 Y 标签）可能越出 available 属合法（cap 保证矩形不坍缩、四边各自受限）；数据范围永不动。右侧 Y + title 极小窗场景由 `tiny_window_with_right_furniture_stays_inside_on_all_sides` 断言四边都不越界。

## R2.2 API 变更（消费者须知）

| 项 | R1 | R2 |
|---|---|---|
| `ChartLayoutSolver::layout` | `Result<ChartLayout, MeasureError>` | `Result<Arc<ChartLayout>, MeasureError>` |
| `layout_chart_once` | `Result<ChartLayout, ...>` | `Result<Arc<ChartLayout>, ...>` |
| Tick 身份 | `TickIdentity`（PartialEq，含裸 f64/u32 回绕） | `TickKey`（Eq + Hash，可作跨帧 HashMap 键） |
| 观测点 | `cache_stats()`、`last()` | 追加 `product_stats() -> ChartProductStats{hits, misses}` |

Arc 化原因：ChartLayout 含多个 Vec，值返回在每次稳定帧 heap 分配一个新副本，违反零调用命中契约；hit 路径成本 = 一次 refcount 递增。消费方式不变（Deref 自动解引用），需要独占副本时按值 `.clone()`。

## R2.3 修改文件与职责

| 文件 | 职责 |
|---|---|
| `layout/chart_convergence.rs`（新建，376 行） | P0-1 联合收敛 owner；P1-3 `fallback_four_sided` |
| `layout/product_cache.rs`（新建，222 行） | P0-2 产品 key / resident cache / stats / 手写 Hash |
| `layout/error.rs`（新建，77 行） | P1-2 typed error 载体（`MeasureError` 别名指向它） |
| `layout/assembly.rs`（重写，615 行） | 请求束、产品缓存编排、严格装配与四联不变量、per-axis cache 推进（`publish_axis` 在 assembly.rs:386，经 `publish_key`/`bump`） |
| `chart.rs`（593 行） | `TickKey` 替代 `TickIdentity`；AxisArtifacts 收紧为 located/offset_text/两个家具高度（labels 字段删除） |
| `layout/measure.rs` | `MeasureError` 别名化；构造点改 `MeasureError::measure()` |
| `layout/axis_work.rs` | 6 处 struct 字面量构造 → `MeasureError::measure()`；format 保留 located 同步 |
| `layout/cache.rs` | `AxisLayoutCache` 公共化推进 API：`revisions()` / `bump()` / `publish_key()` |
| `solve/axes/request.rs` | `AxisName` derive `Hash`（TickKey 需要） |
| `solve/axes/mod.rs`、`layout/mod.rs` | 模块挂载与 re-export 更新（`TickKey`、`LayoutError`、`ChartProductKey/Stats`、`converge/ChartConvergenceOutcome`；移除废弃 re-export） |
| `tests/unit/c05_chart_layout.rs`（重写，849 行） | 24 用例，覆盖任务书 7 类定向测试 |

## R2.4 验证（授权范围内全绿）

```text
cargo test -p matplotlib-gx-core --features text --test c05_chart_layout_contract --locked
    # 24 passed; 0 failed — exit 0
cargo test -p matplotlib-gx-core --features text --test gx_t2_layout_contract --locked
    # 45 passed; 0 failed — exit 0
cargo test -p matplotlib-gx-core --features text --test c05_axes_contract --locked
    # 20 passed; 0 failed — exit 0
cargo clippy -p matplotlib-gx-core --lib --features text --locked -- -D warnings
    # exit 0
cargo clippy -p matplotlib-gx-core --lib --locked -- -D warnings
    # exit 0
cargo fmt --all -- --check
    # exit 1：漂移全部位于 experiments/2026-11-11-gpu-line/** 与
    # experiments/2026-11-15-gx-t3-glyphon/**（他人所有权的基线/平行任务文件，
    # 均不在本轮 git 修改列表）；本轮拥有的 solve/axes/** 与测试文件逐一
    # rustfmt --edition 2024 后单独 clean
```

### R2.4.1 未运行项

- 其余注册测试（`gx_t1_text_contract`、`axis_ticks_contract` 等）：超出返工授权范围，R1 轮的全量执行记录保留在 §4，主审可复跑
- 全 workspace 测试、GPU 测试、图像实验、性能实验、C04/C06 验收：任务书明令禁止，未运行（NOT_RUN）
- `experimental-depth` 相关测试：与坐标轴无关，未运行

### R2.4.1 新增/强化测试对任务书 7 类的覆盖

| 任务书定向类别 | 测试 |
|---|---|
| 1. Y margin 改宽度后 X density/collision 用最终 rect | `y_margin_change_moves_the_x_collision_domain` |
| 2. X margin 改高度后 Y density/collision 用最终 rect | `x_margin_change_moves_the_y_collision_domain` |
| 3. 稳定帧 measurer/placement/locator/formatter 全零 | `stable_frame_calls_no_measurer_and_returns_the_resident_arc`（calls delta == 0）、`stable_frame_recomputes_no_axis_state`（hits/misses == (1,1)） |
| 4. TickKey 负数、-0.0、大坐标、pan 稳定、Eq/Hash | `tick_keys_handle_negative_zero_and_large_coordinates`（负数无回绕、-0.0 == 0.0、1e300 degraded、±4e9 index 精确）、`tick_keys_survive_a_pan`、`tick_keys_hash_across_frames_like_a_resident_map`（HashMap 跨帧） |
| 5. 长度错位返回 Typed Error | `length_misalignment_fails_with_a_typed_invariant_error`（轴名、stage、双长度逐字段断言） |
| 6. Top/Right 家具极小窗确定性降级 | `tiny_window_with_right_furniture_stays_inside_on_all_sides`、`fallback_four_sided_caps_each_side_independently`、`tiny_window_keeps_a_positive_plot_rectangle` |
| 7. 联合收敛最多三轮 | `joint_convergence_respects_the_round_budget` |

另有 `product_key_changes_only_when_product_inputs_change`（key 随产品输入而变）、`x_only_change_keeps_y_tick_set_and_labels_cached`（部分失效）与既有 11 项 R1 用例保留（`y_label_side_flip` 语义按联合循环重确认放宽为 x TickSet/Labels 修订不变）。

## R2.5 Git Diff Stat

本轮所有权范围内：`git diff --stat` 为 **9 files changed, 204 insertions(+), 52 deletions(-)**（axis_work.rs / cache.rs / dependencies.rs / measure.rs / layout/mod.rs / state.rs / solve-axes mod.rs / placement.rs / request.rs），另有 6 个未跟踪文件：本轮新建的 `chart_convergence.rs`（376 行）、`error.rs`（77 行）、`product_cache.rs`（222 行），与 R1 起未跟踪、本轮重写的 `chart.rs`（593 行）、`layout/assembly.rs`（615 行）、`tests/unit/c05_chart_layout.rs`（849 行，24 用例）。

全仓 `git diff --stat`（27 files, 280 insertions, 98 deletions）中 render/** 与 `gx_t3_text_render.rs` 的改动属并行 C06 任务方所有，不在本轮所有权内，未触碰。基线 commit `7b82daa`，未 commit、未 push。
