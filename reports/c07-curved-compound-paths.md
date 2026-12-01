# C07：标准曲线 Patch、复合孔洞与 contour

状态：**CURVED_NONCROSSING_2D_PATH_FAMILIES_PASS**。全部二维与整体 C07 仍 OPEN；本报告追加到原常用二维交付，不改变剩余项目的分母。

## 用户现在可用

保持官方 Figure/Axes/Artist/Setter：`pie` 的 Wedge／标签返回值、Wedge 扇区与完整圆环、轴对齐 Ellipse/Circle、PathPatch 的 CURVE3/CURVE4、互不相交/接触的 compound Path（nonzero winding 孔洞、岛、多区域），以及 exact QuadContourSet 的 `contour` / `contourf`。官方 ScalarMappable 负责 cmap/clim，Path 次序、颜色循环、布局和 aspect 保持官方来源。现有 `render` feature 即可；`scatter` alias 另构建验证。

例图：`examples/c07_curves.py`；运行输出 `output/c07-curved-paths/example-final/index.html`。六格 1296×864、首次／更新 PNG，来自显式 RGBA 读回。普通 draw 没有额外 readback/wait；PNG 输出不代表 savefig/GUI 实现。

## 实现与真实修复

- core `fill/path.rs` 验证并持有官方 codes；忽略 CLOSEPOLY dummy、STOP 终止，拒绝不完整二/三次命令与非有限真实控制点。Rust de Casteljau 细分，以显示空间控制凸包到线段距离 <=0.1px 为曲线预算；另保留既有 primitive 编码精度预算。没有任意深度／点数帽；无法继续 f64 细分时显式 precision failure。
- `FillMesh::compound` 校验 simple rings，按 containment/nonzero winding 划分外环和孔洞，复用既有 Earcut holes。仍为 cold-path O(N²) 校验；没有自交拆分或性能达标声明。
- private native `RenderPath` 绑定既有 FillSession/LineSession authority，控制点留在 Rust。Fill 与 opaque outline 复用细分结果；Python不逐点重建曲线，也没有 Rust→NumPy→Rust 的边框点往返。Python循环单位仍为官方 Path。
- stable/style/pan/reverse 不重复接收源数组；放大 physical scale 时从 Rust 原始控制点重建。FillSession 对 coded source 统计 `16N + code bytes`；LineSession 的 derived-outline admission 是另一类计数。隐藏边框期间放大后再显示，有 warm=cold 精确像素回归。
- 真实红绿：官方 contour 在相邻源顶点差一个 ULP 时，原 polygon 检查先减首点导致两个 local f64 点重合，误报自交。相交检查改用源坐标边，orientation 内部取差；新增专用 CPU 回归。三角化仍使用局部坐标，GPU 精度检查保留。
- 原二维拒绝 fixture 曾用 unit_circle；新支持域接通后改为真实自交面，保持原方法、old-pixels 与 retry 断言，未缩减旧目录。

## 验收

最终 source precommit：`454f3e6 + dirty`；非 clean-source 构建。所有 cargo 使用 `CARGO_INCREMENTAL=0`，locked/offline，既有 venv；没有安装、下载或升级 baseline。

- 新 mandatory exact catalog：**9 方法 PASS，0 skip**（5标准产品＋4 owned/style/生命周期边界）；工具 `python -m tools.c07_curves_check --wheel ... --output ...` 检查完整 class.method identity。
- 同最终 wheel：旧二维16、drawing36、scatter9、bar9、imshow12＋owned image7、fill_between8、collection ABI15、binding36。
- 独立 render-only wheel：新增9、原综合二维16，无 optional marker omission。
- 原生 Figure12＋Image7＋Fill4＋Marker6＝**29 GPU PASS**；coded path CPU **10 PASS**。早期一次带 unit filter 的混合命令只执行CPU10、其GPU0项，未计入GPU通过数；随后独立无filter重跑29。
- workspace all-features/all-targets check PASS；bridge scoped render strict lint PASS。combined core strict lib lint **仍 FAIL34**，诊断均在本次未修改文件；没有 same-feature HEAD control，不能报全库 lint 通过。
- 图册 stable source admission 四项 delta `[0,0,0,0]`；Fill geometry/params 0，Marker/Image upload0；更新 **442090 changed channel bytes**、1 submit /1 command buffer；四 session closed=True。submit 不等于 GPU completion/scanout。
- wheel SHA256 `73e3918fba2192740fe8afbb983a7c5407704a7016138dccb07495b3ae64b56e`；native SHA256 `91ccc24f8b631e678c39473ef35ad2e23aaf0c683cc4d8ead2c160b25a228c92`。fresh wheel unpack 与源码包文件 bytes 独立比较；baseline inventories 保持一致，详见归档 evidence。

原始日志：`output/c07-curved-paths/`，保持不改。精选归档：`reports/c07-data/curves-*`，文本仅规范行尾空白／末尾空行。Edge 实际打开；模型无法显示图像附件，**无肉眼验收声明**。仅 native 执行与 self-review，无独立 reviewer 接口。

## 明确边界

- 当前 affine ranges 要求 independent x/y scale；旋转/剪切 Ellipse 或一般 Artist transform 未接通。曲线路径有展平误差预算，尚无广泛 Agg 像素保真对照。
- 环可嵌套、顺序可置换；自交、相交/接触的 rings 不支持。零面积等退化曲线域尚无完整保证。一般 fill_between/Polygon 旧 simple 路线保持旧契约。
- 面 alpha 复用既有 Fill；可见用户 stroke 仍要求 opaque/solid。Contour 的 dashed（含负层级默认 dash）明确拒绝，可使用官方 `linestyles='solid'`。最多16 dash intervals 的旧 shader ABI 未改变。
- contourf 默认 filled AA=False 目前仍使用后端固定 target MSAA coverage；逐 Artist AA 开关、exact 边界保真未完成。其他 collection 的 AA=False 仍显式拒绝。
- pcolor/pcolormesh、任意 marker/half fill、透明用户 stroke、复杂 legend/colorbar、非线性 Axes、3D 与输出/窗口/交互继续开放。large-count/OOM/device-loss/saturation 与全面性能仍开放，保留既有 Earcut/mesh allocator 的边界，未宣称所有分配均可恢复。
