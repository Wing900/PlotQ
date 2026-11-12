# Render 职责拆分与 ClosePath 静态审查

日期：2026-11-12。用户授权：拆分 Rust 文件、审查 ClosePath、提交 Git；阈值齐备时允许图像 PASS。用户规则：未经明确要求不得启动测试。本轮没有启动单元测试、设备测试、图像实验或 benchmark。

结论：Rust 模块拆分完成，构建与严格 Clippy 通过；GPU 路线与四份 WGSL 保持。ClosePath 发现两项 P1，尚待独立修复与设备回归。C03 尚未闭环；本次提交作为可构建的开发检查点。

2026-11-12 后续：两项 P1 已修复，接缝 join 改由 `line.wgsl::join_neighbours` 在闭合 run 末节点回绕后继生成，cap 端点改取去重后的生成点。用户随后授权运行测试：`cargo test -p matplotlib-gx-core --features gpu --lib --locked` 为 54 passed / 5 ignored，`GX_GPU_TESTS=1` 的 `gpu_curve_contract` 为 23 passed / 0 failed（Intel Iris Xe / DX12，MSAA4）。按新源码重跑的 `output/2026-11-12/100431-accept-close-seam-fix-final/` 工程/语义/图像 PASS、性能 REVIEW_REQUIRED、资源 NOT_RUN，33 帧图像闸门重新覆盖本轮改动；`output/2026-11-12/100736-accept-curve-seam-fix-final/` 为工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN。修复说明见 [曲线报告](2026-11-11-gpu-line-curve.md) 第 13 节与 [闭合路径报告](2026-11-12-gpu-line-close.md) 第 3、5 节；C03 仍因性能预算未冻结与资源 runner 缺失而未闭环。

## 1. ClosePath 审查发现

### P1-1：曲线恰回起点的闭合接缝缺少邻接

位置：`src-core/gx-engine/src/render/line/curve/prepare/topology.rs::commit_subpath`，以及既有 `line.wgsl::vs_join` / Round join。

触发：`MoveTo(A) → LineTo(B) → CubicTo(..., A) → ClosePath`，或末段 QuadTo 返回 A。曲线在 A 处的入射切线与第一段出射方向不同。

源码推导：

1. 尾记录为曲线，直线记录去重循环不会移除它；`last_local == start_local`。
2. `closed` 为 true，但 `seam_repeats = closed && last_local != start_local` 为 false，首尾邻接不会补齐。
3. 生成点仍是 `A, B, ...曲线生成点..., A`。首个 A 缺 predecessor，末个 A 缺 successor。
4. 既有 join shader 仅在同 run 的 `has_prev && has_next` 下生成接角。`RUN_CLOSED` 位仅抑制 Square 外扩，没有环绕取邻居逻辑；Round 端点 cap 又被关闭。

影响：接缝会漏掉应有的 Miter/Bevel/Round join，粗线和锐角可见。已有 `closed_curve_and_line_mix_uses_one_seam_join` 只检查命令数量和闭合标记，无法证明实际接缝已绘制。

后续修复须保持现有折线数学与 GPU 主路线，设计生成点的周期邻接；禁止用重复整条曲线或恢复 CPU 细分掩盖问题。需要末段曲线回起点、三种 join、不同方向和粗线的官方 Agg 对照与 seam ROI。此轮保持原行为，未改 shader。

### P1-2：退化闭合 run 去重后 Round cap 仍使用旧末点

位置：同一 `commit_subpath` 的尾点去重与 `push_cap`。

触发：`MoveTo(A) → LineTo(B) → LineTo(A) → ClosePath`，cap=Round。

源码推导：尾部 B→A 记录被弹出，留下开放 A→B 两点 run；`last_local` 已是 B，但创建 cap 时继续使用函数输入 `last=A`，最终 cap centres 为 `[A,A]`。段 strip 仍画到 B，因此 B 缺少 Round cap。

已有退化单测只检查 cap 数量为 2，没有核对两端位置。现有 `close-degenerate-two-round` 为 `A→B→ClosePath`，没有触发弹尾。

