# C10 收尾验收账本

## 当前结论

**CLOSED / NATIVE_V1_DECLARED_DOMAIN。** 原FINAL_OS_MATRIX_RECHECK暂停点已解除：实时CSV读取改为完整记录快照并通过字节截断测试，最终三点/十万/百万各12项OS检查通过。完整审计见 [C10结项报告](c10-native-interaction-closure.md)。C09保持关闭，下一阶段为C07 Python产品接入。

## 必做账本

| 阶段 | 证据 | 状态 |
|---|---|---|
| C10.1 | 方向/视角、两点一线、确认/拒绝/取消；最终真实三点窗口 | PASS |
| C10.2 | 稳定ID与绘制秩、重叠换选、换场失效、百万完整重叠CPU oracle | PASS |
| C10.3 | accept/correct/reject、版本/删除/取消/迟到、单pending；实际OS旧回复不影响新拖动 | PASS |
| C10.4 | 单槽移动、release终点、按需重绘；物理像素数值scale1/1.5/2；最终三档OS矩阵 | PASS，实际OS144DPI单路径 |
| C10.5 | 显式PointRefs、解绑/fanout/预算；scatter32+line16 source；百万32source/4Mindex/80uniform零新数据buffer/binding | PASS |
| C10.6 | 四档规模、三批热/冷/离屏性能、百万scan/grid窗口与最终OS矩阵 | PASS，无60Hz承诺 |
| C10.7 | 40轮生命周期、60秒内部混合长测、进程/GPU内存、69项最终测试及读取器回归 | PASS |

证据：[协议](c10-window-protocol.md)、[局部上传](c10-local-upload.md)、[调度](c10-demand-scheduling.md)、[共享引用](c10-shared-references.md)、[规模](c10-scale-picking.md)、[Windows输入](c10-window-acceptance.md)、[资源](c10-resource-acceptance.md)。

## 计划与提交

1. [显式共享引用](../docs/superpowers/plans/2026-11-25-c10-shared-references.md)：完成。
2. [规模拾取与拖动](../docs/superpowers/plans/2026-11-25-c10-scale-picking.md)：完成。PointScene职责保留在动态Demo内；冷路径证据支持保留scan默认、显式网格。
3. [窗口、资源与结项](../docs/superpowers/plans/2026-11-25-c10-window-acceptance.md)：完成，包含实时读取恢复子任务。

`c43f799`输入/初轮证据；`bde8164`最终冷路径与完全重叠3批×12+120；`9911957`安全输入路由/快照读取和最终三档OS矩阵。源代码、历史失败和最终通过分开记录。

## 不混淆的端点与边界

- 初轮窗口handler→submit：每档一批12预热+120样本，含Trace，注入间隔35/100/300ms，P95为8.310/11.373/47.023ms。后续十万批次17.2545ms，未隔离后台，不作稳定延迟保证。
- 最终ChecksOnly各12项仅验证功能，measured=0/P95=null，不用短矩阵冒充性能。OS投递排队、GPU timestamp、物理鼠标与scanout缺测。
- OS只枚举一个144DPI显示路径，环境含虚拟显示驱动；跨真实不同DPI显示器迁移未测。数值1/1.5/2及scale边界取消有测试，未改系统缩放。
- 百万点是真实安装；32字节source仍伴随全排序和4N索引。预算128MiB仅含ScreenIndex与查询payload，不包含整个host/GPU内存。
- 60秒长测为窗口内部注入，真实OS另由矩阵验证。短观测不证明长期无泄漏，百万进程/显存峰值未采集，LUID未映射硬件。
- 最终核心22+窗口31+相机5+GPU11=69不同测试通过；all-features及无GPU核心/CPU probe严格Clippy通过。全GPU严格Clippy仍35条旧诊断、exit101，未算通过。
- 透视拖动、复杂选择/控件/多视图、透明曲面拾取、真实Python/IPC拥有者及浏览器产品化后续处理。

无关文字实验未提交，已有用户演示未关闭。当前C10已按声明域结项，C07业务接入尚未实施。
