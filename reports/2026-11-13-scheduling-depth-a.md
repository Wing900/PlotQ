# 工兵A：深度去重单 Render Pass 透明直绘（实验报告）

- 角色：工兵A（实验与自有证据）
- 基线：`be8e23574f258230c84a8d76033fe5fa893d27a4` 归档，zip sha256 `6801b36e32019b636ce63673bc19682c682264ef8b41e7f64c2a14ab6eb340fc`
- 基线校验：解压后 629 文件全部匹配（629/0/0）；实验改动后 625 匹配、4 个预期修改文件不匹配、0 缺失；另有 3 个新增源文件不在 manifest 中
- 时间盒：开始 2026-11-13 16:08:10，绝对截止 17:38；规模采集在 16:20 前完成，收尾工作在截止前完成
- 环境：Windows / Intel Iris Xe / Dx12 / 驱动 31.0.101.4502 / IntegratedGpu（`driver_info` 为空字符串，适配器未提供）；rustc 1.99.1；wgpu 30.0.1；matplotlib 3.11.2（Agg 参考）
- 证据目录：`output/2026-11-13/161512-scheduling-depth-a/`
- 状态：实验自查完成，未独立验证，不宣称上线或正式 PASS；C 的独立 oracle 未运行

## 1. 结论

1. **同 Artist 重叠 sample 只混合一次：支持。** 同一 slot 的所有 segment/join/cap/curve primitive 共享同一深度，`Less` + depth write 让首个 primitive 拥有该 sample；重复覆盖、部分 mask union、self-cross 均只产生一次 alpha 混合。9 个 sample-mask 微场景全部落在 ±3 容差内。
2. **一个 render pass 内混合多个 Artist：支持。** 每帧 1 个 color pass、1 次 resolve、1 次 submit；N=5000 时 10000 次 draw、5000 个 slot、z 范围 0.9237..0.99998，逐 sample 按画家顺序 Source-over。微场景验证了同 mask、异 mask、反向顺序与 alpha 0/1。
3. **负例可识别：支持。** `LessEqual`、关闭 depth write、rank 碰撞、跨 Artist 顺序反转 4 个 mutation 全部被比较器判 FAIL，正常路径全 PASS。
4. **相对现有透明路径的规模收益：显著。** Short 场景 N=500 快 63.4×、N=2000 快 69.3×；N=5000 旧路径直接拒绝（`composite plan exceeds 4096 artists`），深度路径 33.8 ms 完成。LongSin 128 点 N=500 快 6.3×、N=2000 快 33.4×、N=5000 同样从拒绝变 73.5 ms。同输入同画质同完成端点下，深度路径也快于 Agg 3.0×–13.9×（见第 4 节）。
5. **与旧路径的像素差异需要分类描述。** 稀疏场景（Short N=500）只差 60/307200 像素（0.02%）；密集重叠场景差异来自两条既有语义差：逐层 unorm8 舍入累积，以及旧路径"per-Artist coverage 先 resolve 再逐层 blend"与深度路径"逐 sample 直接 blend"的覆盖语义差。两者在完全覆盖像素一致，在密集亚像素重叠处可差到 68–111/255（0.3% 像素超 30）。这一差异是实验要暴露的语义边界，不包装成完全等价。

## 2. 实现与隔离

- 全部实验改动只在 `tmp/render-scheduling-experiments/depth-a/source/` 副本；产品目录只读。
- 新增/修改文件：
  - `src-core/gx-engine/Cargo.toml`：`experimental-depth = ["experimental-composite"]`
  - `render/line/depth.rs`：四类管线（segment/join/disc_cap/disc_join），`Depth32Float`、`Less`、write=true、`alpha_to_coverage_enabled=false`、预乘 Source-over
  - `render/line/depth_fs.wgsl`：复用产品 `Uniforms` 布局（64 B），把 uniform 线性色转回 sRGB 编码域后乘 alpha
  - `render/line/renderer.rs`：`create_depth_stages`、`encode_slot_depth`；深度经 viewport depth range 传入（`set_viewport(0,0,w,h,depth,depth)`），顶点保持 `z=0,w=1`，描边数学零改动
  - `render/depth/mod.rs`：MSAA4 `Rgba8Unorm` 颜色 + MSAA4 `Depth32Float` + 单采样 resolve；`z = 1 - (rank+1)/65536`；先 `prepare_frame_experimental`、再 compute 展开、然后单 render pass 逐 slot 编码、一次 submit
  - 驱动 `tmp/render-scheduling-experiments/depth-a/proto/`（micro/geometry/scale/env，约 700 行）
