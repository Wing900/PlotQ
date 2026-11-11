# GPU 折线模块（render/line）

状态：**首版 2D GPU 折线已实现；真实 DX12 离屏/窗口、官方 Agg 对照、typed rejection 与性能已执行；图像 REVIEW_REQUIRED。**

设计：`reports/2026-11-11-gpu-line-implementation-design.md`。
交接：`reports/2026-11-11-gpu-line-implementation.md`；验证：`reports/2026-11-11-gpu-line-validation.md`。
参考：pygfx commit `ef3907c3c7e8767b9028318b0be8cde63358ea9e`，BSD-2-Clause；许可证与修改说明见同目录 `LICENSE-pygfx.txt`、`NOTICE.md`。

## 首版范围

- 2D 线性/反向轴；单色 opaque；Butt cap；Miter/Bevel join；miter limit；MSAA 4x。
- 不包含 dash、Round、半透明、曲线、clip、逐点样式、3D。
- 外层负责 render pass、单次 clear、MSAA target/resolve、submit/present；本模块只向已有 pass 编码。
- 禁止 CPU 三角化 fallback。

## 文件职责

| 文件 | 内容 |
|---|---|
| `mod.rs` | `LineRenderer`、能力矩阵、Cap/Join、view/style/request、typed error、prepare/encode 边界 |
| `prepare.rs` | finite-run、重复点折叠、f64 anchor、f32 local、data/view 失效分离、精度 guard、宽度换算 |
| `resources.rs` | 点/run-id/uniform buffer、容量、bind group、resident data revision、64-byte uniform |
| `pipeline.rs` | 外 target 元信息、frame plan、两条 triangle-strip pipeline、WGSL 创建与验证 |
| `line.wgsl` | segment strip + join strip 的静态 2D 展开 |

## 数据与失效

- `PreparedLine`：`f32(p - anchor)`，每个 point 一个 run id。
- `LinePreparer` 绑定一个 `LineId`；身份变化时清空缓存并重建，不能只比较 data Revision。
- data revision 变化：重扫 finite runs、折叠相邻重复点、上传 points/run ids。
- view/style/target 变化：只写 64-byte uniform；不遍历点、不重传 points。
- 空/单点/全重复线：不产生 draw；外层仍可 clear/present 空背景。
- `LineFramePlan` 携带准备时的 `frame_id`；准备新帧后编码旧计划返回 `LineError::StaleFramePlan`。`remove_line`/`clear` 也会使旧计划失效。

## 绘制编码

每个 finite run 两条非索引 triangle strip：

```text
segment strip: 6 vertices/node，只保留跨 node 的段矩形三角形
join strip:    6 vertices/node，只保留 node 内 join 三角形
合计：12N 顶点、每 run 2 draw。6N 只是单条 strip 的数量，性能收益需重测。
```

多 run 顺序 draw；多线共享同一 render pass 和一次 clear。
MSAA 只由外层 target 提供；fragment 只输出 opaque 颜色，不做 alpha AA 或形状 discard。

## 已知限制

- miter 超限退化为 bevel；折返/近 180° 退化为无 join 的两段 butt 端。
- 单 anchor 精度超预算显式失败；未实现 chunk/LOD。
- 未实现设备丢失恢复、多线 arena、自动缓存淘汰、GPU timestamp 分阶段统计；外层提供显式 `remove_line`/`clear_line_resources`。
- 首版未验证图像正确性、shader 运行时创建、性能。
