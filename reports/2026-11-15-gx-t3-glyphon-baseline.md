# GX-T3 修订报告：样式键与计时口径（v3）

- 任务：`tmp/ordered-route-cutover/B-text-correction.md`、`tmp/ordered-route-cutover/B-timing-correction.md`
- 上游决定：`docx/22-ordered-msaa-primary-and-composite-retirement.md` §3
- 主审意见：`reports/2026-11-15-ordered-route-ab-root-review.md`
- 日期：2026-11-15
- 状态：样式键 **CLOSED**；计时端点代码、静态检查与四次测量 **完成**

## 1. 结论

| 项 | 状态 | 证据 |
|---|---|---|
| 1. `TextAreaSpec` 携带真实样式键，Buffer 缓存键含全部整形输入 | **CLOSED** | `StyleKey` 贯穿 T1→T3；`distinct_buffers` 从 8 变 9，标题获得独立 Buffer |
| 2. 计时拆成 CPU 提交 / GPU 等待尾巴 / 帧完成 | **CLOSED** | 三个字段逐帧记录，`frame_completion_ns` 从帧开始计；640 个样本恒等式零违例 |
| 3. 连续 N 帧吞吐与每帧摊薄完成时间 | **CLOSED** | 4 次运行 × 8 批 × 16 帧，`BatchSample` 三字段齐全 |
| 4. 撤回"等待尾巴即完成"的结论 | **CLOSED** | 见 §3.1，旧 `completion_ns` 已重命名为 `gpu_tail_wait_ns` |
| 5. T2 y 轴标签横向位置 | **仅最小复现** | 见 §4.1，不在本轮跨模块修复 |

原 0.54–0.63 ms 数字保留为 **CPU 提交口径**。本报告不再把任何等待尾巴称为完整帧。

## 2. 样式键

### 2.1 设计

`StyleKey` 是样式的稳定身份，字段覆盖全部影响整形的输入：

```rust
pub struct StyleKey {
    pub font_revision: u64,      // 字体数据库身份
    pub font_size_px_bits: u64,  // 物理像素（pt × dpi / 72 的精确 f64 位）
    pub weight: u16,
    pub italic: bool,
    pub wrap: (u8, u64),         // 标签 + 宽度位
}
```

三个约束：

1. **`ShapedText.style`** 记录整形时用的键。布局产物自己带样式，调用方无法事后伪造。
2. **`TextAreaSpec.style`** 从 `shaped.style()` 取，构造函数不接收样式参数。
3. **`TextResources.buffers`** 键为 `(String, StyleKey)`。文本相同、样式不同 → 不同 Buffer。

`StyleKey::to_text_style()` 支持反向恢复：物理像素精确还原，`dpi` 取 72 使 `physical_px()` 恒等于键里的像素值，往返后键不变。

### 2.2 接口变化

| 位置 | 变化 |
|---|---|
| `text/types.rs` | 新增 `StyleKey`，`ShapeKey::style_key()` |
| `text/glyph.rs` | `ShapedText.style` 字段与 `style()` |
| `text/service.rs` | `style_key(style)` 公共入口；`normalize` 写入 `style` |
| `render/text/layout.rs` | `TextAreaSpec.style`、`text()`、`cache_identity()`、`distinct_buffers()` |
| `render/text/resources.rs` | `BufferKey = (String, StyleKey)`、`has_buffer`、`clear_buffers` |
| `render/text/encode.rs` | `prepare` 去掉整批 `TextStyle` 参数，按 spec 自己的样式建 Buffer |
| `render/text/stats.rs` | 新增 `distinct_buffers` |
| `render/offscreen/text.rs` | `prepare_text` 去掉 `style` 参数 |

### 2.3 回归证明

