# GPU Bezier 曲线描边（C03 下一项）实现报告

状态：实现完成；图像与性能为 `REVIEW_REQUIRED`（阈值未冻结），资源 runner 为 `NOT_RUN`。
未 commit、未 push。

## 1. 交付范围

- 支持 `MoveTo`、`LineTo`、`QuadTo`（CURVE3）、`CubicTo`（CURVE4）与多个开放子路径。
- 复用既有线宽、颜色、Cap/Join、GPU 上屏与离屏路径；实线与 Dash 的快路径不变。
- 本轮限定：2D 线性变换、opaque、MSAA4。
- `ClosePath`、填充、裁剪、透明度不实现；曲线与 Dash 组合以
  `LineError::Unsupported { feature: "dash curve path" }` 明确拒绝。

## 2. 算法来源

| 来源 | 使用部分 | 位置 | 许可证 |
|---|---|---|---|
| Agg 2.4（Matplotlib 3.11.2 vendored） | `curve4_div` 的平坦度判定与折返/共线分类 | `extern/agg24-svn/src/agg_curves.cpp`：`curve4_div::init` L375、`recursive_bezier` L390–L599、`bezier` L602 | `extern/agg24-svn/src/copying`（permissive，Copyright (C) 2002-2005 Maxim Shemanarev） |
| Matplotlib 3.11.2 `d3ca9172e392048ec242b90e8423e88d1a3000b2` | 二次转三次公式、Path 语义 | `src/_path.h`、`lib/matplotlib/path.py` | Matplotlib/PSF |
| kurbo / Vello | 仅 0.25 px 容差的工程依据（AA 下推荐 1/4 px） | 文档 | 不采用其 ESPC、稀疏条带或整套后端 |

GX 自己设计、并非移植的部分：count → exclusive scan → emit → indirect args 的四段 compute 结构、run-id 输出、失败关闭的 indirect 发布、CPU 端每命令叶子上限估计。`flatten.wgsl` 与 Agg 的三处有意差异（省略 Agg 对 Matplotlib 恒为死代码的 angle-tolerance/cusp-limit 分支；叶点取精确 `B(0.5)` 而非 Agg 的 `x23`；抑制与前一接受点相同的重复叶）记录在 shader 头注释与 `render/line/NOTICE.md`。

## 3. 模块边界

| 文件 | 职责 |
|---|---|
| `model/path.rs` | `Path2D` / `PathData` / `PathCommand` / `PathUpdate`；`ClosePath` 与非法首命令在模型层拒绝 |
| `render/line/curve/prepare.rs` | 命令校验、quad→cubic、anchor/local f32 编码、每命令叶子上限与容量、`CurveTolerance`/`CurveLimits` |
| `render/line/curve/flatten.wgsl` | 屏幕空间展开：count、scan、emit、args |
| `render/line/curve/resources.rs` | compute/render buffer、bind group、expansion/render cache key、参数块、状态位 |
| `render/line/mod.rs` | `CurveRenderRequest`、`prepare_frame_with_paths`、compute/render 编码、Dash 拒绝、能力矩阵 |
| `render/line/pipeline.rs` | `PlannedCurve`、曲线统计累加 |
| `render/offscreen/draw.rs` | `draw_path(s)`、`draw_frame_with_paths`、`read_path_status` |
| `experiments/2026-11-11-gpu-line/src/bin/curve_demo.rs` | 四个示例场景，仅调用产品 API |

`render/line/mod.rs` 只新增与曲线相关的 `HashMap<PathId, CurveResources>` 与分支，实线/Dash 的 prepare、cache key、draw 编码未改动。

## 4. 屏幕空间误差规则

