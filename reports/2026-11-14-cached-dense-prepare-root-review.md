# GX-E6 主审：有效局部优化，核心缓存/融合任务尚未完成

日期：2026-11-14。审查当前未提交源码、handoff与final报告、E6结果JSON和四个检查点RGBA。未启动构建、测试、GPU或测速，未改产品代码。

## 判定

E6.0部分完成；E6.1部分完成；按18号正式计划定义的E6.2 CachedBatchLayout与E6.3融合批量准备未完成。不可接受“E6.0–E6.3全部完成、1ms路线走不到”的交付结论。已有scratch复用、uniform handle集中、point byte复用与shadow原地merge值得保留。

本轮揭示的约1.87ms逐线簿记，正是计划要求消除的重复结构工作；它仍存在，不能据此证明缓存/融合路线达到性能下限。

## 核实的结果与证据范围

在所列E6目录共找到43份决定性JSON；最好的完整帧5.8871ms/p95=10.041ms来自e6-matrix-final-c0，预热20、测量40帧，是正确性矩阵的短样本。prepare的timings中位数约4.176ms（报告4.16可能使用其分位点规则）。这是可保留的观察，不能与不同时段200帧控制样本直接归因为稳定改善。

17场景结果status均ok；四个状态检查点对应state-a的实际RGBA用标准SHA256复算均为20b661b97b8f428387ddef14acccc131ad8d4ee81bdf8b5db8e6a59aef925c60。JSON也使用该hash。报告给出的0B166335…D977784与这些当前证据不一致，应指出具体对应场景/文件或更正，不能笼统称所有场景同一hash。

机器竞争和没有同构交替配对限制了速度归因；不要择优样本或以名称c0暗示冻结旧产品。现有arms.rs的C0/E0都运行当前产品，E1仍标not implemented。阶段比较来自不同源码轮次，缺计划要求的可核对消融/二进制身份映射。

## P1：E6.2没有逻辑plan缓存

renderer/prepare.rs每帧仍调用plan_frame、LineFramePlan::new、build_instances，逐条push_geometry。没有CachedBatchLayout、PlanKey、layout_epoch/结构失效复用协议。

FrameScratch仅复用resolved/pending两个Vec容量，ID排序缓冲仅减少分配。这些不等价于缓存结构规划。应保留新的frame token，另外实现常驻逻辑顺序、slot映射、batch边界与模板；仅结构变化重建，必要动态合法性检查继续执行。

## P1：E6.3没有融合批量入口

仍每条请求调用prepare_line_geometry→LineResources::update_geometry，构建LineResourcePlan、UniformKey、LegacyLineWrite并复制run区间；再独立build_instances、legacy pass、upload pass。没有直接连续读取端点并写最终point/descriptor的批量kernel。

PointShadow原地合并与UniformSpan去clone有价值，但属于局部准备开销优化，不能重新命名成完整E6.3。按计划补独立串行融合路径，复用原精度kernel和ABI，保持单一权威f64数据。

## P1：稳态零分配声明与源码冲突

resources/mod.rs:433每线prepared.runs().to_vec；583在run_ids_stale时runs.clone。5000数据更新帧还会执行这些heap分配。frame.rs::new每帧新建prepared/instance_of及items/instances等Vec。

因此只能声明特定point scratch、pending/resolved与merge容器减少/消除了自身分配，不能声明整条prepare稳态零分配。需要真实allocator计数（独立观测构建）与调用栈，不能用buffer_creations=0代替CPU heap计数。

## P2：哈希查找3→1没有实现到实际调用链

DenseLineStore本身仍用HashMap index。reserve阶段resolve、geometry阶段resolve_or_insert，以及instanced失效阶段get_mut_by_id都访问该index；后者每条instanced line都会执行。resolved只用于后面的legacy pass，没有用于前置reserve和失效，纯U3热路径至少仍存在上述多处查找。

先真实计数，再复用已解析slot。跨帧归零还依赖逻辑plan与受控结构失效，不能仅换容器就声明完成。当前store的slots允许空洞，没有实现紧凑swap_remove映射，名字Dense不证明有效元素连续。

## P1：新句柄在clear后可复活

store.clear_with清空slots/index/free，随后首次insert再次发slot=0,generation=0；clear前的同样LineSlotRef可访问新对象。slot重用wrapping_add也没有generation耗尽策略。

需store/scene epoch或保留不重置的generation，并定义溢出拒绝/退休；补clear→insert旧引用拒绝与跨store反例。现有测试只验证clear后len为0，不覆盖ABA。没有缓存旧slot之前风险局限内部，进入E6.2前必须修正。

## 继续执行的准确任务

1. 修正阶段状态、hash、查找与分配口径；保留已有有效改动和原始结果。
2. 优先真正实现CachedBatchLayout与失效key，而非继续做零散微调；执行token仍每帧新建身份。
3. 在固定短线支持范围做融合串行prepare，消除逐线临时plan/runs和无用派生构造。
4. 按既定18号计划补CPU输出逐字段/字节对照、结构失效与生命周期反例，再做同构交替配对。
5. 未达到1ms可以诚实交付，但“全部实现”必须对应原任务定义，不能以若干容器复用替代。未证明收益和正确性时不要继续扩大无开关产品替换。

本轮不需要新增论文。主路线尚未完整验证；当前剩余簿记开销提供了下一步明确切入点，而非路线失败证据。
