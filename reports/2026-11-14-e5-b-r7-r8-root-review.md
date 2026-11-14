# E5-B r7/r8 复审：GPU区间拆分修正，业务总时长仍重复计数

本轮读取当前probe源码、冻结diagnostics/depth和r7/r8 JSON，未运行测试或GPU，未修改产品。

可以保留：query0已移到encode_compute_tracked/flush之后，0→1可标render（含该pass的clear/resolve等）；2→3为实际flush区间。r7/r8无观测full_frame各100样本，p50=11.8018/12.2603 ms。GPU render固定驻留约1.603/1.730 ms、更新约3.039/3.300 ms，flush约42.291/48.124 µs，限于该探针与负载。

## P1：带观测frame_ns重复加入wait，且仍含timestamp读回

`probe/src/main.rs:493`：

```rust
let frame_timing = draw_stamped(renderer, &requests, &slots)?;
let business_total = nanos(started.elapsed()) + nanos(frame_timing.business_wait);
```

此时started.elapsed已经包含模型准备、draw、业务wait、probe_read_stamps读回。business_wait来自diagnostics中wait开始后started.elapsed，因此又把wait加入一次。实际口径近似为：模型准备+draw+2×wait+timestamp_read，而非要求的模型commit至业务完成。

因此报告“带观测14.293/15.132 ms”“端点已排除读回”均不成立。带观测与无观测的差不能用于证明额外resolve提交改变下一帧节奏；这首先存在确定的计算错误。即使未来修正端点，额外提交是否扰动后续样本仍需独立对照。

## 一次修正的方法

冻结probe_draw_stamped_depth在wait_for_last_draw成功返回后立即记录 `business_end = Instant::now()`，再做query读回；返回该Instant给调用者。

外层统一：

```rust
let frame_start = Instant::now();
// model commit + view + requests
let frame = draw_stamped(...)?;
let business_total = frame.business_end.duration_since(frame_start);
```

timestamp_read_ns另列。不要再使用“函数返回后的elapsed加某个阶段Duration”拼接端点，也不要用不同样本的p50相减修正旧表。增加计时不变量：业务结束早于读回结束；business_total覆盖CPU draw与wait但不会再次加wait；样本数准确。

报告须撤回“2.5–2.9 ms差证明调度扰动”的因果说法。无观测结果仍有效，GPU区间拆分有价值；新取证可保持小范围，原有样本不得覆盖。主审本轮只提出精确修复要求，没有重新执行实验。


## 后续复核：r9/r10 端点修正已确认

主审已核对handoff-r4、当前源码与r9/r10 JSON，未运行新测试或GPU。probe现在返回业务wait结束时的business_end，外层仅计算business_end.duration_since(started)，query读回位于该时刻之后。上述重复wait及混入读回的问题已修正，B的计时边界修正可以收口。

两轮draw_only/full/full_no_stamps均100样本，记录的断言无失败；当前exe SHA256与交接所列065B7767…D0B2一致。无观测完整帧p50=11.3349/10.1090 ms；驻留render=1.7700/1.5433 ms；更新render=3.178489/1.880416 ms；实际GPU flush=44.843/28.177 µs。这些为冻结诊断版本的局部测量，不能代替A最新产品及图像/资源验收。

文字需纠正：“两轮方向相反”与表格不符，r9/r10均为带观测帧低于无观测帧；固定顺序、少量轮次不足以归因，也不能证明无观测扰动。计时不变量的单向不等式并不足以独立证明没有重复计数，本次通过依据是源码端点已正确，断言为辅助。

结论：结束B的反复端点修正，保留有效工具和原始证据。后续优先消费者驱动CPU准备；GPU更新/驻留差异另作固定输入的控制实验。单帧2 ms与p95目标未达，p95尾部及同进程产品配对继续保留待办。不再要求为同一计时bug无目的重跑。
