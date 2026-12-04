# Rust 外壳新增五类原语验收

2026-12-04。范围：路径、矩形、3D 折线、3D 散点、3D 网格，以及这些对象的样式、
公共错误分类和现有窗口流程。用户已明确授权测试与运行，并选择本轮不扩大到完整 Agg 补齐。

结论：**本机指定范围 PASS**。新增外壳验收 4 项、原有回归 38 项，共 42 项通过。
全部 playground 示例和 Python render 绑定编译检查通过。没有性能基准或跨设备验收。

## 实现与补全

- `geometry.rs`：保留式 Path2D/PathUpdate，轴对齐 FigureRect；复用稳定句柄和全局顺序。
- `native3d.rs`：复用 Scene3d、显式相机及原生提交/回滚；数据和样式分别标记变化。
- 五类对象分别提供 `set_path_style`、`set_rect_style`、`set_line3d_style`、
  `set_scatter3d_style`、`set_mesh3d_style`。FillStyle 支持 `new().color(...)`。
- `AppError::kind()` 区分 InvalidInput、InvalidHandle、Unsupported、Backend、Application；
  Display 保留诊断文字，应用仍可通过 AppError::new 创建自身错误。
- Scene::draw 的窗口与离屏入口共享同一组装和提交逻辑，验收读取该路径的真实 GPU 像素。
  没有新增面向用户的 GPU 资源接口或单独的测试渲染实现。
- 路径通过 FigureResources::paths 接入统一帧，路径请求索引、折线请求索引与密集帧槽位
  分离；删除时调用已有 remove_path 释放其缓存。

## 硬件与结果

Windows，Intel Iris Xe Graphics，DX12，驱动 31.0.101.4502，Rgba8Unorm。
主要离屏用例分别运行单采样与 MSAA4；混合段与 DPI 用例运行 MSAA4。

| 用例 | 验证范围 | 结果 |
| --- | --- | --- |
| paths_rectangles_order_clip_updates_and_release | 曲线/折线/矩形混合顺序、颜色/宽度更新、裁剪恢复、路径内容更新、删除、陈旧句柄、清空 | PASS，单采样/MSAA4 |
| native3d_residency_camera_rollback_and_lifecycle | 三类 3D 数据更新、非法网格更新拒绝、样式更新、相机变化、隐藏/恢复、提交前故障回滚、删除与清空 | PASS，单采样/MSAA4 |
| mixed_epochs_clip_styles_resize_and_dpi | 2D/3D 分段及重排序、裁剪、矩形零面积、散点尺寸更新、256×256 / DPI=2 | PASS，MSAA4 |
| cpu_validation_handles_and_atomic_rejection | 非法路径、尺寸、坐标、索引；外画布/已删除句柄；3D Screen 拒绝；公共错误类别 | PASS |
| c07_figure_frame_contract | 原有帧、透明混合、矩形、文字、裁剪与 resize 回归 | 14 PASS |
| gpu_curve_contract | 原有曲线展开、精度、缓存、闭合与失败边界 | 23 PASS，GX_GPU_TESTS=1 |
| m6_scene3d_contract | 原有网格深度、前景、resize、删除和原子失败 | 1 PASS |

上传计数断言：稳定路径不重传命令、不重复展开；稳定矩形不重建实例缓冲；稳定 3D
源几何与相机上传为 0；相机变化只上传相机；3D 折线仅改样式不上传源 XYZ。
路径颜色、宽度和排序变化不重传命令；3D 数据更新有对应几何上传。
这些是指定输入下的真实计数，未扩大为所有容量、缓存或精度边界的零上传承诺。

回滚断言在原生 3D 编码完成后、提交前注入失败：旧画面保留，下一次正常提交显示新颜色。
CPU 对象与 Handle 的删除立即可观察；GPU 缓存通过原有删除和 active 清单清理，
物理资源最终销毁仍受 wgpu 对在途提交的生命周期管理。

## 原生窗口

运行 `playground/examples/primitives.rs`，客户区物理尺寸 1440×1080，逻辑尺寸 960×720。
截图使用按窗口捕获的 PrintWindow，采集线程采用 Per-Monitor DPI Awareness。
已人工检查原始、隐藏和清空截图，避免桌面遮挡或 DPI 虚拟化造成错误证据。

- 初始画面包含路径、矩形、网格、3D 折线和 3D 散点。
- 两张动画截图有 3817 个像素变化；可见线与散点持续更新。
- 通过窗口键盘消息 D 隐藏网格：网格原色像素从 11015 降为 0，线和散点保留。
- 通过窗口键盘消息 C 清空：非白色像素为 0，进程继续响应。
- 关闭窗口后退出码 0，stderr 为空；脚本只清理自己启动的进程。

![实际窗口](../docs/plotq-app-primitives.png)

原始截图、日志与像素统计位于本机 `output/primitives-acceptance/`。
可复现脚本：[verify-plotq-primitives-window.ps1](../tools/verify-plotq-primitives-window.ps1)。

## 复现

```powershell
cargo test -p gx-app --lib --locked --offline -- --test-threads=1 --nocapture
cargo test -p matplotlib-gx-core --features gpu-marker,gpu-fill,gpu-image,text,test-hooks --test c07_figure_frame_contract --test m6_scene3d_contract --locked --offline -- --test-threads=1
$env:GX_GPU_TESTS='1'
cargo test -p matplotlib-gx-core --features gpu-marker,gpu-fill,gpu-image,text,test-hooks --test gpu_curve_contract --locked --offline -- --test-threads=1 --nocapture
cargo check -p matplotlib-gx-python --features render --locked --offline
cargo check --manifest-path playground/Cargo.toml --examples --locked --offline
cargo build --manifest-path playground/Cargo.toml --example primitives --locked --offline
./tools/verify-plotq-primitives-window.ps1
```

曲线测试的设备分支有 GX_GPU_TESTS 开关；本轮已显式设置为 1，并在最终日志中确认
`gx-gpu-tests=on` 与真实设备信息。未设置开关的早期运行不作为设备验收证据。

## 预算与边界

外壳及其验收 Rust 2726 行，playground Rust 1827 行，既有跨目录适配 45 行，
历史副本继续保守计入 260 行，本轮引擎适配按新增物理行计入 44 行。
**合计 4902 行，剩余 98 行**；未通过移动通用职责或压行规避上限。

保留 v0.1 的支持边界：路径描边不支持虚线；3D 需要显式相机，仅 World；折线为
不透明实线，网格为不透明统一色；网格在同一段内共享深度，线与散点为前景。
不同裁剪或二维对象会分隔 3D 深度段。多视图、透明 3D、完整 Agg 缺口及性能普遍优势
均未纳入本次完成结论。视频导出仍处于讨论阶段，没有新增实现。
