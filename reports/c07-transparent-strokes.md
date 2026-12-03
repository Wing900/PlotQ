> 颜色约定已更新：当前 Figure 与 Agg 一样在编码颜色上混合，见 [本次对齐结果](agg-color-alignment.md)。下文线性混色数值属于历史版本，不能用作当前预期。

# C07 标准透明 Stroke 交付

**COMMON_2D_ALPHA_STROKES_PASS；整体 C07 与全部二维保持 OPEN。** 本批接通已支持标准二维 Artist 的 Stroke alpha，与旧曲线／网格／二维目录使用同一交付 wheel 回归。通用 Marker／half fill 留给下一批。

## 用户结果

```python
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend')
from matplotlib import pyplot as plt
fig, ax = plt.subplots()
ax.plot([.1, .9, .1], [.5, .5, .5], color='red', alpha=.5,
        linewidth=15, solid_capstyle='round')
fig.canvas.draw()                  # 不读回，不等待 GPU completion
rgba = fig.canvas.buffer_rgba()    # 显式独立 RGBA 读回
plt.close(fig)
```

- 标准 `plot` 实线／现有 dash、RGBA 内嵌 alpha、`set_alpha` override 与恢复、0／1 边界、style／view／DPI／remove／close 已通过实际像素与驻留测试。
- Polygon、LineCollection 逐 Path 颜色／alpha、fill_between 实线边框以及 Circle retained coded outline 已有专门正例。现有曲线／Path／容器复用同一 Stroke 接口；不外推全部图种的所有参数矩阵。
- `fill_between(facecolor='none')` 官方返回空 facecolors；新增透明 face 表示，边框仍绘制。多 facecolors、dash collection、hatch/effects 等原拒绝边界保留。
- 标准 API、Artist 与 Setter 保留；没有公开新 plotting API、全局 monkeypatch、Python 用户点／像素循环或产品 Agg fallback。

## 原生执行与颜色契约

复用 `prepare_frame_experimental`、resident Line buffers、DepthStages 与 shared FrameUploads。每个 Stroke slot／Path（含断段）在自己的 depth clear 中，以 `Depth32Float/Less/write` 对每 sample 去重：同一路径折返、segment／join／cap 重叠最多混合一次；不同 slot 分别 Source-over。Collection 中不同官方 Path 仍独立混合，保留 Path 次序。面与边框作为独立 primitive 按 painter order 混合。

Figure 使用现有 `Rgba8UnormSrgb` attachment，新增 `fs_linear`／`fs_dash_linear` 输出 linear-premultiplied RGBA；sRGB target 在 store 时编码。红色 alpha=.5 叠白约 `[255,188,188]`，两条独立红线叠加约 `[255,137,137]`。此契约与 Agg encoded-space 数值有区别，未宣称逐像素 Agg 保真。

旧 experimental `Rgba8Unorm` target 继续选择原 encoded fragment，6 项原本 ignored 的真实 depth GPU 用例显式运行通过。普通 opaque Line 编码器对 experimental plan 的拒绝 guard 保留，未将其切换为普通 per-slot 混合。

Figure 有 alpha Stroke 时，每个 Stroke 使用独立 depth pass，连续非 Stroke primitive 共用 depthless pass；**所有 Stroke，包括该 Figure 中的 opaque Stroke，走上述去重 pass**。中间颜色 Load/Store 保留原 MSAA samples，末 pass 才 resolve。空 Figure 仍 clear 一次，纯 opaque Figure 保留原单 pass 快路；同一个 encoder／upload transaction、一次 submit。新诊断 `render_passes` 如实计数。GPU 状态 draw-time lazy 创建，resize 丢弃 target-dependent depth，close 随 renderer 释放。

## 红绿、回滚与自审

