# GPU line 配对测速输入规格

两种规模：128 点、16384 点；三种操作：静态重绘、视图平移缩放、全量数据更新。每个规格 10 帧预热、40 帧测量，profile 要求至少五轮独立进程配对并交替 Agg/PlotQ 顺序，串行执行。

`triangle-wave-v1` 由 Rust collector 生成两份坐标数组和完整视图序列，写到运行目录供两端读取，输入生成不计时。点数、帧数、算法版本和操作均由规格哈希绑定。两端都采用 640×480、100DPI、黑色 2pt、Butt/Bevel；PlotQ MSAA4，Agg 抗锯齿开启、simplify/snap/chunksize 关闭。

端点为“操作更新 + 绘制 + CPU 可读 RGBA”：PlotQ 正常 draw + 显式读回；Agg draw + 内存 RGBA copy。初始化/文件 I/O 排除，update 的数据复制与提交计入。此端点不代表无读回 GPU 显示，也没有 GPU timestamp 探针。

保存原始样本、驻留工作计数、输入哈希、GPU/官方运行身份、进程峰值 RSS。小组判 p95 回归，目标组判 p50 提速，全部判内存；数值目标与参考身份未冻结时只报告测量，不判性能 PASS。