- 判定在屏幕空间进行：`screen = local * signed_axis_scale`，因此平移不改变结果，缩放按轴独立生效。
- 判定式与 Agg 相同：非共线时 `(d2 + d3)^2 <= tol^2 * chord^2`；单侧显著时 `d3^2 <= tol^2 * chord^2` / `d2^2 <= tol^2 * chord^2`；全共线或 `p0 == p3` 时先做弦投影，两个参数都严格在 `(0,1)` 内则直接用弦（Agg 的“静默弦”），否则比较投影距离平方与 `tol^2`。
- 容差由 `CurveTolerance` 提供：`DEFAULT_CURVE_TOLERANCE_PX = 0.25`，`AGG_CURVE_TOLERANCE_PX = 0.5`（`CurveTolerance::agg_parity()`）。0.25 px 的依据是 MSAA 下 AA 边的可见台阶约 0.25–0.5 px。该值的兑现由 GPU 输出的逐点几何检查给出（见第 7 节），整图 MAE 与掩码膨胀只作旁证。
- 细分上限：默认深度 16，硬上限 `MAX_SUBDIVISION_DEPTH = 20`；每曲线默认 4096 段；每路径默认 1,048,576 点、65,535 命令。CPU 用 `4*sqrt(6*max|D|/(8*tol)) + 8` 估计每命令叶子上限并据此分配缓冲，GPU 的判定是最终权威。

## 5. 缓存规则

| 变化 | 命令上传 | bound 重算/上传 | 重新展开 | uniform | args |
|---|---|---|---|---|---|
| 首次绘制 | 是 | 是 | 是 | 是 | 是 |
| 纯平移（scale 不变） | 否 | 否 | 否 | 是（仅 anchor） | 否 |
| 静态帧重复绘制 | 否 | 否 | 否 | 否 | 否 |
| scale / tolerance / depth / 每曲线上限变化 | 否 | 是 | 是 | 是 | 是 |
| 点容量增长（缩放） | 否 | 是 | 是 | 是 | 是 |
| target 尺寸 / DPI / 样式 | 否 | 否 | 否 | 是 | 否 |
| join stride 变化（仅宽度） | 否 | 否 | 否 | 是 | 是（只重跑 args） |
| 数据 revision | 是 | 是 | 是 | 是 | 是 |

点容量增长只替换点/run-id 缓冲并重建 bind group，命令缓冲不重写；这一点由
`gpu_curve_contract::frame_expansion_is_cached_across_pan_and_recomputed_on_zoom`
锁定（4× 缩放后 `curve_command_upload_bytes == 0`、`curve_bound_upload_bytes > 0`、`curve_expansions == 1`）。

## 6. 限制与失败关闭

- 状态位：`DEPTH=1`、`LEAVES=2`、`CAPACITY=4`，由 count pass 与 scan pass 写入 `stats`。
- 任一位非零时 `cs_args` 把全部四个 indirect 顶点数置 0：segment strip、miter/bevel join、round join 扇区、round cap。渲染阶段所有描边 pass 都走 `draw_indirect`，因此没有任何一条 pass 能在失败后继续绘制。cap 顶点数由 CPU 经参数块传入，只用于这个 record。
- `read_path_status` 为诊断接口：复制 `stats` 到 staging、等待本次 submission、读回 `bits` 与 `points`。`read_path_points` 同属诊断接口，读回 anchor-local 生成点，供几何误差检查使用，两者都不在测速端点内。
- `depth_limit_fails_closed_and_reports_the_bit` 用深度 1 验证：状态位出现且图像保持背景。
- `depth_limit_suppresses_round_caps_of_the_same_path` 用同样的深度上限加 Round cap/Round join：状态位出现且整帧前景像素为 0。旧实现里 cap 是独立的直接 draw，这条用例会留下两个圆点。
- `round_caps_stay_visible_after_a_clean_expansion` 是对照：干净展开时 Round 必须比 Butt 画出更多前景像素，防止失败关闭把正常 cap 一起关掉。

## 7. 几何误差验证

图像侧只能给出像素级旁证。容差是否兑现，由 GPU 输出的逐点几何检查直接判定：`gpu_curve_contract::expansion_stays_within_the_screen_space_tolerance` 绘制五条曲线（quad、拐点三次、尖点、近直线、大鼓包），通过 `read_path_points` 读回 emit pass 写出的 anchor-local 点，再按 `LineView::scale()` 变换到设备像素，对同一条三次曲线采样 4096 点，双向测量距离：

- 正向：真曲线上每个采样点到生成折线的最短距离 ≤ 0.25 px；
- 反向：每个生成顶点到真曲线采样集的最短距离 ≤ 0.25 px。

双向都测，是因为单向只能排除“折线离曲线太远”，不能排除“折线绕到别处又回来”。控制点直接取 `PreparedCurve::commands()` 的记录，与 shader 输入完全一致。判定阈值取 `CurveTolerance::max_error_px()`，实测通过。

