# C05 线性轴第一切片：输入与输出 schema

状态：draft。官方 oracle 尚未执行，比较器尚无候选，未批准 C05，也未批准任何图像或性能结论。

本切片只覆盖：单 Axes 物理像素矩形、非零有限线性范围、主刻度配置、point 单位样式；输出轴线、主刻度线、数字标签字符串及标签锚点。文字 glyph/raster、字体驱动的 tick_space、自动布局、offset 文本排版、minor/log/3D 均不在本切片。

## 1. 冻结约定

| 项目 | 冻结值 | 说明 |
|---|---|---|
| display 坐标 | 物理像素，左下原点，x 向右，y 向上 | `f64`；DPR 不再次相乘 |
| canvas | `width_px`、`height_px` 正整数，`dpi` 有限正数 | 官方 Figure 以 `figsize=(w/dpi, h/dpi)` 建立 |
| Axes 矩形 | `[left_px, bottom_px, width_px, height_px]` | 有限、宽高为正、完整位于 canvas |
| 数据范围 | `[lo, hi]`，允许反向 | 首版要求有限且 `hi != lo`；退化范围显式拒绝 |
| spine | bottom/top/left/right 四边保留，位置 `('outward', 0.0)` | 轴线中心线落在 Axes 边界 |
| 主刻度 | 仅 bottom/left | top/right 不画 tick |
| 主标签 | 仅 bottom/left | top/right 不画 label |
| minor tick | 关闭 | `NullLocator` |
| grid | 关闭 | 不生成网格线 |
| locator | `MaxNLocator`，默认 steps，`integer=false`、`symmetric=false`、`prune=None`、`min_n_ticks=2` | `nbins` 每轴显式给出 |
| formatter | `ScalarFormatter` 的明确子集：`useMathText=false`、`useLocale=false`、`usetex=false`、`unicode_minus=true` | 不使用 locale、MathText、TeX |
| 长度换算 | `pt * dpi / 72` | 只在 display 边界做一次；轴锚点全部用 `f64` |
| 字体 | `font.family=["sans-serif"]`，`font.sans-serif=["DejaVu Sans"]` | 本切片只记录身份；字形与 bbox 归 C06 |

官方参考：本地只读源码 `../matplotlib/`，tag `v3.11.2`，commit `d3ca9172e392048ec242b90e8423e88d1a3000b2`。运行环境为 GX 根目录独立 `.venv-baseline/` 中的官方 Matplotlib 3.11.2 wheel，Agg backend；wheel 并非该 checkout 的本地构建，两者分别记录。

## 2. `scenes.json`

顶层字段：

```text
schema_version : u32，必须为 1
suite_id       : string，必须为 "c05-linear-axes"
frozen         : 冻结配置块，见 2.1
scenes         : 已求解场景数组，至少 18 个，id 唯一
rejects        : 显式拒绝场景数组，id 唯一
```

所有已求解场景使用有限数值。非有限值只允许出现在 `rejects[].overrides[].value` 中，并以字符串 `"nan"`、`"inf"`、`"-inf"` 表示，避免 JSON 非标准扩展。

### 2.1 `frozen`

```json
{
  "display_units": "physical_pixels",
  "origin": "bottom_left",
  "x_axis_direction": "right",
  "y_axis_direction": "up",
  "device_pixel_ratio_applied": false,
  "points_to_pixels": "pt * dpi / 72, applied once at the display boundary",
  "axes_rect_convention": "[left_px, bottom_px, width_px, height_px]",
  "spine_sides": ["bottom", "top", "left", "right"],
  "spine_position": "outward 0 pt",
  "major_tick_sides": ["bottom", "left"],
  "major_label_sides": ["bottom", "left"],
  "minor_ticks": "disabled",
  "grid": "disabled",
  "rcparams": { "...": "见下表" },
  "locator": { "...": "见下表" },
  "formatter": { "use_math_text": false, "use_locale": false, "usetex": false }
}
```

`frozen.rcparams` 必须逐项匹配：