- 保留 per-Artist 资源与多个有序 draw，不引入 arena，不追求单 draw，不重排 pipeline：对比变量只有透明执行路线本身。
- 支持边界与拒绝清单见 `tmp/render-scheduling-experiments/contract/a-interface.md`。

## 3. 语义验证

### 3.1 sample-mask 微场景（16×16，探针像素，容差 ±3）

| case | observed RGBA | expected RGBA | 结论 |
|---|---|---|---|
| repeat_1111 | 254,127,127,255 | 255,128,128,255 | PASS：同 Artist 只混一次 |
| union_top_left | 254,159,159,255 | 255,159,159,255 | PASS：部分 mask union 只混一次 |
| two_artists_1111_red_blue | 127,63,190,255 | 128,64,192,255 | PASS：两层各混一次 |
| two_artists_disjoint | 190,127,190,255 | 191,128,191,255 | PASS |
| same_mask_red_then_blue | 127,63,190,255 | 128,64,192,255 | PASS：顺序正确 |
| same_mask_blue_then_red | 190,63,127,255 | 191,64,128,255 | PASS：顺序正确 |
| alpha_zero | 255,255,255,255 | 255,255,255,255 | PASS |
| alpha_one | 255,0,0,255 | 255,0,0,255 | PASS |
| empty | 255,255,255,255 | 255,255,255,255 | PASS |

### 3.2 负例识别（比较器必须报 FAIL）

| mutation | FAIL 的 case | 关键观测 |
|---|---|---|
| `less-equal` | repeat_1111、union_top_left | repeat_1111 变 254,31,31（同一 sample 被混合多次） |
| `no-depth-write` | repeat_1111、union_top_left | 同上 |
| `rank-collision`（所有 slot 固定深度 0.5） | two_artists_1111_red_blue、same_mask_red_then_blue、same_mask_blue_then_red | 后一个 Artist 被遮挡：红蓝 case 退化为 254,127,127 |
| `reverse-order`（画家顺序反转） | 同上三个 | 红蓝结果互换：红→蓝变 190,63,127，蓝→红变 127,63,190 |

`micro-check.json`：`verdict=PASS`，`mutation_detected` 四项全 true。这是开发自查，独立 oracle 仍归 C。

### 3.3 几何与动态

| 场景 | 结果 |
|---|---|
| self_cross（64×64 十字） | 中心 `[254,127,127]` == 臂 `[254,127,127]`，交叠处未加深 |
| round caps/joins | 1 slot、4 draws，图像见 `visualization/round_caps_joins.png` |
| curve closed（MoveTo/LineTo/CubicTo/ClosePath） | 1 slot、2 curve draws，闭合缝无重复混合 |
| 动态 data update | 探针 `[229,127,229]` → `[235,159,235]`，`changed=true` |
| 空帧 | 白色背景，无 draw |

## 4. 规模 A/B

同输入、同 640×480、2 pt、Butt/Bevel、8 色板 alpha 0.5、3 帧预热；p50/p95 为整帧 wall time（含 submit 与 wait 完成）。旧路径与 Agg 用相同场景公式。原始样本全部保留在对应 JSON。

### Short（每线 2 点）

| N | depth p50/p95 (ms) | 旧 composite p50/p95 | Agg p50/p95 | vs 旧 | vs Agg |
|---|---|---|---|---|---|
| 500 | 2.247 / 5.115（10 次） | 142.508 / 147.148（5 次） | 14.224 / 15.720（5 次） | 63.4× | 6.33× |
| 2000 | 20.144 / 25.069（10 次） | 1396.039 / 1468.884（5 次） | 60.357 / 65.255（5 次） | 69.3× | 3.00× |
| 5000 | 33.776 / 34.788（10 次） | 拒绝：`exceeds 4096 artists` | 138.071 / 145.621（5 次） | 旧路径不可比 | 4.09× |

### LongSin（每线 128 点，500 条曲线覆盖全幅）

