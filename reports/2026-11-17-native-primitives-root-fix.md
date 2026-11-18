# 原生图元返工后的主负责人修正

日期：2026-11-17。状态：`STATIC_CHECKED / RUNTIME_NOT_RUN`。由主负责人直接接手，不再派执行者返工。

保留执行者重建的 FrameLayout、稳定数据 Anchor、Pending/Committed Ledger 和模块拆分，直接修正以下问题。

## 已修正

1. **集合索引随 Draw 参数传递。** 撤掉每 Draw 覆写同一个 DrawSlot Uniform 的机制。每集合四个虚拟顶点，first_vertex=collection_index×4，Shader 用 vertex_index/4 选集合、vertex_index%4 选 Quad Corner；instance_index 只选集合内点。删除第四 Buffer/Binding/DrawSlot ABI，Encode 不再接收 Queue/FrameUploads。避免 Flush 后回退直接 Queue 写入、多个 Draw 读取同一最终值。
2. **物理范围占用失效。** Prepare 仅保留当前 Scene 当前可见集合的缓存声明，退出帧的集合不再声称拥有会被别人复用的 GPU 范围。A→只画 B→再画 A 时 A 重新上传；稳定帧/View 更新仍复用。Abort 保守作废当前范围缓存，包含未完成 Stage 的集合；pending_token 限定单个未决帧，迟到 Token 不影响当前事务。
3. **精度统一为 px。** check_transform_budget 将数据单位 Local 误差乘 View Scale，再计入 Scale/Anchor 窄化、乘加舍入。只读缓存 Extent，不逐点扫描；不可表示的 Scale 与超预算均拒绝。
4. **空集合与 Checked 范围。** 全部集合为空时返回零 Draw，无需分配 Buffer/BindGroup。混合帧里的空集合在取绑定前跳过。点数窄化与虚拟顶点范围使用 Checked Conversion。
5. **Uniform ABI。** 原 Rust CollectionUniform 是 56 B，WGSL 数组步长为 64 B。显式补齐 Offset 40..48 Padding，pad1 从 Offset 48 序列化；编译期断言 Size=64、pad1 Offset=48。

## 验证与限制

实际只执行静态检查，未启动 cargo test、GPU、窗口、图像或性能实验：

- Core 默认、gpu-marker、Fill+Marker、Image+Marker、Text+Marker 的 lib cargo check 通过。
- 全组合 gpu-text/gpu-fill/gpu-image/gpu-marker 的 all-targets cargo check 通过，其他测试文件存在既有 Warning。
- gpu-marker 的 all-targets cargo check 与严格 Clippy 通过。
- 全组合的 lib 严格 Clippy 通过。

新增/更新契约源码：View Scale 精度、缓存范围所有权、两集合不同颜色像素、同一 Renderer 的 A→B→A 恢复、旧 DrawSlot ABI 撤除。设备用例继续 ignore，未运行，不宣称正确性/性能通过。

此报告覆盖以上已定位修正，不代表二维底座完整验收通过。其他 Fill/Image 开放项、官方图像对照与设备生命周期仍需独立处理，C09 不因静态通过自动获得前置验收结论。

代码未提交或推送，保留双方完整可审查工作树。后续运行需用户明确要求，无需继续让执行者修改这批接口。