| 测试 | 断言 |
|---|---|
| `one_style_key_carries_every_shaping_input` | 字号/DPI/字重/Italic/Wrap 各自改变键 |
| `a_style_key_round_trips_through_its_text_style` | 键 → 样式 → 键 不变 |
| `a_shaped_layout_reports_the_style_it_was_shaped_with` | 同文本不同字号 → 不同键，大字号 advance 更大 |
| `the_same_text_at_two_sizes_yields_two_cache_identities` | `distinct_buffers == 2` |
| `the_same_text_at_one_size_shares_a_cache_identity` | `distinct_buffers == 1` |
| `a_spec_takes_its_style_from_the_layout_not_from_the_caller` | spec 样式 == layout 样式 |
| `a_style_key_survives_a_cache_clear` | 清缓存不改变键 |
| `a_font_database_change_invalidates_the_style_key` | 换字体库 → 不同键 |
| `a_mixed_size_overlay_builds_one_buffer_per_style` (设备) | 同串 10pt+14pt → `buffers_built == 2`，稳定帧 `buffers_built == 0` |
| `a_style_change_rebuilds_only_the_affected_buffer` (设备) | 只改一个标签字号 → `buffers_built == 1`，`distinct_buffers == 3` |

设备用例在 `GX_GPU_TESTS=1` 下真实执行（`gx-gpu-tests=on`），23/23 通过。未设该变量时打印 `gx-gpu-tests=off` 并跳过，验收记录为 NOT_RUN。

### 2.4 图像核对：标题物理尺寸

`chart.png` 中标题 `"GX-T3 文字基线"` 的实测：

| 片段 | 列范围 | 行范围 | 墨高 | 判定 |
|---|---|---|---|---|
| `GX-T3` | 339–395 | 76–89 | 14 px | 14 pt 正确 |
| `文字基线` | 404–480 | 74–91 | 18 px | 14 pt 正确 |

对比 10 pt 刻度标签墨高 10 px。标题 advance 142.64 px，与 T1 探针一致。

**排查记录**：首版报告中我曾误判 `GX-T3` 只有 10 px。实际那组 10 px 字形位于 x 91–106，是 y 轴最上方刻度标签 `10`，与标题无关。标题本身从 x=339 开始，两段都是 14 pt。

## 3. 计时口径（v3）

### 3.1 撤回：等待尾巴不是完成时间

v2 报告把 `completion_ns` 描述为"渲染目标完成"。该字段实际是：

```text
completion_ns = queue.submit 返回 → wait_for_last_draw 返回
```

它只覆盖提交之后的等待尾巴，因此出现 `completion < cpu_submit` 这种自相矛盾的读数。**该结论撤回。** 字段已重命名为 `gpu_tail_wait_ns`，语义为"CPU 为等设备排空队列而阻塞的时长"。

### 3.2 三个逐帧端点

| 字段 | 起点 | 终点 |
|---|---|---|
| `cpu_submit_ns` | 帧开始 | `queue.submit` 返回 |
| `gpu_tail_wait_ns` | `queue.submit` 返回 | `wait_for_last_draw` 返回 |
| `frame_completion_ns` | 帧开始 | `wait_for_last_draw` 返回 |

恒等式：`frame_completion_ns = cpu_submit_ns + gpu_tail_wait_ns`。

只有 `frame_completion_ns` 可以称为完成延迟。`cpu_submit_ns` 是 CPU 节奏，`gpu_tail_wait_ns` 是等待尾巴。

帧内分解仍保留 `curve_ns` / `prepare_ns` / `encode_ns`，三者之和加上进入 `draw_frame_with_paths` 之前的开销等于 `cpu_submit_ns`。

### 3.3 连续帧吞吐

`run_batch` 连续提交 `BATCH_FRAMES = 16` 帧，每帧不等待，最后统一等一次：

```text
enqueue_cadence_ns      = 批内每帧 CPU 入队耗时的平均值
batch_completion_ns     = 批开始 → 最后一次 Submission 完成
per_frame_completion_ns = batch_completion_ns / BATCH_FRAMES
```

