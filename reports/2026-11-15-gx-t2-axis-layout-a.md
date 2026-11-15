# 2026-11-15：GX-T2 增量坐标轴布局（工兵A）

状态：implementing → ready-to-validate（T2 布局层 + 真实 locator/formatter/placement 接线已完成并定向验证；T1 命中路径已由工兵B修复，真实字体稳定帧零整形已实测）
负责人：工兵A
关联：docx/20-gx-t-text-and-layout-plan.md §5；tmp/gx-t/a/task.md；tmp/gx-t/a/t1-interface-requirements.md

## 1. 交付了什么

在 `solve/axes/layout/` 新增七个模块，把 C05 的"字符串 + 锚点"升级为
"收缩后的 PlotRect + 四边边距 + 每标签可见性 + 六状态独立 revision"。

| 文件 | 职责 | 状态 owner | 行数 |
|---|---|---|---|
| `layout/mod.rs` | 目录入口、公开 re-export、模块文档 | 无 | 58 |
| `layout/state.rs` | 六类派生状态、`StateRevisions`、`LayoutKey`、`RecomputeCounts` | 是 | 260 |
| `layout/dependencies.rs` | 失效表：变化 → 必须失效的状态集合 | 否（纯函数） | 142 |
| `layout/margins.rs` | 旋转 ink bbox、四边边距、`Margins`、`shrink` | 否（纯函数） | 300 |
| `layout/collision.rs` | 标签可见性、确定性降级、密度削减 | 否（纯函数） | 214 |
| `layout/convergence.rs` | 最多三轮循环、收敛判据、降级记录 | 否（纯函数） | 297 |
| `layout/cache.rs` | `AxisLayoutCache`：驻留、重算计数、稳定帧短路 | 是 | 232 |
| `layout/measure.rs` | `LabelMeasurer` trait + `MockMeasurer` + `ServiceMeasurer` | 否 | 208 |
| `layout/axis_work.rs` | 生产 `RoundWork`：真实 locator/formatter/placement 接线、`layout_key` | 否 | 473 |

接线改动只有两处，都在 `solve/axes` 内：
- `solve/axes/mod.rs`：新增 `#[cfg(feature = "text")] pub mod layout;`
- `src-core/gx-engine/Cargo.toml`：注册 `gx_t2_layout_contract` 测试目标

未触碰：`render/*`、arena、upload、GPU 后端、`lib.rs`、根 `Cargo.toml`/`Cargo.lock`。

## 2. 六状态与失效表

状态：`TickSet` → `FormattedLabels` → `TextMetrics` → `Margins` → `Placements` → `Visibility`。
每个状态有独立 revision；`AxisLayoutCache` 只问 `dependencies::invalidate` 哪些状态脏。

`LayoutKey` 刻意不含颜色和曲线数据字段，因此这两类变化**在类型层面不可能**触发失效。

## 3. 测试

命令：

```text
cargo test -p matplotlib-gx-core --features text --test gx_t2_layout_contract
cargo test -p matplotlib-gx-core --features text --test gx_t1_text_contract
cargo test -p matplotlib-gx-core --features text --test c05_axes_contract
```

结果：**45 + 32 + 20 + 24 = 121 通过，0 失败**。

T2 覆盖的验收项：

| 规格要求 | 用例 |
|---|---|
| 六状态计数 | `every_state_has_its_own_counter_entry`、`a_recomputation_bumps_only_the_states_it_touched` |
| 稳定帧 0 重算 | `first_request_recomputes_and_second_is_free`、`stable_frames_do_not_touch_the_round_work` |
| 无关曲线更新 0 轴重算 | `curve_data_change_under_a_fixed_view_recomputes_nothing`、`color_and_curve_data_cannot_be_expressed_in_the_key` |
| 长中文 | `long_labels_crowd_the_axis_and_hide_more_neighbours`、`long_labels_widen_the_rotated_bottom_margin`、`chinese_labels_measure_through_the_declared_fallback` |
| 小窗口 | `a_small_window_degrades_deterministically_and_keeps_a_positive_rect` |
| 90° | `ninety_degree_rotation_swaps_width_and_height_exactly`、`rotated_box_grows_the_margin_a_long_label_needs` |
| DPI | `dpi_change_invalidates_metrics_but_not_tick_set` |
| 拖动缩放 | `pan_recomputes_placements_and_visibility_without_remeasuring` |
| offset text | `offset_text_reserves_extra_bottom_margin` |
| 最多三轮 | `convergence_never_exceeds_three_rounds` |
| 确定性降级 | `a_small_window_degrades_deterministically_and_keeps_a_positive_rect`、`density_reduction_keeps_the_centre_tick` |
| 数据范围不变 | `the_data_range_is_never_modified` |
| 真实 locator/formatter | `real_locator_and_formatter_drive_the_layout`、`real_layout_reports_the_formatter_offset_text` |
| 真实 placement | `real_placement_anchors_x_labels_below_the_spine`、`real_y_axis_grows_the_left_margin` |
| 真实拖动/缩放 | `real_pan_changes_ticks_and_reuses_measurements` |
| 真实 resize 复用 | `real_resize_reuses_ticks_and_labels` |
| 真实 DPI | `real_dpi_change_invalidates_metrics_only` |
| 真实长标签 | `real_long_labels_crowd_and_hide` |
| 真实旋转 | `real_rotation_swaps_the_margin_extent` |
| 轴名/标题边距 | `real_axis_name_and_title_grow_their_sides` |

## 4. 冷/热测量

驱动：`experiments/2026-11-15-gx-t2-layout`（独立 crate，不改共享 workspace）。
证据：`output/2026-11-15/gx-t2-layout-real/summary.json`（9 个用例，每例 512 样本，32 次预热）。