掩码膨胀 1 px 与“展开点数与 Agg 相同”都只说明量级一致：前者是 `sqrt(2)` px 的粗边界，后者只比较段数、不比较位置。两者都不能单独证明 0.25 px 几何上限，因此报告不再以它们作为误差保证。

证据范围限于这五个固定用例、这组视图与 0.25 px 容差。它们能重复地证明该 shader 在这些输入上兑现了容差，构成不了对任意控制点、任意缩放比与任意容差的数学保证；后者依赖 flatness 判据与 Agg `curve4_div` 的等价性论证，本轮未做形式化证明。

## 8. 图像验证

- Oracle：官方 Matplotlib 3.11.2 `Path` + `PathPatch(fill=False)`，`path.simplify=False`、`path.snap=False`、`agg.path.chunksize=0`；变换、DPI、线宽、颜色、cap/join 对齐。
- 15 个冻结点：quad、cubic 拐点、混合直线、多子路径、退化控制点、折返共线、尖点、反向轴、非等比缩放、大坐标、Round cap/join、宽线、0.5 px 容差，以及两个负例（80 px 粗采样、漏段）。

| 用例 | MAE | RMSE | 最大差 | 参考前景 | GX 前景 | bbox 相同 |
|---|---|---|---|---|---|---|
| curve-quad-basic | 0.2149 | 3.962 | 165 | 3489 | 3255 | 否 |
| curve-cubic-inflection | 0.1910 | 3.695 | 152 | 3344 | 3054 | 是 |
| curve-mixed-line | 0.2087 | 3.744 | 157 | 3930 | 3427 | 是 |
| curve-multi-subpath | 0.2555 | 4.266 | 163 | 4360 | 4045 | 是 |
| curve-degenerate | 0.2328 | 3.357 | 136 | 6561 | 5001 | 否 |
| curve-foldback-collinear | 0.0578 | 1.627 | 63 | 1536 | 1024 | 否 |
| curve-cusp | 0.1587 | 3.469 | 255 | 2585 | 2361 | 否 |
| curve-reversed-axes | 0.1951 | 3.575 | 130 | 3343 | 3106 | 是 |
| curve-nonuniform-scale | 0.2012 | 3.722 | 138 | 3383 | 3138 | 是 |
| curve-large-coordinates | 0.1537 | 3.328 | 147 | 2650 | 2442 | 是 |
| curve-round-cap-join | 0.2749 | 4.469 | 155 | 10337 | 10019 | 是 |
| curve-wide-thick | 0.2198 | 3.966 | 156 | 19251 | 18956 | 是 |
| curve-tolerance-agg | 0.2030 | 3.714 | 135 | 3489 | 3256 | 否 |
| curve-neg-coarse-80px | 3.0926 | 26.791 | 255 | 3489 | 3083 | 否 |
| curve-neg-missing-segment | 0.1676 | 3.297 | 143 | 3232 | 2816 | 是 |

掩码检查（`curve_mask_checks.py`）不看 MAE：把参考前景按方形膨胀到能覆盖全部 GX 前景像素，记录所需半径与未覆盖像素数。全部 13 个正常用例与“漏段”负例所需半径均为 1、未覆盖 0，即定向偏差受 `sqrt(2)` px 约束（0.25 px 容差 + MSAA + f32 编码）；`curve-neg-coarse-80px` 需要半径 12。负例对照：以正常用例为控制组，粗采样半径 12、漏段半径 24 且 1699 个未覆盖像素，两个负例都被检出。

容差是否兑现的更强证据：`curve-quad-basic`（0.25 px）与 `curve-tolerance-agg`（0.5 px）是同一条曲线，GX 生成点数分别为 66 与 34，即 64 段与 32 段；用 Agg `curve4_div` 在同样屏幕坐标下逐点重算得到 64 与 32 段，完全一致。这说明误差判定按屏幕像素生效，且随容差正确增减。

bbox 在 5 个用例上差 1–2 px：这是 Agg 与 MSAA4 的前景阈值差异，不是几何缺口——同一批用例的定向掩码半径仍为 1。

## 9. 性能

主端点：`update_and_draw_to_render_target_completion`。GX 从更新/准备开始，到本次 `Queue::submit` 的 `Device::poll(Wait)` 完成；Agg 从更新前开始到 `canvas.draw()` 返回。双方均无 CPU 像素读回、无 PNG、无窗口 present/vsync。5 轮配对，奇偶轮交换顺序，40 帧/轮，10 帧预热。

