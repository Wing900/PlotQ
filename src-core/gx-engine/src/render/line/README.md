# GPU 折线模块（render/line）

**当前整合树状态：构建/静态检查阶段；合并前 Round 的测试与图像不能代替本树验证。内部 join 使用外侧圆扇区，完整圆盘仅用于 cap，防止短 Butt-ended run 外溢。顶点容量仍按完整 fan 预算，未声称减少顶点或提速。Round v2 专项性能与新边界图像待运行。**

状态：**2D GPU 折线已实现 Butt/Round cap、Miter/Bevel/Round join；真实 DX12 离屏/窗口、官方 Agg 对照、typed rejection 与性能已执行；Round 证据待审核，图像 REVIEW_REQUIRED。**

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
- 端点画 radius=half_width 的圆盘，内部节点仅画外侧圆扇区，使用 triangle-list fan，`3*N_arc` 顶点/圆盘。
- `join=Round` 时跳过 join strip；`cap=Round` 时在 run 两端加圆盘。
- Round join 只补外侧圆弧；旧完整圆盘并集论证不覆盖短 Butt-ended run。
- 自适应 `N_arc=clamp(ceil(pi/acos(1-0.2/half_width_px)),8,32)`，目标弦高 <=0.2 px。
- 典型 2 pt @100 DPI（h≈1.39 px）N=8，24 顶点/圆盘；10 pt（h≈6.94 px）N≈14，42 顶点/圆盘。

多 run 顺序 draw；多线共享同一 render pass 和一次 clear。
MSAA 只由外层 target 提供；fragment 只输出 opaque 颜色，不做 alpha AA 或形状 discard。

## 已知限制

- fan 上限 32 时，0.2px 弦高目标仅在半宽约 41.53px 内可满足；更粗线条的误差策略待处理，不宣称质量已达标。
- miter 超限退化为 bevel；Round join 对折返/近 180° 使用外侧半圆扇区，产生端部半圆，不再退化为两段 butt 端。
- 单 anchor 精度超预算显式失败；未实现 chunk/LOD。
- 未实现设备丢失恢复、多线 arena、自动缓存淘汰、GPU timestamp 分阶段统计；外层提供显式 `remove_line`/`clear_line_resources`。
- Round 的 N_arc 上限 32 对极粗线宽有弦高近似误差；需按实际线宽审核。
- 半透明、Square cap、dash、clip 仍不在范围内。