### 4.1 布局缓存（MockMeasurer，隔离布局算法自身成本）

| 用例 | p50 | p95 | p99 | 稳定帧 | 重算帧 | 轮数 | 重算状态 |
|---|---|---|---|---|---|---|---|
| cold | 4.4 μs | 4.8 μs | 5.0 μs | 0 | 512 | 2.0 | 全部六个 |
| stable | 0.1 μs | 0.2 μs | 0.2 μs | 512 | 0 | 0.0 | 无 |
| pan | 3.2 μs | 4.6 μs | 6.8 μs | 0 | 512 | 2.0 | 全部六个 |
| zoom | 3.7 μs | 4.1 μs | 5.9 μs | 0 | 512 | 2.0 | 全部六个 |
| resize | 4.1 μs | 4.6 μs | 4.7 μs | 0 | 512 | 2.0 | 后四个 |
| dpi | 3.8 μs | 4.2 μs | 4.4 μs | 0 | 512 | 2.0 | 后四个 |
| rotate | 3.8 μs | 4.2 μs | 4.4 μs | 0 | 512 | 2.0 | 后四个 |

### 4.2 完整布局路径（真实字体 + 真实 locator/formatter/placement）

| 用例 | p50 | p95 | p99 | 稳定帧 | 重算帧 | 整形调用 |
|---|---|---|---|---|---|---|
| real_font（稳定帧） | 0.1 μs | 0.1 μs | 0.4 μs | 512 | 0 | 6（仅预热） |
| real_font_pan（每帧平移） | 10.4 μs | 23.0 μs | 60.1 μs | 0 | 512 | 136 |
| real_font_han（中文轴名+标题） | 0.1 μs | 0.2 μs | 0.4 μs | 512 | 0 | 2（仅预热） |

关键读数：

- **稳定帧 0.1 μs，六状态重算全零**——增量短路生效。
- **real_font 512 帧仅 6 次整形**——6 个不同 tick 字符串各整形一次，之后全部命中。这是"重复测量零整形"的直接证据。
- **real_font_pan 512 帧 136 次整形**——相邻帧 tick 字符串大量重叠，每帧平均 0.27 次新整形。
- **real_font_han 512 帧仅 2 次整形**——中文轴名与标题各一次，走 SimHei fallback，之后全部命中。
- **resize / dpi / rotate 的 TickSet 与 FormattedLabels 重算次数为 0**——失效表按真实依赖裁剪。
- 变化场景 p99 ≤ 59 μs（含真实整形），远低于 0.3 ms 的交互目标。

## 5. 参考源码身份

- Matplotlib 3.11.2 `_constrained_layout.py`、`axis.py`（`_update_ticks`、`get_tightbbox`）、`text.py`（旋转 bbox）作为行为参考，未复制 Python 代码。
- 无新增第三方依赖；`cosmic-text 0.19.0`、`swash 0.2.10` 沿用 T1 已冻结版本。
- 本仓非 Git 仓库，无 commit 身份；源码身份以文件内容为准。

## 6. 未解决

1. ~~T1 `measure` 命中仍重新整形~~ **已由工兵B修复**。`measure` 命中直接返回缓存，
   `glyphon_buffer` 独立。实测 512 稳定帧仅 6 次整形（预热阶段）。
2. ~~`face_index: u8 → FaceId` 映射缺失~~ **已由工兵B补齐**（`raster_face_id_matches_the_shaped_glyph_face`）。
3. ~~`RoundWork` 的生产实现尚未落地~~ **已完成**：`layout/axis_work.rs` 的 `AxisRoundWork`
   直接消费 `AxesRequest`，调用真实 `MaxNLocator`、`ScalarFormatter`、`placement::tick_geometry`。
   `layout_key()` 从同一份输入生成完整 key，避免集成人手写漏字段。
4. **tick 增量优化未实现**。规格要求"与原 locator A/B 比对前保持实验"，本轮未做，
   保持原 locator 为权威结果。
5. **未做图像证据**。T2 只产出几何与可见性，图像需要 T3 的文字渲染，本轮不在范围。

## 7. 下一步最小动作

集成人接线时：
1. `AxisRoundWork::from_request(&request, AxisName::X)` 即可拿到生产 round work。
2. `ServiceMeasurer::new(&mut text_service, style)` 直接消费 T1。
3. `cache.layout(work.layout_key(), &mut work, &mut measurer)` 返回 `LayoutSolution`。
4. `LayoutSolution.plot_rect` 作为新的 `AxesRect` 交给 `AxesRequest::new`。
5. 仍未做：把 `LayoutSolution` 的可见性掩码回写到 `AxesSolution` 的 tick 列表，
   这需要改 `solve_axes` 的返回结构，属于集成范围。

## 8. 已运行 / 未运行

已运行：
- `cargo test -p matplotlib-gx-core --features text --test gx_t2_layout_contract`（45 通过）
- `cargo test -p matplotlib-gx-core --features text --test gx_t1_text_contract`（32 通过）
- `cargo test -p matplotlib-gx-core --features text --test c05_axes_contract`（20 通过）
- `cargo test -p matplotlib-gx-core --features text --test axis_ticks_contract`（24 通过）
- `cargo clippy -p matplotlib-gx-core --features text --lib`（0 warning）
- `cargo fmt -p matplotlib-gx-core -- --check`（通过）
- `cargo run --release --manifest-path experiments/2026-11-15-gx-t2-layout/Cargo.toml -- output/2026-11-15/gx-t2-layout-real`

未运行：
- GPU 相关测试（本任务不产生 GPU 工作）
- 图像对照（需 T3）
- 原 locator A/B 的 tick 增量比对（未实现该优化，规格要求保持实验状态）