| N | depth p50/p95 (ms) | 旧 composite p50/p95 | Agg p50/p95 | vs 旧 | vs Agg |
|---|---|---|---|---|---|
| 500 | 24.425 / 29.808（10 次） | 152.957 / 153.536（3 次） | 102.322 / 107.540（5 次） | 6.26× | 4.19× |
| 2000 | 41.443 / 42.304（5 次） | 1383.585 / 1592.223（3 次） | 408.172 / 416.636（5 次） | 33.4× | 9.85× |
| 5000 | 73.548 / 75.100（3 次） | 拒绝：`exceeds 4096 artists` | 1020.824 / 1118.679（5 次） | 旧路径不可比 | 13.88× |

旧路径被拒绝的两格保留 error 字段与空样本，不以 0 ms 充当样本。

### 4.1 每帧计数（depth 路径）

| N / points | color passes | resolves | submits | line draws | slots drawn/total | z 范围 |
|---|---|---|---|---|---|---|
| 500 / 2 | 1 | 1 | 1 | 1000 | 500/500 | 0.9924..0.99998 |
| 2000 / 2 | 1 | 1 | 1 | 4000 | 2000/2000 | 0.9695..0.99998 |
| 5000 / 2 | 1 | 1 | 1 | 10000 | 5000/5000 | 0.9237..0.99998 |
| 500 / 128 | 1 | 1 | 1 | 1000 | 500/500 | 0.9924..0.99998 |
| 2000 / 128 | 1 | 1 | 1 | 4000 | 2000/2000 | 0.9695..0.99998 |
| 5000 / 128 | 1 | 1 | 1 | 10000 | 5000/5000 | 0.9237..0.99998 |

render pass 之前有产品既有的 compute 展开（`encode_compute_tracked`），它不计入 `DepthFrameReport` 的 color pass 计数。每帧固定 2 个管线 draw/Artist（segment + join；2 点线的 join 只产生退化三角形），round cap 场景为 4 draws。

### 4.2 像素差（depth vs 旧 composite，RGB 最大通道差）

| 场景 | 平均差 | 最大差 | >±3 像素 | >10 像素 | >30 像素 |
|---|---|---|---|---|---|
| Short 500 | 0.097 | 8 | 60 / 307200（0.02%） | 0 | 0 |
| Short 2000 | 1.474 | 15 | 62150（20.2%） | 29253（9.52%） | 0 |
| LongSin 500 | 2.043 | 68 | 103520（33.7%） | 11667（3.80%） | 880（0.29%） |
| LongSin 2000 | 2.273 | 111 | 119788（39.0%） | 9657（3.14%） | 978（0.32%） |

归因（正例描述）：

- **完全覆盖像素完全一致。** Short 的线落在像素中心行，主体像素覆盖 1.0；差异全部来自多层 0.5 alpha 的逐层 unorm8 舍入，随重叠层数累积（N=2000 时每行约 4 条线重叠，最大 15）。
- **部分覆盖像素存在确定的覆盖语义差。** 旧路径为每个 Artist 先渲染 R8Unorm MSAA4 coverage、resolve 成 `k/4`，再在单采样场景上逐 Artist Source-over；深度路径在 MSAA4 颜色目标内逐 sample 做 Source-over 后一次 resolve。单 Artist 时两者数学等价；多个 Artist 在同一像素的不同 sample 上重叠时，旧路径按像素合并 coverage，深度路径按 sample 保留画家顺序。密集 500 曲线峰值行的最大差 68（alpha 0.5）与 111（alpha 1.0 诊断）即来自此。
- **alpha=1 诊断。** LongSin 500/128 在 alpha=1.0 下两路径非白像素数完全相同（208460），几何一致；像素差 mean 12.3、max 111、51% 超 ±3，40% 像素完全相等。差异与 alpha 取值无关，来源是覆盖合并语义；颜色与几何在两路径一致。
- **与 Agg 的差异更大（mean 11–12），主要来自描边宽度语义**：Agg 2 pt @100 dpi 约 2.78 px，实验驱动 2 px；两者只做性能与语义对照，不做逐像素等价声明。

## 5. 资源