设备：Intel Iris Xe Graphics（IntegratedGpu），DX12，驱动 31.0.101.4502，`Rgba8UnormSrgb`，MSAA4，release 构建。

| 工作负载 | 曲线 | Agg p50 | Agg p95 | GX p50 | GX p95 | GX/Agg p50 |
|---|---|---|---|---|---|---|
| small-static | 24 | 0.832 ms | 1.010 ms | 0.673 ms | 1.095 ms | 0.81× |
| small-pan | 24 | 0.978 ms | 1.098 ms | 0.926 ms | 1.055 ms | 0.95× |
| small-scale | 24 | 0.948 ms | 1.096 ms | 1.744 ms | 2.066 ms | 1.84× |
| small-update | 24 | 0.783 ms | 0.922 ms | 2.069 ms | 2.516 ms | 2.64× |
| dense-static | 192 | 0.767 ms | 0.917 ms | 0.928 ms | 1.105 ms | 1.21× |
| dense-pan | 192 | 0.952 ms | 1.096 ms | 1.068 ms | 1.278 ms | 1.12× |
| dense-scale | 192 | 0.998 ms | 1.193 ms | 1.638 ms | 1.916 ms | 1.64× |
| dense-update | 192 | 1.029 ms | 1.104 ms | 1.874 ms | 2.171 ms | 1.82× |

p50 取 5 轮各自中位数的中位数，p95 取 5 轮各自 p95 的中位数。运行 `output/2026-11-12/000600-accept-gpu-line-curve-p1-fix/`。

每帧 GX 工作计数（第 1 轮第 1 帧）：

| 工作负载 | 命令数 | 点容量 | 实际展开点（Agg 参考） | 展开 | 命令上传 | bound 上传 | cap 上传 | 扫描 | draw |
|---|---|---|---|---|---|---|---|---|---|
| small-static | 24 | 961 | 194 | 0 | 0 | 0 | 0 | 0 | 2 |
| small-pan | 24 | 961 | 194 | 0 | 0 | 0 | 0 | 0 | 2 |
| small-scale | 24 | 961 | 194 | 1 | 0 | 96 B | 0 | 0 | 2 |
| small-update | 24 | 937 | 194 | 1 | 960 B | 96 B | 16 B | 25 | 2 |
| dense-static | 192 | 3265 | 230 | 0 | 0 | 0 | 0 | 0 | 2 |
| dense-pan | 192 | 3265 | 230 | 0 | 0 | 0 | 0 | 0 | 2 |
| dense-scale | 192 | 3265 | 230 | 1 | 0 | 768 B | 0 | 0 | 2 |
| dense-update | 192 | 3313 | 230 | 1 | 7 680 B | 768 B | 16 B | 193 | 2 |

实际展开点数用 Agg `curve4_div` 在相同屏幕坐标下重算：24 条曲线 192 段（深度 4），192 条曲线 228 段（深度 1）；GX 生成点与之一致（每 run 再加起止点）。点容量是 `4*sqrt(6*max|D|/(8*tol)) + 8` 的保守上界，只用于分配，不决定细分。

读法（表中的 GX/Agg 是**耗时比**：0.81× 表示 GX 用时是该轮的 81%，2.64× 表示是 264%；比值小于 1 只描述这一轮样本，不构成加速结论）：

- 静态与纯平移：本轮 small-static 为 0.81×、dense-static 为 1.21×、small-pan 0.95×、dense-pan 1.12×，四个值的跨轮区间覆盖 1 的两侧。24 条与 192 条命令的静态帧工作计数完全相同（0 次展开、0 字节上传、2 次 draw），绝对耗时却落在 0.67–1.07 ms，差值来自测量噪声而非工作量差异。
- 缩放：dense-scale 1.64×、small-scale 1.84×。失效帧要重跑 count/scan/emit/args 四段 compute 并重传 bound；Agg 在同一帧里做 CPU 细分。
- 更新：dense-update 1.82×、small-update 2.64×，帧内要重编码 960 B / 7 680 B 命令、重算 bound 并重新展开；Agg 只是 `set_data` 后重画。
- 这是集显（Iris Xe）上的 640×480、MSAA4 数据，p95 尾部抖动明显，且同一构建跨会话可漂移 30–40%（见 9.1）。不据此宣称整体更快，也不据此设定任何阈值。

