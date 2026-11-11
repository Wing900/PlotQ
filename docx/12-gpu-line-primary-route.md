# GPU 折线主路线与 lyon 退出计划

**整合补充：Round fan 与无读回等待已合入同一代码树并完成 2026-11-11 最终复验。内部 Round join 使用外侧半圆扇区加内侧 join 三角；cap 保留完整圆盘。最终 `185313` 运行工程/语义 PASS，图像/性能 REVIEW_REQUIRED，资源 NOT_RUN；24 帧无硬失败。cap stride 已固定为 `3*N`，join stride 为 `3*ceil(N/2)+3`，CPU draw range、WGSL 解码和资源统计共用 `round_geometry.rs`。半圆 cap 与合并 cap draw 没有稳定整帧收益，已撤销。历史报告保留其原始算法和结果；最终证据见 [stride 修复与优化结论](../reports/2026-11-11-round-cap-stride-verification.md)。**

决定日期：2026-11-11。来源：用户明确选择 GPU 计算折线，停止 CPU/lyon 三角化路线。状态：旧 CPU/lyon 产品链路已实际删除；`render/line/` 的首版 2D GPU 折线已实现：CPU prepare、静态 WGSL、Surface/离屏同帧接入、Butt/Round cap、Miter/Bevel/Round join、MSAA target。真实 DX12 shader/pipeline 创建、23 帧 Agg 图像对照、窗口显示、typed rejection 与三组性能已执行；2026-11-11 C03 基础版收尾最终运行 `152403` 的五闸门为工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN，整体 REVIEW_REQUIRED（exit 2）。矩形绘图区裁剪归 C04，本轮未实现；Round cap/join 已实现并建立 `gpu-line-round-v1` 独立标准与证据。验证交接见 [C03 基础版收尾](../reports/2026-11-11-gpu-line-c03-closure.md)、[Round cap/join](../reports/2026-11-11-gpu-line-round-cap-join.md)、[GPU 折线首版验证](../reports/2026-11-11-gpu-line-validation.md) 与 [统一验收首轮](../reports/2026-11-11-gpu-line-unified-acceptance-run.md)。

## 1. 来源与工作区

```text
matplotlib-GX-dev/
├── matplotlib/       # 官方源码，CPU/Agg 正确性参考
├── pygfx/            # GPU 算法源码参考，独立 Git 仓库，只读
└── matplotlib-GX/    # GX 产品、实验与证据
```

pygfx 从 `matplotlib-GX/tmp/gpu-line-research/pygfx/` 移到工作区同级，完整保留 Git 元数据。固定参考 commit：`ef3907c3c7e8767b9028318b0be8cde63358ea9e`，BSD-2-Clause。旧研究报告中的路径为历史位置；按相同仓库内路径在新位置查找。不复制 Python 框架作为产品运行依赖，不增加指向参考 checkout 的 Cargo/path 依赖。移植源码须同时保留许可证、版权声明和修改说明，随实际移植进入版本管理；报告引用作者文章时单独遵守文章许可。

## 2. 目标执行边界

- CPU 保留 f64 权威输入、Revision、事件、刻度、布局和资源调度。
- 仅数据改变时，CPU 扫描有限 run、选择 anchor、编码 local 点并上传。现有 model 仅支持全量替换，不虚构 append/脏区间 API。
- GPU 从驻留 storage 点读取邻接数据，完成坐标变换、线宽、Join/Cap 展开及光栅化。参考 pygfx 的每节点 6 虚拟顶点方案；GX 用 segment/join 两条 strip，每 strip 6 顶点/node，合计 12N 顶点、每 run 2 draw。独立实现静态 WGSL。
- 支持范围内的静态重绘、平移、缩放、Resize/DPI 变化不做 CPU 全点变换、三角化或点上传。按 line/chunk 更新少量参数，另记录 chunk/run 数和调度成本。
- 普通显示只走 GPU Surface；离屏和按需读回复用既有设施。官方 Agg 继续独立 CPU 出图，作为图像参考。
- 不建设自动 CPU 几何 fallback；不支持的能力、超出精度预算和设备限制均显式报错。

## 3. 模块与依赖

