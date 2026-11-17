# Fill 产品接入：定向正确性与 1000 区域测速

## 结论

用户后续明确允许测试。定向 CPU 3 项、真实 DX12 GPU 4 项全部通过。
产品共享调度机制得到实际计数支持：1000 个连续同 Clip 填充为 1 Draw，首次
创建 4 个 Fill Buffer、1 个共享 BindGroup；静态热帧上传 0 字节，平移与换色
几何上传 0 字节。该结论限定于本次简单四边形集合及定向回归。

正式 Agg 图像、窗口生命周期与统一验收尚未完成，不发布完整产品 PASS。

## 原始证据

目录：`output/2026-11-16/fill-product-validation/`。运行跨越本地 11 月 16/17 日，
沿用启动时的目录名；实际运行日志和文件时间保留。

- `cpu-tests.log`：3 passed，4 ignored；CPU 阶段未运行设备用例。
- `gpu-tests.log`：显式 `--ignored --test-threads=1`，4 passed，0 ignored。
- `screening-1000-verified.json` / `.log`：最终源码对应的 Release 筛选数据。
- `screening-1000.json` / `.log`：较早一次测量，保留，未删除慢帧。
- `round-1.log`：首次测速因 GPU 锁占用退出，未产生性能样本。
- `final-clippy.log`：最终严格 Clippy。
- `receipt.json` / `source/`：结果哈希、最终源码快照与可执行文件身份。

GPU：Intel Iris Xe / DX12，驱动 31.0.101.4502，640×480，MSAA4。
程序日志中的 RendererInfo.format 为历史外层 sRGB 目标；本次实际编码目标
为 Ordered MSAA 的 `Rgba8Unorm`，按 Core contract 保存 encoded-premultiplied。

锁遵守 `tmp/primitive-spikes/gpu.lock`。Marker 与 Image 实验运行期间排队，
未中止其他程序、未清除他人锁。等待时间不计入测速。锁证明协作 GPU 独占，
不证明整个 Windows 系统 CPU、驱动或后台程序完全空闲。

## 正确性用例

| 类别 | 覆盖 |
|---|---|
| CPU | 简单环及大偏移、非法输入、Band NaN 断开与 crossing 拒绝 |
| CPU | owner / generation 检查、删除复用后拒绝旧 handle |
| GPU | 稳定帧零上传、Pan/Zoom、View A→B→A、换色 |
| GPU | 1000 Fill 单 Draw、共享资源计数、透明顺序可观察 |
| GPU | Fill→实例化 Stroke→Fill，保留短线实例化与画家顺序 |
| GPU | 失败准备后回到 A，与冷重建图像逐字节一致 |

GPU 用例读取实际设备像素并检查内部区域、顺序差异或逐字节等价；这组契约
不等价于完整 Agg 图像比较。设备用例在同一锁内串行执行，总执行约 2.49 秒，
不含首次编译及排队时间。

## 性能：最终运行

输入是 1000 个可见、不相交的透明四边形，固定网格，RGBA8 [30,120,200,128]，
无 Clip，全部区域位于画布内。每个 workload 连续采集 5 组 × 150 帧；前置
静态预热 20 帧。保留全部 2250 个样本，无删尾、择优轮次。

这是单臂重复筛选，5 组为连续样本的固定分组，缺少随机交替及独立进程轮次。
不把它称为五轮配对 A/B，也不据此给出相对 Agg 的加速倍数。

| 场景 | CPU Prepare p50 | 绘制 API CPU p50 | 完整帧完成 p50 | 完整帧完成 p95 |
|---|---:|---:|---:|---:|
| 静态热帧 | 0.0047 ms | 0.0713 ms | 0.3449 ms | 1.9533 ms |
| 平移视图 | 0.0408 ms | 0.1322 ms | 0.4694 ms | 2.7800 ms |
| 全部换色 | 0.0396 ms | 0.1474 ms | 0.5275 ms | 2.4995 ms |

完整帧端点包含 CPU 工作、提交与精确 submission 完成等待，不包含 Readback、
PNG、磁盘写入或 Present。Style 的 API CPU/完成端点还包含本帧 1000 次样式
更新，Prepare 端点只含 Coordinator 内的准备阶段。View 在该计时前构造相机。
因此此表用于显示更新与完成成本，不能当作输入处理完全对称的跨场景 A/B。

静态 Prepare 五组 p50 为 0.0049 / 0.0053 / 0.0049 / 0.0044 / 0.00415 ms。
View 为 0.0374 / 0.0366 / 0.0398 / 0.0428 / 0.0439 ms。
Style 为 0.04805 / 0.03635 / 0.03725 / 0.0385 / 0.0415 ms。

三组均为 1 Draw。静态上传 0；View 每帧参数上传最大 47956 B，Style 最大
47980 B，几何均为 0。上传计数包括首末 dirty 字之间的间隙。

### 冷启动必须拆开

| 阶段 | 最终运行 |
|---|---:|
| 首次 Fill 资源 Prepare | 0.8242 ms |
| 首次绘制 API，包括 Pipeline/目标初始化 | 42.0902 ms |
| Device / Renderer 初始化 | 253.6491 ms |

较早运行首次资源 Prepare 为 0.6135 ms，首次绘制 API 为 549.7693 ms，Device
初始化 640.5010 ms。驱动/管线缓存及系统状态会显著影响启动，尚未独立归因。
不能把初始化排除后声称应用启动也在 1 ms 内。

A 的旧 230–520 ms 是逐 Artist 资源架构的首次 prepare。本次共享结构的首次
资源 Prepare 已低于 1 ms；由于没有重新执行同输入旧路径，不报告精确加速倍数。

### 慢帧仍然存在

较早运行完整帧 p50 为 0.4193 / 0.5044 / 0.5187 ms，p95 为
3.6817 / 3.7763 / 3.9328 ms。最终运行 p95 改善，但仍有场景超过 2 ms。
典型帧已达亚毫秒量级，不能宣称所有帧稳定低于 2 ms，不能据此给出上屏 FPS。

## 验证边界与下一步

本次未执行 Data-update 性能、通用凹形/孔洞/自交的完整语义、Agg 配对、真实
窗口、混合文字、长时间资源压力或 GPU Timestamp。Cpu prepare 对简单静态
1000 填充的 0.2 ms 挑战预算有了低于目标的实测，正式预算与验收 profile
仍需按项目审核流程建立。

测速工具最后只调整 CLI 边界校验的写法及 GPU 锁元数据，重建 Release 后重新
测量 verified 运行；引擎源码与 CPU/GPU 契约执行时一致。24 个接入阶段引擎
文件的 SHA-256 与当时静态 receipt 核对一致。最终 Clippy -D warnings 通过。
未 commit、未 push，其他助手交付保留。
