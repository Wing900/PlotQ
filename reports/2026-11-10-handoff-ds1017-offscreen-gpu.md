# 交接：ds1017 真实 GPU 离屏实线

日期：2026-11-10。执行：ds1017（`OL/deepseek-v4.1-flash:1017`）。结果：**partial（P0 实现证据成立；图像验收仍 REVIEW_REQUIRED）**。

## 0. 时间盒与状态

| 项 | 值 |
|---|---|
| 实际开始 | 2026-11-10T12:59:21Z |
| 原 90 分钟截止 | 2026-11-10T14:29:21Z |
| 用户缩短后硬截止 | 2026-11-10T13:20:00Z |
| 本次收工 | 2026-11-10T13:07:25Z |
| P0 | 实现完成，四场景真实 GPU 输出与官方对照已生成 |
| P1 Python 更新边界探针 | **已运行诊断**（官方 Line2D 实测 + ADR-002；GX 绑定 NOT_RUN） |
| P2 文字度量探针 | **已运行诊断**（ttf-parser vs 官方 FreeType/Agg + ADR-003；字形管线 NOT_RUN） |
| 正式测试 | NOT_RUN（未获授权，未执行 cargo test/pytest） |

## 1. 本轮改动

新增：

- `src-core/gx-engine/src/render/mod.rs`：产品离屏 renderer（feature `gpu` 门控）。
- `src-core/gx-engine/src/render/stroke.wgsl`：顶点已映射到 NDC 的实线 shader。
- `experiments/2026-11-10-gpu-offscreen/`：调用产品 renderer 的 GPU 候选生成器；四份 `input.json` 从 `204816-stroke-diagnostic` 逐字节复制，保证同份输入与哈希。另有 `analyze.py` 做边界带归因。
- `experiments/2026-11-10-python-boundary/probe.py`：P1 官方 Line2D 边界实测。
- `experiments/2026-11-10-text-metrics/{official.py,src/main.rs}`：P2 ttf-parser vs 官方度量对照。
- `reports/2026-11-10-adr-002-python-update-boundary.md`、`reports/2026-11-10-adr-003-text-metrics.md`。

修改：

- `src-core/gx-engine/Cargo.toml`：新增 `gpu` feature；`wgpu = "=30.0.1"`（features `std, dx12, wgsl`）与 `pollster = "=0.4.0"` 设为 optional。
- `src-core/gx-engine/src/lib.rs`：`#[cfg(feature = "gpu")] pub mod render;`，默认构建仍无设备依赖。
- 根 `Cargo.toml`：加入 gpu 与 text-metrics experiment member。`Cargo.lock` 由 `cargo build --workspace --locked` 验证一致。

未修改：官方只读 clone、tests/ 源码、既有实验算法与四场景定义。GX 无 Git 元数据，不伪造 commit/dirty。

## 2. 产品 renderer 契约

- 公开类型：`OffscreenRenderer`、`RenderOptions`、`Antialiasing`、`RendererInfo`、`RenderImage`、`RenderError`；不暴露 wgpu 类型。
- 映射：mesh 为左下原点显示像素；CPU 显式映射 `x_ndc=2x/width-1`、`y_ndc=2y/height-1`，完整 viewport；纹理/读回行 0 为顶行，PNG 按行序写出。
- 颜色：sRGB8 配置，转换到线性后写入 `Rgba8UnormSrgb`；仅接受 alpha=255，否则 `UnsupportedTransparency`。
- AA：请求 `Msaa4` 前查询该格式 `MULTISAMPLE_X4` 与 `MULTISAMPLE_RESOLVE`；不满足直接 `UnsupportedAntialiasing`，无静默降级。本次实际 sample_count=4，GPU resolve。
- 生命周期：device/queue/pipeline/固定尺寸纹理随 renderer 复用；`draw` 上传并提交，不等待、不读回；`readback` 是独立显式入口（256 字节行对齐、map/unmap、10 s 超时）。
- 资源：顶点/索引 buffer 容量与有效长度分开；按需增长并检查 `max_buffer_size`；绘制前校验索引 < 顶点数、坐标有限。
- 支持范围：开放实线、butt/miter、白底不透明黑线、固定画布；明确不支持透明/自交 coverage、clip、dash、marker、轴、文字。

## 3. 实际命令与结果（均退出 0）

证据目录：`output/2026-11-10/210214-ds1017-gpu/`（`run.json`、`raw/`、四 case 子目录）。