```text
axes.unicode_minus              = true
axes.formatter.useoffset        = true
axes.formatter.limits           = [-5, 6]
axes.formatter.offset_threshold = 4
axes.formatter.use_locale       = false
axes.formatter.use_mathtext     = false
text.usetex                     = false
axes.autolimit_mode             = "data"
axes.grid                       = false
axes.linewidth                  = 0.8
axes.spines.bottom              = true
axes.spines.top                 = true
axes.spines.left                = true
axes.spines.right               = true
xtick.alignment                 = "center"
ytick.alignment                 = "center_baseline"
font.family                     = ["sans-serif"]
font.sans-serif                 = ["DejaVu Sans"]
font.size                       = 10.0
```

`frozen.locator` 必须为：

```json
{
  "kind": "max_n",
  "steps": null,
  "integer": false,
  "symmetric": false,
  "prune": "none",
  "min_n_ticks": 2
}
```

`frozen.formatter` 固定 `use_math_text=false`、`use_locale=false`、`usetex=false`。`unicode_minus` 在 `rcparams` 中固定为 `true`；本切片逐场景显式写出，避免依赖运行环境默认值。

### 2.2 scene

```json
{
  "id": "basic-0-10",
  "canvas": { "width_px": 640, "height_px": 480, "dpi": 100.0 },
  "axes_rect_px": [64.0, 48.0, 512.0, 384.0],
  "x": { "...": "axis spec，见 2.3" },
  "y": { "...": "axis spec，见 2.3" }
}
```

约束：

- `id` 非空，`scenes` 与 `rejects` 合计内唯一。
- `canvas.width_px`、`canvas.height_px` 为正整数；`dpi` 有限且大于 0。
- `axes_rect_px` 四项有限；`width_px > 0`、`height_px > 0`；`left >= 0`、`bottom >= 0`、`left + width <= canvas.width_px`、`bottom + height <= canvas.height_px`。
- `x.limits`、`y.limits` 两端有限，`lo != hi`；反向用有序数组表达，例如 `[10.0, 0.0]`。

### 2.3 axis spec

```json
{
  "limits": [0.0, 10.0],
  "locator": {
    "kind": "max_n",
    "nbins": 10,
    "steps": null,
    "integer": false,
    "symmetric": false,
    "prune": "none",
    "min_n_ticks": 2
  },
  "formatter": {
    "use_offset": { "mode": "auto" },
    "scientific": true,
    "power_limits": [-5, 6],
    "offset_threshold": 4
  },
  "tick": {
    "direction": "out",
    "length_pt": 3.5,
    "width_pt": 0.8,
    "pad_pt": 3.5,
    "labelsize_pt": 10.0
  }
}
```

`formatter.use_offset` 三种形态：

```text
{ "mode": "auto" }                    -> ScalarFormatter(useOffset=True)
{ "mode": "disabled" }                -> ScalarFormatter(useOffset=False)
{ "mode": "fixed", "value": 1000.0 }  -> ScalarFormatter(useOffset=1000.0)
```

`tick.direction` 为 `"in" | "out" | "inout"`；`length_pt >= 0`（0 是合法的退化零长 tick，label pad 仍生效）；`width_pt >= 0`；`pad_pt >= 0`；`labelsize_pt > 0`。`nbins >= 1`；`power_limits` 两个整数且 `lo <= hi`。每轴配置独立，x 与 y 可不同。

### 2.4 reject

```json
{
  "id": "reject-zero-span-x",
  "reject": "zero_span_limit",
  "base_scene_id": "basic-0-10",
  "overrides": [
    { "path": "/x/limits", "value": [2.0, 2.0] }
  ],
  "description": "退化 x 范围必须显式拒绝"
}
```

`overrides` 使用 JSON Pointer 子集：以 `/` 开头，数组下标用十进制，键中的 `~` 写作 `~0`、`/` 写作 `~1`。解析规则：深拷贝 `base_scene_id` 指向的已求解场景，按数组顺序应用每个覆盖，然后按 `reject` 类别验证。覆盖后的对象必须恰好触发该类别。

拒绝类别：

