# Raw MSAA Resolve Contract

日期：2026-11-15
范围：A 修正任务，颜色契约核验
状态：完成，结论推翻上一轮 A 报告的「Resolve 除以 alpha」

## 1. 判定

**Resolve 是逐通道平均，不做 alpha 除法。**

24 个用例全部符合「被覆盖样本的逐通道平均值」，误差不超过 1 字节量化。探针源码与原始字节见 `tmp/ordered-route-final/a/raw-resolve-probe/`。

因此产品的正确契约是**预乘存储**：

```text
Fragment: encoded * alpha
Blend:    PREMULTIPLIED_ALPHA_BLENDING (One / OneMinusSrcAlpha)
Resolve:  逐通道平均 -> 预乘存储
Export:   去预乘一次
```

这正是复审报告要求恢复的设计。

## 2. 探针

独立 crate，不依赖 `matplotlib-gx-core`。路径里没有 Stroke、Depth Route、Readback Export Helper、Demultiply、PNG 或 sRGB 转换。

- `tmp/ordered-route-final/a/raw-resolve-probe/Cargo.toml`
- `tmp/ordered-route-final/a/raw-resolve-probe/src/main.rs`
- `tmp/ordered-route-final/a/raw-resolve-probe/README.md`
- `tmp/ordered-route-final/a/raw-resolve-probe/output.txt`

方法：4×4 `Rgba8Unorm` MSAA4 + 单采样 Resolve，全屏三角形，Fragment 返回常量，`copy_texture_to_buffer` 直接读原始字节。

覆盖维度：7 组 Fragment 常量、4 档 Sample Mask、3 种 Blend、有无 Depth 附件、两种 Viewport depth range、1–3 次绘制。

## 3. 判定性证据

| 用例 | 片元 | Blend | 原始 RGBA | 逐通道平均预期 |
|---|---|---|---|---|
| `const-A all-samples` | `(0.5,0.25,0.125,0.25)` | REPLACE | `(128,64,32,64)` | `(128,64,32,64)` |
| `const-C all-samples` | `(1,0,0,0.5)` | REPLACE | `(255,0,0,128)` | `(255,0,0,128)` |
| `const-A straight-over` | `(0.5,0.25,0.125,0.25)` | straight | `(32,16,8,64)` | `(32,16,8,64)` |
| `premult-fs const-C` | `(0.5,0,0,0.5)` | premultiplied | `(128,0,0,128)` | `(128,0,0,128)` |
| `premult-fs distinct-channels` | `(0.25,0.5,0.75,0.5)` | premultiplied | `(64,128,191,128)` | `(64,128,191,128)` |
| `premult-fs distinct two-draws depth` | 同上，两次同深度 | premultiplied | `(64,128,191,128)` | 第二次被 `Less` 拒绝 |

`const-A all-samples` 是最直接的证据：`(0.5,0.25,0.125,0.25)` 存成 `(128,64,32,64)`，逐通道等于 `value * 255`，没有任何除法。

## 4. 上一轮误判的根因

上一轮 A 报告依据产品实验观察到 `(0.5,0.25,0.125,0.25)` 存成 `(255,255,128,64)`，推断 Resolve 除以平均 alpha。

真实原因在实验的 PNG 编码器，与 GPU 无关：

1. `tiny_skia::Pixmap` 把缓冲区当作**预乘**像素，`encode_png` 时**去预乘**。
2. 实验把 `readback_depth()` 的预乘字节直接交给 `Pixmap`，于是 `depth-stored.png` 存的是去预乘后的值。
3. `depth.png` 用的是 `readback_depth_straight()`，它已去预乘一次，再经 `Pixmap` 去预乘第二次，得到 `rgb/alpha` 放大。

`(0.5,0.25,0.125,0.25)` 的 RGB 经两次去预乘（每次除以 0.25 并钳制）就饱和成 `(255,255,255)`，alpha 保持 64。这与当时观测到的 `(255,255,128,64)` 一致。

产品代码本身从未做除法。诊断过程中直接打印 `readback_depth()` 的原始像素，在片元返回 `(0.1,0.2,0.3,0.5)` 时得到 `(25,51,76,128)`，即 `value*255`，逐字节正确。

## 5. 修正

### 5.1 实验编码器

`experiments/2026-11-15-ordered-final-a/src/util.rs` 的 `encode_png` 改用 `png` crate 直接写字节，绕过 `tiny-skia` 的预乘假设。`depth-stored.png` 现在与 `readback_depth()` 的原始字节逐字节一致。

`Cargo.toml` 增加 `png = "0.17"`。

### 5.2 产品契约恢复

产品回到预乘存储：

