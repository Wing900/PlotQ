# GPU 折线模块（render/line）

**当前整合树状态：2026-11-11 完成 cap stride 修正与最终复验。cap stride 明确为 `3*N`，join stride 为 `3*ceil(N/2)+3`；CPU draw range、WGSL 解码和资源统计使用同一来源。最终 Round 运行 `output/2026-11-11/185313-final-round-correctness/` 为工程/语义 PASS、图像/性能 REVIEW_REQUIRED、资源 NOT_RUN，24 帧无硬失败。半圆 cap 与合并 cap draw 经过配对测速后没有稳定收益，已撤销；最终保留完整圆盘 cap 和每 run 两个 cap draw。见 `reports/2026-11-11-round-cap-stride-verification.md`。**

状态：**2D GPU 折线已实现 Butt/Round cap、Miter/Bevel/Round join；真实 DX12 离屏、官方 Agg 对照、typed rejection 与性能已执行；Round 证据仍待阈值/Baseline 审核。**

设计：`reports/2026-11-11-gpu-line-implementation-design.md`。
交接：`reports/2026-11-11-gpu-line-implementation.md`；验证：`reports/2026-11-11-gpu-line-validation.md`。
参考：pygfx commit `ef3907c3c7e8767b9028318b0be8cde63358ea9e`，BSD-2-Clause；许可证与修改说明见同目录 `LICENSE-pygfx.txt`、`NOTICE.md`。

## 首版范围

- 2D 线性/反向轴；单色 opaque；Butt/Round cap；Miter/Bevel/Round join；miter limit；MSAA 4x。
- 不包含 Square cap、dash、半透明、曲线、clip、逐点样式、3D。
- 外层负责 render pass、单次 clear、MSAA target/resolve、submit/present；本模块只向已有 pass 编码。
- 禁止 CPU 三角化 fallback。

## 文件职责

| 文件 | 内容 |
|---|---|
| `mod.rs` | `LineRenderer`、能力矩阵、Cap/Join、view/style/request、typed error、prepare/encode 边界 |
| `prepare.rs` | finite-run、重复点折叠、f64 anchor、f32 local、data/view 失效分离、精度 guard、宽度换算 |
| `resources.rs` | 点/run-id/uniform buffer、容量、bind group、resident data revision、64-byte uniform |
| `round_geometry.rs` | cap/join stride、draw range、弦高上限；CPU 统计与测试的单一来源 |
| `pipeline.rs` | 外 target 元信息、frame plan、两条 triangle-strip pipeline、WGSL 创建与验证 |
| `line.wgsl` | segment strip + join strip + Round disc fan 的静态 2D 展开 |

## 数据与失效

- `PreparedLine`：`f32(p - anchor)`，每个 point 一个 run id。
- `LinePreparer` 绑定一个 `LineId`；身份变化时清空缓存并重建，不能只比较 data Revision。
- data revision 变化：重扫 finite runs、折叠相邻重复点、上传 points/run ids。
- view/style/target 变化：只写 64-byte uniform；不遍历点、不重传 points。
- 空/单点/全重复线：不产生 draw；外层仍可 clear/present 空背景。
- `LineFramePlan` 携带准备时的 `frame_id`；准备新帧后编码旧计划返回 `LineError::StaleFramePlan`。`remove_line`/`clear` 也会使旧计划失效。

## 绘制编码

Butt/Miter/Bevel：每个 finite run 两条非索引 triangle strip，合计 12N 顶点、2 draw/run。

```text
segment strip: 6 vertices/node，只保留跨 node 的段矩形三角形
join strip:    6 vertices/node，只保留 node 内 join 三角形
```

Round：
- cap 端点画 radius=half_width 的完整圆盘，stride 为 `3*N_arc`，每个端点一次 draw。
- 内部 join 画外侧弧扇区加内侧 join 三角；外侧弧使用 `ceil(N_arc/2)` 个扇区，stride 为 `3*ceil(N_arc/2)+3`。join 的 sweep 最多 π，角步长与完整圆盘相同。
- cap 与 join 的 stride 分开定义；`round_geometry.rs` 是 CPU draw range、资源统计与测试的单一来源。`shader_uses_the_same_stride_formulas` 与多点/多 run range 回归防止再次混用。
- `join=Round` 时跳过 join strip；`cap=Round` 时在 run 两端加 cap 圆盘。cap 与 join 各用一条 triangle-list pipeline。
- 自适应 `N_arc=clamp(ceil(pi/acos(1-0.2/half_width_px)),8,32)`，目标弦高 <=0.2 px。
- 典型 2 pt @100 DPI（h≈1.39 px）N=8：cap 24 顶点/端点，join 15 顶点/内部节点；dense 单 run 总顶点 344,082、4 draw/run。

多 run 顺序 draw；多线共享同一 render pass 和一次 clear。
MSAA 只由外层 target 提供；fragment 只输出 opaque 颜色，不做 alpha AA 或形状 discard。

## 已知限制

- fan 上限 32 时，0.2px 弦高目标仅在半宽约 41.53px 内可满足；更粗线条的误差策略待处理，不宣称质量已达标。
- miter 超限退化为 bevel；Round join 对折返/近 180° 使用外侧半圆扇区，产生端部半圆，不再退化为两段 butt 端。
- 单 anchor 精度超预算显式失败；未实现 chunk/LOD。
- 未实现设备丢失恢复、多线 arena、自动缓存淘汰；外层提供显式 `remove_line`/`clear_line_resources`。GPU timestamp 仅存在于诊断入口，不进入正式 paired 样本。
- Round 的 N_arc 上限 32 对应半宽约 41.53 px（全宽约 83.07 px）后不再满足 0.2 px 弦高；更粗线宽需单独审核。
- Round/Round 每 run 4 draw；多 run/多线固定 draw 成本尚未专项测量。
- 半透明、Square cap、dash、clip 仍不在范围内。
