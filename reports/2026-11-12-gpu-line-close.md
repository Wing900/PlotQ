# GPU 闭合路径描边（C03 下一项）实现报告

状态：实现完成；图像 `PASS`（33 帧冻结 Baseline、阈值与 SSIM 重算，运行 `084902`），性能 `REVIEW_REQUIRED`（Baseline/预算未批准），资源 runner `NOT_RUN`。未 commit、未 push。

## 1. 交付范围

- 支持 `Path2D` 上的 `ClosePath`（等价 `Path.CLOSEPOLY`）：纯折线多边形、二次/三次 Bezier 与直线混合闭合、同一路径内多开放/闭合子路径。
- 复用既有 `model/path` 与 `render/line/curve`：闭合标记、子路径拓扑和生成点邻接各在其职责层，没有复制渲染器，也没有改动 Line2D、Dash 或曲线细分算法。
- 本轮限定：opaque、MSAA4、2D 线性变换、实线描边。
- 不做填充、裁剪、透明度。曲线或闭合路径与 Dash 的组合仍是 typed rejection（`LineError::Unsupported { feature: "dash curve path" }`）。

## 2. 算法来源（锁定 Matplotlib 3.11.2 / Agg 2.4）

源码身份：commit `d3ca9172e392048ec242b90e8423e88d1a3000b2`（REL v3.11.2），vendored Agg 2.4 位于 `extern/agg24-svn/`。

| 规则 | 符号与位置 | 许可证 |
|---|---|---|
| `CLOSEPOLY` 是闭合标记，不是顶点 | `path_cmd_end_poly (0x0F) \| path_flags_close (0x40)`：`src/mplutils.h`、`extern/agg24-svn/include/agg_basics.h` L378/388；顶点被忽略：`lib/matplotlib/path.py` L58、`src/path_converters.h` L216；`agg_vcgen_stroke.cpp` L58 仅读 `get_close_flag(cmd)` | Matplotlib/PSF；Agg permissive |
| 闭合子路径不产生 cap | `extern/agg24-svn/src/agg_vcgen_stroke.cpp` L70–77（`m_src_vertices.close(m_closed != 0)`，`size < 3` 时清 `m_closed`）、L95–100（`m_status = m_closed ? outline1 : cap1`） | Agg permissive |
| 接缝用 join | `agg_vcgen_stroke.cpp` L146–151 在源顶点 0 调 `calc_join(out, prev=last, curr=first, next=second, ...)`；`prev`/`next` 取模回绕：`extern/agg24-svn/include/agg_array.h` L416–431；两侧轮廓各闭合一次，L197–205；光栅器用显式 `line_to(start)` 闭合：`agg_rasterizer_scanline_aa.h` L329–334 | Agg permissive |
| 重复终点先被去掉 | `extern/agg24-svn/include/agg_vertex_sequence.h` L116–123（`close(true)` 删除与顶点 0 重合的尾部顶点），判据 `dist > vertex_dist_epsilon`（L145；`agg_math.h` L30，`1e-14`，设备单位） | Agg permissive |
| 子路径之间互不连接 | `extern/agg24-svn/include/agg_conv_adaptor_vcgen.h` L105、L115–119、L131–138 逐子路径重建；`remove_all()` 清 `m_closed`：`agg_vcgen_stroke.cpp` L40–45 | Agg permissive |
| 曲线后的闭合边是一条直线段 | `extern/agg24-svn/include/agg_conv_curve.h` L162、L191（不转成曲线） | Agg permissive |
| miter limit | `extern/agg24-svn/include/agg_math_stroke.h` L134/144–147/220/235（`di <= m_width_abs * mlimit`，`m_width_abs = width/2`），溢出退化为两点 bevel L274–281；Matplotlib 传 `points_to_pixels(gc.linewidth)`：`src/_backend_agg.h` L390；`"miter"` → `miter_join_revert`：`src/_backend_agg_basic_types.h` L148 | Agg permissive |

