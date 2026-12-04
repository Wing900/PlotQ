# GX / Agg 交互重绘对比，2026-12-03

后续整理：用户要求清理缓存，项目专用的两个 Cargo 构建缓存已由 cargo clean 清除。
其他 Windows Temp 输入与截图的批量删除被自动审批拒绝，暂时仍保留。
原始结果与必要截图继续保存在本报告的数据目录；输入可由脚本固定种子重新生成。
窗口工作进程现位于独立 `playground/`，历史测量的源码副本保持原样。

重测实际采用 Immediate，无 DwmFlush，每帧等待 GPU 完成。旧测量采用 FIFO 和
DwmFlush，受显示同步限制，不能作为引擎最高速度。

| 总点数（5 条折线） | GX 平均耗时 | Agg 平均耗时 | GX 完成帧率 | Agg 完成帧率 | 耗时比 |
| --- | --- | --- | --- | --- | --- |
| 100,000 | 6.858 ms | 28.528 ms | 145.82 FPS | 35.05 FPS | 4.16 倍 |
| 1,000,000 | 35.732 ms | 87.208 ms | 27.99 FPS | 11.47 FPS | 2.44 倍 |

| 总点数 | GX 第 95 百分位 | Agg 第 95 百分位 | GX 各轮 FPS | Agg 各轮 FPS |
| --- | --- | --- | --- | --- |
| 100,000 | 11.454 ms | 33.682 ms | 129.33 / 130.31 / 193.57 | 35.63 / 35.53 / 34.04 |
| 1,000,000 | 41.976 ms | 96.207 ms | 27.64 / 27.97 / 28.36 | 11.64 / 11.40 / 11.36 |

保留全部样本，无异常值剔除。十万点 GX 存在轮次波动，百万点未达到 60 FPS。
本场景没有证明几十倍加速。

## 方法与边界

两个真实窗口，1200×800 物理像素，同一浮点数据、颜色、1.5 px 线宽和 Butt/Miter。
连续回放相同平移缩放；每项三轮，每轮预热 12 帧、测量 90 帧，共 270 帧，交替
后端先后顺序。截图在计时之外生成。性能测量由用户明确要求，未运行测试套件。

主指标从父进程发送视图指令，到工作进程完成绘制并回复，包含通信开销。GX 等待
本次 GPU 提交完成；Agg 完成范围设置、完整光栅化、Tk blit 和待处理界面更新。
无主动桌面同步等待，Windows 仍由 DWM 合成。完成 FPS 不等于屏幕扫描 FPS，
未测鼠标硬件到屏幕亮起的延迟；这里回放交互视图变化，未测人工鼠标响应。

GX 工作进程是原生 Rust，使用 FigureFrame/FigureSurface，与 gx-app 相同引擎入口，
未经过 Python 绑定，未计入 gx-app 对象收集开销。Python 父进程负责数据生成、
发送指令和收集结果。Agg 使用官方 Matplotlib 3.11.2 FigureCanvasTkAgg，保留
默认路径简化：path.simplify=True，threshold=0.111111111111，agg.path.chunksize=0。
画布无坐标轴、文字或布局；整个视图每帧变化，未使用背景 blit 复用。
两条路径含各自前端处理，不能解释成孤立光栅化内核的速度比。
抗锯齿算法不同：GX 为 4× MSAA，Agg 为默认抗锯齿。

硬件：i9-12900H；GX 使用 Intel Iris Xe 核显、DX12、驱动 31.0.101.4502。
GX 全部测量帧的点数据上传、CPU 数据点扫描、Buffer 创建计数均为零。

## 百万点瓶颈定位

CPU 通过 Windows GetProcessTimes/GetThreadTimes 的累计执行时间差测量，100%
代表占满一个逻辑核。窗口完成计时与独立 offscreen GPU Timestamp 分开采集。
Timestamp 包含图元处理、光栅化和 MSAA resolve，不包含窗口呈现。

| 画布 | 实际窗口 FPS（两轮） | offscreen GPU 耗时（两轮） | 最忙 CPU 线程 / 单核 |
| --- | --- | --- | --- |
| 1200×800 | 27.63 / 27.16 | 28.021 / 27.887 ms | 0.4% / 0.7% |
| 400×300 | 33.07 / 32.60 | 24.479 / 24.005 ms | 0.9% / 0.4% |
| 1920×1080 | 27.02 / 26.79 | 28.524 / 28.680 ms | 0.4% / 0.7% |

每轮预热 12 帧，窗口测量 120 帧，再单独采集 24 个 GPU Timestamp，前 4 个为
诊断预热。尺寸正反顺序各一轮。原始样本全部保留。

关闭 MSAA 的控制：百万点、1200×800，GPU 耗时降到 19.199 / 19.030 ms，
窗口完成帧率 43.39 / 43.18 FPS。改变输出质量仅用于诊断，未混入正式 GX/Agg 数据。

保持 1200×800 和 4× MSAA、降为十万点，GPU 时间为 2.277 / 1.995 ms；
百万点约 28 ms，说明主要开销随点数增长。该单独诊断的窗口完成帧率为
108.74 / 126.16 FPS，和三轮对比的时段、样本数不同，不替换正式对比结果。

CPU 单核饱和假设与实测不符。瓶颈定位在 GPU 绘制阶段；面积减少八倍，仅减少约
13% GPU 时间，关闭 MSAA 减少约 32%，仍有约 19 ms。因此像素面积与 MSAA 均无法
单独解释大部分耗时。当前逐点几何处理值得优先优化。

源码中 Miter 折线对每点在 segment/join 通道各发出六个虚拟顶点，百万点约产生
1200 万次顶点调用，重复读取相邻点并计算方向和连接形状；此入口没有屏幕尺度简化。
GPU 顶点计算、图元组装、存储读取等具体子阶段尚未用硬件计数器拆分，不能声称
已精确测出每种操作的成本。GPU 完成等待也包含驱动及线程唤醒，不能全算作 shader。

