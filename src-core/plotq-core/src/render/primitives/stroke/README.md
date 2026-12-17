# GPU 折线模块（render/line）


状态：**2D GPU 折线已实现 Butt/Square/Round cap、Miter/Bevel/Round join，以及 Dash（pattern/offset/cap/join）；真实 DX12 离屏、官方 Agg 对照、typed rejection 与性能已执行；Dash/Square/Round 证据仍待阈值/Baseline 审核。**

参考：pygfx commit `ef3907c3c7e8767b9028318b0be8cde63358ea9e`，BSD-2-Clause；许可证与修改说明见同目录 `LICENSE-pygfx.txt`、`NOTICE.md`。

## 首版范围

- 2D 线性/反向轴；单色 opaque；Butt/Square/Round cap；Miter/Bevel/Round join；miter limit；MSAA 4x。
- Dash：`dash_pattern`、`dash_offset`、独立的 dash cap/join；NaN/Inf 分段、重复点、DPI/线宽/非等比缩放。
- `Path2D` 曲线描边（`curve/`）：`LineTo`/`QuadTo`/`CubicTo`/`ClosePath`，GPU count→scan→emit 展开，0.25 px 屏幕空间容差。
- 不包含半透明、填充、clip、逐点样式、3D；曲线或闭合路径与 Dash 的组合明确拒绝。
- 外层负责 render pass、单次 clear、MSAA target/resolve、submit/present；本模块只向已有 pass 编码。
- 禁止 CPU 三角化 fallback。

## 2026-12-16 采样线更新

`LineData::sampled` 由模型保存固定轴及 Y，`Line2D::exchange_y` 复用坐标轴，`exchange_points` 交换普通 XY。公开 `points()` 会为采样线按需展开 XY，公开 prepare 与虚线仍提供完整坐标和长度。仅内部共享实线可在上传事务中直接生成 Y。每条线的 80 字节 uniform 在偏移 68、72 记录布局与步长。节点编号和 run id 沿用原始坐标下标。坐标租约仍按每点 8 字节预留，内部按 Y、可选 X 依次放置，奇数点不插入填充。保留旧的普通 XY 布局用于合并上传及独立缓冲区。此次新增路径只在 Metal 副本上完成硬件核对，尚未实测 DX12。

## 2026-12-16 实验性拐角筛选

`experimental-join-filter` 默认关闭。合成事务在上传后、图形 pass 前检查离屏单条线与缓存状态，限制为 Apple M3 Metal 4× MSAA。命中时 `renderer/join_filter.rs` 根据当前 Arena 与动态 uniform 偏移绑定输入，按每段一个线程筛选线身及相邻内部拐角。两个阶段复用 `line.wgsl` 的 `segment_corners` 和 `join_corners`。

CPU 按 `indexed.rs` 的 8192 段区块分层抽四段，计算屏幕长度乘线宽，单段面积封顶 0.5 平方像素。均值 A 对应分数 1 − A / 0.16。分数非正的块直接绘制，其余块以正分乘段数求和，低于 100000 时线身全部直绘。该经验规则只选择计算工作量。四个 u32 的掩码由 CPU 和 GPU 共用，尾块只绘制有效段。

`renderer/join_filter.wgsl` 用 1/256 像素网格，边函数向外留一个单位。接触视口边缘或任一方向超过 8 像素时保留。包围盒只跨一个采样行且宽度小于两像素时检查至多两个位置，其余沿用四采样点遍历。硬件完成最终覆盖。

支持 SUBGROUP 时，等间距 X 的直接块可由 `use_prefix` 选入局部去重。每块中央对齐的 32 段用屏幕纵向总变差减去极差估计重复行程。能放进预计窗口时以 4 × 线宽 × 重复行程 / 32 计分，其余记零，平均大于 1 时启用。此估计只选管线。计算阶段仍收到原始分块掩码，绘制阶段关闭直接块，避免重复提交。

`renderer/coverage.wgsl` 以组内包围盒中点为锚，沿长边选择 2×4 或 4×2 窗口。32 位掩码逐位对应同一空间采样。非 32 线程子组、视口某轴超过 8192 像素、触边或窗口外的直接绘制段保留。原非直接块沿用逐三角形筛选。

