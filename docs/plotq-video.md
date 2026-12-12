# PlotQ 被动视频输出

状态：源代码已接入；用户追加“测试”授权后完成样片和基础运行验收，全程无窗口。
具体证据和限制见 [视频验收记录](../reports/gx-video-acceptance.md)。
实现计划见 [plotq-video-plan.md](plotq-video-plan.md)。视频是独立输出工具，无 SceneItem。

## 使用

依赖 plotq 时显式开启 `features = ["video"]`；普通窗口和 Canvas 无需此 feature。
源代码：[video.rs](../src-core/plotq/src/video.rs)、[canvas.rs](../src-core/plotq/src/canvas.rs)。
完整例子：[playground/examples/video.rs](../playground/examples/video.rs)。

```rust
let (mut canvas, point) = App::new("orbit", 1280, 720).offscreen(|ctx| {
    ctx.add_scatter([[1., 0.]], ScatterStyle::new().size(12.))
})?;
let mut video = VideoWriter::new("orbit.mp4", VideoOptions {
    size: [1280, 720],
    ..Default::default()
})?;
for frame in 0..600 {
    let t = f64::from(frame) / 60.;
    canvas.update(1. / 60., |ctx| ctx.set_scatter(point, &[[t.cos(), t.sin()]]))?;
    canvas.render()?;
    video.capture(&canvas)?;
}
let result = video.finish()?;
```

App::offscreen 消费配置，初始化对象一次，返回 Canvas 与用户状态。Canvas::update
接收用户的 dt，复用 FrameCtx 更新；Canvas::render 复用 Scene 和统一 Composition
事务。尺寸使用固定物理像素、scale=1，不创建窗口，不提供鼠标键盘输入。

capture 接收封装已有 Renderer 的 Canvas，不公开 GPU buffer、纹理或设备。第一版
限定统一 Figure/Composition 结果，避免旧 depth route 独立纹理的歧义。

## 流水线输出

唯一构造函数为 `VideoWriter::new(path, options)`。`VideoOptions.slots` 默认 2，仅接受 2 或 3。若旧代码列出全部配置字段，请补 `slots: 2`。

```rust
let mut video = VideoWriter::new(path, options)?;
// 三槽写法为 VideoWriter::new(path, VideoOptions { slots: 3, ..options })?
```

接口合并前，优化构建的多波样例双槽 600 帧耗时 4.484 秒，三槽 4.554 秒。历史对照见[视频流水线报告](../reports/plotq-video-pipeline.md)。当前版本尚未重新计时。

1. `capture(&mut self, canvas: &Canvas) -> Result<(), AppError>` 在调用线程按 GPU 队列顺序提交纹理复制和映射请求。返回成功即表示快照已入队，可继续绘制下一帧。槽满时等待空位，不覆盖旧帧。
2. 单个后台线程依次等待回读、整理行对齐、转换 YUV420、编码并写 MP4。尺寸错误或未提交画面会立即拒绝。后台出错可能在后续 capture 或 finish 才报告，已失败的流无法继续。
3. `finish(self) -> Result<VideoSummary, AppError>` 等待所有已接受的帧，封口并同步文件，核对写入数和接受数。空流报错。直接 Drop 会等待线程退出，无法代替 finish，可能留下不完整文件。

每个槽按需保留一份 GPU 暂存和一份 CPU RGBA 数据。宽度 W、高度 H 的帧约需 `H × (向上对齐到 256 字节的 4W + 4W)` 字节。1280 × 800 两槽约 15.63 MiB，三槽约 23.44 MiB。另计编码器、YUV、MP4 索引和驱动开销。该路径仍使用 CPU OpenH264。实现见[后台写入器](../src-core/plotq/src/video/pipeline.rs)与[回读模块](../src-core/plotq-core/src/render/backends/readback/mod.rs)。

## 时序与失败

- 用户可多次执行物理子步后抓一帧，也可按绝对时间计算对象。写入器不推进模型时间。
- 每次成功 capture 接受一帧；重复拍摄同一画面合法。输出时长 = 帧数 / FPS。
- 没有成功 render 的 Canvas 会被底层帧状态检查拒绝。update 不会自动 render，
  因此更新后直接 capture 得到上一张已提交画面，这是显式抓拍的定义。
- Canvas 要求不透明背景；固定尺寸，视频不自动裁剪、缩放或补帧。不支持音频。
- 无效尺寸、未绘制画布等入队前错误可修正后重试。后台回读或编码失败会终止写入器。
- 编码/封装开始后的失败使 writer 失效；后续 capture 与 finish 返回错误。
- finish 消费 writer，写索引与封口、flush 并同步文件。空流无法成功封口。
- Drop 仅释放资源，不替代 finish；失败或中途退出可能留下未封口文件，需用户处理。

