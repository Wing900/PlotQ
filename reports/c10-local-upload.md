# C10：固定拓扑局部上传与计数验收

## 状态

**LOCAL_UPLOAD_VERIFIED，C10 整体仍在进行。** 实现小型稀疏补丁、固定 anchor/拓扑、source record 局部写入以及拥有者 ID 到渲染槽位的显式示例映射。C10.5 的两点端点联动/计数切片通过；通用多对象依赖关系、按需重绘、百万点拾取与完整资源/输入验收尚未完成。

计划：[C10 Local Geometry Upload](../docs/superpowers/plans/2026-11-25-c10-local-upload.md)。前置：[窗口协议切片](c10-window-protocol.md)。

## 实现

Surface/Offscreen 均提供：

- `update_scatter3d_points(&[(usize, Scatter3dPoint)])`
- `update_line3d_points(&[(usize, [f64; 3])])`
- `scatter3d_transfer_stats()` / `line3d_transfer_stats()`

`usize` 只表示当前 resident source 槽位。稳定数据身份仍归拥有者，示例将点 ID 41/42 映射到线的两个端点槽位，没有将 GPU 槽位暴露为数据身份。

source buffers 增加 COPY_DST，原始 anchor、source/output/scratch buffer 及绑定保持不变。scatter 每条记录包含 xyz/w/color，共 32 bytes；line 每条 xyz/valid 记录 16 bytes。先预编码和校验整份补丁，再更新 CPU cache/sort 状态及调用 queue.write_buffer；拒绝重复/越界槽位、非法颜色、非有限及无法以固定 anchor 编码的值。无效补丁不写入部分记录、不修改排序缓存。事务范围是单个 primitive 的补丁，不提供跨图元原子提交。

保留 encoded source records 做 no-op 检测；颜色补丁不失效深度缓存。f64 坐标变化即使缩窄后 f32 字节未变，也会更新 CPU f64 排序源并使排序失效。原有 linear-light 和实验 encoded-sRGB blend 模式均被保留。

窗口首次 upload 安装资源，随后只 diff 三个点/两个端点并打补丁。接受相同预览坐标时无需再次写入位置；拒绝/取消则局部恢复。示例 shadow 绑定到本窗口的一组 resident 集合，不是可跨 Renderer 复用的通用资源缓存。

## 实测结果

来自真实 DX12 调用点计数及自动断言；Intel Iris Xe 环境。

| 操作 | source bytes | index bytes | uniform bytes | 新 buffers / bindings | 排序重建 |
|---|---:|---:|---:|---:|---:|
| 三点窗口拖一个线端点：scatter | 32 | 12 | 80 | 0 / 0 | 1 |
| 同步关联 line 顶点 | 16 | 0 | 80 | 0 / 0 | 0 |
| 十万散点只改一个位置 | 32 | 400,000 | 80 | 0 / 0 | 1 |
| 只改 scatter 颜色（双点测试） | 32 | 0 | 80 | 0 / 0 | 0 |
| f64 改变但 f32 编码相同（双点） | 0 | 8 | 80 | 0 / 0 | 1 |
| 原记录 no-op，仅 patch 不 draw | 0 | 0 | 0 | 0 / 0 | 0 |
| 窗口 Resize + zoom：scatter | 0 | 12 | 80 | 0 / 0 | 1 |
| 窗口 Resize + zoom：line | 0 | 0 | 160 | 6 / 2 | 0 |

Resize 的 line uniform 160 bytes 为新 adapter style 80 + camera 80；source 未重传。退休 adapter 的计数保留，替换/移除 resident 对象也不会重置 lifetime totals。

**局部几何更新已成立，整帧 O(1) 未成立。** 坐标修改仍触发既有 CPU 全量 depth sort，并上传完整 N×4 索引；此处未优化局部排序。窗口选择颜色变化产生的额外记录写入也被计入，不只记录有效 xyz 的 12 bytes。

## 验证

- 先编译失败：`local-red.log` 证明缺少更新/计数接口。
- 无 GPU lib：14/14（交互 12 + 排序 2）。
- 窗口示例：12/12。
- 相机数值：5/5。
- 真实 GPU 合同：10/10，其中新增局部更新 3 项。
- 新增局部更新 3 项另外在 **release** 重跑通过；1×/4× MSAA 图像与全量重建对照通过。
- all-features check 通过；无 GPU 核心严格 Clippy 通过。
- debug GX 真窗口烟测通过，含实际端点写入断言、Resize adapter 计数及事件循环延迟确认。保留用户原有 release 演示进程，没有为覆盖可执行文件而关闭它。

GPU 全库 `clippy --features gpu-text --lib -- -D warnings` **未通过**：最后剩余 35 条主诊断，主诊断首行代码片段均存在于本轮前 HEAD（`7c25b46`）源码。它们涉及已有 unwrap/expect、文字模块格式/复杂度等，本轮未批量修改。此核对是源码片段对照，未另建旧版本完整编译环境；不能宣称全库严格 lint 通过。本次新增 expect/编码告警已修正。

本地证据：`output/c10-interaction/local-{red,gpu,regression,release-gpu,window-tests,window-smoke,clippy}.log`，以及 `local-clippy.jsonl` / `local-clippy-spans.tsv`。回归中旧 dense latency 探针的 debug/并发运行输出仅作测试日志，不纳入本轮性能结论或排行榜。

## 计数和内存边界

`Transfer3dStats` 计数显式 API 上传载荷和对应 calls，包含成功安装时 create_buffer_init 数据，以及随后 source/index/uniform queue writes。资源项统计成功安装对象及其退休资源，**不包含失败整对象构建过程中的临时 GPU 分配**。稀疏补丁拒绝在 GPU 创建/写入前完成，能准确计为零。

仅统计 data line/scatter，排除 axes/grid/mesh/text、pipeline、target、内部 staging、驱动开销及真实 PCIe 流量。它不是 GPU residency/allocation telemetry；零 buffer creation 不能单独证明驱动无分配或无泄漏。

新增 CPU 持久缓存：scatter 32N bytes、line 16N bytes（不含 Vec metadata/capacity、现有 f64 排序数据和索引）。没有为取消操作复制完整模型；这份编码缓存服务 no-op 写入检测。重复槽位校验采用 O(k²) 小补丁扫描，面向少量编辑点；批量替换继续走 set 接口，不宣传海量稀疏批处理性能。

## 下一步

优先按需重绘、连续输入合并与有界待确认队列；随后逐级放大拾取场景并测真正交互延迟。百万点拾取、通用共享数据关系、透视拖动、完整 OS/DPI 输入矩阵、Python 产品接入及 GPU memory 长测仍开放。
