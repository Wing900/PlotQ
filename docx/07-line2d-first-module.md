# 第一个 Rust 模块：Line2D 输入与更新契约

状态：experimental。本文描述 `src-core/gx-engine/src/model/` 的 Line2D 输入/更新契约，以及 `geometry::finite_runs` 的原始有限段迭代器。旧 `geometry::StrokeGenerator`/`render::stroke` 已于 2026-11-11 删除；新 GPU 折线入口在 `render/line/`，首版 prepare、静态 WGSL 与 Surface/离屏接入已实现，详见 [GPU 折线主路线](12-gpu-line-primary-route.md)。Python 绑定与完整图表兼容性尚未验收。

## 1. 职责与支持范围

| 类型/模块 | 输入 → 输出 | 所有权与成本 |
|---|---|---|
| `LineData::from_points` | `Vec<[f64; 2]>` → 连续坐标 | 移交 allocation，无逐点复制；无隐式 f32 转换 |
| `LineData::from_xy` | 等长 X/Y slice → 连续坐标 | 明确 O(n) 交错复制；长度不匹配返回错误 |
| `LineStyle` | sRGB RGBA、point 宽度、visible | 固定大小 Copy 值；进入模型时验证 |
| `Line2D` | ID、数据、样式 → 已提交输入 | 模型独占数据，getter 返回只读借用或 Copy 值 |
| `LineUpdate` | 预期 commit Revision、可选数据/样式 → 一次更新 | 消费式提交，禁止提交后共享可变数组 |
| `finite_runs` | 已提交数据 → 有限连续段 slice 迭代器 | O(n) 扫描，无分段数组分配或坐标复制 |

坐标使用数据空间 f64。空数据、单点、NaN、±Inf 均可存储；任一坐标非有限就断开路径。`finite_runs` 仅产出至少两个点的段，单点当前无法产生实线边。非有限原值保留在模型，禁止预先删点后跨断点连接。

宽度单位为 typographic point，1 point = 1/72 inch；允许有限非负值，零宽度表示无 stroke。RGBA 为未预乘 sRGB，四通道分别限制在有限 [0, 1]。这些是 GX 初始输入契约，尚未对 Matplotlib 行为做完整对照。

LineStyle 当前未直接表达 dash、marker、cap/join、clip、zorder、scale、transform、自动范围、axis 或 text；Dash 通过 `LineDash` 独立请求提供 pattern/offset 与 dash cap/join，新增几何请求通过独立类型提供初期变换/描边选项。`finite_runs` 本身仍不处理 log scale 非法域、显示空间溢出或裁剪。后续适配器需要逐项报告实际支持状态，不能把初始类型当作完整 Matplotlib Line2D。

## 2. 身份与更新协议

`LineId` 由未来 session 层分配并保证唯一；单个 `Line2D` 不提供全局注册表、删除后句柄校验或跨 session ID 检查。所有 u64 ID 均可用。`Revision` 只在同一条线内比较，调用者负责把更新路由到目标对象。

```rust
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle, LineUpdate};

fn update_example() -> Result<(), Box<dyn std::error::Error>> {
    let mut line = Line2D::new(
        LineId::new(1),
        LineData::from_points(vec![[0.0, 0.0], [1.0, 1.0]]),
        LineStyle::default(),
    )?;
    let update = LineUpdate::new(line.revisions().commit)
        .with_style(LineStyle { width_points: 2.0, ..line.style() });
    line.commit(update)?;
    Ok(())
}
```

提交顺序：检查 expected Revision → 校验整份新样式 → 判断是否变更 → 检查计数器溢出 → 一次替换已提交输入。所有可恢复错误发生在修改前；旧数据、样式、Revision 保持原值。失败会消费并释放更新中的新数据，调用方需要重建重试输入。

| 操作 | commit | data | style |
|---|---|---|---|
| 初始创建 | 0 | 0 | 0 |
| 替换数据 | +1 | 新 commit | 保留 |
| 更改样式值 | +1 | 保留 | 新 commit |
| 同笔替换数据与更改样式 | +1 | 新 commit | 新 commit |
| 空更新 / 相同样式值 | 保留 | 保留 | 保留 |
| 相同数值的新数据 | +1 | 新 commit | 保留 |
| 过期 expected / 非法样式 / commit 溢出 | 全部保留 | 全部保留 | 全部保留 |

数据替换始终判 dirty，避免在提交阶段扫描全数组比较。移动 Vec 为 O(1)，旧 allocation 的释放成本仍需进入完整更新测量。style 更新只做固定数量校验/比较，保留旧数据 allocation。当前整份样式共用一个 stamp；它只表达输入改变，后续几何/绘制模块根据具体字段和自己的消费记录决定是否重算。