- 旧 sealed grid wheel：扩展后的 **6/6 方法真实红灯**；原生两项 sample1/4 方法先得到 `UnsupportedTransparency`。
- 新目录精确验证 6 个 class.method，拒绝 skip、缺方法、baseline inventory 变化；包含透明自折返、不同 Artist 叠加、dash、curve、原生 RenderPath 非法样式原子性、Fill/Image/Marker/Text 混排／裁剪、style-only 驻留和生命周期。
- 原生测试在 sample1/4 下验证三 pass 的 Rect→Stroke→Text、depth clear／MSAA 保留、clip；prefix prepare 后发生 precision 错误保留旧像素，恢复帧字节一致。
- 两个旧综合方法保留原方法名／分母／旧像素和恢复断言，将过时的 alpha 拒绝 fixture 替为仍拒绝的 gapcolor／hatch。曲线 native boundary 用 alpha=1.5 检查非法范围，新增目录正向覆盖 .5。
- 开发中保留的失败记录：首次 native 混排取点落进 glyph，修正取点到基线下的同一 Stroke；首次产品绿灯遇到 empty facecolors，新增官方空面语义；CPU filter 初次 0 项，正确命令实际 10 项；collection ABI 首次缺 artifact 环境变量，补齐后实际 15 项。这些旧失败日志保留，不计入最终 PASS。
- `cargo fmt --all` 的范围外变化已仅按已知干净起点恢复；最终 scoped fmt check 通过，两个无关 untracked 目录保留。

## 最终验收

源码 **6c1474d + dirty**，非 clean-source；既有 build/baseline venv、locked/offline、所有 cargo `CARGO_INCREMENTAL=0`，没有安装／下载／升级。最终 wheel：

- `output/c07-alpha/wheels-final/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl`
- `output/c07-alpha/wheels-render-final/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl`

每个包的 **16 个 .py/.pyi bytes 与当前源码逐一相等**，native bytes 与隔离 extraction 相等。hash／源码快照见 `c07-data/alpha-source-artifact-ledger.json`。

| 最终门 | 实际结果 |
|---|---|
| alpha，scatter wheel／独立 render wheel | 6／6 PASS，0 skip |
| 同 scatter wheel 曲线／grid／综合二维／drawing | 9／9／16／36 PASS |
| scatter／bar／fill_between | 9／9／8 PASS |
| imshow／owned image ABI／collection ABI／binding | 12／7／15／36 PASS |
| 独立 render 原综合二维 | 16 PASS，无 marker omission |
| 原生 Figure／Image／Fill／Marker GPU | 14／7／4／6，共31 PASS，0 skip |
| 旧 encoded depth | 默认 capability1 PASS；显式 ignored hardware6 PASS |
| coded Path CPU | 正确 filter 10 PASS |
| workspace all-features/all-targets、minimal gpu+text | PASS；workspace 既有 warnings 未冒充零 warning |
| touched Rust fmt、bridge `clippy --no-deps -D warnings` | PASS |
| 完整 core strict lint | **FAIL34**；同 feature clean HEAD control 也是34，message/path multiset 完全一致，见 `alpha-core-lint-control.json`；不报全库 lint 绿 |

`tools/c07_alpha_check.py` 提供真实 wheel 精确目录复现。原始日志保存在 `output/c07-alpha/`；精选 `reports/c07-data/alpha-*` 归档仅规范行尾空白／末尾空行及 LF，不改原始日志；hash 映射见 `alpha-final-evidence.json`。

## 图册与明确欠账

`examples/c07_alpha.py` → `output/c07-alpha/example-final/index.html`：六格1296×864；更新 **75417 changed channel bytes**；stable 与 alpha／边框改色 source delta 均 `[0,0,0,0]`，四 session closed=True。实际 Edge 打开 first／updated 图册，模型没有可用图像附件，**未宣称肉眼验收通过**。仅 native execution/self-review，无独立 reviewer 接口。

**alpha 图册实际186 render passes、1 submit／1 command buffer。** 复用 per-stroke depth 路线优先保障当前混排与透明去重，pass-count／合批性能尚未优化。没有吞吐／帧率达标声明，submit 也不等于 completion／scanout。

任意 marker／half fill、一般 transform、crossing/self-intersecting 面、dash collections／任意 dash ABI、Gouraud／QuadMesh edges／snap=None、更多 imshow／字体／非线性轴／layout／Legend／Colorbar 参数域，以及 OOM/device-loss／百万数据压力与整体保真／性能仍开放；GUI／savefig／3D／交互独立验收。