后续修复应让 cap 端点来自去重后的实际拓扑，同时保持空/单点与普通开放路径规则。需要核对 cap centres 为 `[A,B]`、比较与开放 A→B 的设备图像，并覆盖后续 MoveTo/ClosePath。

两项属于静态确定的控制流/邻接问题；本轮未量化对应像素影响。它们独立于 MSAA/Agg 的常规边缘差异，不能靠放宽阈值关闭。

## 2. 历史证据与阈值审核

历史运行：`output/2026-11-12/084902-accept-gpu-line-close-approved/`。

- `acceptance.json`：engineering/semantics/image PASS；performance REVIEW_REQUIRED；resources NOT_RUN；整体 REVIEW_REQUIRED。
- 原源码身份：`12d5fcfbd34687e5529f5bd99ba3c295f50fd7c353bac04140782c6b17ee9d9d`。
- 本轮保存的五个拆分前 Rust 文件，其内容哈希均与该运行的 `source_files` 对应项一致。
- 独立核对冻结清单中的 33 个 reference SHA-256，与历史运行中的 33 张 PNG 全部匹配。未重新生成或刷新 Baseline。
- 标准保留 MAE 6 / RMSE 22 / changed fraction 0.14 / bbox 3 px / block SSIM 0.98；未根据此次审查调宽。
- 用户已允许冻结条件齐备时图像 PASS。这里的 PASS 只代表指定设备/参数/33 帧集合满足已冻结阈值；不能代替完整闭合语义、性能与资源验收。
- SSIM 实现为 8×8 非重叠亮度块的平均值。阈值绑定该算法；与滑窗、高斯或多尺度 SSIM 的数值不能直接互换。
- 报告中的 `min_ssim=0.9995` 与 manifest 篡改负对照属于阈值/身份检查证据，无法补齐上面两种缺失的几何用例。本轮未重新执行这些对照。

同时把解耦实现写入 04 规范、03 日常流程和 06 任务模板：编码前文件职责/依赖/owner，约 500/800 行结构审查触发，交付结构说明；这项仍由代码审查执行，未声称已有机械结构闸门。

额外修复验收配置缺口：此前 `thresholds_calibrated=true` 即使某个 numeric limit 为 null 也可能进入图像 PASS 分支。现由 `Standard::validate` 拒绝缺少五项中任一项的已校准图像配置。新增边界单测源码，Clippy 已编译，未执行。

同时更新 SSIM 注释与报告 limitations，去掉“GPU-line 图像 PASS/SSIM 尚不可用”的过期表述。历史报告和运行文件原样保留。

## 3. 目录和职责

完整当前目录树见 [GPU 主路线文档](../docx/12-gpu-line-primary-route.md) 与 [line 模块 README](../src-core/gx-engine/src/render/line/README.md)。核心拆分如下：

| 原文件 | 现在的职责文件 |
|---|---|
| `line/mod.rs` | `mod.rs` facade；`types.rs` 契约；`error.rs`；`renderer.rs` 帧调度与 `renderer/diagnostics.rs` 显式读回；`draw_ranges.rs`；测试源码 `tests.rs` |
| `line/resources.rs` | `resources/mod.rs` 状态更新；`plan.rs` 容量计划；`buffers.rs`；`encoding.rs` |
| `dash/resources.rs` | `resources.rs` 更新/编码；`cache.rs` 完整转换协议；`pipeline.rs`；`buffers.rs`；`encoding.rs` |
| `curve/prepare.rs` | `types.rs`；`prepare/mod.rs` 私有准备状态；`topology.rs`；`bounds.rs`；`precision.rs`；`tests.rs` |
| `curve/resources.rs` | `resources.rs` 驻留缓存与命令调度；`pipeline.rs`；`buffers.rs`；`encoding.rs` |

选择 `curve/prepare/` 子目录，是为了让 PreparedCurve 私有字段留在父模块，拓扑/容量实现作为子模块使用；无需把所有字段暴露给整个 curve 或 crate。对外 `render::line::*` 路径保持，通过 re-export 衔接。

