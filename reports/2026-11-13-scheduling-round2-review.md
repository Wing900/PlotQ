# 调度第二轮：独立验证与产品接入前复审

主代理读取A/B第二轮报告、C最新独立验证、adapter-verification以及确认轮manifest和原始sample JSON。本轮未启动测试、benchmark、GPU实验或助手，未修改产品源码。

## 结论

独立候选验证已完成，深度路线与共享arena的价值有第三方证据。三轮筛选279条、五轮确认330条运行记录均有原始证据；其中包含旧路径rejected，不能全部称作成功渲染。此前A的线宽问题已由共享输入与宽度探针核对解决。

当前产品源码尚未接入两条候选：Git工作区只有报告新增，A/B代码仍在各自副本。下一步应进入明确的产品集成与剩余资源验证，不再次从头做算法探索。

## 已独立核对的速度

读取五轮确认各20个原始样本，以statistics.median计算各轮p50，再取五轮中位数：

| 透明static | 旧GX | 深度候选A |
|---|---:|---:|
| Short 2000 | 1488.398 ms | 8.287 ms |
| LongSin 2000 | 1498.555 ms | 32.972 ms |
| Short 5000 | rejected | 28.979 ms |
| LongSin 5000 | rejected | 64.251 ms |

与C按自身分位数函数报告的1492.83→8.31、1499.35→33.01、29.35、64.26 ms有小差异，不改变量级与方向；不要把不同分位数算法拼成一张精确比值表。

静态短线2000约180倍、长线2000约45倍相对旧透明路径。动态更新的收益更小，例如C确认轮Short2000约1487→61 ms，LongSin2000约1518→95 ms。static与update必须分开，不能将静态179倍宣传为所有更新的加速。

arena候选B在opaque固定场景已由C同输入复测，合并8轮速度比约1.01–2.05倍；C验证12组opaque图像arena/independent/旧GX逐字节一致。B不支持透明，A/B尚未组合，不相乘估算组合结果。

## 正确性与支持边界

- C独立oracle核对A九个micro，逐通道差至多1；四类mutation全部识别。A自身expected表有191/192取整不一致，C没有用该表充当预期，后续应修复示例表。
- 13个探针核对了有效线宽、内部颜色、顺序、clip、Dash拒绝和rank/zorder非法输入；同宽对照不再沿用首轮2px/2pt数据。
- 逐sample混合与旧resolve-before-blend仍是不同AA合成语义，密集边缘差异有独立说明。内部颜色/几何正确不表示所有像素等价。
- C执行B九项arena检查，包含clear释放lease。B修复了clear丢弃LineResources但不释放lease的实际缺陷。
- A的RSS/资源数量缺少插桩；B的5000规模churn及本轮自己新增的相关GPU回归、fmt/clippy仍未运行。C独立采样补了性能证据，不替代这部分生命周期验证。
- Agg miter_limit与workload的差异尚未解决；本轮主矩阵Butt/Bevel不依赖该差异，扩到尖角Miter时应单独处理，勿称全算法完全对齐。

## 产品阶段的具体边界

允许开始接线准备；最终启用/晋升仍按计划14第13节完成剩余资源证据与产品复验。无需再次启动609条完整矩阵作为前置条件，先补受影响的缺项。

1. A作为集成owner，将实验DepthOffscreenRenderer拆出可复用的device/queue借用、目标管理和有序编码职责；复用现有Offscreen/Surface生命周期，不在正式帧内初始化第二套设备。不搬整个实验renderer进入热路径。
2. B迁移独立buffer_arena与租约模块，公共renderer/resources/WGSL ABI改动交A统一接线；先opaque arena与透明深度策略分别可选，再组合，分别保留对照入口。
3. 集成前补A资源计数/上界与B 5000 churn、相关Debug/GPU回归；共享输入和排他采样沿用C。修复新增失败，不扩成无关全量重测。
4. 保留未知/未支持能力的安全选路。A的Dash仍拒绝，B的Dash/Curve仍独立；产品不能因此静默缺图。当前Atlas公开coverage接口的安全能力判定也须在接线中处理。
5. C核对最终产品的同输入图像、资源和限定同构A/B及必要Surface验证。原型成绩不直接继承为产品成绩。
6. 结束后固定产品提交与ABI，下一项再做Short两点线instancing与无效join draw消除。当前每5000条线约10000draw，仍有确定的命令组织改进空间，但性能倍数要独立测。

## 报告更新

A/B报告中“C未验证/待GPU锁”等状态属于各自交接时点，最新事实以C实际记录及本复审为准。C报告的旧“待候选sample-mask”条目也需与已完成micro比对区分，避免混淆首轮和第二轮。不要把等待锁继续列作已完成独立验证后的阻塞。

证据：`output/2026-11-13/round2-scheduling-validation-c/`；可视化与分布见其scale-analysis-all/及C报告索引。
