# 原生图元验证：重做轮（r02）

任务 ID：`native-primitives-validation`。日期：2026-11-18。
Run 目录：`output/2026-11-18/native-primitives-validation-r02/`。
上一轮：`output/2026-11-17/native-primitives-validation-01/`（保留，标记为受污染）。
复审输入：`reports/2026-11-18-native-primitives-validation-review.md`。

**结论：`REVIEW_REQUIRED`。正确性部分已被重做并显著收窄；性能部分撤回为 `NOT_COMPARABLE`。**

上一轮的 FAIL 判定中，image 类失败（K03 及受其污染的场景）已证明是实验装置缺陷，
不是产品缺陷。剩余失败集中在 marker 边缘、fill 覆盖率和大偏移。性能轮次因配对
与端点均未对齐，本轮不主张任何加速倍数。

---

## A. 唯一输入契约（已重做）

### 做了什么

色图原本在两侧各自硬编码：`gx.rs::ramp_lut` 写
`over = [50,60,70,80]`（premultiplied），`agg_oracle.py::frozen_cmap` 写
`set_over((1,1,0,1))`（不透明黄）。两臂描述的根本不是同一个色图。

现在：

* `scenes::shared_lut_rows()` 是唯一真相，`LUT_BINS = 8`，末三行
  under `(255,0,255,255)` / over `(255,255,0,255)` / bad `(0,0,0,0)`。
* `ImageFixture::to_value` 将其写入每个 `input.json` 的 `lut` 字段。
* `gx::ramp_lut` 从同一份行打包，并在适配边界做一次
  straight → premultiplied 转换。
* `agg_oracle.py::scene_cmap` 读同一份 JSON 构造 `ListedColormap`；缺 `lut`
  字段直接报错，不允许两侧再各写一份。

### 结果

| scene | 旧 interior | 新 interior | max delta |
|---|---|---|---|
| image-scalar-upper | 0.22866 | 0.00000 | 0 |
| image-scalar-lower | 0.22866 | 0.00000 | 0 |
| image-reversed-extent | 0.22866 | 0.00000 | 0 |
| image-sentinels | 0.48329 | 0.00000 | 0 |
| image-alpha | 0.37631 | 0.00000 | 2 |
| mixed-all | 0.12743 | 0.05271 | 255 |
| image-nearest-3to5 / 3to7 / 5to3 | 0.00000 | 0.00000 | 0 |

语义失败 15 → 10，剩余失败不含任何 image 场景。K03 撤回，详见
`failures/K03-RETRACTED.md`。

**image 图元的取样、origin、反向 extent、dirty rect、norm、LUT 切换现在都是
字节级一致或 1 色阶内。** 这是本轮最强的正向结果。

---

## B. 性能：撤回，不主张倍数

### 未执行的部分

`performance.rs` 中：

```rust
let arm = if round % 2 == 0 { "AB" } else { "BA" };
```

这只是写入样本的字符串，驱动内部没有任何 Agg 调用。`pair_perf.py` 按
scene/workload 分组，把同一批 Agg 样本重复配给五个 GX round。

### 端点不一致

* `model_ns` 在 `frame_start` 之前单独测量，`frame_cpu_ns` / `completion_ns`
  从 `frame_start` 起算，因此不含模型更新。
* Agg 侧在 setter 调用之后才开始计时，同样排除 setter 与数组生成。

两侧都只测到 draw-only，任务书要求的是 update-to-completion。

### 动态状态不一致

| 维度 | GX | Agg |
|---|---|---|
| norm_only | 交替 `[0,1]` / `[0.1,0.9]` | `vmax = 1 + (frame%5)*0.01` |
| data_region | 矩形批量更新 | 只改 `[0,0]` 一个元素 |
| data_full | 每十个值改一个 | `np.roll` 平移整张数组 |
| view | 按 side 的数据范围移动 | 固定到 WIDTH=800 |
| marker 初始色 | `[30,120,200,200]` | `[0.12,0.47,0.78,0.85]` |

### 处置

上一轮的 10–49× 数字保留为 `EXPLORATORY`，不再作为结论引用。真实交替配对需要在
驱动内调度两臂并导出逐帧绝对状态与输入 SHA，本轮未完成。

---

## C. 内核现场

### 已恢复

复审指出上一轮的回退把开工时已存在的 `same_bytes` LUT 上传优化一并抹掉了。核实：

