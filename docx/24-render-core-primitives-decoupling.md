# Render Core / Primitives 解耦计划

状态：D0–D5 已全部完成（2026-11-15）。D6 三分推进：目录迁移（offscreen renderer/depth/diagnostics 入 backends）已完成于 `702a7b9`；提交权收口（Core 去 queue.submit，Recovery Submit 入 backends/upload_recovery.rs）已完成于 `f38649e`；巨型拆分（frame.rs、resources/mod.rs、upload/mod.rs、draw.rs）登记为 D7。迁移提交链：`27f8201`（基线）→ composite/coverage 删除 → `6a39b5b`（D2 core）→ `85edd89`/`4419027`（D3 primitives）→ `0549c90`（D4 backends）→ `e5e73fb`（D5 删壳清零）→ `702a7b9`/`f38649e`（D6 结构与提交权）。WGSL 字节全程冻结验证一致；feature matrix check/clippy 五组合通过；gpu-text 单独 --tests 的失败为基线即存的 depth 门控缺配（登记不处理）。日期：2026-11-15。
前置条件：Ordered Route 集成返工完成；Composite/Coverage 已从产品代码删除；删除后全矩阵与 GPU 回归通过。  
范围：目录、职责、依赖、迁移步骤、代码规模与验收纪律。本文不授权运行测试。

## 1. 目标

把当前 `render/` 从“一个 Renderer 同时管理设备、帧事务、目标、上传、图元和输出”整理为三层：

```text
Public API / Scene Solve
          │
          ▼
┌──────────────────────────────────────────────┐
│ Backends                                     │
│ Offscreen / Surface：组装帧、持有 Queue 提交权 │
└───────────────────┬──────────────────────────┘
                    │
          ┌─────────┴─────────┐
          ▼                   ▼
┌──────────────────┐  ┌───────────────────────┐
│ Core             │  │ Primitives            │
│ Frame/Target/    │  │ Stroke/Text/Fill/...  │
│ Upload/Schedule  │  │ 只准备和编码图元       │
└──────────────────┘  └───────────────────────┘
```

最终效果：

- 一帧只有一个事务 Owner。
- 颜色、Alpha、Format 只有一个 Target Contract。
- Primitive 不创建 Surface、不提交 Queue、不读回图片。
- Backend 不实现描边、文字或填充数学。
- 新增 Fill/Marker/Image/Mesh 时复用同一套帧事务、上传与输出设施。
- 默认开发者只需阅读一个 Backend、Core Contract 和目标 Primitive。

## 2. 目标目录

```text
src-core/gx-engine/src/render/
├── mod.rs                         # 瘦门面：公开类型与稳定 re-export
├── config.rs                      # 产品配置；无旧路线策略开关
│
├── core/
│   ├── mod.rs
│   ├── frame/
│   │   ├── mod.rs
│   │   ├── coordinator.rs         # Prepare→Encode→Submit→Commit/Abort
│   │   ├── transaction.rs         # FrameToken、Pending/Resident、状态机
│   │   ├── report.rs              # CPU/GPU/Draw/Upload 统计
│   │   └── error.rs
│   ├── target/
│   │   ├── mod.rs
│   │   ├── contract.rs            # Format/ColorSpace/Alpha/SampleCount
│   │   ├── ordered_msaa.rs        # MSAA Color/Depth/Resolve Attachments
│   │   ├── export.rs              # Premultiplied→Straight 唯一边界
│   │   └── clear.rs               # Background 编码与预乘规则
│   ├── schedule/
│   │   ├── mod.rs
│   │   ├── painter_order.rs        # Artist Rank、稳定顺序、Barrier
│   │   ├── batch.rs                # 相邻兼容项合批
│   │   └── clip.rs                 # Scissor/Clip 计划
│   ├── memory/
│   │   ├── mod.rs
│   │   ├── arena.rs                # GPU Arena
│   │   ├── upload.rs               # Staging、Dirty Span、Retire
│   │   └── generation.rs           # Allocation Generation
│   └── diagnostics/
│       ├── mod.rs
│       ├── counters.rs
│       └── completion.rs
│
├── primitives/
│   ├── mod.rs
│   ├── stroke/
│   │   ├── mod.rs
│   │   ├── types.rs
│   │   ├── prepare/
│   │   ├── solid/
│   │   ├── instanced/
│   │   ├── dash/
│   │   ├── curve/
│   │   ├── resources/
│   │   ├── shaders/
│   │   └── tests/
│   └── text/
│       ├── mod.rs
│       ├── prepare.rs
│       ├── encode.rs
│       ├── resources.rs
│       ├── atlas.rs
│       ├── layout_adapter.rs
│       └── tests/
│
└── backends/
    ├── mod.rs
    ├── offscreen/
    │   ├── mod.rs
    │   ├── renderer.rs
    │   ├── frame.rs               # Offscreen Frame Coordinator
    │   ├── readback.rs
    │   └── resize.rs
    └── surface/
        ├── mod.rs
        ├── renderer.rs
        ├── frame.rs               # Surface Frame Coordinator
        ├── present.rs
        └── resize.rs
```

