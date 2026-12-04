# 被动视频输出运行验收

日期：2026-12-04。用户明确要求“测试”后执行，全程离屏，无原生窗口。

## 样片结果

Release 示例 `playground/examples/video.rs` 使用用户自己的 600 次循环，逐帧
update/render/capture，最后 finish。尺寸 1280×720，60 FPS，QP 20，Medium。
环境：Windows，Intel Core i9-12900H，Intel Iris Xe，DX12。

| 检查 | 结果 |
| --- | --- |
| 程序退出与封口 | exit 0，finish 返回 600 帧、60 FPS |
| MP4 与 H.264 解码 | FFmpeg 8.1 完整解码，无错误 |
| 帧数与时长 | 容器 600 帧、实际解码 600 帧、10.000 秒 |
| 时间戳 | PTS=DTS=0..599，time_base=1/60，每帧 duration=1 |
| 运动内容 | 600 个解码帧哈希各异；抽查 0/150/300/450/599 帧位置，与 cos/sin 公式偏差小于 2 像素 |
| 颜色与方向 | 白底正常；红点中心 RGB 各通道与源 [210,60,50] 的误差小于 15；上下方向正确 |
| 色彩标记 | yuv420p、limited range、BT.601 matrix、BT.709 primaries、sRGB transfer |
| 已有文件保护 | 再次运行返回失败，原文件 SHA-256 不变 |
| 样片体积 | 67,255 字节 |

端到端一次耗时 **4.496 秒，约 133 帧/秒**，包含设备/字体初始化、绘制、GPU 回读、
编码与封口；每 200 ms 采样进程 PeakWorkingSet64，观测峰值 **169.8 MiB**。
这是简单红点场景的单次观测，未作稳定性能承诺，也没有与外部 FFmpeg 比较。
进程工作集包含运行时和驱动，不代表编码器独占内存或 GPU 显存。

OpenH264 的屏幕内容模式提示自动关闭 AdaptiveQuant/BackgroundDetection；
关闭跳帧时提示码率不受严格控制。程序正常完成，最终帧数符合不跳帧契约。

证据位于本机 `output/video-validation-20261204-151415/`：
`orbit.mp4`、`stdout.txt`、`stderr.txt`、`result.json`、`probe.json`、`validation.json`。
样片与构建产物属于本地输出，没有加入版本控制。

## 相关回归

启用 video feature 的 gx-app 既有离屏验收：4 PASS。
共享回读相关核心回归：Figure 14 PASS、GPU 曲线 23 PASS、3D 场景 1 PASS。
合计 **42 PASS，0 失败、0 忽略**；曲线用例已显式启用 GX_GPU_TESTS=1，
日志确认 Intel Iris Xe / DX12 真实设备路径。编译只有既有 latin_only 未使用警告。

## 复现

在新的输出目录运行 Release `video.exe`，该示例相对当前目录写入 `orbit.mp4`。
构建 NASM/CARGO_HOME 配置见 [构建说明](../docs/plotq-video.md#构建)。

```powershell
.venv-baseline/Scripts/python.exe tools/verify-plotq-video.py output/video-validation-20261204-151415
cargo test -p gx-app --lib --features video --locked --offline
$env:GX_GPU_TESTS='1'
cargo test -p matplotlib-gx-core --features gpu-marker,gpu-fill,gpu-image,text,test-hooks --test c07_figure_frame_contract --test m6_scene3d_contract --test gpu_curve_contract --locked --offline -- --test-threads=1 --nocapture
./tools/check-plotq-glue-budget.ps1
```

验证脚本依赖 Python、NumPy、FFmpeg 和 FFprobe；这些工具只参与验收。
脚本检查既有样片，并再次运行示例验证防覆盖行为；不会删除已有视频。

## 未覆盖范围

本次验证正常输出链路与已有文件保护。非法参数、未绘制抓拍、空流 finish、尺寸不匹配、
重复抓拍及磁盘/编码故障后的 writer 状态仍只做源码核对，没有专项运行用例。
复杂文字/细线的 YUV420 画质、4K、高 FPS、长期内存趋势、回读/编码分项计时与
二进制依赖增量尚未测量。现有示例 EXE 的 8.94 MiB 包含完整绘制引擎。

Rust 胶水预算仍为 **4998 / 5000 行**，本轮增加 Python 验证工具与文档，未改动 Rust。