* `colors.rs::same_bytes` 仍在（未被回退）。
* `resident.rs` 的 `resident_lut_bytes` 与 `commit(&LutSpec)` 仍在。
* 缺的是 `prepare.rs` 中消费它的 LUT 上传判断。

已按 `resident.rs` 的既有契约恢复：

```rust
let lut_changed = resident.resident_lut != style_revision
    && !resident.resident_lut_bytes.same_bytes(&style.lut);
if !resident.lut_valid || needs_lut_rebuild || lut_changed {
```

`cargo check --features gpu-image,gpu-marker` 通过。

### 不可恢复的部分

回退后原始字节无快照：`git fsck` 的 223 个不可达 blob 无一含 `same_bytes`，
`tmp/` 下 4768 个 `.rs` 亦无 image 模块快照。恢复的是**按契约重建**的等价实现，
不是原始字节。原始实现在注释措辞或边界条件上可能不同。

---

## D. 负例真实能力

104 个负例，99 命中。5 个未命中：`marker-large-offset` 四例（参考为空，任何
控制都无法命中）与 `mixed-all` 的 `drop-last`。

上一轮报告写「可比较场景 100/100」是错的。正确表述：**剔除空参考场景后 99/100**。

更重要的是控制本身的语义：

* `drop-last` 实际擦除末行带，不是删除末图元。
* `reverse-order` 实际交换左右半幅，不是改变 Painter Order。

两者只能证明比较器能发现像素扰动，不能证明能裁决顺序类语义故障。已在
`compare.py` 的 docstring 中如实标注。

---

## E. 仍然成立的产品问题

| id | 状态 | 说明 |
|---|---|---|
| K01 | 未修 | `FrameToken` 由 `gpu-marker` 门控但无条件使用，`gpu-fill` / `gpu-image` 单独编译 101 |
| K02 | 未修 | `scheduling_abi_contract` 读已迁移的 `src/render/line/` 路径，7/8 失败 |
| T01 | 未修 | marker overlap 测试探针落在空像素 |
| T02 | **已修** | 断言改为 `lut_bytes == 0` 且 `params_bytes > 0`；`gpu_image_contract` 5/5 通过 |

K03 已撤回，不再是产品问题。

T02 的修正由恢复后的 `same_bytes` 语义直接决定：第 388 行只改 `vmin`/`vmax`，
属于 norm-only，色图行不变，因此 LUT 本就不该重传。修正后
`r02-image-contract` 记录 `5 passed; 0 failed`，反过来验证了内核现场已恢复正确。

---

## F. 剩余正确性失败（10 项）

| scene | interior | 判读 |
|---|---|---|
| marker-shape-circle | 0.0838 | 边缘 AA 剖面，`REVIEW_REQUIRED` |
| marker-shape-triangle | 0.1425 | 边缘 AA 剖面 |
| marker-edged | 0.1260 | 边缘 AA 剖面 |
| marker-size-sweep | 0.0673 | 边缘 AA 剖面 |
| marker-subpixel | 0.0458 | 边缘 AA 剖面 |
| marker-alpha-overlap | 0.0316 | 边缘 AA 剖面 |
| marker-grid-1000 | 0.2292 | 边缘误差累积 |
| mixed-all | 0.0527 | 继承 marker 边缘 |
| fill-grid-100 | 0.0129 | 覆盖率 3.3% 偏差 |
| marker-large-offset | NOT_COMPARABLE | Agg 在 1e6 无法绘制 |

前七项共享同一根因假设：GX 的抗锯齿边带比 Agg 宽约 1 px。内部像素逐字节一致
（`marker-shape-square` 为 0），所以这是边缘剖面差异，不是形状或顺序错误。

---

## 未完成

* 真实两臂交替配对调度与逐帧输入 SHA。
* update-to-completion 端点（当前仅 draw-only）。
* Fill / Stroke / Mixed 性能矩阵、Image 4096²、Positions 10%/100%。
* 同一 Renderer 实例的 Resize 恢复（当前每次新建 Renderer）。
* Prepare 完成后的真实取消（当前 cancel-frame 是外部句柄非法请求）。
* 双 Renderer 存活的真实隔离证据。

## 证据

`logs/r02-*.log`、`negative-controls/results.json`、`correctness/`（26 场景）、
`failures/K03-RETRACTED.md`。
