# Render 三层架构最终静态审查

日期：2026-11-16

审查基线：`98e92f4`

P0 修复：`172c686`

状态：`STATIC_PASS / RUNTIME_NOT_RUN`

## 1. 结论

Render 已形成三层依赖结构：

```text
Public Render Facade
        │
        ▼
Backends ───────→ Primitives
   │                  │
   └──────────┬───────┘
              ▼
             Core
```

- Core 保存 Target Contract、Memory、Upload 与设备无关诊断设施。
- Primitives 保存 Stroke/Text 的准备、资源和编码逻辑。
- Backends 保存 Offscreen/Surface/Readback、Frame Submit、Depth Target 与诊断入口。
- `OffscreenRenderer` 只在 Backend 定义，由 `render/mod.rs` 稳定 re-export。
- Core 产品代码不调用 `queue.submit()`。
- Primitive 的两处 Submit 仅用于显式 Path Readback Diagnostics，不属于产品帧路径。

## 2. 最终目录结构

```text
src-core/gx-engine/src/render/
├── mod.rs                         # 公共门面与稳定 re-export
├── config.rs                      # RendererConfig / StorageStrategy
├── core/
│   ├── diagnostics/
│   │   ├── completion.rs          # 显式完成等待工具
│   │   └── counters.rs            # 资源计数
│   ├── memory/
│   │   ├── arena/                 # 共享 GPU Arena 与 Shadow
│   │   └── upload/                # Frame Upload、Slot Pool、Transaction
│   └── target/
│       ├── contract.rs            # Format / Alpha / Representation 真源
│       ├── clear.rs
│       ├── export.rs
│       └── text_blend.rs
├── primitives/
│   ├── stroke/
│   │   ├── curve/                 # Curve Flatten 与资源
│   │   ├── dash/                  # Dash Compute 与资源
│   │   ├── instanced/             # 短线实例化
│   │   ├── renderer/              # Stroke 协调、Store、Prepare、Compute
│   │   ├── resources/             # Buffer、Plan、Encoding
│   │   └── *.wgsl                 # Stroke Shader
│   └── text/
│       ├── adapt.rs
│       ├── encode.rs
│       ├── layout.rs
│       └── resources.rs
└── backends/
    ├── upload_recovery.rs         # Recovery Submit 唯一 Owner
    ├── readback/
    ├── offscreen/
    │   ├── renderer.rs            # OffscreenRenderer 真源
    │   ├── draw.rs                # 普通帧 Coordinator
    │   ├── depth_frame.rs         # Ordered Depth 帧入口
    │   ├── depth/                  # Depth Target/Route/Present/Select
    │   ├── diagnostics/            # Timestamp 与 Wait Probe
    │   └── text.rs
    └── surface/
        ├── mod.rs                 # Window Frame Coordinator
        ├── depth_route.rs
        └── diagnostics.rs
```

`core/frame` 与 `core/schedule` 当前不存在。相关职责仍由 Backend Coordinator 与 Primitive Frame Plan 共同承担；建立新目录需要出现可复用的中立 Contract，禁止预建空壳。

## 3. P0 Recovery 修复

旧时序：

```text
Abort A → Park A 并取得 Slot 0（Slot 仍为 Free）
        → Encode B 再次取得 Slot 0
        → Claim A 从 Slot 0 读取 B 的字节
```

最终时序：

```text
Abort A → Park A，只保存 bytes + copies
Encode B → B 的 Slot 立即标记 Submitted
Claim A  → Lazy Acquire 另一 Slot；失败则 Direct Write
Submit A Recovery → Submit B Frame
```

`UploadRecovery` 不再保存 Slot ID。`stage_recovery()` 在 Backend Claim 时申请 Slot，并要求 Slot 同时满足 `Free + mapped`。新增两条 ignored GPU 回归源码，覆盖 Arena Off/On：

```text
Abort A → Prepare B → Encode B → Claim A → Submit B → Image Compare
```

## 4. 静态验收

已执行：

- 修改文件 `rustfmt --check`。
- `git diff --check`。
- Core 产品 Submit 搜索。
- Core → Primitive/Backend 依赖搜索。
- Primitive → Backend 依赖搜索。
- 旧 `render::depth`、`render::diagnostics` 路径搜索。
- OffscreenRenderer 定义与 re-export 搜索。

结果：

- Core 产品 Submit：0。
- Core 代码依赖 Primitive/Backend：0。
- Primitive 代码依赖 Backend：0；仅一条文档链接命中。
- 旧路径引用：0。
- 顶层物理目录只剩 `core/`、`primitives/`、`backends/`。
- Diff whitespace error：0。

## 5. 未运行

遵守用户测试授权规则，本轮没有运行：

- Cargo Check / Build / Clippy。
- Unit / Integration / ignored GPU Tests。
- 图像对照。
- Benchmark。

新增 GPU 回归仍需未来明确授权后执行。因此当前仅可声明 `STATIC_PASS`。

## 6. D7 文件职责拆分

D7 已完成，只调整文件职责，没有修改 Shader、GPU ABI、算法或提交语义。

| 原文件 | 原行数 | 最终职责分布 |
|---|---:|---|
| `primitives/stroke/frame.rs` | 1084 | 20 行门面；Identity 96；Stats 296；Plan Contract 401；Plan Update 172 |
| `primitives/stroke/resources/mod.rs` | 1023 | Owner 339；Batch 113；Geometry Update 441；Legacy 106；Buffers 121 |
| `core/memory/upload/mod.rs` | 966 | 数据模型 278；Collector 249；Pool 179；Recovery 182；Trace 105 |
| `backends/offscreen/draw.rs` | 609 | Coordinator 307；GPU 回归 301 |

`Geometry Update` 与 `Plan Contract` 略高于 400 行。二者各自包含一个连续算法/契约单元，继续机械切分会制造跨文件状态流；后续只有在出现第二个独立职责时再拆。

验证状态：默认与 `gpu + experimental-depth + gpu-text` 两套 Library Check 通过；对应 Library Clippy `-D warnings` 通过。测试、GPU 实验、图像对照和 Benchmark 均未运行。