- 常驻目标（640×480）：MSAA4 颜色 4,915,200 B + MSAA4 深度 4,915,200 B + 单采样 resolve 1,228,800 B = 11,059,200 B ≈ 10.55 MiB；另有读回 staging（行对齐 256 B，约 1.23 MiB，仅显式 readback 时创建）。
- 每帧上传：产品既有的静态展开 compute 路径，未做 arena；未测 RSS。
- 未测：CPU submit 与 wait 的分离计时（当前 p50/p95 是含 wait 的整帧 wall time）、显存峰值、多帧驻留增长。

## 6. 支持范围与拒绝（不得静默忽略）

支持：整帧单一不透明背景；每 Artist 恒定颜色/alpha；实线折线与 `Path2D` 曲线（ClosePath、Butt/Square/Round cap、Miter/Bevel/Round join）；每 slot 一个 Artist、slot 内 primitive 连续；空 clip 跳过。

显式拒绝：Dash（无深度 dash 管线，返回 `InvalidConfiguration("dash coverage pipeline")`）；渐变/纹理透明/逐点颜色；analytic AA / alpha-to-coverage；真三维深度；背景 alpha < 255；rank ≥ 65536；未知 geometry；新旧路径混用整帧。

未测项：Dash 专项、渐变、clip 专项图像、取消/重试、resize、规模级 data-update、LongSin 的逐帧数据更新循环。

## 7. 复现

```text
# 构建（副本内，独立 target-dir）
cargo build --release --manifest-path tmp/render-scheduling-experiments/depth-a/proto/Cargo.toml \
  --target-dir output/build/render-scheduling/depth-a --offline

BIN=output/build/render-scheduling/depth-a/release/gx-depth-a.exe
EV=output/2026-11-13/161512-scheduling-depth-a

$BIN micro --out $EV                      # 9 个微场景（另加 --mutate 生成 4 个负例）
$BIN geometry --out $EV
$BIN scale --mode depth --n 500  --points 2   --reps 10 --out $EV
$BIN scale --mode old   --n 500  --points 2   --reps 5  --out $EV
# LongSin / 5000 同理；Agg 参考：
.venv-baseline/Scripts/python.exe tmp/render-scheduling-experiments/depth-a/analysis/agg_reference.py \
  --n 500 --points 2 --reps 5 --out $EV
# 汇总与可视化：
.venv-baseline/Scripts/python.exe tmp/render-scheduling-experiments/depth-a/analysis/analyze.py $EV
```

自交正确性最小复现：`$BIN geometry --out <dir>`，检查 `geometry.json` 的 `self_cross.center_equals_arm=true`，以及 `visualization/self_cross.png`。

## 8. 证据与哈希

- 证据目录：`output/2026-11-13/161512-scheduling-depth-a/`
  - `micro-*.json`、`micro-check.json`、`geometry.json`
  - `scale-n*-p*.json`、`old-n*-p*.json`、`agg-n*-p*.json`、`scale-summary.csv`、`scale-compare.json`
  - `micro-raw/`、`geometry-raw/`、`scale-raw/`（原始 RGBA + meta）
  - `visualization/`（PNG、diff、`index.html`）
  - `diag-a100/`（alpha=1 覆盖语义诊断）
  - `source-snapshot/`（proto、analysis、contract、引擎改动 7 文件）
  - `source-snapshot/SHA256SUMS.txt`（含 `bin/gx-depth-a.exe` 哈希）
  - `manifest-verify.txt`（625 OK / 4 预期修改 / 0 缺失）
- 可执行：`output/build/render-scheduling/depth-a/release/gx-depth-a.exe`
- 基线副本：`tmp/render-scheduling-experiments/depth-a/source/`

## 9. 给主代理与 C

- 实验语义闭环成立，规模收益成立；建议 C 按 `contract/a-interface.md` 独立重建 sample-mask oracle 与负例，并独立复测至少一组 N=5000。
- 产品化前必须决定覆盖语义：逐 sample 画家顺序（本实验）与现有 per-Artist coverage 合成（旧路径、Agg 结构）在密集亚像素重叠处结果不同。若目标是与 Agg 像素级对齐，深度路径需要额外定义 coverage 合成规则；若接受更细的 sample 语义，则应把它写进验收口径并给出图像基线。
- 未测项（Dash、clip、resize、cancel/retry、规模级 data-update、RSS/显存、submit/wait 分离）在进入产品阶段前需要补齐。
