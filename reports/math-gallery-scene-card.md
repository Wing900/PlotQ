# M3/M4 同条件画廊重放卡 v1

在运行 `tools/math_module_benchmark.py` 前固定。共用 `examples/interactive_math/statistics.py` 与 `fields.py`，1200×720、100 DPI、GX 4×MSAA。统计512样本、seed704；场图33×25采样、既有箭头采样与streamplot density0.7，均沿用首次复现输入，未设置产品数量帽。

三轮独立Figure，每轮 cold1、stable30、view10、update10。统计view依次改变前两轴范围，update以seed704+i重采512样本；场图view交替反向方向场x轴，update phase=i×0.2。顺序、数据与每次 setter 完全共用。旧GX v6、新候选wheel、官方Agg分别执行；禁止同时运行其他benchmark。

分别报告采样、Setter、ContourPy、streamplot积分、frontend/native及总draw时间。普通draw无wait/readback；GPU完成/present均NOT_MEASURED，截图用独立runner。cold单列，所有样本保留，输出P50/P95/P99与计数。

回归门：旧/新同阶段P95回退超过5%调查停线；稳定帧不重传不变几何，采样/积分不能藏入draw。M0冻结的60Hz门不变。完整多图画廊用于按键换场，尚无60Hz承诺；实测完整更新延迟必须公开，不将其描述为实时动画。最早v6的逐cell draw与多pass风险必须消除并经同输入像素复验。此卡测量不能替代API、遮罩、方向、色标和真实窗口门。
