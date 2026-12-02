# M0–M5 实施记录：声明域完成

M5更新（2026-12-02）：基础正实数对数轴完成本机限定范围验收，进入产品评审。最终入口：[M5报告](math-m5-merge.md)、[M5来源清单](math-m5-final-manifest.json)、[M5停线解除](math-m5-perf-blocker.md)。三入口、官方指数刻度、逆变换拖动与X/Y/L真实按键通过；141项Python、31项相关GPU通过。log stable/view/data P95 12.61/12.66/13.02ms；旧线性域六轮配对stable +1.26%、update +0.59%。M5 wheel原生二进制与M4一致。运行 `./tools/run_math_example.ps1 log`，其余三个参数继续可用。独立审查、跨设备与GPU完成/scanout未测；未远程发布。以下保留M0–M4历史批次记录，其中“M5范围外”仅描述历史批次。

2026-12-02。用户明确授权后，源码、真实window release wheel、测试与同条件性能证据已完成。本地dirty工作树交付，未远程发布。最终入口：[验收报告](math-m2-m4-merge.md)、[来源manifest](math-m4-final-manifest.json)、[停线解除](math-engine-perf-blocker.md)。

| 阶段 | 完成证据 |
|---|---|
| M0 | 冻结完整/十万点/旧HEAD共有域卡，三轮原始数据；完整P95 9.80ms、十万点11.41ms，stable扫描/上传0 |
| M1 | 标准show/close/resize、同步OS事件、release与取消、idle合并、多窗口重开；真实FIFO补充基线单列 |
| M2 | a=0/1/2、AxLine水平/垂直、Annotation数据+偏移、反向轴/resize、真实积分拖动 |
| M3 | hist计数/边界/weights/density、ECDF权重/重复/互补/水平、官方容器；R换样本与V仅视图真实窗口 |
| M4 | 动态标量/等值线/色标、Quiver方向/offset/angles/mask/set_UVC、官方streamplot、Space真实换场；求解与绘制分计时 |

最终v20：133项Python全部通过、零skip，native Figure35通过；驻留文字T3复用6、四向旋转8通过。CPU343与显式GPU40通过；六组最小feature、workspace全feature/target、bridge strict Clippy、作用域fmt通过。core既有37项lint诊断与干净HEAD逐项一致，未宣称全库strict绿。

性能停线已按既定门解除；调查中的所有失败和版本证据保留。完整多图画廊换场总P95约163.80ms，真实FIFO窗口P95约17.12ms，未承诺它们的16.67ms延迟门。GPU完成和scanout未测。仅本机Windows/DX12实测；执行者自审，独立人员审查未做；全参数、全设备、M5仍不在本批范围。

运行：`./tools/run_math_example.ps1 integral`，参数可换`statistics`或`fields`。baseline环境未安装升级；使用封存解包wheel。用户原有未跟踪计划、marker验证和text实验保留。回滚按manifest逐文件处理，不执行全树clean/reset。

首次窗口DPI尺寸换算已修复：150%缩放保持原Figure英寸，说明与标题完整显示；真实示例及窗口生命周期复验通过。v19离屏画廊/source未改，历史性能独立保留。