未来图元采用平级模块：

```text
primitives/
├── stroke/       # 线、折线、曲线描边
├── text/         # Glyph Atlas 与文字实例
├── fill/         # 多边形/路径填充
├── marker/       # 散点与符号
├── image/        # 图片、imshow、热力图
└── mesh/         # 2D/3D 网格与曲面
```

本轮只迁移 `stroke` 与 `text`。空目录和占位 Trait 不提前创建。

## 3. 单向依赖

允许的依赖：

```text
solve/*
   ↓ produces immutable layout/geometry inputs
render/backends/*
   ├──→ render/core/*
   └──→ render/primitives/*

render/primitives/*
   └──→ render/core/{target,schedule,memory,frame protocol types}

render/core/*
   └──→ wgpu + crate-level neutral types
```

禁止的依赖：

- `core → primitives`。
- `core → backends`。
- `primitives → offscreen/surface/readback`。
- `stroke ↔ text` 横向引用。
- `solve → render`。
- Primitive 内调用 `queue.submit()`、`device.poll()` 或 Surface API。
- Backend 内复制 Stroke/Text Shader、几何公式或 Atlas 算法。

Frame Coordinator 通过明确的 Prepared/Encoded Token 组织 Primitive，避免建立一个拥有所有能力的巨型 Trait。

## 4. 核心契约

### 4.1 Target Contract

Ordered 主路线固定：

```text
format          = Rgba8Unorm
colour space    = sRGB-encoded bytes
alpha storage   = PremultipliedEncoded
sample count    = 4 for color/depth, 1 for resolve
blend domain    = encoded-byte domain
export boundary = exactly one demultiply
```

唯一真源放在 `core/target/contract.rs`。Shader/Pipeline、Clear、Text Blend、Present、Readback 和 Export 必须引用或静态对应同一契约。禁止在实验、Backend 或 Primitive 内创建第二套默认值。

### 4.2 Frame Transaction

状态机：

```text
Idle
  → Prepared
  → Encoded
  → Submitted
  → Committed

Prepared/Encoded
  → Aborted
```

规则：

- Coordinator 是 Commit/Abort 唯一 Owner。
- Primitive Encode 只记录命令并返回状态，不提交、不发布 Resident Stamp。
- `queue.submit()` 成功调用后才能 Commit。
- Abort 必须按 FrameToken 处理，旧帧不得清除新帧 Pending 状态。
- 一帧一个 Encoder、一个 Command Buffer、一个 Submit。
- Readback/等待属于显式调用，不混入普通显示帧。

### 4.3 Primitive Contract

每个 Primitive 只暴露三类行为：

```text
prepare(input, shared_context) -> PreparedPrimitive
encode(prepared, encoder/pass) -> EncodeReport
commit(frame_token) / abort(frame_token)
```

`prepare` 可以更新 CPU Cache 和 staged upload；`encode` 消费已准备资源；`commit/abort` 只处理本 Primitive 的事务状态。

### 4.4 Backend Contract

Backend 负责：

- Device/Queue/Surface/Texture 生命周期。
- Resize。
- 组装 Stroke、Text 及未来 Primitive。
- 创建唯一 Encoder。
- 按 Painter Order 编码。
- 唯一 Submit。
- Present 或 Readback。

