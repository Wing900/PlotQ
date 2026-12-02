# 默认线性轴布局复用合入

状态：已应用产品源码，当前版本正确性与窗口验证通过；性能门例外及既有风险如下。用户在知悉既有FrameBusy和大背景收益限制后明确要求合入轴布局优化。
范围：python/matplotlib_gx/frontend/axis_layout.py；仅扩展一次draw内默认独立线性轴刻度复用。保留既有log支持、prepare_axis接口、异常finally恢复；自定义ticker、共享轴与实例override不进入新增快路。无跨帧缓存，无Rust/ABI/提交/画质变化。

该模块在本轮前已是untracked文件，含既有log布局支持。只对该模块和本报告选择性提交；其他M0–M6未提交工作不纳入本次提交。相对本轮开始的差异及原文件保存在output/layout-integration-v1/。

性能依据：原候选刻度调用9→2；当前M6基线36进程复测中，N0动态文本P95改善20.38%–28.25%。十万点出现原版3次、候选2次busy，不能以此小样本断言故障率相同或降低。static/position部分收益未超过原批间波动门，十万点完整三批配对缺失。

本次为用户明确授权下的有限范围源码合入，性能门例外公开记录：旧实验的BLOCKED证据保持原样，不追认全部门通过，不宣称十万点性能、长进程尾延迟或FrameBusy已修复。已知问题继续由backend调度层处理；若出现可复现候选新增回退，恢复本轮原axis_layout模块。

解耦复核：依赖保持frontend→Matplotlib Axis/Scale/Ticker，无新增core/primitives/backend依赖。绘制、Queue与readback权威不变，无新窗口路径。Rust检查不适用：未改Rust、features、native。验证wheel为当前M6-v7 native加已验证候选；已逐字节确认全部产品Python模块与wheel一致。

正确性、窗口、原始测试命令与哈希将在本轮证据manifest记录。执行者自审，未做独立人员审查。
历史证据：[复测报告](interactive-layout-revalidation-merge.md)。本次合入不覆盖或重写历史封存结论。

## 当前版本验证回执

候选wheel的11条回归命令全部exit0，共141项；原版与候选34个像素/公开状态结果完全一致。十万点uniform真实窗口三批通过，共720个热输入序号、750条move回执（第三批含30条重复序号回调，全部保留）；捕获不重复拾取、release最终值、变视图拾取和idle零提交均通过。未做独立人员审查。

[证据manifest](../output/layout-integration-v1/manifest-v2.json)记录源码与wheel对应、命令、日志及哈希。回滚使用output/layout-integration-v1/axis_layout.before.py，逐文件恢复；整个新增模块含先前未提交的log支持，不能直接删除模块回滚。

计数更正：首版manifest的window_hot_moves=720实际为输入数；v2分列720个输入与750条回执。原manifest保留作更正记录。