### 9.1 重复性

同一套代码、同一输入、同样“0 次展开、0 字节上传、2 次 draw”的工作计数，dense-static 的绝对值却随会话变化：

| 测量 | dense-static GX p50 | small-static GX p50 |
|---|---|---|
| 运行 `234651`（23:46） | 0.52–0.66 ms（5 轮） | 0.63–0.70 ms（5 轮） |
| 运行 `000600`（00:06） | 0.92–1.01 ms（5 轮） | 0.53–0.70 ms（5 轮） |
| 直接重跑同一 release 二进制，dense/small 交替 4 次 | 0.90–0.96 ms | 0.90–0.91 ms |
| 临时去掉点缓冲的 `COPY_SRC` 后重测 | 0.90–1.04 ms | — |

同一构建在 20 分钟内把 small-static 从 0.65 ms 抬到 0.91 ms；同一二进制、同样的工作计数、去掉诊断用途的 `COPY_SRC`，三种情况下漂移都在。具体来源尚未测量。

**假设（待验证，非结论）**：集显时钟波动、共享内存带宽、并发进程占用都可以解释这种漂移，但本轮没有采集 GPU 频率、显存带宽或系统负载计数器，三者都只是候选解释，不能断言是哪一项。要验证需要同时记录 GPU 时钟与系统负载的时间序列，并与逐帧耗时对齐；在拿到该数据前，任何“静态必然更快/更慢”的说法都不成立。

结论：只有同一轮内的配对样本可比，dense-static 的 p50 比在 0.68× 与 1.21× 之间翻转过，“静态必然更快”不成立。性能闸门保持 `REVIEW_REQUIRED`。本节的数字属于曲线功能的实测记录，不能作为 `ClosePath` 的性能证据；闭合路径有独立运行 `output/2026-11-12/083955-accept-gpu-line-close/`。

## 10. 验收接线

- 新 profile：`acceptance/standards/gpu-line-curve-v1.json`，五道 gates 全部 required，`thresholds_calibrated: false`，图像阈值全为 null。
- 夹具：`tests/fixtures/gpu-line-curve-v1/`（15 个冻结点，`input.json` 为渲染器自身 `frame.json` 的字节）与 `tests/fixtures/gpu-line-curve-timing-v1/`（small/dense × static/pan/scale/update 共 8 个 `curve-chain-v1` 规格）。
- `tools/gx-acceptance`：`supports_profile` 增加 `gpu-line-curve-v1`；render-completion 端点规则覆盖该 id；benchmark 增加 `curve-chain-v1` 生成器与 `scale` 视图；`validate_inputs` 要求曲线 profile 具备 8 个负载；`validate_raw` 增加曲线门禁（static/pan 零工作、scale 只重算展开、update 重编码并重展开）。
- `paired`（GX 侧）与 `paired_agg.py`（Agg 侧）都接受曲线负载；曲线 + dash 在两侧都拒绝。
- `runner.rs` 的 `semantic-tests` 增加 `--test gpu_curve_contract`，并显式设置 `GX_GPU_TESTS=1`、追加 `-- --nocapture`；曲线契约进入统一验收，设备回归实际执行。
- 设备证据：该目标启动时打印 `gx-gpu-tests=on target=gpu_curve_contract adapter=... msaa=4`。`evidence.rs` 把“曲线目标出现且日志含 `gx-gpu-tests=on`、至少 5 条非空通过摘要”作为 semantics 闸门条件，跳过的设备套件（`gx-gpu-tests=off` 或缺少该行）只能得到 `NOT_RUN`。
- 最新完整运行：`output/2026-11-12/000600-accept-gpu-line-curve-p1-fix/`，工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN，整体 REVIEW_REQUIRED（exit 2）。

## 11. 未完成与待审核