```text
non_finite_limit        有限性失败（含 "nan"/"inf"/"-inf"）
zero_span_limit         hi == lo
non_positive_canvas     width_px 或 height_px <= 0
non_finite_dpi          dpi 非有限
non_positive_dpi        dpi <= 0
non_finite_axes_rect    axes_rect_px 含非有限值
non_positive_axes_size  axes 宽或高 <= 0
axes_outside_canvas     Axes 矩形越出 canvas
invalid_tick_direction  direction 不在 in/out/inout
negative_tick_length    length_pt < 0
negative_tick_width     width_pt < 0
negative_tick_pad       pad_pt < 0
non_positive_labelsize  labelsize_pt <= 0
zero_nbins              nbins == 0
```

## 3. 官方 oracle 输出

顶层：

```text
schema_version       : 1
suite_id             : "c05-linear-axes"
generated_by         : "official-axes-oracle"
generated_at         : UTC ISO-8601
identity             : 见 3.1
selected_ids         : 本次实际生成的 scene id 数组；完整参考运行等于 scenes 的全部 id
skipped_rejects      : 已解析并验证、但未送官方执行的 reject id 数组
scenes               : 已求解场景输出数组，顺序与 scenes.json 的 scenes 一致
```

### 3.1 identity

```json
{
  "suite_id": "c05-linear-axes",
  "scenes_sha256": "64 位十六进制",
  "scenes_path": "绝对或仓库相对路径",
  "reference": {
    "python": "3.12.1 ...",
    "python_executable": "绝对路径",
    "matplotlib_version": "3.11.2",
    "matplotlib_file": "site-packages 绝对路径",
    "backend": "Agg",
    "numpy_version": "...",
    "freetype_version": "...",
    "freetype_build_type": "..."
  },
  "font": {
    "family": ["sans-serif"],
    "sans_serif": ["DejaVu Sans"],
    "resolved_file": "绝对路径",
    "resolved_file_sha256": "64 位十六进制",
    "default_size_pt": 10.0
  },
  "rcparams": { "...": "与 frozen.rcparams 同键" },
  "source_reference": {
    "tree": "本地只读源码路径",
    "commit": "d3ca9172e392048ec242b90e8423e88d1a3000b2",
    "describe": "v3.11.2",
    "head_matches_arg": true,
    "dirty": false,
    "files_sha256": {
      "lib/matplotlib/axis.py": "...",
      "lib/matplotlib/spines.py": "...",
      "lib/matplotlib/axes/_base.py": "...",
      "lib/matplotlib/ticker.py": "..."
    }
  },
  "installed_sources_sha256": {
    "axis.py": "...",
    "spines.py": "...",
    "axes/_base.py": "...",
    "ticker.py": "..."
  },
  "oracle_source_sha256": "oracle 自身文件 SHA-256",
  "units": {
    "display": "physical_pixels_bottom_left_y_up",
    "data": "f64_axis_units",
    "points": "pt*dpi/72"
  }
}
```

身份检查是硬闸门：

- `reference.matplotlib_version` 必须为 `3.11.2`，`backend` 必须为 `Agg`。
- `source_reference.head_matches_arg` 必须为 `true`；`commit` 为 40 位十六进制；四个源码文件哈希完整。
- `source_reference.dirty` 必须为 `false`；脏源码需显式 `--allow-dirty-source` 才允许输出，并保持 `dirty=true`。
- `font.resolved_file_sha256`、`oracle_source_sha256` 与 `installed_sources_sha256` 的值均为 64 位十六进制。
- `rcparams` 与 `scenes.json` 的 `frozen.rcparams` 逐项相等。
- `scenes_sha256` 为 `scenes.json` 原始字节的 SHA-256；候选必须携带同一个值。

### 3.2 solved scene

```json
{
  "id": "basic-0-10",
  "status": "solved",
  "canvas_px": [640.0, 480.0],
  "dpi": 100.0,
  "figure_bbox_px": [0.0, 0.0, 640.0, 480.0],
  "axes_rect_requested_px": [64.0, 48.0, 512.0, 384.0],
  "axes_rect_actual_px": [64.0, 48.0, 512.0, 384.0],
  "axes_bbox_px": [64.0, 48.0, 576.0, 432.0],
  "spines": {
    "bottom": {
      "visible": true,
      "position": { "kind": "outward", "amount_pt": 0.0 },
      "endpoints_px": [[64.0, 48.0], [576.0, 48.0]]
    },
    "top": { "...": "..." },
    "left": { "...": "..." },
    "right": { "...": "..." }
  },
  "x": { "...": "axis output，见 3.3" },
  "y": { "...": "axis output，见 3.3" },
  "canvas_draw": false
}
```