## 编码、内存与质量

使用 OpenH264 0.9.10 的 Rust 封装及 mp4 0.14.0；不调用外部 FFmpeg，不下载运行时
编码 DLL。构建时会编译第三方 C/C++ 源码，Windows 需要相应 C++ 构建工具。

VideoOptions 默认 1920×1080、60 FPS、QP bound=20、Medium 复杂度。尺寸须为正偶数，
最大为 3840×2160 或对应竖屏；FPS 范围 1..=240，QP 0..=51。
quantizer 越低通常量化越细、文件越大；complexity 可选 Low/Medium/High。
默认选择为实施起点，尚无实际画质、文件大小或速度达标证据。

编码配置显式关闭跳帧，采用 Quality rate control 和固定 QP 范围；码率提示按
像素数与 FPS 估计。编码器若未返回图像 NAL，写入器在后续 capture 或 finish 报错，不悄悄少写一帧。
样本时基为 FPS、duration=1；H.264 时间戳由帧编号生成，与墙上时钟无关。

复用 GPU staging、CPU RGBA 容量、YUV 和 NAL 组装缓冲；RGBA→YUV 使用第三方库的
SIMD/标量实现。最终编码 sample 仍有复制，MP4 内部有 chunk 缓冲，索引随帧数增长。
没有零拷贝、恒定总内存、实时输出或性能普遍优势承诺。

颜色沿用 PlotQ 的 encoded RGBA；Canvas 的不透明背景使导出无需反预乘。所选库当前
转换使用 limited-range BT.601 矩阵，H.264 VUI 对应标记该矩阵，并注明 BT.709
色度坐标与 sRGB 传递函数。YUV420 色度降采样会影响细彩色线条，需后续用解码图像
核对文字、边缘、颜色和抗锯齿；不得把 QP 参数当作无损保证。

## 构建

在 PlotQ 根目录使用正式的 Windows x86-64 视频构建入口。以下命令只构建，不运行示例。依赖已缓存时可追加 `--offline`。

```powershell
python tools/build_plotq_video.py
python tools/build_plotq_video.py --diagnostics
python tools/build_plotq_video.py --example
python tools/build_plotq_video.py --example conics
```

- [构建工具](../tools/build_plotq_video.py)依次查找环境变量 NASM、项目本地 `output/build-tools/nasm-2.16.03/nasm-2.16.03/nasm.exe` 和 PATH。缺少工具时停止并提示配置，不下载或全局安装。
- Windows 下 Cargo 缓存路径含中文时，工具在 `output/build-tools/cargo-home` 创建或核对指向当前 Cargo 缓存的 Junction。工具只为子进程设置环境变量。若项目目录本身含非 ASCII 字符，可自行指定 ASCII 路径的 CARGO_HOME。
- Release 构建使用独立的 `output/build/video-nasm` 缓存。根据 Cargo 本次返回的 OpenH264 原生输出目录核对 19 个非空汇编对象及回退日志。工具缺失、显式禁用汇编、产物不匹配或汇编回退均会导致命令失败。升级 OpenH264 或切换架构时应重新核对对象清单。
- 成功时查看目录下的 `library.json`、`diagnostics.json`、`example.json` 或 `conics.json`。示例程序为 `release/examples/video.exe` 或 `release/examples/conics.exe`。直接调用裸 Cargo 或在外部项目依赖 PlotQ 会绕过此工具的检查。其他应用可复用 Python 的 `build_video(cargo_args, receipt)` 传入自己的 Cargo 参数。

## 圆锥曲线示例

[时间轴和切面方程](../playground/examples/conics/main.rs)与[三维绘制](../playground/examples/conics/solid.rs)共享同一组交点。左侧为旋转相机下的双锥，右侧显示切面局部坐标。开曲线只展示切面和有限锥体内的部分。

构建完成后，从仓库根目录执行 `.\output\build\video-nasm\release\examples\conics.exe .\output\conics.mp4`。生成 26 秒、1920 × 1080、60 FPS 的无声 MP4。路径已存在时请换一个文件名。源代码不依赖本机临时实验目录。

## 历史构建与验证

以下证据采集于接口合并前。编译记录：默认 plotq、video feature、全部 playground 示例、gpu-only 核心和
Python render 绑定均通过 cargo check。Release 视频示例链接通过，生成文件
9,375,232 字节（8.94 MiB，包含完整绘制示例，不能当作编码库增量体积）。最终
OpenH264 构建有 19 个汇编对象、0 次 NASM 回退；本机记录保存在 output/gx-video-build.json。
gpu-only 核心检查有既有的 abort_compute_validated 未使用警告。