## 复现与证据

[对比控制器](../tools/interactive_agg_compare.py)、[Rust 工作进程](../playground/examples/interactive_perf.rs)、
[CPU/尺寸/Timestamp 诊断](../tools/plotq_interactive_diagnose.py)。

```powershell
$env:CARGO_TARGET_DIR='C:\Windows\Temp\gx-clean-verify-cargo'
cargo build --manifest-path playground/Cargo.toml --example interactive_perf --release --locked --offline
.venv-baseline/Scripts/python.exe tools/interactive_agg_compare.py --gx C:\Windows\Temp\gx-clean-verify-cargo\release\examples\interactive_perf.exe --output C:\Windows\Temp\gx-agg-interactive-new-run --counts 100000 1000000 --batches 3 --warmup 12 --samples 90
```

输出目录须不存在。默认 1200×800、4× MSAA，复现勿设置 GX_BENCH_* 环境变量。
[uncapped 原始结果](agg-interactive-comparison-data/uncapped/results.json) 同目录包含
逐帧 CSV、适配器/Present Mode 日志、截图和该轮实际测量的源码副本。
副本在添加诊断功能前保存，供核对源码 SHA-256，不参与构建；代码预算已保守计入副本。
旧数据独立保存在 [synchronized](agg-interactive-comparison-data/synchronized/results.json)。
输入由固定种子 20261203 生成；JSON 含输入、源码和工作进程二进制 SHA-256。
大块输入、RGBA 和编译输出保留 Windows Temp，不加入仓库。

诊断原始数据：[尺寸/CPU](agg-interactive-comparison-data/diagnostics-size/diagnostics.json)、
[关闭 MSAA](agg-interactive-comparison-data/diagnostics-msaa1/diagnostics.json)、
[十万点控制](agg-interactive-comparison-data/diagnostics-100k/diagnostics.json)。
诊断 GPU Timestamp 属于 offscreen 对照，不能解释成已直接测量 Surface 呈现耗时。

## 进一步定位：拐角成本与密集点处理

用户要求继续查清算法优化空间，新增两组控制。原引擎渲染代码最终保持不变。

### 暂时禁用拐角通道

独立诊断二进制只将 stroke/renderer.rs 的
`if item.join != LineJoin::Round {` 临时改为
`if item.join != LineJoin::Round && false {`，其余保持相同，构建后立即恢复源码。
保留全部百万点和 4× MSAA，1200×800，两轮 GPU 时间为 24.470 / 24.759 ms，
窗口完成帧率为 32.75 / 32.85 FPS。拐角绘制合计只解释约 3～4 ms 的差异；
线段绘制仍很重。不能将每点 12 次顶点调用简单解释为拐角通道占一半耗时。
省略拐角改变画质，该诊断版本不作为正式优化，不替换正常构建。

### 对同一百万点波形保留端点和极值

每条原始曲线有 200,000 个点。将其分成 5000 个等宽 X 区间，每区间 40 个点，
按原顺序保留首点、最低点、最高点、末点（重复索引保留），得到每条 20,000 点，
总共 100,000 点。全部原始数据仍保留。归约在测量前由 NumPy 一次性完成，
这仅验证绘图工作量减少的收益，未接入 Rust 产品实现。

| 数据 | GPU 时间（两轮） | 实际窗口完成 FPS（两轮） |
| --- | --- | --- |
| 原始百万点 | 28.289 / 28.412 ms | 28.09 / 28.22 |
| 同一波形保留端点和极值后 | 2.667 / 2.391 ms | 130.49 / 119.65 |

GPU 时间约减少 91%，实际窗口完成吞吐约提升 4.4 倍。这里输入绘制点数发生变化，
不可混入正式全量 GX/Agg 比较，也不等于当前产品已经获得此提升。
一次性归约包括找极值、索引排序和采样，耗时 22.553 ms（不含文件读写）。
如果每帧从头归约，此成本会抵消很大一部分收益；产品应保留原数据、缓存分级结果，
数据改变时更新，缩放时选择足够精细的结果。缓存、选择成本尚未实现和测量。

固定一个相同视图的两张输出已目视检查，曲线整体形状和波峰波谷相近。
RGB 平均绝对差为 0.141/255，任一色通道差超过 16/255 的像素占全图 0.415%。
原图有色像素中，落在简化图有色区域一像素邻域以外的比例为 0.00202%。
背景占比很高，不能仅依靠全图平均差判断质量；这些指标仅覆盖一个视图，
尚未证明深度缩放、任意折线、透明叠加、拐角和所有极细节都能保持一致。

由此可以更明确地判断：当前 GPU 对远超屏幕可分辨密度的线段仍执行完整绘制，
大量密集线段的工作量是本场景最值得先减少的部分。只优化拐角或关闭 MSAA 收益有限。
GPU 内部细分到顶点指令、三角形组装和局部过绘的占比仍需硬件计数器，现有结果
不支持给这些子项各报一个精确百分比。

复现工具：[密集折线控制实验](../tools/plotq_line_density_probe.py)。
证据：[禁用拐角诊断](agg-interactive-comparison-data/diagnostics-no-join/diagnostics.json)、
[归约方法与画面误差](agg-interactive-comparison-data/diagnostics-density/density.json)、
[原始曲线](agg-interactive-comparison-data/diagnostics-density/full.png)、
[保留端点和极值](agg-interactive-comparison-data/diagnostics-density/reduced.png)。
数据目录保存全部计时与设备日志；大块输入、RGBA 和诊断二进制保留在 Windows Temp。
