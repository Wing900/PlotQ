# E5-B 返工复审：GPU诊断有价值，完整帧口径待修

日期：2026-11-14。审查handoff-r1、probe与冻结副本源码、e5-b-r1/r2原始JSON和stamp2.log。只读重算与代码审查，未执行构建/测试/GPU，未修改共享产品；A的工作不受影响。

## 已修正并获得证据的部分

- 驻留draw_only在预热后冻结model/view/style，真实记录上传0 B、0 write、0 copy、1 draw、5000实例；原错误已经修正。
- full_frame显式开启merge_points和skip_legacy_uniforms，断言记录2 copy、1 merged span、1 draw、5000模型变更。
- copy基准缓存4个buffer并预热；独立stamp显式DX12硬件适配器，时间戳递增。不存在上一轮所称驱动倒序故障，B已撤回旧结论。
- r2原始JSON：copy_only 100样本，GPU p50约25.468 µs；draw_only 100样本，GPU p50约1.802447 ms；full_frame实际70样本，GPU区间p50约1.947239 ms。

这些支持：本探针负载中，驻留5000短线GPU执行处于约1.8 ms量级；独立设备内两次copy的区间很短。它们是值得继续利用的诊断结果，尚不能给真实产品约7 ms wait完成全部归因。

## P1：frame_ns仍包含timestamp resolve/map/readback

probe_draw_stamped_depth在等待业务submission后同步调用probe_read_stamps，另开提交、resolve/copy查询结果并等待map。draw_stamped丢弃其timestamp_read返回值；full_frame在整个draw_stamped返回后才结束frame_ns。

因此当前frame_ns约13.6 ms含诊断读回，不能发布为符合原端点的新产品完整帧。cpu_wait_ns未包含这次query读回，但每帧同步读回仍可能改变接下来样本的节奏/设备状态。

应在业务submission完成时直接记录business_total_ns；timestamp_read独立保存，不要通过各分位数相减修正。最好环形延迟读回，并补无timestamp控制臂；观察有无profiling的扰动。原约15 ms产品结果依旧是另一组历史证据。

## P2：full GPU区间包含上传，不是纯render pass

冻结offscreen/depth.rs的query0在encode_compute_tracked之前，query1在route.encode之后。encode_compute_tracked会flush上传，因此full的约1.95 ms包括上传copy、依赖转换和绘制。驻留draw-only因无上传，可作为该路径绘制区间观察。

报告应改称full GPU工作区间。若需实际拆分copy/render，在flush前后及render边界分别布点，或组合encoder时间戳与pass timestamp_writes，不通过独立基准结果直接相减。

独立copy_only使用设备内COPY_SRC缓冲区，和产品mapped staging的placement/usage不完全相同；25 µs不能直接证明产品真实上传的全部成本，需明确近似范围。

## P2：full样本重复裁剪与报告不符

full_frame循环已经只在frame>=WARMUP时push共100个样本，summarize又使用samples[WARMUP..]，最终仅70个。r1/r2文件full_frame均70，r2报告100不正确。draw-only r2为100。

删除第二次裁剪，记录requested/measured/warmup，验收要求长度一致；新运行使用新run_id，不覆盖旧证据。

## 其余边界

- 现有copy_buffer_creations_hot检查为手写true；源码确实存在缓存，但应记录真实creation counter，不能称动态断言已测。
- raw timestamp递增只证明查询结果有序，不等价于图像正确或计时完全无扰动。
- cpu_submit仍是draw_frame_depth整体CPU窗口（prepare+encode+submit），不是单独Queue::submit，后续保持精确字段名。
- p95偶发波动尚未定位，报告不能直接归因于调度；empty的极短wait只说明该空工作实验中没有毫秒级固定wait，不排除有工作时的驱动/同步成本。
- 源码/lock/二进制完整manifest与同进程产品配对仍待补齐。控制组证据不足时不能将约11 ms统归给A或CPU。

## 判断与下一步

诊断机制：有实质进展；完整计时验收：REVIEW_REQUIRED。下一步保留A的CPU批量准备工作；B只做计时边界、样本数、无观测控制和真实upload/render区间的小范围收口。暂不换驱动、不降MSAA、不改描边，不先上双在途帧掩盖延迟。

2 ms冲刺仍需CPU与GPU/同步共同优化：驻留GPU区间中位已约1.8 ms，不能声称清理CPU后完整帧必然≤2 ms。按实际相同负载、无侵入观测的完整端点继续验证。
