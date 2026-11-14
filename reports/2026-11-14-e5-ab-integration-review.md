# E5 A/B 联合审查：约10 ms的筛选成绩，2 ms未达

日期：2026-11-14。读取A handoff、B handoff-r2、共享产品源码、B冻结诊断源码、e5-a-final/e5-a-v2与e5-b-r5/r6的已有JSON。未运行构建、测试、GPU或benchmark，未修改产品，未commit/push。

## 可确认的结果

| 工作 | 已存在原始数据 | 边界 |
|---|---|---|
| A e5-a-v2 U3 | 30帧，p50=9.327 ms、p95=12.292 ms，prepare均值5.851 ms，1 draw/2 copy/5000实例 | 单轮短筛选，图像states为空 |
| A e5-a-final U3 | 30帧，p50=10.544 ms、p95=16.610 ms，prepare均值5.672 ms | 路径名final不代表比v2更新或已验收 |
| B r5/r6 无观测完整帧 | 各100样本，p50=10.055/11.330 ms | 来自较早冻结核心，不能证明A新代码的性能 |
| B实际flush GPU区间 | p50=36.458/42.395 µs | query2→3包围产品FrameUploads.flush |
| B驻留绘制GPU区间 | p50=2.239/1.881 ms | 零上传、1 draw、5000实例 |
| B完整GPU工作区间 | p50=2.347/2.884 ms | query0→1仍包含flush，不能单称纯render |

判断：A完成了避免无用上传记录的部分改造；B获得了有用GPU观测。候选处于约10 ms量级，2 ms目标未达，完整验收REVIEW_REQUIRED。两个驱动的输入/版本不完全相同，不能拼接成一帧阶段账。

## P1 A：无用数据仍然生成，交接描述与源码不符

`render/line/resources/mod.rs::update_geometry`仍创建：
- uniform_stale时LineUniforms::new(...)
- LegacyLineWrite.run_ids = Some(pack_run_ids(prepared)?)
- UniformSpan中的buffer clone

`finish_legacy`仅消费已生成的run_ids Vec并上传，未包含pack_run_ids调用。共享prepare先为每条线构造LegacyLineWrite，再对instanced slot跳过finish。因此run_id_upload_bytes/uniform_upload_bytes=0只证明未上传，不能证明未编码/分配。

需要真正把构造推迟到实际legacy消费者分支，或提前传入经过frame路由确认的消费者需求。纯资格判定不足以保证公开opaque/composite入口按instancing消费；本帧必要资源不能被跳过。保持对象/Revision/allocation与源/派生资源独立有效性。

A的“剩余5.85 ms与被跳过写入无关”与“pack_run_ids已搬入finish_legacy”均不能成立。下一刀先完成这项，而非直接认定HashMap或逐函数调用已不可避免。

## P1 A：正确性和前后对照尚未闭环

A最终JSON未采集图像；独立A/B/A及非instanced消费者切回未运行，shadow重建风险明确未修。单个backend切换回归不能替代On/Off、opaque/composite、扩容、稀疏跨live区域和abort验证。测试套件还有助手报告的一项设备fixture失败，需定位和修复/明确证明，不默认视为通过。

前测20.24 ms prepare/26.46 ms完整帧来自第一轮旧数据；当前最近检查点前已有prepare约6.54 ms/完整15.14 ms。不同源码、负载和轮次不能用26.46→9.33解释本次独立收益。驱动仍对Dense/Static/Sparse无条件切换alt_style，Static并非静态，4.13 ms不能直接用来精确相减出固定成本。

允许将现有数字作为筛选；下一步修正负载，冻结当前对照与候选，做图像和同构配对。CPU分配、生成量与上传量各自计数。

## P2 A：分配与结构收口未完成

prepare新增每帧pending Vec，LegacyLineWrite含每线run Vec；frame plan每帧新建，因此其内部clear/reuse不能自动证明跨帧零分配。shadow merge仍存在new/clone/take丢容量。先测并复用scratch，避免转发层继续加厚resources（已超原职责）。

drop_writes/sort_key已退出热路径但通过allow(dead_code)保留旧实现，与当前替换/删除规范冲突；确认无真实消费者后删除对应代码及仅服务旧机制的测试。功能仍有消费者的路径保留。

## P1 B：带观测完整帧仍包含timestamp读回

handoff-r2称端点已修，但源码full_frame仍调用draw_stamped后再记录business_total。draw_stamped同步调用probe_draw_stamped_depth并丢弃_timestamp_read，后者等待业务完成后又probe_read_stamps。因此带观测12.24/10.35 ms仍包含query resolve/map/读回。

无观测full_frame_no_stamps分支是真正模型commit到业务完成端点，10.06/11.33 ms可保留为该探针结果。不能用有/无观测这两列直接断言观测扰动没有方向；差值混入了明确的读回工作和轮次波动。

修法：在冻结副本业务wait返回时采集绝对end Instant或直接返回business duration，外层增加此前模型准备时长；读query之后只消费已固定的business timestamp。timestamp_read单列保存，禁止丢弃。

## P2 B：上传与绘制区间仍未完全分开

depth query0仍在encode_compute_tracked之前，query1在route.encode之后；flush内部query2/3已正确新增。当前gpu_ns使用query1-query0，因此仍包括upload区间。对本纯短线负载可使用query3→query1作为flush后绘制区间，或将query0移到flush之后；明确是否包含barrier/resolve。

真实flush的36–42 µs有价值；handoff把它概括为设备内copy近似下限不准确，设备内copy近似仅指copy_only独立分支。CPU shadow打包、mapped staging memcpy/回收均不包含在GPU flush timestamp中，不能宣称整个上传体系总共只花0.04 ms。

## 后续优先顺序

1. A先真正推迟run/uniform生成，并修实际消费者与shadow恢复；纠正Dense/Static/Style负载，做有图像的最小正确性。
2. B只修业务结束时间和GPU render区间定义，保留当前有效无观测/flush结果，停止无依据归因。冻结副本继续隔离，不改A内核。
3. 让改动后的A产品使用无侵入完整端点配对，B诊断作为独立观测，不强行相加。正确性优先于五轮长测速。
4. 此阶段无需重写描边公式。若CPU优化后继续冲完整2 ms，还需针对当前GPU约2 ms及尾部做证据驱动优化，不能预先承诺单靠CPU达到2 ms。

本轮源码与测量binary的完整manifest仍待收口；报告中“通过”仅限已明确的局部事实，未把助手测试声明自动升级为主审复验。