线身由 abc、cbd 两片组成。以窗口锚点为原点，令 A = a+b+c+d，U = c+d−a−b，V = b+d−a−c，Z = a+d−b−c。Z 表示两端截面向量之差。沿 U 和 V 的两个未归一化法向 n，用 D = |cross(U,V)| 和余量 h = |n·Z| + 4δ‖n‖₁ 预计算阈值。每轴 δ 取一个定点单位。采样 p 的两个投影 |n·(4p−A)| 都严格小于对应 D−h 时写入内界，都不超过 D+h 时写入外界。任一内阈值非正都会使内界为空，无需另判凸性。外界按三角形的凸组合约束，内界依赖两片沿共享边无缝填充。

排他前缀或合并此前内界，外界没有新增位时跳过整对。若内外界成立，每个采样的首次实际命中必保留。每轴一格为实测余量，尚未证明全部硬件行为。

拐角和线身各有独立记录区。每个节点至多写一条记录，单三角形从前端写入，成对命中从后端写入。绘制时按原绕序解码。原子追加会打乱顺序，因此仅用于单色不透明实线。每帧清零前 64 字节间接参数，同时更新末尾 16 字节掩码。记录扩容时重建对应读取绑定。统计按实际命令计数。详见 [API 手册](../../../../../../docs/plotq-api.md#实验性拐角筛选)。

## 文件职责

```text
render/line/
  mod.rs                   声明与公开 re-export
  types.rs / error.rs      请求、样式、能力矩阵与错误
  renderer.rs              驻留 owner、target/plan 防错与 draw 编码
  renderer/prepare.rs      请求校验与 resident 更新
  renderer/compute.rs      compute 编码与实际调用统计
  renderer/diagnostics.rs   显式状态/点读回，与普通显示分离
  frame.rs / frame/tests.rs plan、统计类型与独立回归源码
  draw_ranges.rs           精确 draw range
  prepare.rs               Line2D 分段、anchor/local、精度
  resources/
    mod.rs                 实线更新、Revision 缓存
    plan.rs                容量与 draw 成本
    buffers.rs             Buffer、bind group、容量增长
    encoding.rs            上传字节 ABI
  pipeline.rs              帧计划与实线 pipeline
  round_geometry.rs        共享 stride 与弦高数学
  line.wgsl                GPU segment/join/Round 展开
  dash/
    mod.rs                 参数、单位、相位与容量规则
    cache.rs               resident/pending 转换
    resources.rs           更新、compute 与 draw 调度
    pipeline.rs            Dash pipeline
    buffers.rs             Buffer 与 bind group
    encoding.rs            pattern/run/uniform 编码
    dash.wgsl / dash_render.wgsl
  curve/
    mod.rs / types.rs      公开契约、容差、上限
    prepare/
      mod.rs               PreparedCurve 私有状态与缓存
      topology.rs          子路径、ClosePath 与命令编码
      bounds.rs            容量 bound（CPU，无细分）
      precision.rs         anchor/local 精度
      tests.rs             准备逻辑回归源码
    resources.rs           曲线驻留缓存与 compute/draw 调度
    pipeline.rs            count→scan→emit→args pipeline
    buffers.rs             容量增长与 bind group
    encoding.rs            命令/参数字节 ABI
    flatten.wgsl           GPU 曲线细分
  tests.rs                 帧代号、draw range 等回归源码
```

## 数据与失效

- `PreparedLine`：`f32(p - anchor)`，每个 point 一个 run id。
- `LinePreparer` 绑定一个 `LineId`；身份变化时清空缓存并重建，不能只比较 data Revision。
- data revision 变化：重扫 finite runs、折叠相邻重复点、上传 points/run ids。
- view/style/target 变化：只写 64-byte uniform；不遍历点、不重传 points。
- 空/单点/全重复线：不产生 draw；外层仍可 clear/present 空背景。
- `LineFramePlan` 携带准备时的 `frame_id`；准备新帧后编码旧计划返回 `LineError::StaleFramePlan`。`remove_line`/`clear` 也会使旧计划失效。

## 绘制编码

整条实线替换时，prepare.rs 对至少 32768 点的无需弧长输入尝试连续编码。逐轴核对像素误差，验证相邻编码值没有重复，失败时清空候选并由通用编码器处理。resources/update.rs 在小端共享 Arena 上借用坐标字节，保留上传暂存和合并写入。resident_runs 保存已安排写入的完整分段范围，每段占 8 字节有效数据，容量可复用。换租、代次变化、分段边界变化或批处理丢弃编号写入后，下一次逐线绘制重建编号。

共享 Arena 的单段长实线在完整准备时可建立每 1024 条线段的二维包围盒。相邻块共享端点，局部覆盖只扩大受影响的包围盒，全量准备重建。visibility.rs 按着色器所用 f32 变换检查屏幕范围，计入斜接上限、方端帽和两个像素余量。保留首末相交块及相邻点，折返时不剔除范围中间的块。仅在完整 run id 写入数据准备后缩短提交区间，避免生成假端帽。完全不可见仍提交必要的数据更新，绘制次数为零。圆端帽、圆连接、虚线和多段不缩短。资源计划的点容量以完整编码为准，帧绘制统计以实际提交区间为准。

普通二维实线按提交的连续段长度分别选择拓扑。少于 32768 点或超出有符号 base_vertex 范围时，Butt/Square/Miter/Bevel 沿用两条非索引 triangle strip，合计 12N 顶点、2 draw/run。Square 不增加顶点或 draw。

较长连续段使用 indexed.rs 的 u16 索引表，保留原 WGSL、绕序和对角线。线段取原条带每节点的 4、5、6 和 7 号位置，拐角取内部节点的 1 至 4 号位置。每批最多 8192 个线段或拐角，base_vertex 分别从段首和首个内部点开始推进。线段提交 6(N−1) 个索引，Miter/Bevel 另提交 6(N−2) 个，调用次数分别为对应图元数除以 8192 后向上取整。Round 扇形、虚线、曲线路径和投影三维路径仍用原方法。每套颜色和深度管线各新增两个三角形列表管线，LineRenderer 首次需要时分配并复用 192 KiB 索引表。统计中的顶点数对索引路径计提交的索引项，不能据此推断顶点着色器调用次数。

```text
segment strip: 6 vertices/node，只保留跨 node 的段矩形三角形
join strip:    6 vertices/node，只保留 node 内 join 三角形
```

Square cap：在 `vs_segment` 中，run 首 node 的 start 截面沿屏幕出射方向后移 `half_width`，run 末 node 的 end 截面沿屏幕入射方向前移 `half_width`；两侧仍为 `±half_width` 法向。公式来自 Agg `math_stroke::calc_cap` 的 `square_cap` 分支，对应 Matplotlib `solid_capstyle="projecting"`。反向轴与 DPI 使用变换后的屏幕坐标；零屏幕方向不外移。

Round：
- cap 端点画 radius=half_width 的完整圆盘，stride 为 `3*N_arc`，每个端点一次 draw。
- 内部 join 画外侧弧扇区加内侧 join 三角；外侧弧使用 `ceil(N_arc/2)` 个扇区，stride 为 `3*ceil(N_arc/2)+3`。join 的 sweep 最多 π，角步长与完整圆盘相同。
- cap 与 join 的 stride 分开定义；`round_geometry.rs` 是 CPU draw range、资源统计与测试的单一来源。`shader_uses_the_same_stride_formulas` 与多点/多 run range 回归防止再次混用。
- `join=Round` 时跳过 join strip；`cap=Round` 时在 run 两端加 cap 圆盘。cap 与 join 各用一条 triangle-list pipeline。
- 自适应 `N_arc=clamp(ceil(pi/acos(1-0.2/half_width_px)),8,32)`，目标弦高 <=0.2 px。
- 典型 2 pt @100 DPI（h≈1.39 px）N=8：cap 24 顶点/端点，join 15 顶点/内部节点；dense 单 run 总顶点 344,082、4 draw/run。

多 run 顺序 draw；多线共享同一 render pass 和一次 clear。
MSAA 只由外层 target 提供；fragment 只输出 opaque 颜色，不做 alpha AA 或形状 discard。

## Dash

Dash 走独立资源与 pipeline；实线不创建 dash buffer，也不执行 dash compute。

- 语义锁定 Matplotlib 3.11.2/Agg：pattern/offset 为 point；`lines.scale_dashes=True` 时乘 linewidth，再乘 `dpi/72`；奇数 pattern 复制一次；负 offset 使用正模（`-2 % 9 = 7`），offset 按原始 pattern 总和归一化；每个 finite run 从相位 0 重新开始。
- 屏幕上逐段长度在 GPU 计算，相位按周期取模；不累积 f32 绝对长度，不做每帧 CPU 逐点变换或三角化。
- cache key 分离 phase、geometry、uniform：仅平移只改 anchor uniform；offset/cap/join 只重三角化；scale/resize/DPI/linewidth/pattern period 才重扫相位。
- cap/join 使用 dash 自己的样式；Round cap 为完整圆盘，Square 沿段方向外伸 `half_width`，Butt 无；dash 跨节点时使用 join，dash 起止在节点时使用 cap。
- 顶点容量增长只重建 vertex buffer 与相关 bind group，保留 cumdist/scan bind group；无重新分配时不重扫。
- prepare 只更新 pattern/uniform/cache key；counter 与 indirect args 的清零在 `encode_compute` 内、tessellate 之前执行，返回 resident 几何不会破坏已缓存绘制。
- 超限、非法 pattern、非有限值、相位/长度精度超预算均返回 typed error。
## 曲线

`Path2D` 与实线 `Line2D` 并行；曲线路径不影响实线/Dash 的 prepare、缓存与 draw 成本。

- 数据：`model/path.rs` 提供 `MoveTo`/`LineTo`/`QuadTo(CURVE3)`/`CubicTo(CURVE4)`/`ClosePath`。`QuadTo` 按 Matplotlib 3.11.2 `src/_path.h` 转成三次 Bezier；子路径用 run id 分隔。
- CPU：`curve/prepare/` 只做命令校验、anchor/local f32 编码、按 `4*sqrt(6*max|D|/(8*tol))+8` 估计每命令叶子上限并设置容量；不做逐帧采样或细分。
- GPU：`curve/flatten.wgsl` 沿用 Agg `curve4_div` 的平坦度判定，按 count → exclusive scan → emit → indirect args 四段 compute 展开。判定在屏幕空间进行，容差由 `CurveTolerance` 给出，默认 0.25 px，`agg_parity()` 为 0.5 px。
- 描边：生成折线通过 `draw_indirect` 复用现有 segment/join/cap pipeline；`@group(0)` 的 per-path bind group 建在生成点缓冲上，生成点不回读 CPU。
- 缓存：命令按 data revision 上传；scale/tolerance/depth/每曲线上限变化只重算 bound 并重新展开；纯平移与静态帧零上传、零展开；join stride 变化只重跑 args。
- 限制：深度 16（硬上限 20）、每曲线 4096 段、每路径 1,048,576 点、65,535 命令。任一状态位（depth/leaves/capacity）置位时四条 indirect 记录全部清零（失败关闭），`read_path_status` 读回 `CurveStatus`。
- 曲线 + Dash 以 `LineError::Unsupported { feature: "dash curve path" }` 明确拒绝。
- 顺序：scan 按命令连续分块（每个线程一段连续命令），offsets 始终跟随命令顺序。`gpu_curve_contract::scan_preserves_command_order_at_workgroup_boundaries` 用 255/256/257/512 条命令逐点核对，`scan_orders_mixed_expansion_lengths` 覆盖同帧不同展开长度与多子路径。
- 失败关闭：`cs_args` 写四条 indirect 记录（segment、miter/bevel join、round join、round cap），任一状态位置位时四条全为 0；round cap 不再走直接 draw，因此不会在失败后留下端点圆点。
- 诊断：`read_path_status` 与 `read_path_points` 都提交复制并等待，只能在测速端点之外调用；后者读回 anchor-local 生成点，供几何误差检查。
- 几何：`expansion_stays_within_the_screen_space_tolerance` 对 quad、拐点、尖点、近直线、大鼓包五条曲线做双向偏差检查，真曲线与生成折线的距离都不超过 `CurveTolerance::max_error_px()`。

## 闭合子路径（ClosePath）

`ClosePath` 把末点连回子路径起点，接缝使用 join，不产生首尾 cap。没有新增描边 pass：闭合状态在 prepare 期编码成生成点邻接。

- 拓扑：`curve/prepare/topology.rs::commit_subpath` 为闭合 run 在生成点首部重复“末个不同顶点”、尾部追加“子路径起点”，因此接缝是普通内部节点、闭合弦是普通 segment。末段正好回到起点时没有闭合弦可重复，run 以首节点的重复点收尾；`line.wgsl::join_neighbours` 把这个末节点的后继回绕到 run 首节点之后的第一个生成点，接缝 join 因此在末节点生成一次（Miter/Bevel/Round 各走既有分支），首节点依旧没有前驱，不会生成第二个。回绕用 `run_first_node` 二分查找，上界是当前节点，不会读到容量缓冲里未写入的尾部。
- 标记：run 的 id 带 `CLOSED_RUN`（`0x80000000`），由 `curve/flatten.wgsl::run_tag` 写入每个生成点；`line.wgsl::run_is_closed` 读它并关闭 Square cap 的半宽外扩。
- cap：Round cap 走独立 pass，端点取自去重后的生成点：弹出“回到起点的尾记录”后，末个 cap 落在实际末点而不是子路径起点；全闭合路径的 `cap_count` 恒为 0，cap 上传字节为 0。
- 退化：尾点等于子路径起点的直线记录先被弹出（不产生零长度接缝）；生成的设备顶点数 < 3 时按开放 run 描边并保留 cap（与 Agg 的 `< 3` 退化规则一致，曲线弦精确时同样适用）。
- 之后继续绘制：`current` 重置为子路径起点，新 run 是带 cap 的开放 run；连续 `ClosePath` 被跳过；子路径之间不连接。
## 已知限制

- fan 上限 32 时，0.2px 弦高目标仅在半宽约 41.53px 内可满足；更粗线条的误差策略待处理，不宣称质量已达标。
- miter 超限退化为 bevel；Round join 对折返/近 180° 使用外侧半圆扇区，产生端部半圆，不再退化为两段 butt 端。
- 单 anchor 精度超预算显式失败；未实现 chunk/LOD。
- 未实现设备丢失恢复、多线 arena、自动缓存淘汰；外层提供显式 `remove_line`/`clear_line_resources`。GPU timestamp 仅存在于诊断入口，不进入正式 paired 样本。
- Round 的 N_arc 上限 32 对应半宽约 41.53 px（全宽约 83.07 px）后不再满足 0.2 px 弦高；更粗线宽需单独审核。
- Round/Round 每 run 4 draw；多 run/多线固定 draw 成本尚未专项测量。
- 半透明、填充、clip 与曲线+Dash 仍不在范围内；曲线与闭合路径只支持 2D 线性变换、opaque 与 MSAA4。
- Dash 的极小 Butt on 区间（约 0.001 pt）在 Agg 上不可见，PlotQ MSAA4 可能因采样格点出现 1 px 灰列；该亚像素量化边界列为 REVIEW_REQUIRED，不进入冻结图像 profile。
- Dash 的顶点容量上界按最小正 interval、run 重启、点数与 cap/join stride 保守计算；超限返回 typed error，不静默截断。
- Square 的端点外移复用 segment strip；没有新增顶点/draw，但极短线与折返端点会与相邻段重叠，按 opaque 覆盖语义绘制。零屏幕方向（例如变换后重合）不外移，保持项目现有退化语义。
- 闭合路径的重复点判定用 anchor/local f32 精确相等，Agg 用设备空间 `1e-14` 距离；不足一个设备单位的差异在 PlotQ 会保留一条极短闭合边，接缝仍是 join 而非 cap。`gpu-line-close-v1` 已冻结 Baseline 与图像阈值（含 SSIM 下限），图像闸门可判 PASS；曲线 profile 的阈值仍未冻结，其图像与性能保持 REVIEW_REQUIRED；资源 runner 为 NOT_RUN。


## 2026-11-12 结构审查与证据边界

本轮拆分 Rust 职责，四份 WGSL 字节保持一致；缓存、拓扑和容量计算保持原有行为。数据变更会上传控制点/命令，静态帧复用显存，纯平移通常只更新 uniform；曲线缩放仍会在 CPU 重算容量 bound。普通 Surface 显示没有 CPU 像素读回。

ClosePath 静态审查发现的两项 P1 已修复：末段曲线恰回起点时，接缝 join 由 `join_neighbours` 把闭合 run 末节点的后继回绕到首节点之后补齐，Miter/Bevel/Round 各走既有分支；退化 `A→B→A→ClosePath` 删除重复末点后，Round cap 端点改取去重后的首末生成点。准备级单测（`cap_endpoints_follow_the_topology_left_by_close`、`cap_endpoints_after_close_keep_the_next_subpath_intact`）与文本契约 `closed_seam_join_wraps_to_the_next_node_of_the_run_start` 已通过（`cargo test -p plotq-core --features gpu --lib`：54 passed，5 ignored）；两个设备用例（`degenerate_closed_run_caps_match_the_open_segment`、`closed_seam_join_covers_a_returning_curve_corner`）在 Intel Iris Xe / DX12 上通过（`gpu_curve_contract`：23 passed）。历史 33 帧图像与 8 组配对测速属于修复前源码；修复后按新源码重跑，`output/2026-11-12/100431-accept-close-seam-fix-final/` 的 33 帧图像闸门 PASS、性能 REVIEW_REQUIRED、资源 NOT_RUN，`output/2026-11-12/100736-accept-curve-seam-fix-final/` 为图像/性能 REVIEW_REQUIRED，两者 `image_source_relation` 都是 `same_source_content`。C03 仍因性能预算未冻结与资源 runner 缺失而尚未闭环。


## 2026-11-15 透明帧主路线

- 透明描边统一进入 Ordered MSAA4 Depth 路线；Artist 顺序、Clip、Dash、Curve 与文字共享单帧协调器。
- 历史 Coverage/Composite 路线、Feature、API 与专属资源已从产品树删除；历史实验和报告继续提供审计证据。
- `LineFramePlan::slot_kind` / `slot_planned_draws` / `has_dash` 服务 Ordered Batch Planner；不复制点、不做 CPU 三角化、不读回。

### 提交、导出与呈现协议（复审 R1/R2/R3）

- `encode_compute_tracked` 只把本帧编码过的 Dash/Curve compute 记为 pending；`commit_compute` 在 `Queue::submit` 之后确认，`abort_compute` 在 encoder 被丢弃时恢复同一 revision 的请求。两者都先校验 plan 的 renderer instance：外来的 plan 返回 `PlanInstanceMismatch`，不改 pending、computed 或 resident；同实例的旧 generation 仍可确认/中止，按 frame id 只处理自己的记录。只恢复本帧实际编码的资源，之前成功提交的 resident 不被牵连；下一次 tracked encode 还会自动丢弃更早的未确认记录。
- `LineRenderer::encode_compute` 保留旧的“编码即提交”契约，供 opaque 路径继续使用。
- 场景导出绑定“成功提交过的 scene generation”，纹理存在不等于可导出；重建/失败/resize/release 后导出被拒绝。
- present 初始化以 adapter 的实际 format 为准；配置失败后下一帧重试，不用“executor 已存在”代替“adapter 已就绪”。

### 2026-11-13 调度产品接入契约

- 外部提交优先调用 `commit_submission(queue, plan)`，统一 owner 检查、compute/upload 确认与 arena 完成通知。`commit_compute` 仍保留 compute-only 语义；单独使用它无法回收 arena 的退役租约。内部所有普通、stamped、composite、depth和Surface帧提交均走统一确认。
- `after_submit` 返回 `Result`，外来 plan 在注册回调前返回 `PlanInstanceMismatch`。队列必须属于renderer的device，确认只可发生在实际submit之后；同实例旧代号可确认。
- solid uniform=80 B，offset64为point_base，offset68..80为padding；arena动态slot=256 B，independent动态offset=0。Dash独立layout不变。
- arena/independent后端切换使数据与uniform驻留key失效；相同revision也需要填充新buffer。Dash和Curve保留独立buffer，solid可用于opaque与depth透明路线。
- 透明主路线的完整状态见根README与调度实验计划14。
