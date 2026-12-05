# 数学波面交互对比 · 2026-12-04

已完成相同参数轨迹的三轮绘制完成测量，并提供 PlotQ、Matplotlib、WebGL 的可操作演示。
用户在本轮实际观察中反馈：Agg 明显慢，PlotQ 与 WebGL 的体验差别不明显。
这是本次观察，不作为广泛用户研究的结论。

## 结果

1920×1080，129×129 网格，32,768 个三角形，不透明同色波面。
每项三轮，每轮 8 帧预热、24 帧测量，共 72 个测量帧；按轮次轮换后端顺序。

| 操作 | PlotQ 平均 / p95 | Matplotlib Agg 平均 / p95 | WebGL 平均 / p95 |
| --- | --- | --- | --- |
| 只旋转 | 1.64 / 3.60 ms | 137.10 / 178.45 ms | 7.41 / 14.20 ms |
| 曲面变形 | 10.43 / 15.82 ms | 148.50 / 203.98 ms | 15.54 / 21.65 ms |
| 变形＋旋转 | 10.44 / 16.03 ms | 140.39 / 164.34 ms | 15.45 / 23.03 ms |

曲面变形的测量帧中，完整计算/绘制超过 16.67 ms 的比例为：PlotQ 4.17%，
Agg 100%，WebGL 29.17%。这描述帧预算余量，不能称为实测屏幕掉帧率。
只旋转时 PlotQ 与 WebGL 都没有重新上传几何；变形时两者都更新全部顶点和颜色。
各轮存在波动，保留全部结果，未剔除异常帧；首轮、末轮差异不能忽略。

PlotQ 在该场景的变形完成时间约为 Matplotlib 的 1/14.2，混合操作约为 1/13.5。
这证明了相对 Matplotlib 的明显交互计算/绘制完成优势。
WebGL 也能支持流畅交互。表里的差值尚未证明 PlotQ 对普通数学展示有可感知的产品优势。
两者相同静态状态的物体区域 RGB 平均差约 0.193/255；不同绘制输出的差值不是质量评分。

## 计时到底测了什么

统一函数：`z = A sin(kr − φ) exp(−0.18r²)`，x/y ∈ [-2,2]。
网格坐标与拓扑预先缓存；变形时更新高度、按相同三角法线计算明暗。
三者均由 CPU 求波面，不给 WebGL 或 PlotQ 单独增加参数曲面 GPU 求值。
Native Rust、NumPy、JavaScript 的循环实现不同；结果涵盖各自的模型生成与绘制链路。
相机与上一组实验相同，从 PlotQ 现有相机导出 181 组共同矩阵，只改变水平观察角度。
Agg 使用单个 Poly3DCollection，并复用该对象，关闭坐标轴、面描边与面抗锯齿。

主指标从工作进程已收到参数，到新帧完成光栅化/GPU 工作；包含 CPU 几何生成、
资源更新、绘制提交和等待。排除进程通信、PNG 导出、GPU 像素回读、GUI 控件、
垂直同步及物理屏幕扫描。PlotQ 是纯 Rust 原生执行，Python 只负责控制器和 Agg 基线。
这不是鼠标硬件到屏幕亮起的延迟，也不是实测 GUI FPS。

PlotQ 使用现有 managed Scene3d / Figure、DX12、Iris Xe、4× MSAA，并等待本次队列提交完成。
WebGL2 使用 Edge 158、ANGLE / Iris Xe / D3D11，4 samples。WebGL 的完成端点采用
fenceSync，先让出事件循环，再查询 clientWaitSync，确认完成后回复控制器。
浏览器事件循环和定时查询的唤醒延迟计入，因此不能把 PlotQ/WebGL 差值全归为 GPU 速度差。
WebGL 采用 COOP/COEP 隔离启用高精度计时，结果记录实际上下文和完成方式。

初始 pilot 的 gl.finish 端点无效：Chromium 的实现只 Flush，不可用于证明 GPU 完成。
该轮不用于任何速度结论；fence-pilot 是协议检查，正式结果独立保存在 formal/。
依据：[Chromium finish 实现](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/third_party/blink/renderer/modules/webgl/webgl_rendering_context_base.cc)、
[WebGL2 同步对象规范](https://registry.khronos.org/webgl/specs/latest/2.0/)。
本轮读取的 Chromium 源码摘要保存在 chromium-finish.txt。

## 已暴露的具体优化点

PlotQ 的 CPU 波面生成平均约 1.53 ms；WebGL JavaScript 版本约 7.66 ms，
NumPy 版本约 5.64 ms。后续原生绘制准备、上传和等待仍有明显成本。
当前引擎接受 Mesh 变更时用 ResidentMesh::new 替换资源，重新创建顶点、索引和
Uniform 缓冲。每个变形帧的几何上传为 2,752,512 B；索引拓扑虽然没变也会重传。
本 WebGL 版本复用顶点和索引缓冲，仅以 bufferSubData 更新顶点与颜色，每帧
2,359,296 B。该差异来自实际实现，未为某方人为增加冗余操作。
若继续完善 3D 原语，稳定句柄下的 Mesh 数据原地更新值得优先验证。
本轮没有修改内核或宣称已经完成此优化。

## 交互演示与限制

- PlotQ：run-gx.cmd，拖动窗口上部 A/k 的刻度改参数，拖动曲面水平旋转；空格播放，R 重置。
- WebGL：web-standalone.html，离线双击打开即可；滑条、拖动旋转、播放/暂停。
- Matplotlib：`python agg_worker.py --window`，Tk 滑条、拖动旋转与播放按钮。

GUI 演示使用实际渲染，不预录动画；默认暂停。三者的控件、窗口承载方式不同。
定量测量未包含这些 UI 差异；连续运动的局部闪烁没有做逐帧图像量化。
不涉及透明网格、3D 文字、完整坐标轴布局、任意相交对象或网络远程渲染。
本例不能证明所有数学场景都比 WebGL 快，也不能证明仅用 Rust/wgpu 就有产品优势。

## 文件

- formal/results.json、formal/frames.csv：原始样本、汇总与设备信息；三张静态对照截图也在 formal/。
- index.html、comparison.png：结果页与图形概览。
- common.py、agg_worker.py、web.html、compare.py：模型、基线、WebGL 与控制器。
- ../raster-quality/gx/src/bin/math_wave.rs：临时原生工作进程，所有模型/UI 代码留在 tmp。
- source-hashes.json：临时脚本和输入哈希；formal/results.json 另含实际测量二进制 SHA-256。

复现正式测量：先用 math_wave --export 生成 cameras.json，再运行
`python compare.py --output <新的目录名> --samples 24 --warmup 8 --batches 3`。
最后运行 analyze.py。Python 使用 .venv-baseline；构建目标继续留在 tmp/raster-quality/build。
本轮测量与演示由用户要求，未运行其他测试套件。