### 2.1 官方探针（实际执行，matplotlib 3.11.2/Agg，640×480 @100 dpi，lw=3.0，`path.simplify=False`、`path.snap=False`、`agg.path.chunksize=0`）

`tmp/2026-11-12-c03-closepath/` 下四个探针共 60+ 输入，关键结论：

| 探针输入 | 实测 |
|---|---|
| 三角形闭合 / 同点开放 | 前景 5584 / 3759 → 闭合多出一条边且无 cap |
| `M A B A CLOSE` / 同点开放 | 5584 / 5576 → 显式重复起点不产生额外几何 |
| `CLOSEPOLY` 自带顶点 = 50 | 5584，与不带顶点完全相同 → 顶点被忽略 |
| 两点 + CLOSE（butt/round） | 2690/2704，与同点开放逐字节相同 → 退化为带 cap 的开放线段 |
| 单点 / 全重复点 + CLOSE | 前景 0 |
| `CLOSE` 后继续 `line` | 与“新子路径从子路径起点开始”完全一致（0 像素差）；与“从末点开始”差 655 像素 |
| 连续两次 `CLOSE` | 与一次 `CLOSE` 相同（0 像素差） |
| 闭合矩形 butt/round/square cap | 三者完全相同 → 闭合路径忽略 cap 样式；与开放矩形差 1436 像素 |
| 曲线回到起点后 `CLOSE` | 与不闭合差 23 像素（唯一差别是接缝 join） |
| 弦精确三次曲线 + `CLOSE`（butt / round cap） | 与同点开放**逐字节相同** → 生成的设备顶点数 < 3 时退化为开放描边，round cap 会暴露 |

最后一条决定了下面的 `generated_bound` 规则：Agg 的 `< 3` 判定数的是**生成的设备顶点**，不是源命令数，所以“含曲线”不能作为闭合判据。

## 3. 拓扑设计

闭合标记、子路径拓扑、生成点邻接分三层：

| 层 | 文件 | 职责 |
|---|---|---|
| 命令模型 | `model/path.rs` | `PathCommand::ClosePath` 无顶点、无 endpoint；`validate()` 接受它；`PathError::ClosePathUnsupported` 已删除 |
| 拓扑与邻接编码 | `render/line/curve/prepare.rs` | 子路径切分、去重、`generated_bound` 判定、接缝记录、`CLOSED_RUN` 标记、run id 计数 |
| 生成点邻接 | `curve/flatten.wgsl` + `line.wgsl` | 逐点写带标记的 run id；Square cap 外扩读该标记 |

编码方式（方案 A）：闭合 run 的生成点在首部重复“末个不同顶点”，在尾部追加“子路径起点”，于是

- 接缝是普通内部节点，直接用现有 Miter/Bevel/Round join 与既有 miter limit，没有新增 join 代码；
- 闭合弦是普通 segment，沿用现有 6 顶点 strip；
- run 的 `run_id` 写入 `CLOSED_RUN (0x80000000)`（`CurveCommand::CLOSED_RUN`，第 2 位），`line.wgsl::run_is_closed` 据此关闭 Square cap 的两处半宽外扩；Round cap 走独立直接 pass，只在 `cap_count > 0` 时才编码，全闭合路径的 `cap_count` 恒为 0。

`commit_subpath()` 规则：

| 输入 | 结果 |
|---|---|
| 尾点与子路径起点重合的直线记录 | 先弹出（`generated_bound` 相应递减），不产生零长度接缝 |
| `generated_bound < 3` | 不闭合，按开放 run 描边并保留 cap（与 Agg 一致） |
| `last != start` | 首部插入重复末点记录 + 尾部追加闭合弦记录，共 2 个生成点 |
| 连续 `ClosePath` | `subpath_closed` 守卫跳过 |
| `ClosePath` 之后继续绘制 | `current` 重置为子路径起点，新 run 是带 cap 的开放 run |

`generated_bound`：`MoveTo` 计 1，每条直线记录计 1，曲线按其是否 `chord_exact` 计 1 或 2（`chord_exact` 在数据空间做共线与严格内投影判定，对可逆线性轴变换不变）。