```text
cargo build -p gx-gpu-offscreen
gx-gpu-offscreen.exe generate output/2026-11-10/210214-ds1017-gpu output/2026-11-10/204816-stroke-diagnostic
.venv-baseline/Scripts/python.exe -I experiments/2026-11-10-stroke-comparison/baseline.py output/2026-11-10/210214-ds1017-gpu
gx-stroke-comparison.exe compare output/2026-11-10/210214-ds1017-gpu
cargo fmt --all -- --check
cargo clippy -p matplotlib-gx-core --lib --features gpu --locked -- -D warnings
cargo clippy -p gx-gpu-offscreen --bin gx-gpu-offscreen --locked -- -D warnings
cargo build -p matplotlib-gx-core
cargo build -p matplotlib-gx-core --features gpu --locked
```

实际 GPU 身份（`gpu-render.json` / `manifest.json`）：

- adapter `Intel(R) Iris(R) Xe Graphics`，`DeviceType::IntegratedGpu`，backend `Dx12`，wgpu 30.0.1。
- 格式 `Rgba8UnormSrgb`，sample_count 4，AA `msaa4-gpu-resolve`。
- 拒绝软件 adapter；未使用 CPU 光栅替代 GPU 像素；tiny-skia 仅用于 PNG 编码（不透明字节）。

## 4. 四场景 GPU 对照（官方 Matplotlib 3.11.2 / Agg）

指标由既有 Rust comparator 计算；未对齐、未裁边、未缩放；输入与图像 SHA-256 身份 `MATCH`；SSIM `NOT_IMPLEMENTED`；全部 `REVIEW_REQUIRED`。

| case | 顶点/三角 | 全图 MAE | RMSE | 变化像素 | 最大差 | 前景 ref/cand | 前景 bbox ref=cand |
|---|---:|---:|---:|---:|---:|---:|---|
| horizontal | 4/2 | 0.043333 | 0.750555 | 0.3333% | 13 | 5120/5120 | [64,235,576,245] |
| right-angle | 6/4 | 0.040602 | 0.726379 | 0.3125% | 13 | 4800/4799 | [128,96,325,389] |
| nan-break | 8/4 | 0.032500 | 0.650000 | 0.2500% | 13 | 3840/3840 | [64,91,576,389] |
| large-offset | 6/4 | 0.159941 | 2.952607 | 0.4714% | 93 | 2885/2643 | [78,117,561,302] |

预声明 ROI（在候选生成前写入 input.json）：

- `horizontal` 左/右端帽：MAE 0.507812，变化 3.906%，最大差 13，前景 200/200。
- `right-angle` miter 拐角：MAE 0.645625，变化 5.0%，最大差 13，前景 400/399。
- `nan-break` gap ROI：MAE 0，前景 0/0（无跨断点桥接）；两段端部各 MAE 0.406250。
- `large-offset` 精度敏感 ROI：MAE 0.452664，RMSE 4.9672，最大差 93，前景 2885/2643。

证据：每 case 的 `input.json`、`reference.png`、`candidate.png`、`diff.png`、`heatmap-x8.png`、`metrics.json`、`baseline-identity.json`、`mesh.json`（GPU 记录）；汇总 `comparison.json`。

未解决差异：large-offset 最大差 93、前景像素少 242。补充边界带归因（`edge-analysis.json`）：965 个 RGB 最大差 >16 的像素**全部**落在任一方前景的 1px 边界带内，0 个落在边界外；bbox 一致、无跨 NaN 桥接。支持“边缘覆盖/AA 差异”解释，仍不能证明与官方 Agg 等价。**不构成图像通过。**

## 5. 验收对照（A1–A6）