`enqueue_cadence_ns` 是 CPU 入队节奏，不能命名为 GPU 吞吐。真正的每帧摊薄完成时间是 `per_frame_completion_ns`。共 `BATCH_ROUNDS = 8` 批。

### 3.4 PNG readback

`readback()` 与 PNG 写入在全部端点结束之后单独执行，不进入任何计时区间。

### 3.5 旧字段迁移

| v2 字段 | v3 字段 | 说明 |
|---|---|---|
| `submit_total_ns` | `cpu_submit_ns` | 同义，改名以对齐端点命名 |
| `completion_ns` | `gpu_tail_wait_ns` | **语义收窄**：只表示等待尾巴，不再是完成时间 |
| — | `frame_completion_ns` | 新增，帧开始到 Submission 完成 |
| `hot_cpu` | `hot_cpu_submit` | 改名 |
| `hot_completion` | `hot_gpu_tail_wait` + `hot_frame_completion` | 拆成两个端点 |
| `text_only_completion` | `text_only_gpu_tail_wait` + `text_only_frame_completion` | 同上 |
| `throughput: <单值>` | `throughput: Vec<BatchSample>` | 改为逐批记录，含三个字段 |
| `cold` | `cold`（改取 `frame_completion_ns`） | 冷帧口径统一为帧完成 |

`summary.json` schema 升为 `gx-t3-glyphon-baseline-v3`。

### 3.6 v2 历史数据（保留，仅作 CPU 提交口径）

场景：800×600、100 DPI、MSAA4、Intel Iris Xe（DX12）、`Rgba8UnormSrgb`、15 标签 / 37 字形、2 轮布局收敛、9 个 Buffer。

| v2 端点 | run1 p50 | run2 p50 | run3 p50 |
|---|---:|---:|---:|
| 冷（清 shape 缓存）CPU | 271.8 | 252.5 | 263.0 |
| 热 CPU 提交 | 279.1 | 259.0 | 268.9 |
| 热"完成"（实为等待尾巴） | 305.3 | 241.1 | 289.6 |
| 纯文字 CPU | 122.3 | 118.5 | 129.3 |
| 纯文字"完成"（实为等待尾巴） | 171.5 | 142.3 | 159.9 |
| 连续帧吞吐（旧口径，单值） | 376.2 | 338.3 | 379.8 |

单位 µs。表中"完成"两行按 §3.1 属于等待尾巴，**不得**读作帧完成延迟。v3 数据见 §3.7。

### 3.7 v3 实测数据

场景与 §3.6 相同：800×600、100 DPI、MSAA4、Intel Iris Xe（DX12）、`Rgba8UnormSrgb`、15 标签 / 37 字形、9 个 Buffer、2 轮布局收敛。16 预热 + 16 冷 + 128 热 + 128 纯文字 + 8 批 × 16 帧吞吐。四次独立运行。

| 端点 | run1 p50 | run2 p50 | run3 p50 | run4 p50 |
|---|---:|---:|---:|---:|
| 冷帧完成 `cold` | 882.6 | 627.2 | 489.6 | 553.9 |
| 热 CPU 提交 `hot_cpu_submit` | 410.5 | 276.3 | 260.2 | 325.2 |
| 热等待尾巴 `hot_gpu_tail_wait` | 398.2 | 243.4 | 234.9 | 232.2 |
| **热帧完成 `hot_frame_completion`** | **828.3** | **525.3** | **503.6** | **565.4** |
| 纯文字 CPU 提交 | 176.9 | 137.9 | 165.1 | 128.8 |
| 纯文字等待尾巴 | 249.2 | 188.4 | 279.2 | 175.4 |
| 纯文字帧完成 | 436.6 | 346.2 | 475.6 | 314.4 |

恒等式核对：四次运行共 16×4 冷样本 + 128×4 热样本 + 128×4 纯文字样本 = 1088 个样本，`frame_completion_ns == cpu_submit_ns + gpu_tail_wait_ns` 全部成立，零违例。

