# 原生二维图元底座收口

- 任务 ID：`native-primitives-closure`
- 运行目录：`output/2026-11-17/native-primitives-closure-01/`
- 唯一报告：`reports/2026-11-17-native-primitives-closure.md`
- 结论：**STATIC_CHECKED / RUNTIME_NOT_RUN**

> 当前接口修正与未验证边界见 主负责人修正报告（历史记录已归档：`reports/2026-11-17-native-primitives-root-fix.md`）。初次实现完成结论已撤回，DrawSlot 已移除。

## 1. 目标

把 Fill、Image、Marker 三个二维图元收成同一套产品底座：同一帧、同一编码器、同一次提交、同一 painter 顺序、同一上传事务、同一精度协议。收口后 C09 的三维图元可以照抄这套结构，不需要新机制。

## 2. 支持表

| 图元 | 特性 | 形状/输入 | 深度策略 | 上传粒度 | 状态 |
|---|---|---|---|---|---|
| Stroke | `gpu` | 折线、曲线、虚线、cap/join | 每槽一个 rank | 点 + 实例描述符 | 既有 |
| Fill | `gpu-fill` | 多边形、band | 每 fill 一个 rank | 顶点/索引/参数分缓冲 | 既有，本轮核对 |
| Image | `gpu-image` | R32Float、Rgba8、Nearest | 每 image 一个 rank | 脏矩形 + LUT + 参数 | 既有，本轮修 2 处缺陷 |
| Marker | `gpu-marker` | `o`/`s`/`^`，`s` 为 pt² | 每集合一个 rank | 点 + 描述符 + uniform 三路独立 | 本轮新建 |
| Text | `gpu-text` | 文字 | 最终覆盖 | 图集 | 既有 |

## 3. Marker 的关键设计

### 3.1 稳定数据锚点与视图解耦

集合存 `f64` 数据坐标，并缓存一个**数据空间**锚点（包围盒中心）。点缓冲存 `local = point - anchor` 的 `f32`，每集合一个 64 字节 uniform 存 `display_anchor`（锚点的显示位置，f64 计算后窄化）与 `scale`。着色器算 `display = display_anchor + local * scale`。

锚点在数据空间，所以平移、缩放、改变目标尺寸只重写 uniform，点缓冲零上传，CPU 也不遍历点。uniform 里没有数据原点字段：锚点在上传时已经把它吸收掉，再存一个原点会减两次。

### 3.2 三条独立 revision

`data_revision`（点）、`style_revision`（面/边/集合 alpha）、`shape_revision`（形状/尺寸/dpi）。渲染器按三者分别决定重传点、重写描述符、重写 uniform。稳定帧三者都不动，上传为零。

### 3.3 一集合一平面，一集合一次绘制

集合深度由路由按全局 rank 下发，写入 uniform，着色器直接写该值。`LessEqual` + 深度写入，同一集合内的点按点序叠加，跨集合按 painter 顺序叠加，与 Agg 的 `draw_markers` 先面后边、按集合顺序的语义一致。

索引分两路：集合索引由 binding 3 的 `DrawSlot` 顶点 uniform 在每次绘制前写入，点索引是 `@builtin(instance_index)`。着色器读 `instances[draw.slot]` 和 `points[point_base + instance_index]`，两个索引互不借用。两个点数不同的集合因此各画各的，不会互相越界。

### 3.4 精度

位置误差合计受 0.01 px 预算约束：

- Local 编码误差按 View Scale 从数据单位换算为物理像素；
- 显式计入 Scale 窄化、Display Anchor 窄化和 GPU 乘加舍入，细节由 `check_transform_budget` 定义。

尺寸 `k = sqrt(s) * dpi / 72`，误差上界 `k * 2^-24`，同一预算。超预算为类型化拒绝，不做静默降级。数据原点从不窄化为 `f32`：映射全程 `f64`，只在最后一步窄化。

### 3.5 容量与事务

每帧只做一次布局：从本帧真实点数规划每个集合的 `point_base`/`point_count`/`descriptor_index`/`uniform_index`，三路字节数全部 checked 算术，超限返回 `MarkerError::LimitExceeded`。

上传判定只对比**已提交**事实：`Facts { committed, pending }`。prepare 只写 pending，`commit(token)` 才发布，`abort(token)` 清 pending 并作废 committed（encoder 未提交，缓冲内容不可信）。token 不匹配的迟到 commit/abort 静默忽略。等长数据变更因此仍会重传，range 迁移也会重传。

## 4. 失败边界

| 输入 | 结果 |
|---|---|
| 标记码不是 `o`/`s`/`^` | `MarkerError::UnsupportedShape` |
| `s < 0`、NaN、无穷 | `MarkerError::InvalidSize` |
| 位置 NaN 或无穷 | `MarkerError::NonFinitePosition { index }` |
| 颜色通道或 alpha 越界 | `MarkerError::InvalidStyle` |
| 锚点误差超 0.01 px | `MarkerError::PrecisionBudget` |
| 尺寸误差超 0.01 px | `MarkerError::SizeBudget` |
| 超出设备缓冲上限 | `MarkerError::LimitExceeded` |
| 陈旧句柄 | `MarkerError::StaleHandle` |
| 同帧重复集合 | `MarkerError::DuplicateHandle` |
| `SceneItem::Marker` 与 `marker_order` 不一致 | `MarkerError::OrderMismatch` |
| `order`/`marker_order`/`marker_draws` 长度不一致 | `MarkerError::OrderLength` |
| 空集合 | 合法，不产生 draw |
| 透明面 / 零边宽 | 合法，无对应覆盖 |

## 5. 本轮修掉的既有缺陷

1. 图像重建纹理后绑定组仍指向旧视图（防御性显式化，未证明存在真实陈旧路径）。
2. 图像只改归一化参数也重传 LUT。
3. 两个 image 示例无条件编译，任何缺 `gpu-image` 的组合都静态失败。
4. 窗口后端的三个文字访问器被 `gpu-text` 挡住，`surface_acquire` 测试在非文字构建下 19 处报错。

## 6. 未做

运行时全部未执行：没有测试、没有 GPU 绘制、没有像素对照、没有测速、没有二进制构建。所有运行时行状态为 `IMPLEMENTED_NOT_RUN`。

## 7. 返工（静态复审 R1–R6）

静态复审判定首次交付的 Marker 在静态追踪下不可用，返工按“先写协议、再做一次性布局、再做事务、再修索引、最后拆文件”的顺序完成：

| 编号 | 处置 |
|---|---|
| R1 | 布局从本帧真实点数规划，首个非空集合得到真实 `point_count` |
| R2 | 集合索引走 `DrawSlot` uniform，`instance_index` 只索引该集合的点 |
| R3 | 数据空间稳定锚点，uniform 删除 `data_origin`，原点不减两次 |
| R4 | `committed`/`pending` 分离，上传判定只对比已提交事实，token 校验 |
| R5 | 锚点与 `max_local` 缓存，视图变化 `points_scanned == 0` |
| R6 | `SceneItem::Marker(handle)` 与 `marker_order[ordinal]` 比对 |

`marker/resources.rs` 已拆为 `resources/{mod,layout,resident,upload,encode}.rs`，最大 478 行；`scene.rs` 522 → 466 行。协议文档见 `output/2026-11-17/native-primitives-closure-01/marker-contract.md`。

## 8. 下一步

1. 取得授权后先跑 CPU 契约，再跑设备契约，按协议文档的十项输入逐项记录证据。
2. 进入 C09 前先做相机与投影，见 `c09-readiness.md`。
