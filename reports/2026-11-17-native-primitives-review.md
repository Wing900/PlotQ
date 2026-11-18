# 原生图元底座交付静态复审

结论：`REQUEST_CHANGES / MARKER_NOT_FUNCTIONAL_BY_STATIC_TRACE`。

审查对象：本轮未提交 Diff、`render/primitives/marker/**`、Scene 接线与交付报告。仅阅读源码和既有日志，未构建、未启动测试/GPU/窗口/测速。

交付者正确保留了 RUNTIME_NOT_RUN，没有捏造测试通过。但 `IMPLEMENTATION_COMPLETE` 不成立：Marker 首次准备和 Shader ABI 存在确定性错误，不能以只剩运行验收交接。

## R1 / P0：首次非空集合不会分配点 Buffer

`marker/resources.rs:260` 将新 Resident 的 `point_count` 初始化为 0。约第 317 行构建布局时使用这个 0；在首次布局前，没有将当前 `points.len()` 纳入权威布局。

推演单集合 3 点：

```text
insert Resident(point_count=0)
→ layout count=0
→ total_points=0
→ Buffer::reserve(0) 不创建点 Buffer
→ uploads 的点写入因 buffer=None 跳过
→ create BindGroup 时 points=None
→ MarkerError::Pipeline("marker buffers")
```

即便绕过绑定错误，PreparedCollection.points 仍来自旧 count_for=0，Encode 不发 Draw。已有 `one_collection_draws_one_instanced_pass` 若执行应能抓住，但该用例未运行。

修复要求：先收集并校验当前帧集合输入，再计算真实点范围/容量/描述符，最后统一 Stage。禁止只在某处补 `point_count=len` 掩盖多集合移动范围与 Grow 后数据恢复问题。

## R2 / P0：集合描述符和点索引混用

`marker.wgsl:123`：`instances[instance_index]`。
`marker.wgsl:128`：同一个 `instance_index` 又用于集合内点索引。
`resources.rs` 的 Encode：`pass.draw(0..4, 0..collection.points)`。

CPU 每集合只有一个 Descriptor，GPU 每点却读取一个 Descriptor。单集合三个点会读 descriptor[0/1/2]；后两项不是该集合合法描述符。多集合 Encode 也没有传当前集合 Descriptor Index，每次都从索引零开始。

修复要求：明确 Collection Slot 与 Local Point Index 两个独立索引，并贯穿 PreparedCollection、Draw 与 WGSL。不得复制每点 Descriptor 来掩盖 ABI 错误。检查两个集合、不同点数、逆序绘制。

## R3 / P0：CPU/GPU 坐标协议相互矛盾

`resources.rs:402` 上传 `(point - transform.data_origin()) as f32`。
Uniform 又保存该 data_origin，Shader 第 129 行计算：

```text
anchor_px + (uploaded_local - data_origin) * scale
```

Data Origin 被减两遍；anchor_px 却是整个集合的显示包围盒中心，与上述编码参考点不相同。即使原点为零，也会重复加上集合中心。

此外 Local 编码基于当前 View Origin，而 View 更新宣称点不重传，下一次 Pan 会让 Uniform 和旧 Local 数据失配。Uniform 直接 f32 化大数据原点，显示空间 Budget 并未约束这项消减误差。

修复要求：定义稳定、数据更新时才改变的 f64 Collection Anchor，点保存相对该 Anchor 的 f32 Local；每次 View 用 f64 将稳定 Anchor 映射到 Display，再上传小的映射参数。GPU 消费 `display_anchor + local * scale`。精度预算覆盖实际编码误差及映射参数，超预算 Typed Reject。

## R4 / P0：修好点数后，同长度数据更新仍可能不上传

`resources.rs:299` 在检查是否需要上传之前执行 `resident.data_revision = data_revision`；第 392 行随后检查两者相等作为不上传的条件。

Descriptor 也先赋给 resident，随后比较 `descriptor != resident.descriptor`，该比较恒假。`let _ = needs_descriptor` 丢弃结果。

Commit 只把三个 Buffer 标为有效，没有发布独立的 Pending/Committed Collection Revision。文件顶部宣称以 FrameToken 区分旧帧，但 Resident/Commit 并未实现对应 Token 校验。

修复要求：本帧 Prepared Facts 与已提交 Resident Facts 分开；上传判定基于旧 Committed Revision/Range/Buffer Generation；Submit 后统一 Commit，失败 Abort 不发布。不得简单移动一行赋值后宣称事务闭合。

## R5 / P1：热帧仍逐点 CPU 映射与临时分配

`resources.rs:229` 每次 Prepare 分配 Display Vec，遍历全部点 `transform.map`，随后 choose_anchor 再扫多遍。

每准备一个集合，还会对全部 Resident Keys 排序、重建所有集合 Layout、编码全体 Descriptor/Uniform。多个集合的准备会放大为重复全局工作。

这与任务书“静态驻留、View 按集合更新参数”的要求冲突。零 GPU 点上传不能证明 CPU 无全点工作。

修复要求：Bounds/Anchor/Local Extent 在 Data Revision 更新时缓存；View 精度验证使用缓存 Bounds，成本按集合数量增长；Frame Layout 一帧一次，复用容量。输出 points_scanned/points_encoded/layout_rebuilds 等真实计数或等价可观测结果。

## R6 / P1：SceneItem 中的 Marker Handle 被忽略

`backends/scene/mod.rs:271` 匹配 `SceneItem::Marker(_)`，随后仅保存 ordinal。准备时按 `frame.marker_order[ordinal]` 找实际对象，未验证与 SceneItem 中的 Handle 相同。

调用者给出的最终 Painter Order 可能写 A，实际画 B，不会得到 Typed Error。

修复要求：唯一权威选择必须明确。本轮保留现有公共类型则验证两份 Handle 精确一致、数量一致、重复和缺失都 Typed Reject，且在上传或状态发布前完成。

## 已有可保留进展

- gpu-marker 默认关闭、Feature 组合与两个 Backend 的模块接线。
- 一 Collection 一 Rank、Marker 专用 LessEqual 路线方向。
- MarkerScene 的独立类型、支持表与多数参数校验。
- CPU/设备契约源码和运行门控，不执行测试的事实边界。

Image 的 LUT 按真实内容决定上传有优化价值。所谓“新纹理后的 bind_group=None”在此前 Resident::create 已初始化 None，不能仅凭新增该赋值宣称修复了实际旧绑定缺陷；需要独立证明原先确有错误路径。

## 处理决定

先返工 R1–R6 的布局、坐标、索引与事务协议，再评估运行验证。大文件按职责拆分应随这次所有权修正完成，避免先切文件再保留错误逻辑。

本轮不接受 Marker 产品完成结论，不进入 C09。Fill/Image 已有能力不因此撤销，新增改动仍按各自证据独立审核。

执行入口：`tmp/native-primitives-closure/correction-task.md`。
