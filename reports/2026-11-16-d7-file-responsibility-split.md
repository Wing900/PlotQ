# D7 文件职责拆分

日期：2026-11-16

状态：`LIB_CHECK_PASS / LIB_CLIPPY_PASS / TEST_NOT_RUN`

## 1. 目标

拆分四个高耦合入口，同时保持状态 Owner、公开 API、GPU ABI、算法和提交时序不变。

## 2. 提交

```text
af1837a split offscreen draw regressions from coordinator
12bab43 split stroke frame contracts by responsibility
ebdab0c split stroke resource update responsibilities
0f4181c split frame upload collector responsibilities
```

## 3. 最终职责

### Offscreen Draw

```text
offscreen/draw.rs          Frame Coordinator 与公开绘制入口
offscreen/draw/tests.rs    Dash A/B/A、缓存与 GPU 图像回归
```

### Stroke Frame

```text
stroke/frame.rs                  稳定门面与 re-export
stroke/frame/identity.rs         Renderer Instance 与 Plan Binding
stroke/frame/stats.rs            Prepare/Compute/Encode 统计
stroke/frame/plan.rs             Plan 数据模型
stroke/frame/plan/contract.rs    构造、查询、Clip 与 Slot 路由
stroke/frame/plan/update.rs      Prepare 阶段的 Plan 构建
```

### Stroke Resources

```text
stroke/resources/mod.rs       LineResources Owner 与公共资源类型
stroke/resources/batch.rs     Instanced Batch Residency
stroke/resources/update.rs    Geometry Prepare 与 Payload Update
stroke/resources/legacy.rs    Deferred Run ID 与 Legacy Write
stroke/resources/buffers.rs   Buffer Growth 与 Bind Group
```

`LineResources` 仍是唯一状态 Owner。子模块只为同一 Owner 提供按职责分组的 inherent impl。

### Frame Upload

```text
core/memory/upload/mod.rs         数据模型、常量与稳定门面
core/memory/upload/collector.rs   Frame Transaction 与写入收集
core/memory/upload/pool.rs        Staging Slot Pool
core/memory/upload/recovery.rs    Park/Claim/Stage Recovery
core/memory/upload/trace.rs       Capture Trace
```

`FrameUploads` 仍是唯一 Transaction 与 Slot Owner。Core 保持零产品 Submit。

## 4. 验证

实际执行：

```text
cargo check -p matplotlib-gx-core --lib --locked
cargo check -p matplotlib-gx-core --lib --features "gpu experimental-depth gpu-text" --locked
cargo clippy -p matplotlib-gx-core --lib --locked -- -D warnings
cargo clippy -p matplotlib-gx-core --lib --features "gpu experimental-depth gpu-text" --locked -- -D warnings
```

四条命令均为 exit 0。

没有运行 Unit Test、Integration Test、ignored GPU Test、图像对照或 Benchmark。

## 5. 不变量

- WGSL 文件零修改。
- Public re-export 保持原路径。
- `LineResources` 与 `FrameUploads` 没有复制状态 Owner。
- Upload Recovery 保持 Backend Claim 时 Lazy Acquire。
- Offscreen Frame Coordinator 仍按 Prepare → Encode → Recovery Claim → Submit → Commit 排序。
- 测试源码只迁移模块位置，没有执行。