2026-11-12 结构审查补了两处接缝缺陷（详见 [曲线报告](2026-11-11-gpu-line-curve.md) 第 13 节）：

- 末段曲线恰好回到起点时，最后一条记录是曲线，尾部去重不适用，生成点是 `A … A`，首节点没有前驱，接缝 join 缺失。`line.wgsl::join_neighbours` 现在把闭合 run 末节点的后继回绕到“run 首节点之后的第一个生成点”，Miter/Bevel 与 Round 两个 join pass 共用这对邻居，接缝在三种 join 下各生成一次；已插入闭合弦的 run 回绕后落到同一顶点，方向为零，原行为不变。回绕用 `run_first_node` 二分定位 run 首节点，搜索上界是当前节点，不会读到容量缓冲的未写入尾部。
- `A→B→A→ClosePath` 这类退化形状弹出尾记录后按开放 run 描边，cap 端点改用去重后的首末生成点（`pending[0].p0` 与 `last_local`），B 端不再丢端点圆点。

## 4. 缓存与失败关闭

- 闭合状态是 prepare 期拓扑，随命令 Revision 一起失效；静态帧与纯平移帧复用驻留结果（第 7 节工作计数：static/pan 全为 0）。
- 去重改变记录数在 prepare 阶段完成，容量与 indirect 参数都按提交后的实际记录数重算，因此不会出现“点数变了但 args 没变”。
- 全闭合路径没有 cap 点：`curve/resources.rs` 用 `cap_bytes = required_caps.max(GENERATED_POINT_STRIDE_BYTES)` 保证仍有可绑定缓冲，cap 上传在 `cap_count == 0` 时跳过。
- 失败关闭沿用既有机制：`DEPTH`/`LEAVES`/`CAPACITY` 任一位非零时四条 indirect 记录（segment、join、round join、round cap）顶点数全部清零，该路径不残留 segment、join 或 cap；`read_path_status` 报告原因。
- run id 计数在 `0x7fff_ffff` 处检查，保证 `RUN_CLOSED` 高位不与真实 id 冲突。

## 5. 单元与设备契约

`cargo test -p matplotlib-gx-core --features gpu --lib`：当时 51 passed / 5 ignored，接缝修复后为 54 passed / 5 ignored。新增 prepare 用例：

`closed_triangle_repeats_its_ends_and_has_no_caps`、`duplicate_start_is_dropped_before_closing`、`two_point_closed_subpath_matches_the_open_segment`、`single_point_and_collapsed_subpaths_draw_nothing`、`closed_subpath_returning_to_its_start_is_stroked_open`、`closed_curve_and_line_mix_uses_one_seam_join`、`closed_seam_is_added_when_the_last_vertex_differs_from_the_start`、`mixed_open_and_closed_subpaths_cap_only_the_open_runs`、`draw_after_close_restarts_at_the_subpath_start`、`close_with_512_commands_keeps_run_order`。

`GX_GPU_TESTS=1 cargo test --test gpu_curve_contract`：当时 21 passed（5.02 s，真实 DX12），接缝修复后 23 passed（4.31 s）。新增设备用例：

- `closed_path_paints_the_seam_and_ignores_the_cap_style`：闭合三角形在 butt/round/square 下逐字节相同，接缝像素已绘制。
- `closed_triangle_differs_from_the_open_polyline_only_at_the_seam`。
- `closed_subpaths_do_not_connect_across_runs`：含一个“连桥”反向对照，必须画出 `[7.0, 1.0]` 处的缺口。
- `mixed_open_and_closed_subpaths_cap_only_the_open_run`：闭合接缝 12 px 裁切区在 butt/round 下完全相同。

`shader_extends_square_cap_only_at_open_run_ends` 与 `closed_runs_are_marked_in_the_generated_run_id` 锁定 shader 文本契约。设备套件的执行标记由 `runner.rs` 强制：启动即打印 `gx-gpu-tests=on target=gpu_curve_contract adapter=... msaa=4`，缺该行时 semantics 只能是 `NOT_RUN`。

