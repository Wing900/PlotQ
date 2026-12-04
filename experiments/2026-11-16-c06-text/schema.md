# C06 文字标签第一切片：输入与输出 schema

状态：draft。官方 oracle 尚未执行，比较器尚无候选，未批准 C06，也未批准任何图像或性能结论。

本切片只覆盖：锁定字体清单下的单行普通文字标签。输入文字字符串与 `TextStyle`（字号 pt、DPI、weight、italic、wrap）；输出整形后的 glyph 列表、advance/ink/baseline 度量、subpixel bucket、shape cache 状态和字体身份。GPU 绘制、glyph atlas 上传、旋转、多行换行布局、自动布局（tight/constrained）、offset 文本排版和图像比较不在本切片。

## 1. 冻结约定

| 项目 | 冻结值 | 说明 |
|---|---|---|
| display 坐标 | 物理像素，左下原点，y 向上 | `f64`；DPR 不再次相乘 |
| 长度换算 | `pt * dpi / 72` | 只在 `TextStyle::physical_px` 做一次 |
| 标签路径 | 单行 | 文本含 `\n` 或 `\r` 即拒绝 |
| 字体清单 | `tests/fixtures/gx-t1-text/manifest.json` | SHA-256 验证；不加载 OS 字体 |
| 字体身份 | DejaVu Sans (primary) + SimHei (fallback) | fallback 顺序由清单声明 |
| font.family | `["sans-serif"]` | rcParams 冻结 |
| font.sans-serif | `["DejaVu Sans"]` | rcParams 冻结 |
| axes.unicode_minus | `true` | Unicode minus (U+2212) 是唯一减号形式 |
| weight | 400 (normal) | 本切片不切换 weight |
| italic | `false` | 本切片不使用斜体 |
| wrap | `none` | 本切片不换行（reject 覆盖 `width` 以测试拒绝路径） |

官方参考：本地只读源码 `../matplotlib/`，tag `v3.11.2`，commit `d3ca9172e39204ec242b90e8423e88d1a3000b2`。运行环境为 PlotQ 根目录独立 `.venv-baseline/` 中的官方 Matplotlib 3.11.2 wheel，Agg backend。

## 2. `scenes.json`

顶层字段：

```text
schema_version : u32，必须为 1
suite_id       : string，必须为 "c06-text-labels"
frozen         : 冻结配置块
scenes         : 已测量标签场景数组，id 唯一
rejects        : 显式拒绝场景数组，id 唯一
```

### 2.1 `frozen`

```json
{
  "display_units": "physical_pixels",
  "origin": "bottom_left",
  "device_pixel_ratio_applied": false,
  "points_to_pixels": "pt * dpi / 72, applied once",
  "label_path": "single_line",
  "font_manifest_path": "tests/fixtures/gx-t1-text/manifest.json",
  "font_manifest_sha256": "<64 hex>",
  "font_dir": "tests/fixtures/gx-t1-text",
  "rcparams": {
    "font.family": ["sans-serif"],
    "font.sans-serif": ["DejaVu Sans"],
    "axes.unicode_minus": true
  }
}
```

`font_manifest_sha256` 是 `font_manifest_path` 指向的 JSON 文件的 SHA-256；adapter 加载前重算并比对，不一致即终止。`font_dir` 是字体 .ttf 文件所在目录，相对于仓库根。

### 2.2 scene

```json
{
  "id": "tick-0",
  "role": "tick",
  "text": "0",
  "style": {
    "font_size_pt": 10.0,
    "dpi": 96.0,
    "weight": 400,
    "italic": false,
    "wrap": { "mode": "none" }
  }
}
```

`role` 记录标签用途（`tick` / `axis_label` / `title`），仅供证据分类，不转发给产品。`text` 必须单行。`wrap` 为 `{"mode": "none"}` 或 `{"mode": "width", "width_px": <正有限>}`。

### 2.3 reject

```json
{
  "id": "reject-nan-fontsize",
  "reject": "invalid_font_size",
  "base_scene_id": "tick-0",
  "overrides": [
    { "path": "/style/font_size_pt", "value": "nan" }
  ],
  "description": "non-finite font size"
}
```

`overrides` 通过 JSON Pointer 替换 base scene 的字段。非有限值以字符串 `"nan"` / `"inf"` / `"-inf"` 表示。`reject` 必须是已知拒绝类别。