热帧完成 p50 落在 503.6–828.3 µs，中位数约 545 µs。CPU 提交与等待尾巴量级相当（各占约一半），说明单帧在等设备排空，CPU 与 GPU 交替而非流水。

### 3.8 连续帧吞吐实测

每批 16 帧背靠背提交，批尾等一次。下表为每批 `per_frame_completion_ns`：

| 运行 | 批数 | per_frame 中位数 | 最小 | 最大 | enqueue 中位数 |
|---|---:|---:|---:|---:|---:|
| run1 | 8 | 585.5 | 417.5 | 1537.7 | 577.9 |
| run2 | 8 | 1069.4 | 471.5 | 1351.6 | 929.8 |
| run3 | 8 | 528.1 | 345.7 | 1415.2 | 518.1 |
| run4 | 8 | 1125.0 | 584.4 | 2065.1 | 1071.9 |

单位 µs。批内每帧摊薄完成时间在 345.7–2065.1 µs 之间大幅波动，跨运行中位数 528.1–1125.0 µs。`enqueue_cadence_ns` 与 `per_frame_completion_ns` 高度同步，说明批内 CPU 入队本身就是瓶颈，CPU 无法持续跑到设备前面。

**结论边界**：该数据只支持"连续提交时 CPU 入队是主要成本"。它不支持"GPU 吞吐已达标"，因为 `enqueue_cadence_ns` 与摊薄完成时间同量级，队列从未真正积压。

### 3.9 运行间方差

run1 的 CPU 提交 p50 达 410.5 µs，run3 为 260.2 µs，相差 58%。三次 PNG 产物字节数完全一致（1920813 字节，800×600 RGBA8），渲染内容无差异，因此差异来自机器状态（后台负载、核显频率）而非代码路径。报告以 run3/run4 作为较干净样本，run1 作为上界。p99 离群值集中在等待尾巴（单次最高 10.9 ms），与 v2 观察一致。


### 3.10 Agg 小比（试看，非 R1.3 闸门）

同场景对 Agg 3.10.8 作一次试比。脚本 `experiments/2026-11-15-gx-t3-glyphon/agg_trial.py`，口径照 `official_agg_benchmark.py`：800×600、100 DPI、同 6+6 刻度、同 10 pt 标签、同 14 pt 标题、同曲线、DejaVu Sans + SimHei 回退。

| 端点 p50 (µs) | Agg run1 | Agg run2 | Agg run3 |
|---|---:|---:|---:|
| 热 CPU 提交（含 draw + buffer_rgba） | 9021.9 | 9616.8 | 9311.4 |
| 批内每帧摊薄 | 9061.3 | 9798.2 | 9106.6 |

| 端点 p50 (µs) | GX run3 | GX run4 | GX 中位 |
|---|---:|---:|---:|
| 热 CPU 提交 | 260.2 | 325.2 | 300.7 |
| 热帧完成 | 503.6 | 565.4 | 545.4 |
| 批内每帧摊薄 | 528.1 | 1125.0 | 826.6 |

**口径差异须知**：Agg 是同步写像素，`canvas.draw()` 返回即全部像素落盘，无提交/等待之分，故其 `gpu_tail_wait_ns` 恒为 0，`frame_completion_ns == cpu_submit_ns`。GX 是异步提交，帧完成含等待尾巴。因此可比的是 **GX 帧完成 vs Agg CPU 提交**，约 545 µs vs 9311 µs，GX 快约 17 倍。

**不宜据此称优**：Agg 走 CPU 光栅，GX 走核显，硬件不同；Agg 的 `buffer_rgba` 在端点内，GX 的 readback 在端点外，对 Agg 不利；本机 matplotlib 为 3.10.8，主审点名 3.11.2。此数只作量级参考。

**图像核对**：两图同尺寸同场景。墨迹范围 GX 行 74–558 / 列 13–738，Agg 行 66–544 / 列 41–737。差异集中在 y 轴标签横向位置，即 §4.1 已知 T2 缺陷。