以上计数属于本轮运行。2026-11-12 的两项接缝修复另加了两个准备级用例（`cap_endpoints_follow_the_topology_left_by_close`、`cap_endpoints_after_close_keep_the_next_subpath_intact`）、一个文本契约（`closed_seam_join_wraps_to_the_next_node_of_the_run_start`）与两个设备用例（`degenerate_closed_run_caps_match_the_open_segment`、`closed_seam_join_covers_a_returning_curve_corner`）。修复后重跑：`--lib` 为 54 passed / 5 ignored，`GX_GPU_TESTS=1` 的 `gpu_curve_contract` 为 23 passed / 0 failed（Intel Iris Xe / DX12，MSAA4）。随后按新源码跑 `output/2026-11-12/100431-accept-close-seam-fix-final/`：工程/语义/图像 PASS、性能 REVIEW_REQUIRED、资源 NOT_RUN，33 帧图像闸门重新计算并落在冻结阈值内，`image_source_relation` 为 `same_source_content`。第 6 节的逐帧表格与第 8 节的测速数字取自修复前那次运行，仍作为历史记录。

## 6. 图像验证

Oracle：官方 Matplotlib 3.11.2 `Path` + `PathPatch(fill=False)`，同一变换、DPI、线宽与样式。`close` 命令在参考侧写入被忽略的 CLOSEPOLY 顶点（取子路径起点）；GX 侧接受 0 个点。33 个冻结帧：29 个用例（含 255/256/257/512 条命令的 4 帧与开放/闭合切换的 2 帧）。

| 用例 | MAE | RMSE | 最大差 | 参考前景 | GX 前景 | 覆盖半径 |
|---|---|---|---|---|---|---|
| close-triangle | 0.3156 | 4.352 | 109 | 6943 | 5696 | 1 |
| close-rect | 0.1706 | 1.896 | 41 | 7484 | 4992 | 1 |
| close-concave | 0.4234 | 5.098 | 127 | 9084 | 7424 | 1 |
| close-quad | 0.1828 | 3.133 | 130 | 4606 | 3688 | 1 |
| close-mixed | 0.2537 | 3.793 | 143 | 6072 | 4914 | 1 |
| close-sharp-seam | 0.2945 | 4.267 | 107 | 5321 | 5040 | 1 |
| close-fold-back | 0.0700 | 1.715 | 42 | 1536 | 1024 | 1 |
| close-duplicate-endpoint | 0.3156 | 4.352 | 109 | 6943 | 5696 | 1 |
| close-degenerate-single | 0.0000 | 0.000 | 0 | 0 | 0 | 0 |
| close-degenerate-all-duplicate | 0.0000 | 0.000 | 0 | 0 | 0 | 0 |
| close-degenerate-two | 0.0488 | 1.137 | 74 | 2308 | 2308 | 0 |
| close-degenerate-two-round | 0.0501 | 1.200 | 120 | 2320 | 2320 | 0 |
| close-multi-subpath | 0.3232 | 3.874 | 104 | 9467 | 7010 | 1 |
| close-joins-miter | 0.1706 | 1.896 | 41 | 7484 | 4992 | 1 |
| close-joins-bevel | 0.1717 | 1.934 | 81 | 7464 | 4988 | 1 |
| close-joins-round | 0.1703 | 1.893 | 41 | 7468 | 4992 | 1 |
| close-caps-butt | 0.1706 | 1.896 | 41 | 7484 | 4992 | 1 |
| close-caps-round | 0.1706 | 1.896 | 41 | 7484 | 4992 | 1 |
| close-caps-square | 0.1706 | 1.896 | 41 | 7484 | 4992 | 1 |
| close-reversed-axis | 0.3129 | 4.333 | 125 | 6943 | 5760 | 1 |
| close-nonuniform-scale | 0.4020 | 5.114 | 110 | 6749 | 6498 | 1 |
| close-large-coords | 0.3156 | 4.352 | 109 | 6943 | 5696 | 1 |
| close-wide-line | 0.4302 | 4.774 | 53 | 42432 | 42432 | 0 |
| close-command-boundary f0 (255) | 2.4492 | 13.295 | 187 | 44703 | 42271 | 1 |
| close-command-boundary f1 (256) | 2.4628 | 13.340 | 187 | 44876 | 42435 | 1 |
| close-command-boundary f2 (257) | 2.4740 | 13.370 | 187 | 45056 | 42607 | 1 |
| close-command-boundary f3 (512) | 4.8752 | 18.798 | 187 | 89969 | 85220 | 1 |
| close-open-toggle f0 (闭合) | 0.3130 | 4.326 | 108 | 6921 | 5686 | 1 |
| close-open-toggle f1 (开放) | 0.1958 | 3.195 | 122 | 4934 | 3884 | 1 |
| close-after-close | 0.2455 | 3.729 | 104 | 4972 | 3955 | 1 |
| close-neg-missing-edge | 0.1947 | 3.175 | 108 | 4930 | 3874 | 1 |
| close-neg-round-cap | 0.1404 | 1.768 | 122 | 6062 | 4048 | 1 |
| close-neg-joined | 0.3349 | 4.061 | 123 | 9718 | 7266 | 1 |

