# M1 标准窗口桥：运行验收通过

父提交 `2913d3bcfec6b839013a9ebd285bf466a691d434`，工作树含用户原有未跟踪计划、marker 验证与 text 实验；未暂存、未合入。

## 声明域与行为

Windows / DX12，opaque Figure，既有 C07 Artist 声明域，4×MSAA。
`window` feature 复用已锁定的 winit 0.30.12，隐式包含 render；无 window feature 的离屏调用保留。
普通 `plt.show/close`、resize、Canvas 鼠标键盘事件、Timer、draw_idle 为本批接入范围。
`examples/math_integral_window.py` 给出单写入者拖动与积分联动场景。GUI 导出、工具栏和完整快捷键矩阵不在本批声明域。

## 责任与事务

- Python Artist / Setter 掌管数据；示例 callback 是编辑权威。事件同步派发，未另建 native 编辑提交路径。
- `windowing.py` 管宿主、Timer 和窗口登记；`events.py` 做物理像素→Matplotlib 事件。Winit 在 host callback 内同步绘制，避免延迟 RedrawRequested。
- PyO3 WindowHost / NativeWindow 只持有宿主资源；FigureRenderer 持 Surface 和 session 引用。模型无 Python、窗口依赖。
- `FigureSurface` 位于 render/backends；复用 OffscreenRenderer 的 Figure transaction，在同一 encoder 末尾编码现有 DepthPresent，单次 Queue Submit 后 present。图元间依赖无变化。
- Renderer 保留 instance/adapter，用同一设备接 Surface；resolved texture 增加 TEXTURE_BINDING。resize 重绑定 resolve view。普通 draw 无 readback/wait。
- 未取得 swapchain texture 时不提交；回执 `submitted=false`，Python 不清 stale。窗口输出比离屏增加一个 fullscreen pass，已计入 render_passes。
- 离屏仍无需创建 WindowHost；窗口延迟到 show 创建。close 丢 Surface/window 引用，Canvas 既有 adapter/session 清理保留。

## 验证回执

用户已明确授权完成 M4 所需测试。release wheel v20，CPython3.12/win_amd64，`--release --features window --locked --offline`；完整来源见最终 manifest。

- `output/math-engine/window-v20/results.json`：真实 Win32 press/move/release 将上限最终置于1.5010752688172049；Escape取消后迟到release保持恢复值；resize为1200×900物理像素、DPR1.5；100次draw_idle只提交1帧；250ms空闲无新增提交；close_event恰好1次。
- 关闭首窗后重新打开两个独立窗口，分别首绘、不同窗口ID；关闭其一后另一窗继续draw成功。
- 产品普通draw累计readback为0；测试随后显式屏幕截图与GPU读回用于Surface呈现对照。截图与数值见同目录，执行者进行视觉自审。
- 全workspace/all-features/all-targets检查通过；default、gpu、gpu+depth、gpu-text、gpu-text+depth、gpu+text+depth六组最小编译通过；bridge `clippy --no-deps -- -D warnings`通过。日志见output/math-engine中workspace-check-v18、minimal-features-v18、clippy-bridge-v18。v20在修复首次show的logical/physical尺寸后再次通过workspace与bridge检查，见workspace-check-v20.log和clippy-bridge-v20.log。首次show保持Figure英寸，窗口resize仍按物理像素；真实画廊新增12×7.2inch不变断言，1800×1080截图已视觉复验。
- v6窗口测试最初未置前景导致OS输入未命中；v12多窗测试最初借已关闭Canvas泵事件导致未首绘。这两次测试工具问题已修复，失败原始记录保留，未冒充产品通过。

官方依据为本地Matplotlib3.11.2 backend_bases.py/figure.py，winit0.30.12同步RedrawRequested约束，及仓库wgpu30 Surface接口。

## 异常路径与限制

暂不可用的swapchain或驻留文字在途满额返回未提交，保留stale并延迟重试；正常draw没有GPU wait/readback。异常回调沿Python路径传播。GPU完成、present/scanout耗时为NOT_MEASURED，普通draw CPU时间不能解释为输入到屏幕延迟。只验本机Windows/DX12；其他OS/设备未验。完整GUI工具栏、导出与平台快捷键矩阵不在M1声明域。

## 解耦、自审与回滚

WindowHost仅在gx-python；Surface/submit/present在render/backends；model/interaction不依赖Python或窗口，离屏构造不创建宿主。图元无跨图元直接依赖。已由执行者审查代码、像素与真实设备回执；无独立人员审查，不宣称独立审查通过。

M1运行门通过；整批合入决定以M2–M4最终报告及性能停线解除记录为准。工作树尚未提交。回滚按最终source manifest恢复父提交中的tracked文件并删除本批新增文件，保留用户原有计划、marker验证与text实验；禁止全树clean/reset。