- 图像阈值、性能预算与 baseline 未冻结，图像/性能为 `REVIEW_REQUIRED`；资源生命周期 runner 未实现，为 `NOT_RUN`。
- 本轮不含 `ClosePath`、填充、裁剪、透明度，也没有 Python API 接线。
- GX 的 miter limit 语义（4.0）与 Matplotlib（等于线宽像素）本就不同，已记入 `baseline-identity.json` 的 limitations；曲线沿用它。
- 几何误差证据是 5 个固定用例的实测，属可重复证据，不能推广为所有输入的数学保证。
- 性能结论只到“同端点、同轮配对”的程度：静态/平移在本轮为 0.81–1.21×，跨会话可翻转；缩放/更新稳定更慢（1.64–2.64×）。任何“整体更快”的说法都缺证据。

## 12. 审查修复（2026-11-12）

针对评审提出的三处 P1 与一处证据缺口，源码、测试与验收接线均已修改。

### 12.1 超过 256 条命令时路径顺序错乱

scan 原来按线程残差类划分命令（线程 0 处理 0、256、…），offsets 因此按线程而不是按命令排序；第 257 条命令的点会插到第 0 与第 1 条之间，产生错误连线。现改为按命令连续分块：每个线程负责一段连续的 `[tid*chunk, (tid+1)*chunk)`，块内顺序累加，块间用 workgroup 前缀和给出基址，`offsets` 始终跟随命令顺序。命令上限 65,535 时 chunk ≤ 256，仍是单 workgroup 单 dispatch。

回归：`scan_preserves_command_order_at_workgroup_boundaries` 用 255/256/257/512 条命令逐点核对读回坐标；`scan_orders_mixed_expansion_lengths` 用 5 条不同鼓包、不同叶数的子路径检查分带顺序与长度差异。把 shader 临时改回旧实现后该用例确实失败（257 条时第 2 个点读回 `[4.608, 0]`，应为 `[0.018, 1.2]`），改回修复版后通过。

### 12.2 展开失败后 Round cap 仍然绘制

`cs_args` 现在写四条 indirect 记录：segment strip、miter/bevel join、round join 扇区、round cap。任一位状态置位时四条全为 0。cap 顶点数由 CPU 通过参数块（`cap_vertices`，参数块由 32 B 扩到 48 B）传入，round cap 改走 `draw_indirect`，不再有绕过失败状态的直接 draw。

回归：`depth_limit_suppresses_round_caps_of_the_same_path` 在深度 1 下用 Round cap/Round join 断言整帧前景像素为 0；`round_caps_stay_visible_after_a_clean_expansion` 是反向对照，要求干净展开时 Round 的前景像素多于 Butt。

### 12.3 设备契约测试可能空跑

`--test gpu_curve_contract` 在 `GX_GPU_TESTS` 未设置时直接返回成功，统一 runner 也没有设置该变量，日志因此无法区分“执行过”与“跳过”。现在：

- `runner.rs` 的 `semantic-tests` 显式设置 `GX_GPU_TESTS=1`，并追加 `-- --nocapture`；
- 该目标启动时打印 `gx-gpu-tests=on target=gpu_curve_contract adapter=<name> ... msaa=4`；设备不可用时 `OffscreenRenderer::new` 失败，测试随之失败，不能记作通过；
- `evidence.rs` 要求日志同时包含 `tests/unit/gpu_curve.rs`、`gx-gpu-tests=on` 与至少 5 条非空通过摘要，否则 semantics 闸门为 `NOT_RUN`；`semantic_logs_reject_a_skipped_device_suite` 覆盖 `off` 与缺少整行两种跳过形态。

本机运行记录 `logs/semantic-tests.stderr.log` 已包含 `gx-gpu-tests=on ... adapter=Intel(R) Iris(R) Xe Graphics ... msaa=4`，17 项曲线契约全部真实执行（4.6 s）。

### 12.4 0.25 px 几何上限的验证

新增 `read_path_points` 诊断接口（点缓冲增加 `COPY_SRC`，只在调用时复制并等待，测速端点不调用）与 `expansion_stays_within_the_screen_space_tolerance`：对 quad、拐点、尖点、近直线、大鼓包五条曲线，把 emit pass 写出的点变换到设备像素，与真三次曲线的 4096 点采样做双向距离检查，均不超过 `CurveTolerance::max_error_px()`。

掩码膨胀半径 1 px 与“展开点数与 Agg 相同”不再作为误差保证，只作为旁证；第 4 节的措辞已相应收紧。这五个用例证明的是这些输入上的兑现情况，未覆盖任意输入，报告不把它写成数学证明。

### 12.5 性能表述