已运行 Release 视频示例：1280×720、60 FPS、600 帧，MP4 时长 10 秒、67,255 字节。
FFmpeg 完整解码无错误；600 个解码帧哈希各异，时间戳逐帧连续。五个采样帧的红点
位置符合用户公式，中心 RGB 各通道误差小于 15，白色背景正常。再次运行拒绝覆盖
原文件且 SHA-256 不变。FFmpeg/FFprobe 仅用于验收，产品运行仍使用内嵌编码。

本机一次端到端生成耗时 4.496 秒（约 133 帧/秒），进程峰值工作集观测为 169.8 MiB。
包含 GPU/字体初始化、绘制、回读、编码及封口；这是简单红点场景，不能外推到复杂
场景或 4K。尚未做长期内存趋势、复杂文字/细线质量和独立编码器性能对比。
后续经用户授权完成三轮分项测量，普通导出中位数：红点 4.519 秒、多波 10.314 秒；
分项边界、帧哈希对照与局限见 [性能报告](../reports/plotq-video-performance.md)。
启用 video feature 的外壳 4 项、Figure 14 项、GPU 曲线 23 项和 3D 场景 1 项
相关离屏回归均通过，合计 42 PASS；设备曲线路径已设置 GX_GPU_TESTS=1。
非法参数、空流及故障后的 writer 状态目前为源码核对，未增加专项运行测试。
OpenH264 提示屏幕内容模式自动关闭 AdaptiveQuant/BackgroundDetection；禁用跳帧时
码率不受严格控制，与固定 QP/不丢帧契约一致，未当作编码失败。

依赖接口参考：[openh264 0.9.10](https://docs.rs/openh264/0.9.10/openh264/)、
[mp4 0.14.0](https://docs.rs/mp4/0.14.0/mp4/)。

## 预算

当前 app 源码和已有测试 3211 行，playground 1854 行，旧跨目录适配 89 行，
共享回读与诊断适配 114 行，合计 **5268 行**，当前上限 **7000 行**，剩余 **1732 行**。
包括用户授权性能测量新增的可选诊断入口，全部 feature 代码均计入。
逐文件列表由 tools/check-plotq-glue-budget.ps1 输出。

旧预算中的“历史副本 260 行”在本次盘点时不在当前项目树，清理记录说明历史副本已于
之前集中归档。本轮没有搬移或删除源文件来释放预算。旧报告保留当时的保守口径；
当前核算只计当前源码与跨目录适配，上限已按用户要求从 5000 行调整为 7000 行。

## 可选分项计时

启用 `video-diagnostics` feature 会同时启用 video，并提供
`VideoWriter::capture_timed(&Canvas) -> Result<VideoCaptureTiming, AppError>`。
诊断调用会等待回读，并等待同一后台线程完成当前帧编码和样本写入。此时流水线并发度下降，不能用诊断吞吐替代普通 capture 的吞吐。返回四个 CPU 墙钟时长。

| 字段 | 范围 |
| --- | --- |
| `readback_wait` | 纹理回读与同步，包含此前尚未完成的 GPU 绘制等待 |
| `conversion` | RGBA8 → YUV420 |
| `encoding` | OpenH264 编码 |
| `packetize_write` | NAL 打包与 MP4 sample 写入；不含 finish 的最终 flush/sync |

普通 `capture` 不读取分项时钟；它与诊断入口共用实现，避免维护两套编码流程。
用户的 update、render 和 finish 可在外层单独计时。render 返回是提交端点，
不能把其 CPU 耗时当成独立 GPU 执行时间；readback_wait 也不能直接解释成纯传输耗时。

进一步拆分通过 `timing.readback_profile` 读取：`cpu.prepare` 为复制/映射请求，
`cpu.wait` 为等待，`cpu.copy` 为映射取数、去行填充和解除映射。

GPU 探针使用以下顺序，类型均由 video-diagnostics 提供：

```rust
let render = canvas.render_profiled()?;
let capture = video.capture_profiled(&mut canvas, VideoCaptureProbe {
    spin_wait: false,
    gpu_timestamps: true,
})?;
```

`render.gpu_frame` 和 `capture.readback_profile.gpu` 的 draw/copy 来自 GPU 时间戳。
render_profiled 显式等待绘制完成并读取查询结果，capture 的 GPU 探针额外读取查询，
开销分别记录在 `render.timestamp_read` 和 `capture.readback_profile.timestamp_read`。
它们会改变同步位置，用于独立归因；GPU 区间与 CPU 等待相互重叠，不能相加或硬相减。
普通 render/capture 保持原策略，不启用这些探针。

`spin_wait` 为诊断忙轮询选项；本机三轮未显示稳定提速，默认仍为 false。
时间戳模式要求最近一次调用 render_profiled，设备不支持时返回显式错误。
三轮数据、首帧分解和画面对照见 [回读细分报告](../reports/plotq-readback-performance.md)。
