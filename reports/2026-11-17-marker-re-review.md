# B Marker 返工复审

结论：REQUEST_CHANGES。当前成果保留为实验，暂不接入产品内核。
本轮仅阅读源码、既有 JSON 和文档、计算文件哈希，未执行编译、测试、GPU、测速。

## 证据选择

根报告仍指向旧 output/marker-handoff，integration-needs 仍有旧契约。
发现两个更新目录：

- output/marker-review-fix：23 个 sources 中22个与当前代码哈希不同，仅作历史。
- output/marker-debug：23 个 sources 全部与当前文件匹配，本轮以此及当前源码为准。
  fingerprint f4cd5bde00e1f2b492fa5e365a9ead08e6e98f744648b8064727acfee6f04a49。

未发现 b/handoff.md 或新的正式收口说明；请在下一次交接明确唯一最终运行目录。

## 已有进展

- 当前运行记录 Agg 3.11.2。
- large-offset、subpixel-grid 已改成可见场景，避免空图证明精度。
- view/style/data 实际改变输入，已修复只递增 revision 的旧问题。
- 每 Collection 重复一个 rank，停止直接用点序号占用 Artist rank。
- GPU 图像比较仍标 REVIEW_REQUIRED；保留这一准确状态。

## P1：细分深度方案无法实现点之间的透明顺序

位置：experiments/primitive-spikes/marker/src/candidate/pipeline.rs:41–77,203–220；
三个 WGSL 的 instance_depth；pipeline Less + depth write。

每个 Artist 深度带宽2^-16，企图容纳65536个点，步长2^-32。深度接近1时
f32相邻间隔约2^-24，整段仅约256个间隔，无法给65536个点提供独立深度。
前两个点的深度直接相同；当前源码自己的
the_shader_f32_step_collapses_below_the_depth_ulp 单测也断言二者相等。
分开计算 band/step、CPU f64 参考均无法恢复最终 f32 已丢弃的位。
同深度点在 Less 下重叠，后面的点被拒，透明混合顺序不成立。
最后一个 Artist rank 的带还会向0以下延伸。

建议撤回 per-instance 微深度，沿用“一 Collection 一 rank”。独立验证 Marker
pipeline 的 LessEqual 或明确的无深度写入方案，保持图元顺序和与 Stroke/Fill
的接口约束。Marker quad 自身的无面积重叠三角形无需 Stroke 自交去重。
先跑2/3个不同颜色半透明点的相同中心、部分重叠、不同输入顺序，验证实际颜色；
覆盖三种形状、MSAA边界以及Collection前后插入其他Artist。
禁止更改 Stroke 的 Less 自交去重，禁止以切为百万 Artist 解决。

## P1：百万点 benchmark 实际只绘制第一批65536点

位置：main.rs:1990–2005,2434–2440。

计算 collections=16 后，没有循环准备并编码16个批次。bench_frame 对完整输入
生成 Collection 后 truncate display/sizes/ranks 至65536，随后仅编码这一份。
因此 point_count=1000000 / collections=16 的标签不能代表百万点完成成本。
多余的colors与全量CPU处理还使两侧工作范围不一致。

要求：一个真实百万点 Collection；若因绑定上限采用chunk，须全部chunk被实际
编码，总实例数精确为N，首/中/尾每段哨兵均有覆盖和正确颜色。显式拒绝也可，
不得截断后标为处理了全部输入。

## P1：动态场景与计时端点仍失真

位置：main.rs:2390–2455、run_bench 聚合循环。

- view 每调用一次 origin 累积(+1,-1)，多轮后大量图形离开400x400视口。
  marker-debug/bench/1M-uniform-small.json 的哨兵位置约(781.54,-302.82)，
  visible_sentinel_covered=false，单点对照也false。它无法诊断深度正确性。
- rebuild_geometry、构造/复制Collection、截断、choose_anchor 均发生在
  prepare_start之前；静态帧也仍构造Collection。报告的prepare省略大量CPU工作。
- view实际O(N)重算和重新锚定；view revision又未纳入 Revisions。零instance上传
  不能证明显示坐标已经正确更新，需A/B画面及固定采样点核查。
- 两个臂连续调用bench_frame，各自继续修改同一份输入，未使用同帧冻结状态。
- 汇总static/view/style/data时，分别抽prepare/encode/submit/completion，并且
  未先按sample.workload过滤。名为workload的表实际混合负载和不同计时阶段。

要求：每个样本先生成有界的绝对动画状态，再让两臂消费相同状态；Pan/Zoom
让可见覆盖量受控。区分model_update、全CPU prepare、encode、submit、完成。
所有必要CPU工作必须落入明确计时端点。重新按工作负载和同一阶段聚合，保留原样本。
性能之前先验证真实场景变化、点数和可见性；禁止重复完整矩阵掩盖机制错误。

## 交付要求

1. 先修透明顺序与两点/三点图像验证，再确认全部实例确实提交。
2. 先做1k/100k小矩阵确认计时和可见性，再执行百万点及完整五轮。
3. 报告撤回旧百万点MET及错误聚合值，精确区分实验与产品接入。
4. 更新integration-needs：目前仍为直接Queue写和即时cache publication，
   原样移植不满足产品FrameToken/pending/submitted协议。后续接入须复用共享上传。
5. 收口文档指定唯一manifest、源码哈希、实际命令与失败项；完整保留旧证据。
6. 控制main.rs继续增长，分离场景、基准、oracle、生命周期驱动；
   禁止将整理目录当成数学/计时缺陷已解决。

正确的现有形状公式、大小换算、官方基线与可见精度用例可以复用；无需推翻整个Marker实验。