五个旧文件行数：1241 / 917 / 1265 / 1630 / 1032。拆分后 facade 48，renderer 约 480，solid resources 344，Dash resources 617（含回归源码），curve prepare 245，topology 535，curve resources 约 600。以职责为边界，没有强制所有文件低于某个行数，也没有创建通用 GPU 框架或转发层。

resident/pending 状态转换留在 `dash/cache.rs`；资源更新和 compute 提交顺序不变。超过约 500 行的 Dash resources 保留完整 prepare/encode 状态调度（约 125 行为单测）；curve resources 保留同一驻留状态的更新和编码（约 80 行为单测）；topology 保留一个原子子路径构建过程。三者本轮已完成职责审查，进一步细分须保持状态转换完整。

单元测试源码按原职责保留，较大的 curve prepare 测试移到其 `tests.rs`，均由 `cfg(test)` 门控。

## 4. GPU 与 CPU 分工

- GPU/WGSL：屏幕变换、solid/Round 描边展开、Dash 相位扫描与几何生成、曲线 count→scan→emit→args；GPU 固定功能光栅化与 MSAA。
- CPU/Rust：f64 权威数据与 Revision、参数校验、finite-run/子路径拓扑、anchor/local 编码、容量上界、精度 guard、显存生命周期、缓存和命令提交。
- 数据更新需要上传 GPU。静态帧复用驻留内容；纯平移通常只更新少量 uniform。曲线缩放会在 CPU 重算容量 bound，并在 GPU 重新细分。
- 普通显示走 Surface，没有 CPU 像素读回。PNG/一致性分析等显式诊断保留 readback。
- 没有恢复 CPU/lyon 三角化、CPU 曲线细分或 CPU 显示路径；本轮结构拆分没有宣称加速。

## 5. 本轮实际检查

保存区统一为 `tmp/2026-11-12-render-refactor/`，包含拆分前源码、Git 状态、WGSL SHA-256、构建/Clippy/plan 日志与静态对比脚本。临时脚本不进入产品或 Git 提交。

已通过：

- `cargo build --workspace --locked`。
- `cargo build -p matplotlib-gx-core --lib --no-default-features --locked`。
- `cargo build -p matplotlib-gx-core --lib --features gpu --locked`。
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`：包含测试 target 的静态编译，没有运行它们。
- `cargo fmt --all -- --check`。
- `cargo accept plan --standard acceptance/standards/gpu-line-close-v1.json`：CONFIG_VALID，execution=NONE，不能视为验收 PASS。
- 四份 WGSL 与拆分前 SHA-256 全部一致。
- 五个拆分文件中的 164 个函数体，经忽略注释/空白并归一化两处内部模块路径后，163 个保持一致。剩余一个测试函数把 unwrap 改为 `?` 错误传播，断言未删除。
- 全工作区 Clippy 另检出既有 `gpu_curve.rs` 两处 unwrap，一并改为显式错误传播。未改变 GPU 算法。

未执行：cargo test、pytest、设备创建/渲染、图像对照、benchmark、完整统一验收 run/evaluate。没有把旧 PASS 绑定到新源码，也没有报告本轮性能收益。

## 6. 后续闭环顺序

1. 修复 P1-1 和 P1-2，补对应语义和设备/Agg 对照用例，维持原有折线算法。
2. 用户明确要求运行测试后，执行受影响的准备/缓存/闭合设备回归与固定图像集，记录新源码身份。
3. 新增用例独立审查后升级 profile/冻结清单，保留旧版本；禁止只放宽阈值让缺陷过关。
4. 性能预算和资源 runner 分别补齐后，再决定完整 C03 是否可以关闭。

本轮 Git 提交同时收录工作树已有的 Square、Dash、Curve、ClosePath 产品与验收接线，避免留下依赖缺失的半份模块。此前各专项实验仍以原报告为证据；此次审查重点为 ClosePath、结构保持与阈值齐备约束，并未声称重新验证全部历史功能。未 push。