覆盖半径由 `curve_mask_checks.py` 给出：把参考前景按方形膨胀到覆盖全部 GX 前景像素。全部 33 帧所需半径 ≤ 1 且未覆盖 0，即定向偏差受 `sqrt(2)` px 约束。前景计数差（如 close-rect 7484 vs 4992）来自 Agg 解析式 AA 留下 234 级边缘像素而 MSAA4 量化到 255，同一批帧的定向半径仍为 1。

SSIM（luma，8×8 非重叠块，`C1=(0.01·255)²`、`C2=(0.03·255)²`，丢弃边缘不完整块）：33 帧最低 **0.981347**（`close-command-boundary-frame-3`），两个空帧为 **1.0**，其余帧 0.9906–0.9999。验收闸门从像素独立重算同一算法并据此判定 `min_ssim`；`metrics.json` 里生产者记录的 SSIM 只作信息字段，若与重算值差超过 0.05 直接失败。

关键 ROI：`seam-mid` / `seam-corner` 两侧均非空（闭合边确实画出）；`interior` / `outside` / `gap` / `above-seam` 两侧前景为 0（无填充泄漏、无跨子路径连桥）。`close-multi-subpath` 的 `gap` 与 `interior-closed` 在参考与候选上都是 0。

三个负例由 `curve_mask_checks.py` 的跨用例对照检出（控制组半径 1）：

| 负例 | 未覆盖像素 | 检出 |
|---|---|---|
| 漏闭合边（同点开放三角形） | 1656 | 是（半径 24） |
| 接缝上的 cap（开放矩形 + round cap） | 1128 | 是（半径 24） |
| 跨子路径连桥（省略 close 与第二个 MoveTo） | 572 | 是（半径 24） |

## 7. 性能

主端点 `update_and_draw_to_render_target_completion`：GX 从更新/准备开始到本次 `Queue::submit` 的 `Device::poll(Wait)` 完成；Agg 到 `canvas.draw()` 返回。双方无 CPU 像素读回（`pixel_readback_bytes = 0`、`readback_calls = 0`）、无 PNG、无 present/vsync。5 轮配对、奇偶轮交换顺序、40 帧/轮、10 帧预热。

设备：Intel Iris Xe Graphics（IntegratedGpu），DX12，驱动 31.0.101.4502，`Rgba8UnormSrgb`，MSAA4，release 构建。运行 `output/2026-11-12/083955-accept-gpu-line-close/`。