Backend 不拥有图元数学。

## 5. 当前目录映射

| 当前 | 目标 | 处理 |
|---|---|---|
| `render/line/` | `render/primitives/stroke/` | 整体迁移，内部 solid/instanced/dash/curve 保持 |
| `render/text/` | `render/primitives/text/` | GPU Text 迁移；`src/text/` 继续负责整形服务 |
| `render/depth/targets.rs` | `render/core/target/ordered_msaa.rs` | 只保留 Attachment 生命周期 |
| `render/depth/select.rs` | `render/core/schedule/` + Backend capability | 拆分纯策略与设备入口 |
| `render/depth/route.rs` | Backend Frame + Stroke Encode | 按 Owner 拆分，禁止整体搬家 |
| `render/depth/present.rs` | `render/backends/surface/present.rs` | Surface 专属 |
| `render/output/` | `render/core/target/` | Contract、Clear、Export 合并 |
| `render/buffer_arena/` | `render/core/memory/arena.rs` | 迁移 |
| `render/upload/` | `render/core/memory/upload.rs` | 迁移 |
| `render/completion.rs` | `render/core/diagnostics/completion.rs` | 迁移 |
| `render/counters.rs` | `render/core/diagnostics/counters.rs` | 迁移 |
| `render/offscreen/` | `render/backends/offscreen/` | 迁移并瘦身 |
| `render/surface/` | `render/backends/surface/` | 迁移并瘦身 |
| `render/readback/` | `render/backends/offscreen/readback.rs` | Backend 专属 |
| `render/diagnostics/` | `render/core/diagnostics/` | 合并 |
| `render/composite/` | 删除 | 验收完成后退出产品树 |
| `render/coverage/` | 删除 | 验收完成后退出产品树 |
| `render/line/coverage.rs` | 删除 | 旧路线适配层 |

Oracle 代码不进入 `src-core/gx-engine/src/render/`。需要保留的参考实现放到 `experiments/` 或专用 test-support crate。

## 6. 删除旧路线的先后关系

旧路线删除先于目录迁移：

```text
1. Ordered Correctness / Performance / Resources 闸门闭合
2. 冻结 Composite Oracle 最终证据
3. 删除产品 Composite/Coverage
4. 删除策略开关、Fallback、Feature 与旧入口
5. 建立干净 Commit
6. 开始 Core/Primitives 目录迁移
```

原因：先搬旧代码会扩大 Rename、Delete 与行为修改的混合 Diff，审查成本急剧上升。

## 7. 解耦迁移批次

### D0：基线冻结（完成）

- GLM 集成返工通过主审。
- 唯一 Color Contract 固定为 Premultiplied。
- 单 Submit 与统一 Acceptance 完成。
- 创建删除前 Commit。

### D1：旧路线删除（完成）

- 删除 `composite/`、`coverage/`、`line/coverage.rs`。
- 删除 `TransparentStrategy::Composite` 等产品策略。
- 删除相关 Feature、Fallback、构造器、统计字段和活动测试。
- 历史报告与冻结输出保留。

### D2：创建 Core 骨架

- 先迁移无业务数学的 Leaf：Target Contract、Memory、Diagnostics。
- 使用短期 re-export 维持内部编译。
- 每个 re-export 标注迁移批次；D5 必须清零。

### D3：迁移 Primitives

- `line → primitives/stroke`。
- `render/text → primitives/text`。
- 保持 Shader 内容和 GPU ABI 不变。
- 同一批次禁止优化算法、修改阈值或重写资源布局。

### D4：迁移 Backends 与 Frame Coordinator

- Offscreen、Surface 分别持有 Coordinator。
- 提取统一 Frame Transaction。
- Primitive 中的 Submit/Readback/Present 调用归零。

### D5：清理门面与依赖

- `render/mod.rs` 只保留公开 API、类型 re-export 与 Renderer 构造。
- 删除临时 re-export。
- 删除重复 Contract、重复 Report 和过期注释。
- 更新 README、架构文档和开发规范。

### D6：扩展入口

目录稳定后再建立 `fill`、`marker`、`image`、`mesh`。每个新 Primitive 必须消费 Core Contract，禁止自建提交与上传体系。

