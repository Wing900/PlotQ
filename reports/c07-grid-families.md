# C07：标准 pcolor / pcolormesh

**COMMON_2D_GRID_FAMILIES_PASS**。追加到常用二维与曲线批次；全部二维参数兼容、性能和整体 C07 仍 OPEN。

## 用户可见结果

- 标准 `Axes.pcolormesh()` 返回 exact QuadMesh：flat、nearest、auto；nearest/auto 使用官方已经展开的边界坐标。
- 官方 ScalarMappable 处理 scalar/RGB(A)、cmap/clim、set_array、mask/bad colors；面 alpha 沿用既有 linear-light blend。网格 C 的 masked 值变为官方透明 facecolor。
- 标准 `Axes.pcolor()` 返回 exact PolyQuadMesh，直接使用官方过滤后的 Paths 与 facecolors；C mask 或 X/Y mask 改变时，官方负责重建 polys。支持现有 opaque solid 边框。
- 支持非矩形/凹四边形、rectangular clip、与 Line2D/marker 混排、reverse/DPI、remove/clear/close、错误后原 pixels 和 retry。普通 draw 无新增 readback/wait。
- `examples/c07_grids.py` 实际生成六格 1296×864 的 first/updated PNG 与 `output/c07-grids/example-sealed/index.html`。这是显式 RGBA 输出，未实现 GUI/savefig。

## 路线及真实红绿

`RenderGrid` 是 private native bulk binding；保留源 f64(H,W,2) 和每 cell authored facecolor。一个标准 QuadMesh 对应一个 FillSession collection，其 handles/cell meshes 全在 Rust 构建、按官方 cell 次序进入既有 unified Figure transaction。没有 Python cell/vertex 循环、没有新 renderer 或用户手动 sync API。

每 cell 一个 Fill handle/draw，复用当前 Fill renderer/shared uploads；**没有 one-draw／吞吐达标声明**。无任意 cell/point 数帽；保留整数、真实 device buffer/storage、分配和精度限制。既有 mesh/Earcut 分配的全面可恢复 OOM 仍开放。

源 admission 为 16HW bytes，颜色不计入 source bytes。stable/color 更新不接收坐标、不替换 mesh；snap view/DPI 改变时由 Rust 原始坐标重建。close 丢弃 owned source/color Vec，释放本 collection 的 mesh handles。

native authority 自审新增真实红绿：原 wheel 允许 legacy uniform setter 修改 bulk grid ID；封存版本以独立 bulk registry 在任何 mutation 前拒绝 legacy set_paths/set_color（包括白色 no-op），错误 revision/foreign-owner 也拒绝。保留 before/after info/stats 断言；正常 uniform Fill 与 coded Path 旧入口回归通过。

两处验收发现的边界均按官方实现修复：

1. 官方 `colorizer.py::set_array` 替换 `_A`，不保证置 artist.stale；适配器同时追踪官方 array identity，避免 setter 后保留旧颜色。没有 monkeypatch。
2. `path_converters.h::PathSnapper` 使用 top-left display 和 `floor(v+0.5)`；默认无边界 stroke 时 snap offset=0。Rust 按同样 tie 规则对齐后反变换到 data space。包含 x=48.5 与 bottom-y=49.5 的实际像素断言，覆盖 Y flip；未使用 ties-to-even 替代官方位置规则。

另外，官方部分坐标为 mask 全 False 的 MaskedArray：前端检查真实 mask 后批量 canonicalize；拒绝实际 masked QuadMesh 坐标，pcolor 的 mask 交给官方 polys。native low-level ABI 仍要求 unmasked ndarray。半透明蓝叠白的187通道值沿用项目 linear-light blend；最初127的错误预期已修正并保留原始失败日志。

## 验收与证据

构建源：**3320c92 + dirty**，不声称 clean-source。locked/offline、CARGO_INCREMENTAL=0、既有 build/baseline venv，无安装／下载／升级。两个 fresh wheel 的 package .py/.pyi bytes 均与源码核对；完整 wheel/native/source hashes 见 `reports/c07-data/grid-source-artifact-ledger.json`。

同封存 sealed scatter wheel：

| 目录 | 实际方法数 | 结果 |
|---|---:|---|
| 新标准 grid | 6 product +3 native boundary =9 | PASS，0 skip，exact class.method |
| 曲线／compound／contour | 9 | PASS |
| 原综合2D | 16 | PASS |
| 原 drawing | 36 | PASS |
| scatter / bar / fill_between | 9 /9 /8 | PASS |
| imshow / owned image ABI | 12 /7 | PASS |
| collection ABI / binding | 15 /36 | PASS |

独立 render wheel：grid9 与综合2D16 PASS，无 marker omission。原生 Figure12＋Image7＋Fill4＋Marker6＝29 GPU PASS，Path CPU10 PASS。workspace all-features/all-targets check PASS，render bridge scoped strict lint PASS。core combined-feature strict lib lint 仍 FAIL34；本批未改 core 文件，无 same-feature HEAD control，不报全库 lint 绿。

图册实测：stable source delta `[0,0,0,0]`，Fill geometry/params0；颜色/RGBA/cmap 更新 source delta仍 `[0,0,0,0]`、Fill geometry0、params55644 bytes；**1205127 changed channel bytes**；1 submit /1 command buffer、1161 Fill draws，四 session closed=True。submit 不等于 GPU completion/scanout。

原始日志保持 `output/c07-grids/` 不改。精选归档 `reports/c07-data/grid-*` 仅规范尾空白和末尾空行；baseline inventory 与前批一致。Edge 实际打开图册，模型无法显示图像附件，**没有肉眼验收声明**。仅 native execution/self-review，无独立 reviewer 接口。

## 仍开放

- Gouraud 顶点插值；QuadMesh visible edges（可用 pcolor 的已验收边框）；手动 `snap=None` auto 策略明确拒绝，标准 snap=True/False 可用。
- Artist 旋转/剪切、per-cell transforms/offsets、hatch/effects/rasterized，以及全面退化/跨界/百万 cell/OOM/device-loss 性能矩阵。当前要求有限 simple cells，snap 后发生真正自交也会明确拒绝。
- filled Artist 的 AA=False 仍使用 target MSAA，逐 Artist AA 开关／exact Agg 边界保真未完成。linear-light alpha 与 Agg encoded-space 数值不混为相同保真契约。
- 其他二维剩余项：任意 marker/half fill、透明用户 stroke、dash collections/任意 dash 长度、通用相交／自交面、旋转 Patch、复杂 legend/colorbar、非线性轴。3D、输出／窗口／交互继续独立开放。
