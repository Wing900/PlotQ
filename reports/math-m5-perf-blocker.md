# M5 性能停线：CLOSED（声明域）

固定log-v1卡在v3三轮复现超预算：stable P95 19.723645ms、view21.27376ms、data20.84342ms，目标16.67ms。原始output/math-m5/log-benchmark-v3.json。暂停M5放行；不降低刻度、数据量、MSAA或改预算。

初步候选：数字指数每字形描述符/字体身份校验重复、官方Axis布局成本；先profile区分native与Python，复用官方缓存并保持字体/位置/格式失效，不换排版算法。旧M4线性快路另外配对回归。正确性v3六项通过，原v2的Agg导入失败已修复，失败记录保留。

## 修复与同条件复验

profile-v3显示50帧内450次Axis._update_ticks、1800次nt.stat。v4先对规范字体路径做字符串身份短路，路径别名仍走samefile；stable/view/data P95为17.653/16.423/17.759ms，继续停线。v5仅在单帧布局内缓存内置log tick结果，异常finally恢复，custom locator/formatter bypass；三项P95降至12.607/12.659/13.025ms。卡片、数据量、ticks/grid、MSAA与预算未改变。

旧线性M0首轮stable +5.35%触发调查，保留原始。倒序配对三轮复测-0.28%，合并六轮所有样本stable +1.26%、update +0.59%、cold +0.28%，均在5%容差内。未剔除任何帧，原始四份与m0-paired-six-rounds.json同存。十万点更新P95 10.432ms，完整/压力stable点扫描及上传均0。未证实持续回退。

解除证据：最终wheel141项Python、31项相关native GPU通过；三入口九场景官方ticks/transform/vector布局完全一致；缓存/不缓存逐像素相同，custom调用与异常恢复通过；真实OS X/Y/L切换、拖动、取消、反向轴/resize、原M4双窗生命周期通过。详见[端到端报告](math-m5-merge.md)。v2/v3/v4失败与v5首轮数值断言的零点浮差记录均保留，未将失败标绿。

2026-12-02解除M5声明域合入停线，进入产品评审。GPU完成/scanout未测，独立人员审查未做，完整画廊60Hz与全设备兼容未承诺。
