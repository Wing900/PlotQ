# Fill 产品共享调度接入

## 决策与当前状态

Fill 从独立算法 Spike 进入产品代码。入口在 `gpu-fill` feature 下，依赖现有
`experimental-depth`；默认无设备核心的依赖集合保持不变。

2026-11-17 更新：用户后续授权测试后，CPU 3 项、真实 GPU 4 项全部通过；
1000 区域 Release 单臂筛选已执行，静态 Prepare p50 0.0047 ms，完整帧完成
p50 0.3449 ms。Agg、窗口及完整验收尚未完成，未批准统一验收 PASS。
原始证据与慢帧见 验证报告（历史记录已归档：`reports/2026-11-17-fill-product-validation.md`）。

## 对象身份与执行资源

`FillHandle` 是 owner / slot / generation 身份，用于样式、几何更新和删除。
对象身份不会产生逐对象 Device Buffer、BindGroup 或 Queue 上传。

```text
FillScene：f64 Mesh + Style + Generation
                  ↓
FillRenderer：共享 Vertex / Index / ArtistTable / View 四个 Buffer
                  ↓
FrameUploads：复用 Stroke 当前帧的 staging pool 和 FrameToken
                  ↓
Scene Coordinator：全局画家顺序，合批被 Clip / Stroke 阻隔
                  ↓
Ordered MSAA Pass → 一次正常 Submit → Present / 显式 Readback
```

GPU Fill 使用硬件 Indexed Draw，vertex stage 直接读取硬件已索引的 local
顶点。每顶点 16B（local xy、artist slot、padding），每 Artist 参数 48B，
viewport uniform 16B。所有 Fill 共用一个 bind group，Buffer 扩容才重建。
Primitive 不创建窗口、Queue，不提交或读回。

## 目录职责

```text
render/primitives/fill/
├── mod.rs                导出与观测计数
├── error.rs              类型化失败
├── mesh.rs               冷路径验证、Earcut、Band 模板
├── scene.rs              权威对象、版本、稳定句柄
├── pipeline.rs           设备对象与 ABI
├── fill.wgsl             变换与预乘颜色
├── resources/mod.rs      集合准备、Clip 批次、编码
└── resources/storage.rs  共享 Buffer、提交字节影子、脏区间

render/backends/scene/mod.rs             公共请求、规划 scratch
render/backends/offscreen/scene.rs       离屏 Coordinator
render/backends/surface/scene.rs         GPU 直显 Coordinator
render/backends/offscreen/depth/scene.rs 单 Pass 有序混合编码
```

## API 与更新规则

1. `FillMesh::polygon` 验证简单直边环，调用 Earcut；`FillMesh::band` 构造单调
   X、无上下穿越的带状模板。NaN 边界切断 Band；Inf、交叉环、退化环显式拒绝。
2. `FillScene::insert / set_mesh / set_style / remove` 管理对象。形变通过新 Mesh
   明确验证，顶点数量相同不视作索引可复用的证明。
3. `SceneFrame` 借用 FillScene、原有线条/曲线请求与 f64 LinearTransform。
   `SceneItem::Stroke(i)` 中 i 为 Stroke 已排序的 draw index，必须从 0 按升序
   各出现一次。Fill 可在 Stroke 之间插入，全帧最多 65536 个排序位置。
4. Offscreen/Surface 的 `draw_scene_depth` 编码混合帧，
   `draw_scene_depth_with_text_batch` 追加已准备的文字 overlay，共用业务提交。
   文字当前仍为最终 overlay，不支持文字任意插入 Fill/Stroke 之间。

| 变化 | 执行规则 |
|---|---|
| 稳定帧 | 复用几何、参数、绑定和批次；不扫描顶点或重打包 |
| Pan / Zoom | 按对象检查精度、更新参数表；GPU 变换 local；零几何上传 |
| Color / Clip | 更新参数或批次，几何常驻；不三角化 |
| Data / Topology | 显式构造合法 Mesh；刷新 CPU 几何影子，按变化字节上传 |
| Order | 更新有序索引流与 rank；不三角化或上传顶点 |
| Grow | 扩容集合 Buffer，刷新绑定与相应数据 |
| Abort | 所有 Fill 上传影子失效；下一帧从 CPU authority 恢复 |

Dirty 上传按 Buffer 的首末变化 4B 字取一个连续区间，包含的间隙也计入上传量。
当前 Data 变化会重新打包集合的 CPU 几何影子，尚未做逐 Mesh 子分配与局部 CPU
打包；不能宣称稀疏更新的 CPU 工作只与受影响对象数相关。

## 事务与混合顺序

先准备 CPU/资源，通过原有 FrameUploads 记录写入；Stroke 的
encode_compute_tracked 统一 flush。业务提交成功后 Coordinator 同时提交
Stroke 与 Fill residency。失败时统一 abort；遗留写入沿用产品 UploadRecovery
语义，后续恢复帧以完整权威数据覆盖，不能靠清 dirty 撤销 Queue 写入。

短线实例化保留：descriptor rank 映射到混合帧全局 rank；连续同 Clip 短线继续
批量绘制。Fill / Stroke 之间不跨越合批，不按颜色重排透明对象。

## 冷启动与测速口径

A 报告中的 1000 区域 230–520 ms 来自首次 prepare，包含逐对象资源创建和首次
上传。它与静态热帧 CPU Prepare ≤0.2 ms 假设端点不同，不可计算热帧超标倍数。

产品源码的设备对象规模变为集合级 4 Buffer、1 BindGroup（不含 Pipeline 与共用
目标）。同 Clip、没有 Stroke barrier 的连续 Fill 编成一个 Draw。这些属于实现
机制，实际运行计数仍需 GPU 证据。

`examples/fill_product.rs` 是单臂筛选探针，记录 model construction、device
creation、cold CPU/完成端点、static/view/style 热帧原始样本、p50/p95、上传量。
GPU 锁沿用 `tmp/primitive-spikes/gpu.lock`，遇占用排队，20 分钟仍不能取得才退出。
不清理他人锁。逐帧 wait 测精确完成
延迟，结果不代表多在途帧吞吐或纯 GPU Timestamp。

```powershell
# 静态检查，不执行测试或 GPU：
cargo check -p matplotlib-gx-core --all-targets --features gpu-fill,gpu-text --locked

# 以下在用户要求相应验证后执行：
cargo test -p matplotlib-gx-core --features gpu-fill --test gpu_fill_contract --locked
cargo test -p matplotlib-gx-core --features gpu-fill --test gpu_fill_contract --locked -- --ignored
cargo run -p matplotlib-gx-core --example fill_product --features gpu-fill --release --locked -- --count 1000 --frames 150 --rounds 5 --output tmp/fill-product/run-001.json
```

Probe 不替代正式五轮配对、输入/源码 manifest 与官方 Agg 对照，不输出统一验收
PASS。正式性能结论还需同输入正确性、冷/热分离和独占 GPU 测量。

## 待验收与能力边界

回归源码覆盖 CPU 输入、Handle generation、1000 Fill 合批、热帧零上传、View
A→B→A、Style、Fill→Instanced Stroke→Fill 顺序、失败后与冷重建比较。
上述 3 项 CPU 与 4 项 GPU 回归现已执行并通过。

还需真实设备 shader/pipeline、窗口 resize/present、混合文字、Clip、大偏移、
资源压力、锁定官方 Agg 图像及配对性能验证。孔洞、一般自交、曲线边界填充、
任意路径 Clip 尚未支持，统一验收 profile 未新增。保留独立 Spike 与失败证据。