## 7.1 GLM 执行边界

GLM 从 D2 开始，严格按 D2 → D3 → D4 → D5 提交。每批只做结构迁移：

- 保持所有 WGSL 文件字节、Bind Group Layout、Buffer ABI、Draw 数、Upload 字节与 Submit 数。
- 保持公开 API；短期 re-export 允许存在，必须登记到 `tmp/render-decoupling/reexports.md`，D5 清零。
- 不恢复 Composite/Coverage、Fallback、LayerPaint 或路线开关。
- 不建立空的 Fill/Marker/Image/Mesh Trait。
- 不顺手优化算法、缓存、阈值、图片或性能基准。
- 每个文件只有一个 State Owner；目录移动后立即更新模块文档和依赖图。

每批交付：`handoff.md`、文件迁移表、职责表、依赖反向检查结果、实际执行过的命令与未执行项。遇到 `core → primitive/backend` 反向依赖时停下并报告，禁止用全局对象或永久转发层绕过。

## 8. 文件规模与解耦规范

以下是 Review Gate，超出时需要拆分说明：

| 文件类型 | 建议上限 | 规则 |
|---|---:|---|
| `mod.rs` | 200 行 | 文档、声明、re-export；禁止堆实现 |
| Coordinator | 350 行 | 事务编排；算法放 Primitive |
| Resource Owner | 400 行 | 一个资源族、一个生命周期 |
| 普通 Rust 模块 | 300 行 | 单一职责 |
| 单个函数 | 80 行 | 超出需拆阶段或解释 |
| 单测文件 | 500 行 | 按契约族拆分 |

WGSL 依据 Pipeline 与 ABI 拆分，禁止为了行数机械切碎。共享公式通过受控 Shader Source Composition 或代码生成复用；采用前必须验证错误行号与静态校验体验。

代码异味：

- 同一函数同时 Prepare、Encode、Submit、Readback。
- Primitive 读取 Backend 私有字段。
- `bool` 表示多阶段事务状态。
- 一个默认常量与 Shader 行为分离。
- Feature Gate 只在调用处存在，类型定义仍泄漏。
- 测试与实现放在同一个超长文件。
- 为兼容旧路径保留永久转发层。

## 9. 验收

结构验收：

- `queue.submit()` 仅存在于 Backend Frame Coordinator 和显式诊断工具。
- Primitive 内无 Surface、Present、Readback 类型。
- Core 内无 Stroke/Text 类型。
- Stroke 与 Text 无横向引用。
- `render/mod.rs` 不包含帧算法。
- Product Tree 无 Composite/Coverage。
- Color Contract 只有一个产品常量。

行为验收：

- 目录迁移阶段不得改变图像、GPU ABI、Draw 数、Upload 字节或 Submit 数。
- 每个批次保存 Source Hash 与文件迁移表。
- 正式测试、GPU 实验与 Benchmark 等待 Owner 明确授权。

性能验收：

- 稳态 Draw/Upload/Allocation 计数不退化。
- 单 Submit 保持。
- P50/P95 预算沿用迁移前冻结值。
- Rename-only 批次不宣称性能提升。

## 10. 提交策略

每个批次独立 Commit：

```text
commit 1  delete retired composite/coverage product route
commit 2  move target/memory/diagnostics into core
commit 3  move line into primitives/stroke
commit 4  move render/text into primitives/text
commit 5  move offscreen/surface into backends
commit 6  extract frame transaction and remove temporary re-exports
commit 7  docs and final dependency cleanup
```

禁止把旧路线删除、目录 Rename、算法优化和阈值修改混入同一个 Commit。

## 11. 完成定义

解耦完成需要同时满足：

1. 目标目录落地。
2. 单向依赖成立。
3. Frame Transaction 只有一个 Owner。
4. Premultiplied Target Contract 只有一个真源。
5. Stroke/Text 共享 Core 调度、上传和输出边界。
6. Composite/Coverage 退出产品树。
7. 临时 re-export 清零。
8. 文档、公开 API 与源码一致。
9. 经 Owner 授权的完整验收通过。

完成后，Fill/Marker/Image/Mesh 可以横向开发，无需重新发明 Queue、Arena、Submit、Target 与 Export。