`&mut self` 串行提交；成功返回后 getter 立即观察新状态。此处的 atomic 指单对象逻辑提交，不提供多线程 lock-free 原子性，也不提供多对象/整帧事务。异步 renderer 不能长期借用一个随后要更新的对象；后续 runtime 需定义帧快照与资源租约。

## 3. 类型化错误

`ModelError` 实现 `std::error::Error`，包含长度不匹配、非法宽度、非法颜色通道、Revision conflict 和 Revision exhausted。冲突/溢出附带 LineId；错误不会静默改色、裁掉输入、返回旧帧或触发兼容回退。进程级 allocation failure 不属于此处的可恢复输入错误。

当前没有最大点数或设备容量策略；未来上传边界必须做字节数/容量溢出与预算检查。不要把 Rust Vec 的安全性当作 GPU 容量协议。

## 4. 实验、回归和构建

- `experiments/2026-11-10-line2d/`：Rust 调用器，创建输入、联合提交、打印 Revision 与分段数；没有断言、性能计时或绘图。
- `experiments/2026-11-10-wgpu-probe/`：独立 Windows DX12 探针，枚举 adapter、选择硬件 GPU、创建 device/queue、提交 4 字节 buffer clear 并限时等待完成。没有 shader、线条或图像输出；不依赖引擎，暂不升格成产品 render 模块。
- `tests/unit/line2d.rs`：正式语义回归源码，通过核心 crate 的显式 `[[test]]` 入口关联。覆盖联合更新回滚、过期更新、样式更新保持 allocation、数据所有权移交、无变化更新、非有限值断段、XY 长度及颜色错误。编写与执行分开，未经用户要求不得运行。
- 旧 `tests/unit/stroke.rs`（11 个几何/变换用例）随 CPU mesh 实现删除；保留 `tests/unit/line2d.rs` 与 `tests/unit/axis_ticks.rs`。2026-11-11 统一运行已执行核心 47/47（含 line2d 8/8、axis 24/24、gpu_line 10/10 与库内 5/5）与验收工具 19/19；历史 43/43 不能证明当前树。旧 `gx-stroke-comparison` 与 `gx-gpu-offscreen` 可执行 target 已删除，历史四场景结果全部 REVIEW_REQUIRED，不能用于新 GPU line。

workspace 默认只选择核心 crate；`cargo build --workspace` 才连同实验一起构建。核心已不再直接依赖 lyon；旧描边 Adapter 及其 mesh 类型已删除。Line2D 模型仍不依赖第三方类型。wgpu 30.0.1 与 pollster 0.4.0 用于 `gpu` feature 的 Surface/离屏目标和 `render/line` 骨架，准确解析版本保存在 Cargo.lock。原设备探针只启用 std/dx12；新 GPU line 的首版绘制已实现，图像/性能验证未执行。

在 GX 根目录可构建与运行以下开发入口；这些命令不会启动正式测试：

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --lib --bins -- -D warnings
cargo build --workspace --locked
cargo run --locked -p gx-line2d-experiment
cargo run --locked -p gx-wgpu-probe
```

构建产物进入 `output/build/cargo/`；单次执行的日志和状态进入日期运行目录。项目锁定 Rust 1.99.1；MSVC/SDK 已安装，当前 Cargo 可完成工具发现。GPU 探针仅针对 Windows DX12，其他平台暂未验证。

wgpu 接口依据：[Instance](https://docs.rs/wgpu/30.0.1/wgpu/struct.Instance.html)、[Adapter](https://docs.rs/wgpu/30.0.1/wgpu/struct.Adapter.html)、[PollType](https://docs.rs/wgpu/30.0.1/wgpu/type.PollType.html) 与 [features](https://docs.rs/crate/wgpu/30.0.1/features)。

## 5. 后续集成

旧 `StrokeGenerator` 与 mesh 管线已删除；新 `render/line` 的 CPU finite-run、重复点折叠、f64 anchor/f32 local 编码、精度 guard、静态 WGSL 和 Surface/离屏接入已实现。原始 f64 数据不能直接全量 cast 为 f32；新路线在数据 revision 变化时编码 anchor/local，在视图变化时只更新参数并检查精度。阶段证据依次为 CPU 编码正确、GPU 图像正确、完整图表对照、动态更新资源与整帧性能。任何阶段都不能用设备初始化、构建成功或历史 mesh 结果替代绘图验收。
