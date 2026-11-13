# 多 Artist 扩展实验：主代理复核

读取 A 的报告、results.csv、实验 driver、当前 buffer/coverage 资源设计。未运行测试或新实验，未修改产品。

## 原始结果复核

独立按三轮取中位数，2点线、static：

| 路径 | Artist 数 | GX p50 | Agg p50 | GX render pass 总数 | GX峰值RSS |
|---|---:|---:|---:|---:|---:|
| opaque | 500 | 2.015 ms | 9.257 ms | 1 | 223.5 MiB |
| opaque | 2000 | 5.465 ms | 38.903 ms | 1 | 569.8 MiB |
| opaque | 5000 | 17.189 ms | 99.311 ms | 1 | 1261.9 MiB |
| transparent | 500 | 114.131 ms | 9.936 ms | 1001 | 474.9 MiB |
| transparent | 2000 | 2066.241 ms | 39.337 ms | 4001 | 1558.1 MiB |
| transparent | 5000 | rejected | 100.885 ms | 未编码 | 未形成正常样本 |

render pass总数=scene_passes+coverage_passes。5000透明帧触发4096 Artist上限。

## 判断

透明合成全幅coverage与单图元顺序退路存在严重的规模限制：500层超预算/尺寸后，每层重复全幅clear/resolve/composite。Atlas把少量层的pass合并，没有解决每层全幅存储与纵向尺寸限制；继续放大同一结构无法覆盖此实验。

opaque已有相对Agg的加速，但每对象独立资源/命令仍有明显增长。每条LineBuffers持有points、run_ids、uniform三个buffer及bind group；5000线即约15000个此类buffer。其物理分配、驱动元数据、命令或其他持有者对RSS的具体贡献需要证据，不能仅凭API对象计数断定根因。

## A 报告需要收紧的表述

- “2N个draw是必需工作”不成立。当前实现这样编码；共享几何/描述符、兼容批次和instancing等组织方式有减少逐对象调用的设计空间。保留绘制数学与顺序约束，不把现有次数当理论下限。
- “修全幅coverage后内存问题会一起下降”尚未证明。透明fallback只有一对常驻coverage目标，不持有N张全幅图；opaque也已达约1.26 GiB。因此CPU/驱动资源占用须作为独立问题。
- 约8 GB是2000层的每帧逻辑流量估算，含clear/resolve/颜色操作；它没有测量物理显存容量或真实总线流量。
- static 2000透明帧的约2.07秒中，CPU draw约1.63秒、提交后wait约0.43秒；“带宽饱和”只是一个候选解释。大量pass的CPU编码/driver处理同样需要关注。
- 当前图像验证仅检查初始帧，IoU/bbox不能单独证明每个重叠对象均未遗漏。报告性能结果有用，图像结论应限制在已检查的结构范围。

## 下一项设计优先级

1. 透明合成：保守屏幕边界的紧凑coverage tile + 有预算的二维分页；逐页生成coverage并按原Artist顺序合成，复用固定页资源，避免每层扫描整个画布。目标是成本随实际覆盖面积与批次数增长。边界包含线宽、cap/join、AA与clip；无法可靠界定时显式选择保守退路，不静默裁掉图形。无需重写现有描边数学。
2. 公共资源与命令：共享GPU arena/描述符，减少每对象独立buffer/bind group；随后按兼容条件研究连续有序批次。优先量化资源数与RSS归属，避免再加一层泛化池掩盖碎片结构。

两项可按接口边界准备，先闭合透明路径的规模设计；不以提高预算到数GB或仅放宽4096上限作为解决方案。保留原矩阵作前后对照，未经用户要求不启动后续验证。

证据：`output/2026-11-13/143542-artist-scaling-a/results.csv`；可视化：同目录`visualization/index.html`。