| 文件 | 状态 |
|---|---|
| `render/line/depth_fs.wgsl` | `return vec4(encoded * alpha, alpha)` |
| `render/line/instanced.wgsl` | `return vec4(encoded * alpha, alpha)` |
| `render/line/dash/depth_render.wgsl` | `return vec4(encoded * alpha, alpha)` |
| `render/line/depth.rs` | `PREMULTIPLIED_ALPHA_BLENDING` |
| `render/line/instanced/pipeline.rs` | `PREMULTIPLIED_ALPHA_BLENDING` |
| `render/line/dash/pipeline.rs` | `PREMULTIPLIED_ALPHA_BLENDING` |
| `render/depth/route.rs::encoded_clear` | 预乘清屏，alpha=0 时全零 |
| `render/depth/route.rs::readback_straight` | 单次去预乘 |
| `render/depth/targets.rs::demultiply_stored` | 保留，导出边界唯一去预乘点 |

### 5.3 透明背景

`select.rs` 接受任意背景 alpha，包括全透明。`encoded_clear` 在 `a == 0` 时清成 `(0,0,0,0)`，在 `a > 0` 时写预乘值。不透明背景与旧行为逐字节等价。

## 6. 验证

### 6.1 透明矩阵

`output/2026-11-15/ordered-final-a/alpha-matrix-verified/`

```text
scenes=10, transparent_scenes=9, scenes_with_partial_alpha=7,
invariant_failures=0, depth_composite_byte_identical=5
```

预乘不变量 10/10 成立，`max_round_trip_error = 0`。

| 场景 | depth vs composite 最大通道差 | 逐字节一致 |
|---|---:|---|
| alpha-empty-frame | 0 | 是 |
| alpha-opaque-baseline | 0 | 是 |
| alpha-half-background | 0 | 是 |
| alpha-two-artists-cross | 2 | 否 |
| alpha-self-overlap | 8 | 否 |
| alpha-dash | 8 | 否 |
| alpha-curve | 4 | 否 |
| alpha-round-cap | 4 | 否 |
| alpha-clip | 0 | 是 |
| alpha-full-opaque-artist | 0 | 是 |

### 6.2 对照 Agg

官方 Agg canvas 基线（`depth_vs_agg_canvas`）：

| 场景 | MAE | 硬失败 |
|---|---:|---|
| alpha-empty-frame | 0.000 | 否 |
| alpha-opaque-baseline | 0.401 | 否 |
| alpha-half-background | 230.708 | 是（比较器无法表达半透明背景，见下） |
| alpha-two-artists-cross | 1.554 | 否 |
| alpha-self-overlap | 0.709 | 否 |
| alpha-dash | 1.184 | 否 |
| alpha-curve | 0.792 | 否 |
| alpha-round-cap | 1.306 | 否 |
| alpha-clip | 无法比较（Agg 不能表达 display-pixel clip） | — |
| alpha-full-opaque-artist | 0.000 | 否 |

`alpha-half-background` 对 NumPy 合成 Oracle 的 MAE 是 0.136。Agg canvas 无法表达半透明背景，该行是已知比较器限制。

### 6.3 静态检查

```text
cargo build  --features gpu,experimental-depth,experimental-composite,gpu-text   -> 通过
cargo clippy 同 features --all-targets                                           -> 零警告
cargo fmt --check                                                                -> clean
cargo test   --lib                                                               -> 216 passed, 0 failed, 29 ignored
python -m py_compile tools/compare_alpha_rgba.py                                 -> 通过
```

## 7. 遗留

- `gpu-text` 现在是构建 `render/offscreen/depth.rs` 的必需 feature：B 新增的 `draw_frame_depth_with_text` 引用了 `crate::render::text::TextOverlay`，但没有按 feature 门控。A 不改 B 的文件，需要在集成时处理。
- 窗口 Surface 透明、Text/Present 消费契约由 B 负责。
- 性能闸门由 B 负责，单提交完成后重跑。

## 8. 复现

```text
# 探针
cargo build --release --manifest-path tmp/ordered-route-final/a/raw-resolve-probe/Cargo.toml \
  --target-dir output/build/raw-resolve-probe
output/build/raw-resolve-probe/release/raw-resolve-probe.exe

# 产品
cargo build --release --manifest-path src-core/plotq-core/Cargo.toml \
  --features gpu,experimental-depth,experimental-composite,gpu-text \
  --target-dir output/build/ordered-final

# 透明矩阵
cargo build --release --manifest-path experiments/2026-11-15-ordered-final-a/Cargo.toml \
  --target-dir output/build/ordered-final
output/build/ordered-final/release/ordered-final-alpha.exe \
  experiments/2026-11-15-ordered-final-a/scenes/alpha-matrix.json \
  output/2026-11-15/ordered-final-a/alpha-matrix-verified \
  --source-commit local

.venv-baseline/Scripts/python.exe \
  experiments/2026-11-15-ordered-final-a/tools/compare_alpha_rgba.py \
  output/2026-11-15/ordered-final-a/alpha-matrix-verified/manifest.json \
  experiments/2026-11-15-ordered-final-a/scenes/alpha-matrix.json \
  --out output/2026-11-15/ordered-final-a/alpha-matrix-verified/metrics.json
```