## 3. 输出 schema

### 3.1 候选顶层

```text
schema_version : 1
suite_id       : "c06-text-labels"
generated_by   : "gx-text-candidate-adapter"
identity       : 见 3.2
scenes         : measured label 数组
rejections     : [{ "id": "...", "category": "...", "detail": "..." }, ...]
```

### 3.2 candidate identity

```json
{
  "suite_id": "c06-text-labels",
  "scenes_sha256": "<64 hex>",
  "manifest_sha256": "<64 hex>",
  "implementation": {
    "name": "gx-c06-text-labels",
    "revision": "adapter 0.1.0 product-src <16 hex>",
    "notes": "thin adapter over text::TextService; no shaping math"
  },
  "product": {
    "name": "plotq-core",
    "version": "0.1.0",
    "git_revision": null,
    "git_dirty": null,
    "manifest_scope": "c06_executed_subset",
    "source_files_sha256": { "...": "11 files" }
  },
  "adapter": {
    "name": "gx-text-candidate-adapter",
    "version": "0.1.0",
    "source_sha256": "<64 hex>"
  },
  "lock_sha256": "<64 hex>",
  "executable_sha256": "<64 hex>",
  "provenance": {
    "product_sha256":  { "before": "<64 hex>", "after": "<64 hex>", "changed": false },
    "adapter_sha256":  { "before": "<64 hex>", "after": "<64 hex>", "changed": false },
    "input_sha256":    { "before": "<64 hex>", "after": "<64 hex>", "changed": false },
    "lock_sha256":     { "before": "<64 hex>", "after": "<64 hex>", "changed": false },
    "manifest_sha256": { "before": "<64 hex>", "after": "<64 hex>", "changed": false }
  },
  "runtime_checks": {
    "measured_labels": 23,
    "rejections": 11,
    "shape_cache_hits": 0,
    "shape_cache_misses": 23,
    "shape_cache_evictions": 0,
    "raster_cache_hits": 0,
    "raster_cache_misses": 0,
    "raster_cache_evictions": 0
  },
  "units": {
    "display": "physical_pixels_bottom_left_y_up",
    "points": "pt*dpi/72"
  }
}
```

`manifest_sha256` 是字体清单文件字节的 SHA-256，必须与 `frozen.font_manifest_sha256` 一致。`provenance` 有五对 before/after（product / adapter / input / lock / manifest），任一 `changed: true` 或 before≠after 即 `FAIL_STRUCTURE`。`executable_sha256` 由 `product` / `adapter` / `lock` / `manifest` 四项 before 摘要拼成的规范串取 SHA-256。

`product.source_files_sha256` 是显式 11 文件子集（`Cargo.toml` + `lib.rs` + `text/` 下 9 个模块），`manifest_scope` 固定为 `c06_executed_subset`，比较器持有同一份 11 文件清单。

### 3.3 label output

```json
{
  "id": "tick-0",
  "status": "measured",
  "role": "tick",
  "text": "0",
  "style": { "...": "与输入 style 相同的回显" },
  "font_revision": 1,
  "style_key": {
    "font_revision": 1,
    "font_size_px_bits": "4639876487147827200",
    "weight": 400,
    "italic": false,
    "wrap": [0, 0]
  },
  "shape_cache_status": "miss",
  "shaping_calls_before": 0,
  "shaping_calls_after": 1,
  "used_fallback": false,
  "faces": [0],
  "glyphs": [
    {
      "face_index": 0,
      "glyph_id": 18,
      "x": 0.0,
      "y": 0.0,
      "advance_px": 5.5312,
      "x_bucket": "zero",
      "y_bucket": "zero",
      "ink": { "min_x": 0.375, "min_y": 0.0, "max_x": 5.1562, "max_y": 6.5938 }
    }
  ],
  "metrics": {
    "advance_px": 5.5312,
    "ascent_px": 6.5938,
    "descent_px": 1.7969,
    "line_height_px": 8.3906,
    "baseline_px": 6.5938,
    "glyph_count": 1
  },
  "ink_bounds": { "min_x": 0.375, "min_y": 0.0, "max_x": 5.1562, "max_y": 6.5938 }
}
```

