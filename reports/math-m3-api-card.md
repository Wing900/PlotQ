# M3 统计接入卡：声明域验收通过

数据权威：老师样本→NumPy / Matplotlib 官方求值→现有 Line2D、Path、Rectangle 与集合适配。
不得实现第二套分箱、排序、分位数算法；`Axes.hist/ecdf/boxplot/errorbar/bar` 返回对象直接保持官方对象。

示例 `interactive_math/statistics.py` 固定 seed=704 / 512 样本；复用同份样本绘 hist、ecdf、boxplot，另有离散概率柱与误差线。
支持普通线性轴、实数有限样本、固定 hist edges、官方 ECDF compress；保留继承自已有适配层的颜色、线型、返回值。
示例 flier 明确选择已支持的圆点；全 Marker 矩阵未扩面。额外选项按 Artist 声明域拒绝。

更新协议：

1. 新样本：官方构造器重算；旧容器/Artists remove，保留更新后的官方返回对象。记录求值时间，canvas.draw 独立计时。
2. View-only：仅 set_xlim，复用 histogram bins/counts、ECDF 数据及箱线统计；不得触发样本重算。
3. 概率柱：使用 BarContainer 中 Rectangle.set_height；误差图使用官方返回 Line2D / LineCollection Setter，沿用现有适配。

已验数值与继承的官方语义：hist 计数含右端点、范围外值、空 bin、density/weights；ECDF 重复值/压缩/互补/权重、返回 Line2D；boxplot 分位数与误差线更新。
声明域边界应逐例记录，不能以演示中的一个输入替代这些验收项。v20专项已验证 hist weights/density/edges/BarContainer 和 ECDF weights/重复值/返回值/view-only；旧综合2D目录复验通过，性能按画廊卡单列。

上游限制：固定依赖 Matplotlib3.11.2 的 `Axes.ecdf` 在 compress=True 时用首个重复x的索引筛选累计权重，输入[-1,-1,0,.5,1]、weights=[1,2,3,2,2]得到[0,.1,.6,.8,1]。GX保持此官方结果；加权重复值教学使用compress=False（完整[0,.1,.3,.6,.8,1]）。未在GX重写统计算法。首次专项失败与修正后的兼容/数值双断言分别记录于math-contracts-v10.log/v10b.log。
