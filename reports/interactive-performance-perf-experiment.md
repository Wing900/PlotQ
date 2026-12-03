测的假设：仅移动一个控制点时，静态背景是否造成重复CPU扫描、native上传或其他帧成本。
复现与否：Python有限值/mask/样式扫描CONFIRMED；native背景点重传NOT_REPRODUCED；大背景优化收益INCONCLUSIVE。
主要成本及占比：轻量控制更新的frontend prepare占CPU提交端点约93–94%；独立profiler中重复刻度更新约24–26%（存在探针扰动）。
同端点A→B各批P95：E5静态标签N0为9.242→6.680、9.949→7.046、8.732→7.025ms；N100k为42.669→16.636、98.391→63.229、20.525→29.769ms。
建议改哪一层或不改：保留轴布局候选；先解决异步FrameBusy和轮间波动，当前不晋升、不合入。

状态：实验交付完成，候选 **BLOCKED_FOR_PROMOTION**；性能停线未解除。

任务书（历史记录已归档：`docs/superpowers/plans/2026-12-05-interactive-performance-experiments.md`） · [驱动与冻结门槛](../experiments/2026-12-05-gx-interaction-perf/README.md) · [完整逐批分位数及审计](../output/interaction-perf-final-audit/results.json) · [哈希索引](../output/interaction-perf-final-audit/manifest.json) · [停线记录](interactive-performance-perf-blocker.md)

## E0：环境与端点

实际日期2026-12-02，目录沿用任务书日期。实际HEAD为2913d3bcfec6b839013a9ebd285bf466a691d434，另有dirty和untracked源码；基线身份以output/interaction-perf-e1-original/manifest.json、dirty.patch及driver-snapshot为准，不能以同期M6更新后的工作树代替。
原始wheel SHA256：c7a4cbcd201f33d9bdfe18a4f3be323eb70b129b59233a6ac0355e1e31f8e950。release/window/locked/offline、CARGO_INCREMENTAL=0，fresh wheel解包运行，未安装进baseline。

i9-12900H、Iris Xe/DX12、驱动31.0.101.4502、Balanced电源、60Hz，另有虚拟显示适配器；Python3.12.1、Matplotlib3.11.2、NumPy2.5.4。原始环境见output/interaction-perf-20261205-build/environment.json。
960×720物理像素、100DPI、4×MSAA、seed20261205；独立背景与控制点数组，白底、默认可见轴/标题、固定范围。N0/1k/10k/100k、uniform/vector两样式。冷绘制单列，每批20预热、240热帧、三批。截图在计时外保存，慢帧完整保留。

E1驱动端点包含轨迹求值及Setter→draw；queue诊断预先准备输入，精确从set_offsets入口计时。两者分报。窗口另记输入序号、handler→submit、相邻提交与release。
completion只在独立策略使用已有bounded wait，包含GPU完成、CPU等待与调度。GPU timestamp、present/scanout缺测，不换算屏幕FPS，不将两个P95相减作为GPU时间。本轮未做Agg性能倍率比较。NumPy内部不可见分配标UNKNOWN，可观测数组字节与证实复制字节分列。

## E1：CPU验证与native上传

两构建各28,920行，含28,800热行、120冷行、120组；24张对应PNG字节一致，24组idle统计不变。完整核验见output/interaction-perf-e1-audit/audit.json。

| 控制更新背景N | uniform三批P95 ms | vector三批P95 ms |
|---|---|---|
| 0 | 8.267 / 10.280 / 10.687 | 8.770 / 9.520 / 9.523 |
| 1k | 8.717 / 9.372 / 9.407 | 9.263 / 12.347 / 10.280 |
| 10k | 8.687 / 9.696 / 9.532 | 10.294 / 9.178 / 9.633 |
| 100k | 10.625 / 11.100 / 9.960 | 10.849 / 11.283 / 11.074 |

控制更新均值uniform从N0的8.138ms增至100k的8.899ms，vector从7.967ms增至9.832ms。prepare约93–94%、native draw约5–6%，均为CPU端点占比。

| 100k背景操作 | native扫描 | 坐标上传 | vector样式上传 | descriptor / uniform |
|---|---:|---:|---:|---:|
| stable | 0 | 0 | 0 | 0 / 0 |
| 控制点更新 | 1 | 8 B | 0 | 64 / 64 B |
| 背景坐标更新 | 100,000 | 800,000 B | 6,400,000 B | 64 / 64 B |
| 背景颜色更新 | 0 | 0 | 6,400,000 B | 64 / 64 B |

控制点准入16B（f64 XY）、GPU坐标8B（f32 XY）；背景坐标准入1.6MB。uniform无vector上传，非空场景两个marker draw。native字段保持全帧口径，Python属性提取/profile/sync/mask/map按Artist分列。
非空背景每帧isfinite处理元素：uniform为2N+18，vector为10N+2，包含样式与重复调用，不能解释成唯一点数。既有mask仍被读取，稳定背景没有再次update_scalarmappable。嵌套profile/sync耗时禁止相加。
完整诊断轮曾观察到短暂M6编译，其时间不作正式性能结论。独立cProfile每120帧1080次_update_ticks，选E5依据本轮热点。
Python完整数据/样式revision尚未建立，可变getter数组、mask与ScalarMappable需要明确失效协议。本轮未引入裸数组地址版本或跨帧数据缓存，优先试已有明确事务边界的布局变量。

A原版/B候选/D诊断另做三批交错，共9个完成进程，每个1920热行；全部分位数见audit的paired数组。例如uniform N0控制更新批0，A P95约8.83ms、D约12.65ms，探针扰动明显。D2发生GPU Figure busy，失败manifest与样本保留，D2-retry另目录完成，未抹除失败。

## 队列诊断与计数更正