- `text` 和 `style` 逐项回显输入；比较器与 `scenes.json` 对照。
- `font_revision` 来自 `TextService::font_revision()`，是 shape cache key 的一部分。
- `style_key` 来自 `StyleKey`，让消费者区分同字符串不同字号/weight/italic/wrap 的标签。
- `shape_cache_status`：`hit` / `miss` / `miss_evicted`。
- `shaping_calls_before` / `shaping_calls_after`：`TextService::shaping_calls()` 在 measure 前后的值。`hit` 必须不变；`miss` 必须恰好 +1。这是 cache hit 不执行 shaping 的证明。
- `used_fallback`：`true` 表示至少一个 cluster 由 fallback face 整形。
- `glyphs`：每个 `GlyphPlacement` 的 `face_index` / `glyph_id` / `x` / `y`（baseline-relative, +Y up） / `advance_px` / `x_bucket` / `y_bucket` / `ink`。不删除、不重排、不重新取整。
- `metrics`：`advance_px` / `ink`（`null` 当无 ink）/ `ascent_px` / `descent_px` / `line_height_px` / `baseline_px` / `glyph_count`。
- `ink_bounds`：`InkBounds` 或 `null`。与 `advance_px` 分开报告，避免把裁剪与笔位移混淆。

值为物理像素，PlotQ display space（左下原点，+Y up）。adapter 不做单位换算。

## 4. 拒绝类别

| 产品错误 | 类别 |
|---|---|
| `InvalidFontSize`（非有限或非正 size/DPI） | `invalid_font_size` |
| `InvalidWrapWidth`（非有限或非正 width） | `invalid_wrap_width` |
| `MultiLineText`（含 `\n` 或 `\r`） | `multiline_text` |
| `MissingGlyph`（无 face 覆盖字符） | `missing_glyph` |
| `InvalidManifest`（清单畸形） | `invalid_manifest` |
| `FontUnreadable`（文件不可读） | `font_unreadable` |
| `FontHashMismatch`（SHA-256 不匹配） | `font_hash_mismatch` |
| `FontFaceMissing`（无 face） | `font_face_missing` |
| `CacheCapacity`（shape cache 满） | `cache_capacity` |
| `RasterBudget`（bitmap 超预算） | `raster_budget` |
| `UnknownGlyph`（glyph index 不存在） | `unknown_glyph` |

## 5. 比较语义与建议容差

比较器分组报告，状态互不抵消：

| 组 | 字段 | 建议判定 | 单位与依据 |
|---|---|---|---|
| identity | `scenes_sha256` / `manifest_sha256` / `font_revision` / `lock_sha256` | 精确相等 | 内容关联锚点 |
| style echo | `font_size_pt` / `dpi` / `weight` / `italic` / `wrap` | 精确相等 | adapter 必须回显转发过的配置 |
| text | `text` | 字符串精确相等 | 无 locale、无 MathText、无 TeX |
| metrics | `advance_px` / `ascent_px` / `descent_px` / `line_height_px` / `baseline_px` / `glyph_count` | 绝对像素，建议 `0.5 px` | cosmic-text 与 Agg 使用不同 shaper，本阶段不期望亚像素一致 |
| ink | `ink_bounds` 或 `null` | 存在性不一致硬 `DIFF`；最大边差 `> 2.0 px` 硬失败；界内降级为 `REVIEW_REQUIRED`；两者皆 null 必须匹配 | ink union；两侧测不同量，见下文 |
| glyphs | `glyph_id` / `face_index` / `x` / `y` / `advance_px` / `x_bucket` / `y_bucket` | `glyph_id` 精确；位置绝对 `0.5 px` | 不同 shaper 可能亚像素偏移；位置一致时 bucket 必须一致 |
| cache | `shape_cache_status` / `shaping_calls` delta | 候选自身一致性精确（hit 不改变 `shaping_calls`） | oracle 不报告 cache 状态；此组为候选结构性检查 |

容差状态固定为 `PROPOSED_NOT_FROZEN`。比较器输出 `MATCH` / `DIFF` / `FAIL_STRUCTURE` / `REVIEW_REQUIRED` / `NOT_RUN`。`MATCH` 只表示本切片可比较字段在建议容差内一致，不表示 C06 通过，也不表示图像或性能通过。

### ink 为何单独降级

两侧测的是不同量：