GX/Agg 明确标注为耗时比（0.81× = 本轮耗时为 Agg 的 81%）。同构建跨会话漂移 30–40% 的证据见 9.1，dense-static 的 p50 比在两次运行间从 0.68× 翻到 1.21×，因此静态/平移不宣称更快。集显时钟/共享带宽只是**待验证假设**，没有采集频率、带宽或系统负载计数器；要确认需要与逐帧耗时对齐的时间序列。

## 13. ClosePath 接缝与退化 cap 修复（2026-11-12）

结构审查报告 `reports/2026-11-12-render-modularity-review.md` 的两项 P1 已修：折线数学、容量上界与 GPU 主路线都没有改动。

### 13.1 末段曲线恰回起点时的接缝 join

`commit_subpath` 只在末个不同顶点与子路径起点不同时插入闭合弦记录。曲线正好回到起点时没有弦可重复，run 的生成点是 `A, …, A`，首节点没有前驱，join pass 因此不生成接缝角，粗线与锐角处可见缺口。

修复在 `line.wgsl`：`join_neighbours` 给出 join 用的前驱/后继，闭合 run 的末节点把后继回绕到“run 首节点之后的第一个生成点”，`vs_join`（Miter/Bevel）与 `vs_disc_join`（Round）都用这一对邻居，接缝在三种 join 下各生成一次，首节点仍无前驱所以不会画第二次。回绕用 `run_first_node` 二分定位 run 首节点，上界是当前节点，不会读到容量缓冲里未写入的尾部（早先把搜索改成在 `[node, point_count)` 内找末节点，读到了容量尾部，接缝仍然缺失）。已显式插入闭合弦的 run 回绕后落在同一顶点，方向为零，接缝角仍由原有内部节点提供，行为不变。段条带无需改动：首节点缺前驱、末节点缺后继，跨节点四边形本来就是退化的。

### 13.2 退化闭合 run 的 cap 端点

`A → B → A → ClosePath` 会先弹出回到起点的尾直线记录，留下开放的 `A → B`，但 cap 仍使用函数入参 `last = A`，两个 Round cap 都落在 A，B 端没有端点圆点。现在 cap 端点直接取去重后的生成点：首端 `pending[0].p0`、末端 `last_local`，与段条带实际画到的顶点一致。

### 13.3 用例

- 准备级：`cap_endpoints_follow_the_topology_left_by_close` 要求 cap 为 `[A, B]`；`cap_endpoints_after_close_keep_the_next_subpath_intact` 要求后续子路径的两个端点不受影响；`closed_curve_and_line_mix_uses_one_seam_join` 增加“末记录 `p3` 等于首记录 `p0`”的断言；`closed_seam_join_wraps_to_the_next_node_of_the_run_start` 固定 shader 文本契约（`run_first_node` 的搜索上界、两个 join pass 都经由 `join_neighbours`，且 `join_predecessor`/`run_last_node` 不再存在）。
- 设备级（`GX_GPU_TESTS=1`）：`degenerate_closed_run_caps_match_the_open_segment` 要求闭合退化路径与开放 `A → B` 的像素完全一致，并单独探测 B 端圆点；`closed_seam_join_covers_a_returning_curve_corner` 在 40 pt 粗线、135° 接缝上取 0.7 半宽的外侧角点，要求 Round 命中而 Bevel 与开放对照不命中，再在 1.5 半宽处要求 Miter 尖角命中、Round 与 Bevel 不命中，并断言闭合路径的 cap 模式不改变图像。

本节的结果：`cargo test -p matplotlib-gx-core --features gpu --lib --locked` 为 54 passed / 5 ignored；`GX_GPU_TESTS=1` 的 `gpu_curve_contract` 为 23 passed / 0 failed（Intel Iris Xe / DX12，MSAA4），其中新增的两个设备用例与上面的文本契约全部通过。图像与测速按新源码重跑：`output/2026-11-12/100431-accept-close-seam-fix-final/`（闭合路径）为工程/语义/图像 PASS、性能 REVIEW_REQUIRED、资源 NOT_RUN，33 帧图像闸门重新覆盖本轮改动；`output/2026-11-12/100736-accept-curve-seam-fix-final/`（曲线）为工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN。两条运行的 `image_source_relation` 都是 `same_source_content`。C03 仍因性能预算未冻结与资源 runner 缺失而尚未闭环。