queue-v4/v5各6,264行，三批×两样式×两N×async/completion，无失败。v4的retained_before/after实际计pinned glyph keys，108不能解释成108帧排队。v5通过atlas.in_flight_ids().len()记录submission数，glyph keys另列；实际容量3，async最多2，completion最多1。该轮未复现busy，不能否定其他轮失败。

| v5 N100k端点 | uniform三批P95 ms | vector三批P95 ms |
|---|---|---|
| async submit | 9.977 / 10.472 / 10.305 | 11.303 / 11.688 / 11.329 |
| completion策略submit | 10.392 / 9.844 / 10.463 | 11.420 / 10.976 / 10.845 |
| completion完整端点 | 22.421 / 17.941 / 21.148 | 23.727 / 23.125 / 23.046 |

旧二维baseline已有Poll，证据不足以将busy归因为缺少Poll。v4原始数据保持原样，正常draw未增加同步等待。

## E2：标准窗口与隔离C10

标准路径WindowLoop.dispatch→WindowEvents→Matplotlib callbacks→Setter/draw_idle，未接C10 Editor/ScreenIndex/DepthOrder。向二维移植标记BLOCKED_NO_PRODUCT_ENTRY。
真实OS窗口原版24组、候选100k uniform另3组，每组240热move通过。捕获后不重复拾取背景，release与官方逆变换一致，变视图首次拾取通过，250ms idle零提交。物理960×720/100DPI与OS缩放1.5分列，详见window-A/B结果。

C10协议31项通过；scan/tiles全hit-ID一致、重叠选择/循环、取消及迟到确认保留断言。隔离冷/热/拖动共13,680阶段行，见最终audit/native-frames.csv与c10原始日志。
100k热查询P95：scan 0.515/0.548/0.561ms，tiles32 0.0155/0.0182/0.0165ms；冷总成本scan 9.280/8.320/8.375ms，tiles32 17.716/15.447/15.137ms。相机排序约4.67–5.24ms、投影3.37–3.74ms、tiles32建表7.70–8.49ms。
100k原生拖动submit P95 4.505/4.602/5.227ms，completion 11.936/13.284/13.767ms；每帧排序1次、index400,000B、source32B（orbit0）、uniform80B，零新建buffer/binding。
原生卡为1×MSAA、22px点径，和标准二维分报。本轮未重跑C10完整OS窗口时序，不将隔离原生端点拼接成标准二维端点。

## E5：布局候选与停线

候选将既有draw内layout transaction扩展到精确默认、独立线性轴；跨帧清空，保留log行为，自定义ticker/共享轴保留原路径，finally恢复方法。output/interaction-perf-e5-candidate/candidate.patch可审查。wheel只变axis_layout.py和RECORD，native完全相同，候选SHA256为647dd98634f68e9d35560c3a75fa80abe5a22c22a6bad609008071ec28447226。

| N / 标签模式 | A三批P95 ms | B三批P95 ms |
|---|---|---|
| 0 / static | 9.242 / 9.949 / 8.732 | 6.680 / 7.046 / 7.025 |
| 0 / position | 9.284 / 9.694 / 8.725 | 6.829 / 7.647 / 7.085 |
| 0 / text | 9.019 / 8.820 / 9.874 | 6.528 / 7.203 / 7.437 |
| 100k / static | 42.669 / 98.391 / 20.525 | 16.636 / 63.229 / 29.769 |
| 100k / position | 74.587 / 75.886 / 100.730 | 17.500 / 68.352 / 51.368 |
| 100k / text | 67.874 / 83.364 / 89.722 | 15.955 / 44.411 / 69.813 |

初轮与诊断各完成A/B三批，每条件240热帧、同轨迹三模式。诊断刻度调用9→2；静态Text._get_layout仍50次/帧，动态1次。热atlas上传均0；static文本上传0、position label48B、text label48B与instance0–112B。shape命中及文本变化miss分别记录，热raster miss为0。native文本为全帧差值，未虚构按Artist的atlas归属。
线程CPU时钟有15.625ms量化，逐帧CPU P95不作精确归因。GC最大暂停约0.14–0.56ms，无法解释初轮数十毫秒波动；诊断节奏变化不能替代轻量配对。

34个像素/公开状态场景A/B完全一致，覆盖首中末、DPI/字号/resize/reverse、数据/颜色、mask、cmap/clim、删除重建、自定义ticker与异常恢复。11条回归命令141项通过、零skip；27组真实窗口通过。正确性证据无法替代性能门：改善须>10%且超过轮间波动，旧快路无可复现>5%回退。

额外fresh-process卡计划36进程，7完成，第8个B0/100k/static预热时报GPU Figure busy: resident text submissions are still in flight，热样本0。按停线终止，28个未启动，无候选重试。失败cold.json、空热文件及外部.log保留；异常没有正常manifest，由最终索引补充身份。完整初轮三批保留，额外卡未冒充通过。根因尚未证明，候选BLOCKED_FOR_PROMOTION。

## 源码隔离、风险与回滚

诊断source-v1混入同期M6更新，未用于配对；v2因surface hash变化主动失败。v3从初轮HEAD、dirty patch、核对的untracked和wheel Python重建；v4加文本/等待探针，v5修正submission计数。恢复surface仅保存在输出目录，其SHA256为380cd3e34bc95b83bd0634c7659c05fb6c40c54b44425fb48b1420e35dc48419。版本patch/source-manifest/wheel/build log均保留。
本实验未修改共享产品源码，未合入或发布；M6结论独立。回滚候选直接选原始wheel，不对共享工作树reset。
后续需单独定位异步背压/调度，再以原输入同条件三批复验布局候选及旧快路。实验报告完成不代表性能问题修复；缺测、噪声及停线均保留。