| ID | 状态 | 证据 |
|---|---|---|
| A1 模块 | **MET** | render 与 experiments 分离；核心默认构建无 Python/wgpu 依赖；`cargo build -p matplotlib-gx-core`、`cargo build --features gpu --locked`、`cargo fmt --check`、两条严格 clippy 均退出 0；接口/单位/错误/范围见 rustdoc |
| A2 真实 GPU | **MET** | 四张 `candidate.png` 由 Intel Iris Xe DX12 硬件 render pass + 显式 readback 产生；adapter/format/samples/源码/输入哈希见 run 目录 |
| A3 四场景 | **MET** | 四场景 GPU 候选 + 官方 Agg 参考；输入/图像身份 MATCH；索引合法性由 renderer 校验；NaN gap ROI 全 0；端点/拐角/大偏移有独立 ROI 与原图 |
| A4 图像结果 | **REVIEW_REQUIRED** | 差图/热图/全图+ROI 指标齐全；SSIM `NOT_IMPLEMENTED`；无冻结阈值与负例校准，未自行批准 Baseline。large-offset 强差像素全部位于 1px 边界带（`edge-analysis.json`） |
| A5 资源 | **MET（有未验证项）** | draw/readback 分离；device/pipeline 复用；容量与长度分离、对齐/超时/错误路径有实现与说明。未验证：buffer 扩容分支、设备丢失、超时注入、空 mesh 路径 |
| A6 可接续 | **MET** | 修改文件、命令、退出码、源码/lock 哈希、run_id、失败与 NOT_RUN 项、下一步齐备；无 Git 不伪造 commit；产物均在 output |

P0 结论：**partial**。A1/A2/A3/A5/A6 有实现与真实运行证据；A4 未通过正式图像验收。未把“程序跑完”写成“图像已验收”。

## 6. P1 / P2（已运行诊断）

### P1 Python 更新边界：probe executed / binding NOT_RUN

证据：`output/2026-11-10/210652-ds1017-p1-python/`（facts.json、raw 日志与源码快照）。ADR：[ADR-002](2026-11-10-adr-002-python-update-boundary.md)。

官方 Line2D 实测事实：

- `set_data` 经 `copy.copy` **复制**输入 ndarray；之后改输入不影响已存数据。
- `get_xdata(orig=True)` 返回内部 `_xorig` 本体；改它会改数据，但不置 invalid/stale。
- `plot` 自动缩放阶段已 recache；绘制后经 Getter 原地修改 `_xorig` **不进入画面**，`recache_always()` 后才可见。`get_xdata(orig=False)` 返回独立缓存数组。
- 无公开 Revision/版本号；只有 `stale` 布尔。样式 Setter 只置 stale。

结论：GX 必须使用显式 `commit -> Revision`，Getter 返回 `(Revision, 快照)`，禁止返回可写内部数组；原地修改无法自动可靠识别，首期要求显式 recommit，可选指纹必须显式开启并计入 O(N) 成本。未创建 gx-python、未安装 maturin、未验证 GIL/借用。

### P2 文字度量：diagnostic run / glyph pipeline NOT_RUN

证据：`output/2026-11-10/210553-ds1017-p2-text/{official.json,comparison.json}`。ADR：[ADR-003](2026-11-10-adr-003-text-metrics.md)。

- 依赖 `ttf-parser 0.25.1`（MIT OR Apache-2.0，独立探针 crate，未进核心）。
- 字体：官方 wheel `DejaVuSans.ttf`，SHA-256 `3fdf69ca…d22`；12 pt、100 DPI；FreeType 2.14.3、Raqm 0.10.5、`text.hinting="default"`。
- 纯 advance 求和与 FreeType `NO_HINTING` 多数样本差 ≤0.016 px；`AV` 差 −1.05 px，因为官方 `set_text` 走 Raqm 整形（kerning）。
- Agg 实际宽度比纯 advance 大 +0.13…+1.14 px（native hinting + shaping）。

结论：度量可复用 ttf-parser，但要与官方对齐必须补 shaping（如 rustybuzz）并锁定字体/字号/DPI/hinting；字形栅格与 baseline 是独立未验证层。

## 7. 未运行与已知限制

- `cargo test` / `pytest` / 正式回归：未获授权，NOT_RUN。
- 性能：NOT_MEASURED；无 CPU/GPU 加速声明。
- 透明自交、clip、dash、marker、轴、刻度、文字：范围内显式不支持。
- MSAA 仅验证 4x 本机可用；其他格式/设备未验证。
- 官方参考为 wheel Matplotlib 3.11.2 / Agg，不是 `../matplotlib/` 本地构建。

## 8. 下一次最小动作

1. 用户授权后运行已编写的 19 个正式回归（`cargo test`），并校准首次图像阈值/负例；不得由执行者自行批准 Baseline。
2. 按 ADR-002 实现最小 `gx-python` 显式 commit/Revision 探针（maturin），用同一组场景验证 Getter 快照与原地修改边界。
3. 按 ADR-003 增加 shaping（rustybuzz）并锁定字体，补一组文字包围盒/基线对照；字形栅格另立任务。
4. large-offset 已确认强差只在 1px 边界带；是否接受该 AA 差异仍需用户/审核阈值决定。
