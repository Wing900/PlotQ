# M0 固定场景卡 v1

状态：v20声明域验收通过。完整原轨迹0→2→0与十万点压力卡三轮完成，旧HEAD共有域配对、Agg参考及真实FIFO窗口补充基线完成。最终数值见math-m2-m4-merge.md。
父提交：`2913d3bcfec6b839013a9ebd285bf466a691d434`。
开始时有用户未跟踪的计划、marker 验证和 text 实验，均保留。

## 输入与端点

- 共用入口：`examples/interactive_math/baseline.py`。1024 点、一个控制点、面积填充、文字与固定轴。960×720，100 DPI；GX 4×MSAA。
- 上限 0→2→0，各方向 121 帧；三轮，每轮重新创建 Figure，冷帧独立，随后 242 更新帧、60 stable draw。
- 压力卡单列 100000 背景点，NumPy default_rng seed=704。两种负载分别记录。
- 普通 draw 无 readback / wait。GX 记录 Setter→queue submit；官方 Agg 记录 Setter→CPU raster。两个端点不能解释为显示延迟，也不能直接宣称同画质加速。
- M1 的Surface/idle/resize/输入合并/release与FIFO基线已补充，见文末及M1报告。历史 C10 数据保持独立。
- 设备、backend 与 sample count 来自 native stats。驱动、wheel/native hash与实际依赖已记录在最终报告及manifest。

## 门槛（开测前固定）

目标 60 Hz，CPU 更新路径 P95 ≤ 1000/60 ms。旧/新同机同环境三轮，P95 回退 >5% 触发调查与停线；120 Hz 仅探索。
stable 点数据扫描和点上传均为 0；资源参数改变不能重传不变点坐标。明显卡顿、无故全量扫描、正确性错误均触发停线，均值不能覆盖失败帧。
原始样本全保留，不覆盖文件。每轮配对分析，记录 P50/P95/P99、超预算比例，独立检查末态与画质。

## 采集入口

`python tools/math_baseline.py --backend gx --output <new-path.json>`

旧 wheel 使用隔离环境和同一场景源码；显式 `--backend agg` 仅作官方参考。添加 `--background-points 100000` 采压力卡。
runner 只采集，不授予 PASS。新旧 wheel 配对、像素与生命周期验收仍需单独完成。

## 旧 HEAD 配对补充卡 math-m0-positive-v1

旧 HEAD 不支持 a=0 的 collapsed FillBetween。保留原卡完整端点验收，另外用 `--positive-only` 对原序列只过滤 upper==0 的两帧：每轮240次更新、60次stable，其他数据、轴、像素、MSAA及输入顺序均一致。该卡只比较新旧共有域，不能替代原卡 a=0 门。旧 HEAD 从2913d3b独立 worktree重新构建 release render wheel，避免把历史脏树 wheel当作精确父提交。


## M1 标准窗口补充卡 math-m1-window-v1

在运行 --window 前冻结。沿用完整242输入×3轮与60 stable×3，真实FIFO Surface，正常draw不wait/readback；端点setter→acquire→queue submit→present调用返回，不能当作GPU完成或scanout。960×720物理像素，实际DPI/DPR由Windows记录；窗口DPI与离屏100DPI分列，禁止直接混算。cold包括show和固定200ms首次事件泵，故不与离屏冷初始化比较；窗口每次flush_events在样本外处理OS事件并保持响应。旧HEAD无标准窗口，作为新窗口基线记录，历史C10保持独立。M0的16.67ms CPU离屏门保持不变；FIFO等待与绘制时间共同报告，不虚报输入到显示延迟。


窗口DPI修复补充（v20开测前）：首次show改用logical size，保持Figure物理英寸不变；v19将初始逻辑像素误当物理像素，使150%缩放下画布英寸缩小。修复后本机原9.6×7.2inch窗口应为1440×1080物理像素、150DPI，v20真实窗口基线按该尺寸记录，不能和原960×720混算。关闭/resize既有接口继续接收物理尺寸。原v19窗口基线保留为缺陷状态历史数据。