| 工作负载 | 曲线 | Agg p50 | Agg p95 | GX p50 | GX p95 | GX/Agg p50 |
|---|---|---|---|---|---|---|
| small-static | 24 | 0.714 ms | 0.828 ms | 0.550 ms | 1.407 ms | 0.77× |
| small-pan | 24 | 0.907 ms | 1.043 ms | 0.680 ms | 1.208 ms | 0.75× |
| small-scale | 24 | 0.876 ms | 1.064 ms | 1.131 ms | 2.167 ms | 1.29× |
| small-update | 24 | 0.727 ms | 0.857 ms | 2.029 ms | 2.397 ms | 2.79× |
| dense-static | 192 | 0.712 ms | 0.902 ms | 0.656 ms | 1.036 ms | 0.92× |
| dense-pan | 192 | 0.882 ms | 1.047 ms | 0.555 ms | 0.642 ms | 0.63× |
| dense-scale | 192 | 0.902 ms | 1.078 ms | 0.942 ms | 1.172 ms | 1.04× |
| dense-update | 192 | 0.950 ms | 1.161 ms | 1.098 ms | 1.587 ms | 1.16× |

p50 取 5 轮各自中位数的中位数，p95 取 5 轮各自 p95 的中位数。GX/Agg 是耗时比：0.77× 表示 GX 用时少 23%，2.79× 表示用时多 179%。

每帧 GX 工作计数（每轮 40 帧求和）：

| 工作负载 | 命令记录 | 点容量 | run | draw | 展开 | 命令上传 | bound 上传 | cap 上传 | 命令扫描 | 新建 buffer |
|---|---|---|---|---|---|---|---|---|---|---|
| small-static | 26 | 963 | 1 | 2 | 0 | 0 | 0 | 0 | 0 | 0 |
| small-pan | 26 | 963 | 1 | 2 | 0 | 0 | 0 | 0 | 0 | 0 |
| small-scale | 26 | 963 | 1 | 2 | 40 | 0 | 4160 B | 0 | 0 | 0 |
| small-update | 26 | 939 | 1 | 2 | 40 | 41600 B | 4160 B | 0 | 1040 | 0 |
| dense-static | 194 | 3267 | 1 | 2 | 0 | 0 | 0 | 0 | 0 | 0 |
| dense-pan | 194 | 3267 | 1 | 2 | 0 | 0 | 0 | 0 | 0 | 0 |
| dense-scale | 194 | 3267 | 1 | 2 | 40 | 0 | 31040 B | 0 | 0 | 0 |
| dense-update | 194 | 3315 | 1 | 2 | 40 | 310400 B | 31040 B | 0 | 7760 | 0 |

`curve_command_count = 26` = 24 条三次曲线 + 首部重复末点 + 尾部闭合弦；点容量 963 = 24 条曲线的保守上界 + 2 个接缝点。cap 上传恒为 0：全闭合路径没有 cap 点，cap pass 不会被编码。峰值 RSS 147–148 MB。

读法：本机同一构建跨会话漂移 30–40%（曲线报告 §9.1 的原始数据），本轮 static/pan 的比值从 0.63× 到 0.92×，scale 1.04–1.29×，update 1.16–2.79×。只有 update 在两个尺寸上都稳定更慢，方向与曲线报告一致；static/pan 不作为“更快”的证据。

冻结 Baseline/阈值后的复审运行 `084902` 重测同一 8 组负载，合并 5 轮的中位比值：small-static 0.70×、small-pan 0.72×、small-scale 1.24×、small-update 1.91×、dense-static 1.21×、dense-pan 1.04×、dense-scale 1.44×、dense-update 1.80×。候选序列出现 9.3 ms 量级离群帧，按轮最差 p95 变化被放大到 +131%（small-static）与 +934%（small-update）。两次运行的 update 方向一致，dense-static 从 0.92× 翻到 1.21×，说明跨运行离散度大于被测差异。性能预算仍为 null，两次运行都只报告测量，不产生通过/失败结论。

### 7.1 闭合 vs 开放的几何成本（同构建 GX 对比）

同一条 24 段三次曲线链，唯一差别是末尾有无 `CLOSEPOLY`：闭合多 2 个生成点（接缝重复 + 闭合弦）和 1 个 join，`draw_calls` 都是 2，`curve_expansions` 都为 0（静态帧）。