`canvas_draw` 记录是否在执行时调用了 `fig.canvas.draw()`；默认 `false`，几何直接读取 spine/tick/label transforms。`axes_rect_actual_px` 是官方 `ax.bbox` 的 `[x0, y0, width, height]`；`axes_bbox_px` 是 `[x0, y0, x1, y1]`。请求矩形与实测矩形都保留，二者差超过 `1e-6 px` 时 oracle 直接失败，避免静默布局干扰。

`spines` 键集合固定为 `bottom`、`top`、`left`、`right`。`endpoints_px` 为该 spine 变换后的两个端点，顺序按官方 path 顶点顺序；比较器按无序端点对比较。

### 3.3 axis output

```json
{
  "axis": "x",
  "requested_limits": [0.0, 10.0],
  "effective_limits": [0.0, 10.0],
  "locator": { "...": "与输入 axis.locator 相同的回显" },
  "tick_style": { "...": "与输入 axis.tick 相同的回显" },
  "formatter": {
    "use_offset": { "mode": "auto" },
    "scientific": true,
    "power_limits": [-5, 6],
    "offset_threshold": 4,
    "offset": "",
    "offset_value": 0.0,
    "order_of_magnitude": 0
  },
  "ticks": [ { "...": "见下" } ]
}
```

`requested_limits` 保持输入顺序；`effective_limits` 为官方 `axis.get_view_interval()`，保持官方顺序。`offset` 是 `ScalarFormatter.get_offset()` 的原始字符串；`offset_value` 是 `formatter.offset`；`order_of_magnitude` 是 `formatter._orderOfMagnitude`。offset 文本的最终排版归 C06，本切片不输出 offsetText 锚点。

tick 对象：

```json
{
  "loc": 0.0,
  "loc_hex": "0x0.0p+0",
  "drawn": true,
  "tick1_visible": true,
  "label1_visible": true,
  "anchor_px": [64.0, 48.0],
  "segment_px": [[64.0, 48.0], [64.0, 44.86]],
  "label_text": "0",
  "label_anchor_px": [64.0, 44.86],
  "label_ha": "center",
  "label_va": "top"
}
```

- `loc` 保留 locator 生成的全部位置；范围外位置保留在数组中，用 `drawn` 标记是否实际绘制，禁止删除或 clamp。
- `drawn` 依官方 `Axis._update_ticks()` 的结果；`tick1_visible`、`label1_visible` 是官方 artist 可见性。本切片启用 bottom/left 的 tick 与标签，所有 located tick 的这两个字段均为 `true`，`drawn=false` 的 tick 也一样；`drawn` 单独表示是否进入绘制列表。
- 仅 `drawn=true` 的 tick 输出 `anchor_px`、`segment_px`、`label_text`、`label_anchor_px`、`label_ha`、`label_va`；`drawn=false` 时这些字段为 `null`。这样候选只需实现实际绘制的几何。
- `anchor_px` 是 tick 线与 spine 的交点在 display 中的位置。
- `segment_px` 是 tick 线 marker path 的两个端点；`out`/`in` 时一端与 `anchor_px` 重合，`inout` 时两端跨在 spine 两侧。端点顺序不做语义要求，比较器按无序对比较。
- `label_anchor_px` 是标签文本锚点（官方 label transform 作用于 `(loc, 0)` 或 `(0, loc)` 的结果），包含 tick direction 对 outward 长度和 pad 的影响。它正确不代表字形、文本 bbox 或布局正确。
- `label_ha`、`label_va` 从官方 label artist 读取；x 标签的 `va="top"`，y 标签的 `ha="right"`，`ha`/`va` 的另一维由 `xtick.alignment`/`ytick.alignment` 固定。

## 4. 候选输出

候选顶层：

```text
schema_version : 1
suite_id       : "c05-linear-axes"
generated_by   : "gx-candidate-adapter"
identity       : 见 4.1
scenes         : solved scene 数组，结构与 3.2 相同
rejections     : [{ "id": "...", "category": "...", "detail": "..." }, ...]
```

