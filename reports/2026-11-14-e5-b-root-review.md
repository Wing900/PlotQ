# E5-B 主审：探针已交付，等待归因不通过

日期：2026-11-14。读取B handoff、冻结副本、probe源码、run.log/stamp.log和已有gpu-wait-probe.json。未启动构建、测试或GPU，未修改A或共享产品源码。

## 结论

B按时提交了隔离探针和样本，没有覆盖共享产品；但核心实验不符合定义，不能用来解释产品约7 ms等待，也不能宣称GPU绘制需要71 ms或驱动timestamp故障。本轮归因验收FAIL，需要修探针重新取证。

可保留的观察：该次探针empty_submit的CPU wait p50约0.2 µs；copy-only的CPU wait约0.202 ms。但两者都不足以给真实full-frame拆出固定系统成本或绘制占比。

## P1：draw_only仍逐帧更新数据

`tmp/e5-15m/b/probe/src/main.rs::draw_only` 每帧alternate切换并调用set_frame，随后draw_frame_depth，因此它仍产生点/参数上传。与full_frame调用同一个draw_only_frame，二者都在更新，无法隔离驻留绘制与完整更新。

要求：warmup完成后固定模型、视图、样式；每帧断言points/run/uniform/descriptor上传均0 B，1 draw、5000实例。不能只用注释或work字符串定义负载。

## P1：full_frame没有启用U3配置

探针只配置instancing On+SharedArena，没有调用set_merge_points(true)或set_skip_legacy_uniforms(true)，冻结副本中两者默认关闭。因此声明的“2 copy+1 draw”不成立，实际走仍有大量小上传的控制路径。源码足以解释为什么回到约90 ms等待；具体copy数仍应由探针真实计数确认，不能凭推断填报告。

要求：固定U3配置，输出实际copy/draw/slots/bytes。full-frame必须包含模型commit与请求准备；目前cpu_submit计时仅包住draw_frame_depth，模型更新在该计时前，不能称完整业务成本。

## P1：timestamp故障结论与日志矛盾

stamp.log共40组，全部t1>t0，没有一次倒序；有1KiB copy时GPU区间约4896–5365 ns、其中位数约5156 ns；无copy时为52/104 ns。交接称“raw1=raw0-1、wrap到u64::MAX、最小复现同样失败”，与实际文件不符。

该独立stamp程序没有输出adapter/backend，且使用默认Instance/adapter选择，不能据其正常结果直接证明产品DX12上的计时一定正常；同样不能拿它宣称DX12驱动故障。应显式选择DX12硬件、打印adapter/driver/features、保存raw0/raw1/period，核对索引与解析。

最终四臂所有GPU区间均为None；draw_only_frame未调用实际render timestamp计时。冻结副本probe_draw_stamped_depth当前仅提交一个写query0的空encoder，没有绘制、没有写query1，不能用于真实pass时长。将该方法或日志错误归因给硬件没有依据。

## P2：copy-only每帧重新分配4个buffer

冻结副本diagnostics::probe_copy_only在每次调用内部创建src/dst，而非跨样本复用；有潜在首次初始化/分配及GPU清零差异，和产品常驻staging/目标不同。其约0.202 ms仅作为该探针观察，不能说明产品两次copy成本已被充分隔离。

要求：buffer在样本循环外预建并预热，记录0次热帧buffer创建；src使用真实已初始化内容和明确usage，近似设备内copy与真实mapped staging上传分开标注。

## P2：结论和证据身份

- draw-only/full-frame未隔离且没有GPU timestamp，不能推出“wait几乎全部来自GPU光栅”，不能据此优先降MSAA/裁减覆盖面积。
- 同一输出文件两次运行被覆盖，当前只能审查最后一份；不同轮次使用不同run_id，保留旧证据。
- baseline-ready记录文件名与HEAD，未提供完整内容哈希manifest；需补原快照、诊断修改、lock、exe的身份与映射。
- CPU submit字段在empty/copy中只含queue.submit，在draw/full中含prepare+encode+submit，不可直接横向相减。

## B返工最小清单

1. 修正draw-only为驻留零上传，full为真实U3；写入机制断言和输入identity。
2. copy资源预分配；显式DX12适配器；修好同设备最小timestamp与真实pass边界计时。
3. 保留原端点，模型commit开始计完整帧；CPU/GPU时间域单列，query读回不混进业务wait。
4. 原有授权范围内、占用GPU锁后再运行；没有授权则交脚本与NOT_RUN。先一轮正确性与机制断言，再小样本计时，不扩大矩阵。
5. 交接如实撤回71 ms纯绘制和驱动故障的说法；向A只传递被证据支持的结论，不能干扰其当前优化。

这项返工仍是计时与对照修正，无需修改共享内核架构。A的实现继续，当前产品约15 ms的成绩不受B错误探针影响。