| 次 | open p50 | closed p50 | 闭合/开放 p50 | p95 比 |
|---|---|---|---|---|
| 1 | 0.416 ms | 0.467 ms | 1.12× | 1.26× |
| 2 | 0.482 ms | 0.466 ms | 0.97× | 1.07× |
| 3 | 0.490 ms | 0.487 ms | 0.99× | 0.99× |

三次比值跨过 1，落在本机噪声内。结论只到“2 个额外生成记录在这台集显的这一分辨率下不可测量”，这是几何成本，不能当作同图加速。

## 8. 已知限制

- 去重判据是 anchor/local f32 的**精确相等**，Agg 用设备空间 `1e-14` 距离。在选定 anchor 下相差不足一个设备单位的两个顶点，GX 可能保留一条极短闭合边，Agg 会丢掉它；此时 GX 的接缝仍是 join，不会变成 cap。该差异已记入 `render/line/NOTICE.md`。
- 闭合路径不与 Dash 组合（typed rejection），填充/裁剪/透明不在范围内。
- 单个 anchor 无法保证任意深度缩放；超出 f64/f32 预算时 prepare 返回 `PrecisionBudgetExceeded`（`close-large-coords` 用 1e6/2e6 量级验证了预算内路径）。
- miter limit 语义沿用曲线路线，与 Matplotlib 的“等于线宽像素”本来就不同，已记入 `baseline-identity.json`。
- 图像证据是 33 个冻结帧的定向掩码与 ROI 结论，不是任意输入的形式化保证。

## 9. 验收接线