候选的 solved scene 必须逐项回显输入的 `locator`、`tick_style`、`formatter` 配置；比较器会把回显与 `scenes.json` 对照，防止候选静默改配置。候选可以多写 `detail` 字段，比较器忽略未知字段。

### 4.1 candidate identity

```json
{
  "suite_id": "c05-linear-axes",
  "scenes_sha256": "与 oracle.identity.scenes_sha256 相同",
  "implementation": {
    "name": "gx-c05-linear-axes",
    "revision": "adapter 版本 + 产品源码摘要",
    "notes": "可选"
  },
  "product": {
    "name": "matplotlib-gx-core",
    "version": "0.1.0",
    "git_revision": null,
    "git_dirty": null,
    "manifest_scope": "c05_executed_subset",
    "source_files_sha256": {
      "src-core/gx-engine/Cargo.toml": "<64 hex>",
      "src-core/gx-engine/src/solve/axes/mod.rs": "<64 hex>"
    }
  },
  "adapter": {
    "name": "gx-candidate-adapter",
    "version": "0.1.0",
    "source_sha256": "<64 hex>"
  },
  "lock_sha256": "<64 hex>",
  "executable_sha256": "<64 hex>",
  "provenance": {
    "product_sha256": { "before": "<64 hex>", "after": "<64 hex>", "changed": false },
    "adapter_sha256": { "before": "<64 hex>", "after": "<64 hex>", "changed": false },
    "input_sha256": { "before": "<64 hex>", "after": "<64 hex>", "changed": false },
    "lock_sha256": { "before": "<64 hex>", "after": "<64 hex>", "changed": false }
  },
  "runtime_checks": {
    "solved_scenes": 26,
    "rejections": 14
  },
  "units": {
    "display": "physical_pixels_bottom_left_y_up",
    "data": "f64_axis_units",
    "points": "pt*dpi/72"
  }
}
```

`scenes_sha256` 是输入身份的锚点，必须与 oracle 完全一致。`product.source_files_sha256` 是显式子集：产品 `Cargo.toml` 加 `solve::axes` 路径编译到的 16 个文件，不覆盖整个产品源码树；`manifest_scope` 固定为 `c05_executed_subset`，比较器持有同一份 16 文件清单，增删任一文件都会失败。`adapter.source_sha256` 是 adapter 自身源码清单的摘要；`lock_sha256` 是实验 workspace `Cargo.lock` 的哈希。

adapter 在求解前和求解后各采集 product、adapter、input、lock 四项摘要写入 `provenance`，逐项比对；任一 before/after 不同或 `changed: true` 即终止且不写候选。比较器逐项重算并强制：`input.before == scenes_sha256`、`lock.before == lock_sha256`、`product.before == manifest_digest(source_files_sha256)`、`adapter.before == adapter.source_sha256`，以及 `executable_sha256` 等于由 `product.before`、`adapter.before`、`lock.before` 拼成的规范串的 SHA-256。删字段、改哈希、`changed: true` 一律 `FAIL_STRUCTURE`。

`executable_sha256` 是内容关联记录：它把候选文件与本次运行观察到的 manifest、adapter 源码和 lock 绑定。运行时读取的文件哈希本身不能证明运行中的二进制由这些字节编译而来，这个字段也不作此声明。哈希统一走 workspace 已有的 `sha2`（`sha2 0.10.9` 离线可用），adapter 与比较器各只有一个窄 helper，不再维护第二套实现。

adapter 把 `AxesRequest` 直接交给 `solve::axes`；`power_limits`、`offset_threshold`、`scientific`、offset mode、Unicode minus 和全部 tick 样式原样透传，solved scene 的数值只来自 `AxesSolution`。唯一派生字段是 `anchor_px`：产品输出 `segment` 与 `label_anchor`，`anchor_px` 按产品文档的端点顺序取 `out`/`in` 的 spine 端、`inout` 取线段中点；这是字段换算，不复制 placement 数学。

## 5. 比较语义与建议容差

比较器分四组报告，状态互不抵消：