- 产品 `TextService::glyph_ink` 报告 raster 后的位图边界（`image.left` / `image.top` / `image.width` / `image.height`），是 hint 过的整数像素。
- oracle 报告 `TextPath` 的未 hint 轮廓包围盒。

`0.5 px` 容差在这里不成立。判定分三档：

- 一侧有墨迹、另一侧为 `null` → 硬 `DIFF`。缺字与丢 glyph 必须能被拒绝。
- 四条边差值的最大值 `> 2.0 px` → 抛 `ink_beyond_convention`，场景 `FAIL_STRUCTURE`。2.0 px 是物理论证：hinting 移动一条边不超过 1 px，四个亚像素相位下同一条边最坏差 2 px。
- 界内 → `classification` 标为 `measurement_convention`，发一条 `ink_measurement_convention` 警告，场景进入 `REVIEW_REQUIRED`，数值保留。

`compare.rs` 有 5 个反例测试证明越界与存在性不一致仍会被拒绝。

2026-11-17 实测：23 场景中 3 `MATCH`、20 `REVIEW_REQUIRED`、0 `DIFF`、0 `FAIL_STRUCTURE`；137 条残留 diff 全部为 ink，绝对值 0.50–1.65 px（中位数 0.75）。非 ink 字段全部一致。

### oracle 的独立测量与 PlotQ 约定

oracle 输出分成两块，不能混为一谈：

| 块 | 字段 | 来源 |
|---|---|---|
| `independent` | `advance_px`、`ink_height_px`、`ink_descent_px`、`pen_y_px`、`glyph_pen_y_px`、`ink_bounds`、`control_hull_excess_px` | Matplotlib 自身报告：Agg 测量路径、`get_glyphs_with_font` 的真实笔原点、含三次与二次 Bezier 极值的精确轮廓包围盒 |
| `gx_convention` | `ascent_px`、`descent_px`、`line_height_px`、`baseline_px`、`line_y_px`、`ascent_em`、`descent_em` | 字体 `hhea` 表经 cosmic-text `LayoutRun` 公式推导，即 PlotQ 的行盒规则 |

`glyphs[*].y` 是 PlotQ 的 baseline 相对位置，因此含 `gx_convention.line_y_px`；每个字形的真实笔原点在 `independent.glyph_pen_y_px` 里单独记录，首个字形另见 `independent.pen_y_px`。

`gx_convention` 一致只证明共同约定被复现，不构成“Matplotlib 的实际布局与 PlotQ 一致”的独立证据。

每个 label 还带 `face_identity`（实际解析到的文件、其 SHA-256、声明值、是否一致）与 `face_sha_matches`；任一 label 的文件与声明不符时 oracle 以 exit 4 失败，比较器也会记 `FAIL_STRUCTURE`。

## 6. 明确不覆盖

- GPU 文字绘制、glyph atlas 上传、命令编码、渲染通道。
- 旋转文字、多行换行布局、自动布局（tight/constrained）。
- offset 文本排版、axis label 位置、title 位置。
- 像素 bitmap 内容、抗锯齿、hinting 策略差异。
- 字体驱动的 `Axis.get_tick_space()`。
- DPR 缩放；本切片 display 坐标已是物理像素。
- 完整图表渲染、GPU、图像比较、性能。

## 7. 状态词

```text
MATCH           本切片可比较字段在建议容差内一致；不构成验收
DIFF            至少一个 identity、text、metric 或 glyph 字段超出建议容差
FAIL_STRUCTURE  identity、schema、维度或 cache 一致性失败
NOT_RUN         缺少候选或未执行；不得当作 PASS
REVIEW_REQUIRED 仅有警告；ink 超容差属于此类，数值仍记录在 diffs 中
```

## 8. 出处

- `src-core/plotq-core/src/text/`：`TextService`、`ShapedText`、`TextMetrics`、`FontManifest`、`ShapeCache`、`RasterCache`。
- `tests/fixtures/gx-t1-text/manifest.json`：锁定字体清单（DejaVu Sans + SimHei）。
- `../matplotlib/lib/matplotlib/text.py`：`Text.get_window_extent()`、`TextPath`。
- `../matplotlib/lib/matplotlib/_ft2font.pyi`：FreeType face/metrics 接口。
- `../matplotlib/lib/matplotlib/font_manager.py`：`findfont`、`FontProperties`。