```text
model/line/              保留：权威数据与提交
solve/axis/              保留：刻度与标签
solve/transform/         保留：f64 数学定义、view 参数与参考计算
render/line/             新主路线，首版 2D GPU draw/WGSL 已实现
  mod.rs                 入口、能力矩阵、Cap/Join、typed error、LineRenderer
  prepare.rs             数据变更时分段、anchor/local、精度元数据
  resources.rs           GPU 驻留点容量与 Revision 职责（当前无 buffer）
  pipeline.rs            外层 target 与 binding/绘制编码边界
  line.wgsl              segment/join 两条 triangle strip 的静态 2D 展开
render/surface/          保留并适配：获取目标、呈现
render/offscreen/        保留并适配：离屏目标
render/readback/         保留：导出与图像对照
render/diagnostics/      保留并适配：CPU/GPU 计时与工作量
```

数据准备不创建窗口或发起 present。绘制管线接受外层提供的目标，在同一帧中与其他图元共享编码和有序合成，禁止为每条线单独 clear 画面。solve 不引入 wgpu。实验调用正式模块，产品不依赖实验。无需预先创建没有实现的 Rust 空模块。

### 当前已落实接口

```text
model::Line2D (f64 authority)
  + LineView { LinearTransform, dpi }
  + LineAppearance { cap, join, miter_limit }
        ↓
LinePreparer::prepare(line, view)
  -> PrepareOutcome { prepared, data_changed, view_changed }
  -> PreparedLine { f64 anchor, f32 local points, runs, max_abs_local }
        ↓
LineRenderer::prepare_frame(device, queue, target, requests)
  -> LineFramePlan { items, stats }；点/run-id 必要时上传
        ↓
LineRenderer::encode(&existing_pass, &plan)
  -> segment/join triangle-strip draw；外层 pass 已 clear
```

外层 target 提供共享 device/queue、render pass、MSAA target/resolve view 和单次 clear；line 模块不 clear、不 present、不读回。GPU 编码入口为 `LineRenderer::prepare_frame` + `LineRenderer::encode`，shader 文件为 `render/line/line.wgsl`。能力矩阵 `LineCapabilities::CURRENT` 标记 2D/opaque/Butt/Round/Miter/Bevel/MSAA4 已实现，Square cap、dash、透明与 CPU fallback 不支持。Round 使用 triangle-list 圆盘 fan；密集折线的实测成本单独报告。

缓存不变量：`LinePreparer` 绑定单个 `LineId`，身份变化时清空并重建；`LineFramePlan` 携带准备时的单调 `frame_id`，`encode` 拒绝已被新 prepare 取代的旧计划，`remove_line`/`clear` 也使旧计划失效。每条 run 两条 strip，合计 12N 顶点、2 draw/run。

## 4. lyon 退出与删除结果

停止新增 CPU mesh 产品能力。以下旧链路已于 2026-11-11 实际删除：

- `geometry/stroke/` 的 CPU lyon 三角化实现及只服务该实现的 `GeometryError`、mesh 类型和重导出。
- `render/stroke/` 的旧 mesh 上传、重复颜色打包、pipeline 和 `stroke.wgsl`。
- Cargo 中不再被其他能力使用的 `lyon_tessellation` 直接依赖及其 lock 条目；lock 由 Cargo 正常解析更新。
- 旧 mesh 专用 `tests/unit/stroke.rs`、`gx-stroke-comparison` 与 `gx-gpu-offscreen` 可执行 target/source；旧实验说明保留，官方 Agg 脚本迁到 `experiments/2026-11-11-gpu-line/`。

保留：common finite-run 语义、`Line2D`、Revision、`solve`/axis、f64 变换数学定义、Surface、离屏、读回和通用诊断设施。历史报告和原始证据保留，不篡改旧结果。

没有保留兼容 mesh，没有把旧三角化搬到别处换名，也没有自动 CPU fallback。官方 Agg 继续作为独立正确性参考；GX CPU mesh 不再承担图像 oracle。

## 5. 分阶段交付状态