| 组 | 字段 | 建议判定 | 单位与依据 |
|---|---|---|---|
| 语义/数值 | `requested_limits`、`effective_limits`、`loc`、`offset_value`、`order_of_magnitude` | 精确 f64 位相等；不等时报告 ULP 距离 | 纯 f64 线性运算，locator/formatter 复用同一实现，期望 0 ULP |
| 文本 | `label_text`、`offset`、`label_ha`、`label_va` | 字符串精确相等 | 无 locale、无 MathText、无 TeX；Unicode minus 固定 |
| display geometry | spine/tick 端点、tick 锚点 | 绝对像素，建议 `1e-6 px` | 只经过 f64 仿射变换与一次 `pt*dpi/72`；无字体度量 |
| label anchor | `label_anchor_px` | 绝对像素，建议 `1e-6 px` | 锚点由 transform 决定，与字形 bbox 无关；tick 尺寸和 pad 均显式 |

容差状态固定为 `PROPOSED_NOT_FROZEN`。比较器输出 `MATCH`、`DIFF`、`FAIL_STRUCTURE`、`NOT_RUN` 四类结果；`MATCH` 只表示本切片数值对照一致，不表示 C05 通过，也不表示图像、性能或完整图表通过。

尚无候选时输出 `NOT_RUN`，不产生空结果 `PASS`。identity 缺失、场景/轴/tick 维度不一致、drawn 标记与几何存在性冲突，一律 `FAIL_STRUCTURE`。数值超差为 `DIFF`，文本不等为 `DIFF`。

`axis-compare negative` 用同一套门禁与比较路径。它先对未变异候选运行正对照，必须得到 `MATCH` 才能继续；正对照为 `DIFF`、`FAIL_STRUCTURE`、`NOT_RUN` 或 `REVIEW_REQUIRED` 时整轮报 `NOT_RUN`（exit 4），不评估任何变异。每个用例记录相对正对照新增的 diff 位置或预期 issue code：仅有任意 `DIFF` 不算检出。缺输入走 IO 错误，缺候选走 `NOT_RUN`，任何缺省都不会落成 `MATCH`。负例通过只证明这些错误可被识别，不证明数值正确，更不构成验收。

## 6. 明确不覆盖

- 文字 glyph、字形轮廓、文本 bbox、字体 hinting、baseline 像素落点。
- 字体驱动的 `Axis.get_tick_space()`；`nbins` 由输入显式给出。
- 自动布局、tight/constrained layout、offset 文本排版、axis label 排版。
- minor tick、log scale、3D、极坐标、时间轴、分类轴。
- 裁剪、抗锯齿、线宽像素覆盖、spine 描边宽度与 cap/join。
- DPR 缩放；本切片 display 坐标已是物理像素。
- 完整图表渲染、GPU、图像比较、性能。

## 7. 状态词

```text
MATCH           本切片可比较字段在建议容差内一致；不构成验收
DIFF            至少一个语义、文本或几何字段超出建议容差
FAIL_STRUCTURE  identity、schema、维度、drawn/几何一致性失败
NOT_RUN         缺少候选或未执行；不得当作 PASS
REVIEW_REQUIRED 仅有警告（例如端点顺序可解释差异）
```

## 8. 出处

- `../matplotlib/lib/matplotlib/axis.py`：`Tick._pad`、`Tick._apply_tickdir`、`XTick/YTick._get_text1_transform`、`Axis._update_ticks`、`Axis.get_majorticklocs`。
- `../matplotlib/lib/matplotlib/spines.py`：`Spine.get_spine_transform`、`Spine._adjust_location`、`Spine.linear_spine`。
- `../matplotlib/lib/matplotlib/axes/_base.py`：`get_xaxis_transform`、`get_xaxis_text1_transform`、`get_yaxis_text1_transform`。
- `../matplotlib/lib/matplotlib/lines.py`：marker path 以 `markersize * dpi / 72` 缩放，`TICKDOWN`/`TICKUP`/`|` 的 path 与 transform。
- `../matplotlib/lib/matplotlib/markers.py`：`_tickvert_path`、`_set_tickdown`、`_set_tickup`、`_set_tickleft`、`_set_tickright`。
- `../matplotlib/lib/matplotlib/ticker.py`：`MaxNLocator` 默认参数、`ScalarFormatter._compute_offset`、`_set_order_of_magnitude`、`get_offset`。
- `../matplotlib/lib/matplotlib/transforms.py`：`_interval_contains_close`。
