# C5 原生 Quiver 批量几何

状态：原生批量求解与固定版本数值对照通过；Python adapter 产品替换尚待接线。

## 原支持域与职责

已读取 `frontend/artists/quiver.py` 的 profile/sync/_key，以及本地 Matplotlib
3.11.2 `quiver.py` 的 `_init/_set_transform/_angles_lengths/_make_verts/_h_arrows`。
现 profile 允许 exact Quiver、affine offsets，要求 antialiasing，排除 forced snap、
hatch/effects/filter/rasterization/sketch、额外 per-path transforms 与 dashed 边界。
上述验证仍属于 host 的输入能力检查。

新增 `geometry/quiver` 消费原始 XY、U/V、current offsets、U/V/C 各自 mask、
angles、样式、原生视图声明。XY 与 current offsets 分开保留，匹配 set_offsets
只修改绘制锚点的语义。Scalar U/V、mask 与角度支持广播；非有限 U/V/C 参与 mask
合并，显式非有限/被 mask 角度填零。

支持 uv/xy/显式角度；x/y/xy/width/height/dots/inches width units 和 scale units；
auto/显式 width、scale；tail/middle/tip；headwidth/headlength/headaxislength、
minshaft/minlength；短箭头缩头、长度截断、hexagon dot；反向视图、DPI、log clip/mask
方向求解、独立 affine offsets。显式角度搭配 scale_units=xy 时保留固定版本
`_make_verts` 覆写角度变量后再 deg2rad 的行为，不能凭直觉改写其兼容语义。

`QuiverGeometry` 返回连续 `Vec<QuiverArrow>` 和 resolved scale/width/pixels_per_unit。
每个 source slot 始终存在，masked/nonfinite slot 标记 invisible。Figure 输入 owner
在成功提交后保存 auto scale/width；后续更新继续输入这两个 resolved 值，显式 reset
为 None 才重新计算。失败事务不应写回值。模块本身无 cache/ID/revision/submit。

`append_path` 直接输出既有 `model::PathCommand`。dot 只输出六个角和 ClosePath，
避免重复边遍历；普通箭头保持原八点路径。后续 bridge 可整批消费，禁止恢复逐箭头
Python Path。数值颜色仅参与 mask；normalize/LUT 由共享颜色模块处理，尚未接入。

## 数值对照与运算顺序

复用 native Scale/AxisTransform。为精确复现微小向量有限差分，AxisTransform
新增 `affine_coefficients`，按 `BboxTransformTo * BboxTransformFrom` 顺序构造
scale/translation。初始对照发现交换矩阵与原点减法的运算顺序会放大小向量角度误差，
已修统一系数构造，未放宽容差。

独立 `tools/native_quiver_reference.py` 在固定 Matplotlib 3.11.2 进程输出 196 场景：

- 7 个 units × 8 个 scale_units（含 None）× 3 pivots，共 168 场景；穿插 angles、
  auto scale/width、head 参数、mask、反向轴、DPI 与 log 视图。
- 24 个真实 set_UVC/set_offsets/DPI/反向视图联合更新场景，保留首次 auto 参数。
- 4 个 log 端点越过零的 clip/mask 更新场景。

每例三箭头、每箭头八个 local vertices。resolved scale/width、pixels_per_unit
逐项对照；visible 精确一致。有限值容差预先设为
`3e-12 * max(abs(expected), 1e-3)`，NaN/Inf 则按对应类别/符号精确比较。
fixture 保存 LF；`reports/native-quiver-reference.json` 记录版本、quiver.py
源码 SHA-256 与 fixture SHA-256。许可证沿用项目已有 Matplotlib License 记录。

执行证据（2026-12-02）：

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `../matplotlib-GX/.venv-baseline/Scripts/python.exe tools/native_quiver_reference.py` | 0 | 196 个独立参考场景 |
| `cargo test --locked -p matplotlib-gx-core --lib geometry::quiver` | 0 | 5 passed；含 oracle、dot closure、mask、scalar broadcast、空输入、更新保留、零 scale |
| `cargo clippy --locked -p matplotlib-gx-core --lib -- -D warnings` | 0 | 无警告 |
| `rustfmt --edition 2024 src-core/gx-engine/src/geometry/quiver/mod.rs src-core/gx-engine/src/solve/scale.rs` | 0 | 定向格式化 |

## 剩余接线

替换 `_init/_make_verts/set_verts` 产品计算，批量 bridge/renderer 接入、颜色 normalize/LUT、
query get_paths 派生状态发布、C2 dirty 依赖与失败回滚、像素对照及实际更新成本尚待执行。
本组件没有提交帧或测量性能；不能据此认定 C5/C7 或 5 ms 闸门通过。