- 新 profile `acceptance/standards/gpu-line-close-v1.json`：五道闸门全部 required，`thresholds_calibrated: true`，`baseline_manifest` 指向 `tests/baseline/gpu-line-close-v1/manifest.json`，`endpoint` 为 render-target completion，`min_paired_rounds: 5`，8 个 `curve-closed-v1` 负载。性能预算继续为 null。
- 图像阈值由本轮 33 帧的实测分布定出并留余量：`max_rgb_mae: 6.0`（实测最大 4.8752）、`max_rgb_rmse: 22.0`（18.798）、`max_changed_pixel_fraction: 0.14`（0.114749）、`max_bbox_edge_difference_px: 3.0`（1）、`min_ssim: 0.98`（最低 0.981347）。这些数字来自 Intel Iris Xe 上的观测，不是独立评审的预算。
- `tests/baseline/gpu-line-close-v1/manifest.json`：33 帧，每帧记录 `reference.png` 的 sha256，`producer` 标注 matplotlib 3.11.2 / Agg。清单只存哈希，参考图留在验收运行里。`verify_baseline` 要求 profile id、清单长度、帧 id 唯一且逐帧哈希相等；候选运行无法刷新自己的 oracle。
- SSIM 由验收工具从像素独立重算（luma、8×8 非重叠块、`C1=(0.01·255)²`、`C2=(0.03·255)²`），先校验 `[-1,1]` 再比对 `min_ssim`；`metrics.json` 中生产者记录的 SSIM 若与重算值差超过 0.05 直接失败，只作信息字段。
- 夹具：`tests/fixtures/gpu-line-close-v1/`（33 帧，`input.json` 为渲染器自身 `frame.json` 的字节）与 `tests/fixtures/gpu-line-close-timing-v1/`（small/dense × static/pan/scale/update）。
- `tools/gx-acceptance`：`supports_profile` 增加 `gpu-line-close-v1`；render-completion 端点规则覆盖该 id；benchmark 增加 `curve-closed-v1` 生成器与 `close_profile()`；`validate_inputs` 要求 8 个负载并交叉核对生成器类型；`gpu_line/image.rs` 把 `close-degenerate-single` 与 `close-degenerate-all-duplicate` 列入冻结空帧白名单（其余帧要求参考与候选两侧都有前景）。
- `paired.rs` 与 `paired_agg.py` 都接受 `close`；Agg 侧把被忽略的 CLOSEPOLY 顶点写成子路径起点。
- 冻结后的完整运行 `output/2026-11-12/084902-accept-gpu-line-close-approved/`：工程/语义/**图像 PASS**，性能 REVIEW_REQUIRED，资源 NOT_RUN，整体 REVIEW_REQUIRED（exit 2）。`standard_sha256` 为 `c8ad0cc4…`。`semantic-tests` 日志含 `gx-gpu-tests=on target=gpu_curve_contract adapter=Intel(R) Iris(R) Xe Graphics ... msaa=4`，21 项设备契约全部真实执行。
- 反向对照（`tmp/2026-11-12-c03-closepath/build_tamper_probes.py`，只改 tmp 副本）：把 `min_ssim` 抬到 0.9995 后图像闸门报 `whole-image SSIM below frozen threshold`（FAIL）；把清单里 `close-triangle-frame-0` 的哈希改掉后报 `reference image differs from the frozen baseline: close-triangle-frame-0`（FAIL）。两项都在 SSIM 与 Baseline 检查处关闭，没有静默刷新。

## 10. 复现命令

```powershell
# 生成用例、渲染候选、官方参考、对比与掩码检查
.venv-baseline\Scripts\python.exe tmp\2026-11-12-c03-closepath\build_close_cases.py
cargo build --release --locked -p gx-gpu-line --bin validation
output\build\cargo\release\validation.exe `
  tmp\2026-11-12-c03-closepath\cases-close.json <new-run-dir>
.venv-baseline\Scripts\python.exe -I `
  experiments\2026-11-11-gpu-line\validation\official_agg_validation.py <run>
.venv-baseline\Scripts\python.exe -I `
  experiments\2026-11-11-gpu-line\validation\compare_validation.py <run>
.venv-baseline\Scripts\python.exe -I `
  experiments\2026-11-11-gpu-line\validation\curve_mask_checks.py <run>

# 冻结夹具、Baseline 与新 profile
.venv-baseline\Scripts\python.exe tmp\2026-11-12-c03-closepath\create_close_fixtures.py
.venv-baseline\Scripts\python.exe tmp\2026-11-12-c03-closepath\create_close_baseline.py
.venv-baseline\Scripts\python.exe tmp\2026-11-12-c03-closepath\set_close_thresholds.py

# 统一验收（测试 + 图像 + 配对测速）
cargo accept plan --standard acceptance\standards\gpu-line-close-v1.json
cargo accept run --standard acceptance\standards\gpu-line-close-v1.json `
  --output output\<YYYY-MM-DD>\<HHMMSS>-accept-gpu-line-close `
  --execute-tests --execute-images --execute-benchmarks

# 闸门反向对照（只改 tmp 副本）
.venv-baseline\Scripts\python.exe tmp\2026-11-12-c03-closepath\build_tamper_probes.py standard-ssim.json
cargo accept evaluate --standard tmp\close-probe\standard-ssim.json `
  --evidence tmp\close-probe --output tmp\close-probe-out-ssim
.venv-baseline\Scripts\python.exe tmp\2026-11-12-c03-closepath\build_tamper_probes.py standard-manifest.json
cargo accept evaluate --standard tmp\close-probe\standard-manifest.json `
  --evidence tmp\close-probe --output tmp\close-probe-out-manifest

# 闭合/开放几何成本
.venv-baseline\Scripts\python.exe tmp\2026-11-12-c03-closepath\run_cost_probe.py

# demo
output\build\cargo\release\close_demo.exe <new-output-dir>
```

## 11. 未执行 / 待审核

- 图像：`gpu-line-close-v1` 已冻结 Baseline 与阈值并启用 SSIM 重算，运行 `084902` 判 PASS。阈值来自本机 33 帧观测分布，独立评审仍未进行；其他 GPU line profile 的阈值与 Baseline 仍未冻结，图像维持 `REVIEW_REQUIRED`。
- 性能：预算（`min_speedup`、p95 回归上限、内存预算、`baseline_sha256`）仍为 null，性能保持 `REVIEW_REQUIRED`，不自行批准。
- 资源生命周期/预算 runner 未实现：`NOT_RUN`。
- 未 commit、未 push，未清理其他助手的文件。