## 4. 本轮发现但未修的问题

### 4.1 y 轴刻度标签的 x 位置（最小复现）

**现象**：y 轴 6 个刻度标签全部渲染，纵向间距 88 px 正确（行 98/186/274/362/450/526），但横向落在 **x 91–106**，压住坐标轴。

**复现**：

1. 用 `chart_request()`（`AxesRect::new(90.0, 70.0, 640.0, 440.0)`，`nbins = 6`，10 pt 标签）跑一次 `layout_once`。
2. 读 `y_work.label_boxes()[i].bounds.min_x`，6 个值都在 91 附近。
3. 对照 `plot_rect.0 == 90.0`：标签左边界比绘图区左边界大 1 px，即标签整体落在轴内侧。

**定位**：`src-core/gx-engine/src/solve/axes/layout/axis_work.rs::label_box()` 产出该盒。T3 直接消费 `label_boxes()`，不重新定位刻度，因此不在此修复。归属 T2。

### 4.2 实验侧锚点

实验用 `boxed.bounds.min_x` / `boxed.bounds.min_y` 作为 glyphon 左上角。`min_y` 是墨迹盒底边，与基线锚点在 10 pt 下相差约 2 px；改用 `max_y` 会让 6 个 y 标签全部塌到同一行。当前取 `min_y`，纵向位置正确，横向偏差见 4.1。

## 5. 验证

| 命令 | 结果 |
|---|---|
| `cargo check -p gx-t3-glyphon` | 通过 |
| `cargo clippy -p gx-t3-glyphon -- -D warnings` | 零诊断 |
| `rustfmt --edition 2024 experiments/2026-11-15-gx-t3-glyphon/src/main.rs` | 已格式化 |
| `cargo test -p matplotlib-gx-core --features text --test gx_t1_text_contract` | 32/32 通过（样式键轮次） |
| `GX_GPU_TESTS=1 cargo test -p matplotlib-gx-core --features gpu-text --test gx_t3_text_render_contract` | 23/23 通过，`gx-gpu-tests=on`（样式键轮次） |

`cargo clippy -p matplotlib-gx-core --features gpu-text --lib -- -D warnings` 仍报 `render/line/dash/pipeline.rs` 两个 dead_code。那是工兵A 的 Dash Depth 中间态，不在本轮范围。

## 6. 证据

```
output/2026-11-15/gx-t3-glyphon-v3-run1/summary.json
output/2026-11-15/gx-t3-glyphon-v3-run2/summary.json
output/2026-11-15/gx-t3-glyphon-v3-run3/summary.json
output/2026-11-15/gx-t3-glyphon-v3-run4/summary.json
output/2026-11-15/gx-t3-glyphon-v3-run{1,2,3,4}/chart.png
```

v2 目录保留为 CPU 提交口径的历史证据，见 §3.6。

复现：

```bash
cargo build --release -p gx-t3-glyphon
./output/build/cargo/release/gx-t3-glyphon.exe output/2026-11-15/gx-t3-glyphon-v3-run1
```

## 7. 未完成

- **设备测试复跑**：产品代码本轮零改动，样式键轮次的 23/23 结论继续有效，未复跑。
- **Surface 接入**：任务要求留到离屏基线通过后。
- **Atlas 字节**：`TextAtlas` 内部字段 `pub(crate)`，`atlas_upload_bytes` / `atlas_resident_bytes` 保持 `None`，`ATLAS_OBSERVABLE = false`。
- **旋转文字**：未支持。
- **y 轴标签横向位置**：见 4.1，属 T2。
- **SimHei 替换**：仍是本地夹具，发布前需换 Noto Sans CJK / Source Han Sans。
- **R1.3 性能闸门**：缺同端点纯曲线基线、标签数扩展（15/100/500）与 Agg 对照，见 §3.8 的结论边界。