1. 数据/精度协议：**首版已实现**。`prepare.rs` 固定 anchor/local 编码、finite run、重复点折叠、Revision 消费和精度 guard；`resources.rs` 已接入 points/run-id/uniform buffer 与容量/Revision 状态。
2. GPU 子集：**已实现**。2D 线性/反向轴、单色 opaque、屏幕宽度、Butt/Round cap、Miter/Bevel/Round join、miter limit、MSAA 4x；NaN/Inf 断线、重复点与空/单点策略由 prepare 分段。Square cap、dash、透明、曲线仍单列。
3. 接入：**首版完成**。Surface/离屏/窗口 demo/诊断已改用 `LineRenderRequest`；同帧先 prepare，再在一个已有 render pass 中 clear 一次并编码多线/多 run。
4. 验证：**已执行**。核心契约 52/52、验收工具 19/19；真实 Intel Iris Xe / DX12 / MSAA4 离屏 23 帧基础图像与 24 帧 Round 图像对照官方 Agg，硬性失败 0，图像 REVIEW_REQUIRED；窗口捕获为历史证据；静态/缩放/更新性能已测量。
5. 统一验收：**C03 基础版收尾与 Round 复验已执行**。C03 历史运行 `152403` 的 `gpu-line-v1` 为工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN。最终 `gpu-line-v2` 运行 `output/2026-11-11/165452-final-gpu-line-v2/` 为工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN；最终 `gpu-line-round-v2` 运行 `output/2026-11-11/164521-optimized-round-v2/` 同状态。源码 `570be9e7…`，23+24 帧无硬失败；small p95 与 dense p95 仍退化，预算未冻结。图像阈值、Baseline、SSIM、资源 runner 仍未冻结/实现。详见 [复验与优化报告](../reports/2026-11-11-round-verification-optimization.md)。
6. 主性能端点：**已改为 render-target completion**。`gpu-line-v2` 从更新前计到官方 Agg `canvas.draw()` 返回或 GX 本次 submission 的 `Device::poll(Wait)` 完成，双方无 CPU 像素读回；`gpu-line-v1` 保留为历史读回/导出 profile。最终 `165452` 与 `164521` 均为 REVIEW_REQUIRED，small p95 与 dense-update p95 仍退化，预算未冻结。详见 [主端点交接](../reports/2026-11-11-gpu-line-render-completion-baseline.md) 与 [复验与优化报告](../reports/2026-11-11-round-verification-optimization.md)。
7. 后续：C04 矩形绘图区裁剪尚未实现；Round cap/join 已实现并完成 24 帧复验，仍保持 experimental。join 采用外侧半圆扇区加内侧三角，cap 保留完整圆盘；Round/Round 每 run 4 draw。

## 6. 精度和验收

anchor/local 是候选编码，不是精度保证。f64 anchor 与 view_origin 之差在 CPU 计算；`prepare.rs` 已保存 local 上界并在视图变化时用 O(1) 误差预算复核，超预算返回 `PrecisionBudgetExceeded`。误差预算尚未包含实际 shader 运算、顶点展开和光栅化差异。单 anchor 无法保证深度缩放；首版声明支持范围并校验，超出报错；后续高低位编码/分块方案独立论证，不能缩放时隐式重新编码全点而声称零上传。

工作量闸门：数据不变时，CPU 全点遍历=0、CPU 三角化调用=0、点上传字节=0；稳态不创建 buffer/bind group；显示 readback=0。GPU 仍每帧执行顶点/片元工作，不声称开销归零。

正确性：关键坐标对 f64 oracle；图像对锁定 Matplotlib/Agg；覆盖断线、尖角、反向轴、宽度、DPI、巨大偏移和支持边界。沿用语义与图像双闸门，未冻结图像阈值时保留 REVIEW_REQUIRED。

性能：主端点分别测静态重绘、缩放平移、全量替换；配对、相同画质/分辨率。`gpu-line-v2` 不含像素读回，`gpu-line-v1` 的读回结果只作历史/导出参考，不能与新端点拼接成加速结论。基础 Butt/Miter/Bevel 每次 run 提交两条 strip、合计 12N 顶点与 2 draw；Round/Round 优化后为 segment `6N`、cap `2*3*N_arc`、join `3*ceil(N_arc/2)+3` 顶点/内部节点，合计 dense 2 pt 344,082 顶点与 4 draw/run。旧 6N 假设不能沿用；收益必须实测。记录 CPU 活跃时间、Render Pass GPU timestamp、上传字节、分配/资源创建、draw/submit 次数和帧延迟。普通 timestamp 不直接拆分 Vertex/Fragment 时间；submit 返回不等于 GPU 完成。无阈值或正式对照时只报告测量。
