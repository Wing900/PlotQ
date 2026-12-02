# 轴布局优化复测与合入决定

2026-12-02。用户授权继续尝试并在验证通过后合入。决定：**BLOCKED，未应用到产品源码**。
本次完整执行预先登记的36个独立进程，无失败重跑、无删样本；原封存实验文件保持原样。

## 版本与方法

A为当前M6 release-v7 wheel，B为相同wheel只替换axis_layout.py及RECORD的布局候选，native字节一致。
[场景卡](../experiments/2026-12-06-gx-layout-revalidation/README.md)在采样前固定：3批，N0/100k，static/position/text，AB/BA/AB；每进程20预热、240热帧。
原e5.py、scene.py未修改；960×720/100DPI/MSAA4、seed和输入轨迹保持相同。无并行GPU测试，未添加draw等待、读回、降画质或点数帽。
[原始退出记录](../output/layout-revalidation-v1/ledger.json)、[逐批汇总](../output/layout-revalidation-v1/summary.json)保留每条命令、失败堆栈及部分样本。

## 结果

36个进程，31完成、5失败。A失败3次：A0-100000-text、A2-100000-static、A2-100000-text；B失败2次：B1-100000-position、B2-100000-position。
错误均为GPU Figure busy: resident text submissions are still in flight。失败比例样本很小，不能断言候选降低或增加故障率；可以证明未优化基线也会触发同类错误。

| N0模式 | A三批P95 ms | B三批P95 ms | 各批变化 |
|---|---|---|---|
| static | 8.405 / 13.064 / 8.602 | 7.559 / 9.830 / 6.756 | −10.06% / −24.76% / −21.46% |
| position | 9.545 / 9.505 / 8.906 | 8.690 / 8.144 / 7.005 | −8.96% / −14.31% / −21.34% |
| text | 10.538 / 11.413 / 9.113 | 8.065 / 8.188 / 7.255 | −23.47% / −28.25% / −20.38% |

text的收益超过10%，中位P95改善2.473ms也超过两版本最大批间范围2.300ms。
static/position仍有噪声或个别批次不足10%。汇总脚本以三批均改善>10%、中位收益超过最大批间范围作为保守判据，不据此声称统计显著性。
十万点每种模式均有一方失败，无法用成功子集拼成三批通过。不放宽原冻结门，不将低负载收益外推到十万点。

## 背压定向验证

[pressure.py](../experiments/2026-12-06-gx-layout-revalidation/pressure.py)使用之前已封存的v5诊断native，固定描述直接提交，绕过Python布局以隔离队列准入。
每场景最多100次尝试，遇首次busy即停止压力并执行一次显式诊断等待、一次相同描述提交；这是独立故障诊断，不能作为正常性能结果。
[原始记录](../output/layout-revalidation-pressure-v1/results.json)：N0第8次、N100k第4次触发busy，失败时text_retained_submissions均为3。
诊断等待后同描述提交成功，frame_count恰增加1、retained为1、readback为0。

源码机制：ResidentAtlas.max_in_flight固定为3，poll_text_submission_room执行非阻塞Poll及recycle；容量仍满则返回FrameBusy。
窗口FigureSurface把busy转换为未提交回执，由既有timer调度重试；离屏直接draw_frame会抛出异常。
该验证证明有限队列准入可复现并可在GPU完成后恢复，未证明每次原始慢帧的调度根因，也未测GPU timestamp/present/scanout。
不能通过提高容量、提前释放尚在使用的glyph、吞掉异常或普通draw阻塞等待来伪造通过。

## 合入边界与下一张卡

本次未触及产品Python、Rust或ABI，未commit、发布，也未更改原封存报告。候选仍保存在独立wheel/patch。
本轮性能门失败，因此没有重复像素/回归/窗口验收来掩盖性能失败；先前141项回归与34场景证据仍属旧候选版本验收，不能当作当前M6候选新验收。

后续改动应落在backend调度层：复用现有窗口owner/timer，对受控输入记录pending状态年龄与最终release；若需要改变离屏draw的背压契约，须先定义显式结果与调用方重试责任，避免隐性丢帧。
该设计需要独立场景卡及同条件旧/新验证，不能用一次布局优化顺带改变draw语义。
恢复布局合入要求：完整配对无未解释失败，收益达到冻结门，正确性、旧快路及真实窗口复验通过。
当前优化方向有实测收益，合入决定仍为BLOCKED。
