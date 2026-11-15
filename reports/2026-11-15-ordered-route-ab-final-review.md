# Ordered Route A/B 最终静态复审

日期：2026-11-15  
范围：A/B 交接、产品源码、实验源码、接口契约、性能报告。  
限制：主审按 Owner 规则未启动测试。

## 判定

| 交付 | 判定 | 说明 |
|---|---|---|
| A：Dash Depth 接线与能力边界 | 接受 | 复用现有 Dash Compute/Indirect Draw，保留 Typed Rejection，模块边界合理。 |
| A：Straight MSAA Resolve 契约 | 拒绝 | 核心硬件结论缺可复现的独立探针，并与 D3D12 Resolve 语义冲突。 |
| B：`render/output/` 与文字编码接口 | 条件接受 | 模块职责清楚；当前实现绑定了未获批准的 Straight Resolve 假设。 |
| B：单目标、单提交集成 | 未完成 | Depth 内部提交一次，文字协调层再提交一次。 |
| B：性能闸门 | 失败 | 热帧 completion p50 +69.6%，p95 +35.7%，超过 5% / 10% 预算。 |
| Composite/Coverage 退役 | 禁止执行 | 主路线颜色契约、单提交、窗口 Alpha、性能闸门尚未闭合。 |

## P0-1：MSAA Resolve 的颜色契约缺乏有效证据

A 报告声称 Intel Iris Xe / DX12 的 MSAA4 Resolve 会先平均颜色，再用平均 Alpha 除 RGB。产品据此改成：

```text
Fragment: straight encoded RGB + alpha
Blend: SrcAlpha / OneMinusSrcAlpha
Resolve output: straight RGBA
```

该结论当前不能进入产品契约：

1. D3D12 的 `D3D12_RESOLVE_MODE_AVERAGE` 定义为样本值的平均；文档没有 Alpha 除法语义。
2. WebGPU Resolve 契约没有声明 Straight-Alpha 恢复步骤。
3. `experiments/2026-11-15-ordered-final-a/` 中没有交接所述“固定常量 Fragment + REPLACE”的独立探针源码。
4. 现有实验调用产品 `draw_frame_depth`，同时改变 Shader、Blend、Clear、Resolve 与 Export，无法隔离 Resolve 行为。
5. `check_invariants()` 只比较两个普通拷贝入口，并检查 `alpha == 0 => rgb == 0`。该检查无法证明 Straight/Premultiplied 语义。

权威资料：

- [D3D12 Resolve Mode](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/ne-d3d12-d3d12_resolve_mode)
- [WebGPU Specification](https://www.w3.org/TR/webgpu/)

在独立探针给出可复现证据前，以下产品改动全部保持待定：

- `depth_fs.wgsl` / `instanced.wgsl` / Dash Depth Shader 的 Straight 输出。
- Stroke/Dash/Instanced Pipeline 的 Straight Blend。
- `DepthTargets::readback()` 直接声明 Straight。
- `render/output/` 的 `stores_straight() == true`。
- 透明背景的 Straight Clear 规则。

## P0-2：接口契约互相冲突

`tmp/ordered-route-final/interface.md` 同时保留：

- §1：Resolve 存储为编码域 Premultiplied RGBA。
- C1–C3：Resolve 存储为 Straight RGBA。
- §3：仍要求 B 确认消费 Premultiplied 或 Straight。
- §6：又把 Straight 结论写成硬件事实。

产品注释也存在同类冲突：

- `render/depth/select.rs` 同时出现 Premultiplied 与 Straight 描述。
- `render/offscreen/depth.rs::readback_depth_straight` 的公开注释仍写 Premultiplied，调用实现直接拷贝。

此状态下，下游 Text、Present、PNG Export 无法形成唯一 ABI。

## P0-3：B 尚未完成单提交

当前调用序列：

```text
draw_frame_depth()
  └─ queue.submit(depth encoder)

encode_text_overlay_into_depth()
  └─ queue.submit(text encoder)
```

`TextOverlay::encode_into()` 的 API 方向正确：借用 caller-owned encoder，不自行提交。Depth 入口仍持有提交权，导致每帧两次 Submit。

最终协调边界应为：

```text
prepare depth
encode depth into caller encoder
encode text into same caller encoder
queue.submit(exactly one command buffer)
commit frame transaction
```

失败或中止时，Pending/Resident Stamp 必须沿现有事务协议处理，不能提前发布缓存有效状态。

## P0-4：窗口 Alpha 契约未闭合

`DepthPresent` 已区分 `Opaque` 与 `Carried`，运行时仍未验证透明窗口。若 Surface 使用 `CompositeAlphaMode::PreMultiplied`，提交给 compositor 的 RGB 必须符合 Premultiplied 契约。当前 `Carried` 直接转发 Straight Alpha，仅能作为未接通的实验入口。

离屏导出与窗口合成必须分开验收：

- Offscreen Export：输出 Straight RGBA8。
- Opaque Window：强制 Alpha = 1。
- Transparent Window：按 Surface `CompositeAlphaMode` 进行明确转换。

## P0-5：性能闸门失败

B 报告的最终数据：

| 指标 | 变化 |
|---|---:|
| Hot frame completion p50 | +69.6% |
| Hot frame completion p95 | +35.7% |
| GPU tail wait p50 | +160.9% |
| CPU submit p50 | +5.3% |

计划预算为 p50 ≤ +5%、p95 ≤ +10%。当前结果构成明确失败。两次 Submit 是已知结构性问题；其余 GPU Tail 原因尚未定位。

## 可保留资产

1. `render/output/` 的统一输出边界设计。
2. `TextOverlay::encode_into()` 的 caller-owned encoder 设计。
3. Text Resources 按 Target Format 分离的生命周期设计。
4. Dash Depth 复用现有几何算法的实现。
5. `DepthPresent` 的 Opaque/Carried 类型化入口；Carried 暂不接产品。
6. A/B 的图像、性能与交接证据，保留作后续对照。

## 修正顺序

### A：颜色契约核验

1. 写独立 Raw Resolve Probe；禁止调用 GX Draw/Export Helper。
2. 固定 1×1 或 4×4 `Rgba8Unorm` MSAA4 Target，Fragment 输出常量，Blend=`REPLACE`。
3. 分别覆盖全部 Sample 与受控 Sample Mask，直接 Copy Resolve Texture 到 Buffer。
4. 记录 WGSL、Pipeline、Raw Bytes、Adapter/Backend/Driver、理论逐通道平均值。
5. 结论通过规范与多组输入交叉校验后，选定唯一 Storage Contract。

### B：协调器收口

1. 输出模块改为消费显式 `ColorRepresentation`，避免硬编码 Straight。
2. Depth 提供 caller-owned encoder 的 Encode API；Frame Coordinator 持有唯一 Submit。
3. Text、Present、Export 都从统一 Contract 读取颜色表示。
4. 透明 Surface 未验证前，产品只启用 Opaque Present。
5. 单提交完成后再执行性能闸门。

## 最终状态

```text
          ᕱ__ᕱ
Color ──> ( •ω• ) ──> Text ──> Present/Export
Contract   唯一真源       同一 Encoder
                         ↓
                    One Submit
```

当前状态：`REVIEW_REQUIRED / CUTOVER_BLOCKED`。A/B 交付含有高价值模块；主路线尚未达到可删除 Composite/Coverage 的条件。
