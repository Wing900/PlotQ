# GX 交互数学教学内核开发现状报告

> 后续归档更新：M0至M6主体已提交为`5c8ff6a`。本轮重新验证结果与提交边界见[Git归档账本](git-consolidation.md)。下文的dirty、HEAD和封存制品状态保留为报告生成时的历史快照。

日期：2026-12-02。范围：当前本地工作树、已封存的阶段制品与验证记录。文档中沿用的2026-12-04至2026-12-06文件名为计划和实验目录标识，实际执行日期以各报告为准。

## 1 当前结论

**目前已经能够用普通顶层Python编写并运行数学交互教学程序。** 老师可以创建Figure和多个子图，绘制声明域内的曲线、散点、区域、统计图和物理场，接收鼠标与键盘事件，通过官方Setter更新数据和文字，再调用draw_idle请求重绘。三维部分已接通限定的线、圆点与规则曲面。

这条链路已经贯通：Matplotlib对象和回调 → Python适配 → PyO3桥 → Rust资源与帧协调 → GPU绘制 → 真实桌面窗口。用户代码无需手动同步native数据或提交GPU命令。

M0至M5完成了限定二维教学范围的本机验收；M6完成了限定标准mplot3d接入和本机验收。最近的默认线性轴布局优化已经进入本地main，提交为`20cb988333685468be66b3a0eded341396617f5d`。

**主体交付仍包含大量未提交的本地源码，以及本地封存wheel。** 单独的布局优化提交不包含整个M0至M6实现。从Git HEAD单独检出，不能据此认为已经拿到了完整教学引擎版本。尚未完成远程发布、统一安装包交付和跨设备验收。

当前定位：可用于开发与演示的本机教学引擎，具备真实交互能力；全Matplotlib兼容、全设备支持和稳定低延迟发布版仍有后续工作。

## 2 已完成的阶段

| 阶段 | 已完成内容 | 用户可以做什么 | 主要记录 |
|---|---|---|---|
| M0 基线 | 场景、尺寸、DPI、MSAA、输入轨迹与分层计数；完整和十万点压力卡 | 在相同条件下比较更新成本，识别扫描和上传 | [M0场景卡](math-m0-scene-card.md) |
| M1 窗口和交互 | Canvas/Manager、真实Surface、show/close/resize、事件分发、draw_idle合并、timer | 拖点、按键换图、缩放、取消操作、关闭重开窗口 | [M1报告](math-m1-merge.md) |
| M2 几何与微积分 | AxLine、受限Annotation、区域与几何更新、积分教学联动 | 拖动积分上限，曲线、阴影和解析积分读数同步变化 | [M2至M4验收](math-m2-m4-merge.md) |
| M3 概率统计 | hist与ECDF语义、样本重算和view-only更新；复用官方容器 | 重采样、更新直方图/经验分布，组合箱线和误差线 | [M3接口卡](math-m3-api-card.md) |
| M4 物理场 | 动态标量、等值线、Quiver方向与mask、set_UVC、官方streamplot | 更新Z或U/V/C，显示方向、颜色和流线变化 | [M4接口卡](math-m4-api-card.md) |
| M5 基础对数轴 | 正实数semilogx/semilogy/loglog、默认指数刻度、逆变换与交互 | 切换线性/对数坐标、缩放、在对数图上拖点 | [M5验收](math-m5-merge.md) |
| M6 标准三维 | 单Axes3D、Line3D、圆点Path3DCollection、规则plot_surface、相机与窗口 | 旋转螺旋线、缩放三维散点、更新曲面、切换投影 | [M6验收](math-m6-merge.md) |
| 后续布局优化 | 默认独立线性轴在一次draw内复用刻度结果 | 减少重复刻度计算，改善部分交互场景的CPU提交耗时 | [布局合入记录](interactive-layout-integration.md) |

阶段完成仅覆盖接口卡明确列出的参数、更新序列和错误边界。路线中的71个官方绘图入口是排程分母，其中30项计划接入、3项基础对数后置、3项保留已有用法、35项不做专项接入；该表不能转换成整个Matplotlib的完成百分比。

## 3 顶层Python已经能怎样使用

### 3.1 创建和绘制

入口保持Matplotlib的使用方式：选择GX backend，使用plt.subplots、Figure、Axes和官方Artist。二维多子图、GridSpec/mosaic、部分共享轴和twins组合已有能力记录。多子图成立，复杂排版和布局引擎仍有边界。

基础示意如下，具体Artist参数遵循当前支持域：

```python
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend')
from matplotlib import pyplot as plt

fig, (left, right) = plt.subplots(1, 2)
point = left.scatter([1.0], [1.0], color='red')
line, = right.plot([0, 1], [1, 0.5])

def on_press(event):
    if event.inaxes is left and event.xdata is not None:
        point.set_offsets([[event.xdata, event.ydata]])
        line.set_ydata([1, event.xdata ** 2 + event.ydata ** 2])
        fig.canvas.draw_idle()

fig.canvas.mpl_connect('button_press_event', on_press)
plt.show()
```

运行环境须能找到带window功能的GX native扩展。仓库现有示例启动脚本使用封存artifact设置PYTHONPATH，无需向baseline解释器安装或升级依赖。

### 3.2 事件和更新

已打通press/move/release、键盘、scroll、resize和close。用户在回调中用set_data、set_offsets、set_text、set_position、set_UVC等修改官方对象。连续输入通过窗口重绘请求与timer进入现有宿主循环；空闲时无需持续提交。

公开数据以官方Artist及其Setter为权威。GX不要求用户暴露GPU buffer，也不应静默修改用户数组。未调用Setter、未发出失效通知的原地数组修改不在保证范围内。

### 3.3 当前二维绘图范围

| 类别 | 已接通的典型能力 | 主要边界 |
|---|---|---|
| 曲线和线段 | plot、step、stairs、无限线、线段集合、实线/常用虚线、非有限值断段 | 任意Path效果和全部dash参数未覆盖 |
| 点 | scatter、scalar或逐点颜色/大小、cmap/clim、mask、常见Line2D marker | 任意marker及自定义marker transform未覆盖；Line2D marker仅声明的o/s/^/_/竖线等 |
| 面和几何 | fill、fill_between/x、Polygon、受限PathPatch、Circle/Ellipse/Wedge | 一般自交、相交/接触复合环、通用旋转剪切、hatch未全面支持 |
| 标量和网格 | nearest imshow、flat/nearest等pcolormesh、受限pcolor、contour/contourf | Gouraud、可见grid边框、负等值线默认dash等存在拒绝域 |
| 统计 | bar/barh、hist、ECDF、boxplot、errorbar、stem等官方返回对象及其children | 全统计参数和全部容器更新组合未逐项覆盖 |
| 物理场 | arrow、quiver、streamplot与公开数据更新 | QuiverKey、任意投影和effects未覆盖 |
| 轴和文字 | 线性轴、基础正实数对数轴、普通文字、限定指数布局 | 首档字体为DejaVu Sans Regular；通用MathText/TeX、任意字体/粗体及复杂legend排版未承诺 |

精确支持与拒绝列表以[二维能力表](c07-2d-capability-map.md)和各阶段接口卡为准。有效但超出支持域的输入会明确拒绝；不能把一次成功显示外推为该API全部参数兼容。

### 3.4 当前三维绘图范围

支持单Figure、单Axes3D和线性XYZ。Line3D支持有限等长坐标、统一不透明样式与公开Setter；散点支持统一大小和颜色的圆点，depthshade=False；规则曲面支持单色不透明、shade=False、无面边框，并消费官方stride/count选出的面边界。

相机支持elev/azim、roll=0、z为竖轴，以及ortho和默认焦距persp。左键旋转、滚轮缩放、resize和close已接通。

曲面内部使用深度测试；线和点按当前C09契约作为前景叠层。透明曲面排序、跨图元精确遮挡、完整官方pane/grid/tick布局仍在范围外。详见[三维接口卡](math-m6-api-card.md)。

## 4 内核和桥接已经完成的工作

### 4.1 官方对象到GPU帧的职责划分

```text
老师的Python教案
  Figure / Axes / Artist / Getter / Setter / mpl_connect
                         |
Python frontend          |  参数域校验、官方几何提取、失效识别、布局
                         v
PyO3 native bridge          身份、所有权、类型化描述、宿主窗口事件
                         |
Rust engine              v
  model / solve / interaction / text
                         |
  backend 帧协调 --------+-------- render primitives
       |                            Stroke / Fill / Marker / Image / Text / 3D
       v
  shared target / uploads / resident resources
       |
  queue submit --> offscreen 或 Surface --> 桌面窗口
```

这条链路保留官方对象的公开语义，复用既有GPU图元和资源层。NumPy统计、ContourPy提取、Matplotlib流线积分等上游计算仍沿官方实现，当前没有把它们全部迁到shader。

### 4.2 Rust数据模型和求解层

model维护线、Path、显式PointRefs与更新错误；solve维护变换、轴/刻度布局、相机矩阵与散点排序等设备无关计算。interaction已有选择、屏幕索引、编辑提案与motion等原生模块。

原生C10的索引与编辑机制属于独立能力。标准二维当前通过Python callbacks更新Artist，本轮实验确认没有直接调用C10 Editor/ScreenIndex/DepthOrder；不能宣称所有二维交互已经自动获得C10 tiles拾取加速。

### 4.3 GPU渲染和资源生命周期

render按core、primitives、backends拆分。core提供目标契约、内存上传和诊断等底层设施；primitives负责准备和编码具体图元；backends持有帧协调与Queue提交、Surface和读回职责。

已有能力包括驻留坐标与样式资源、独立失效、上传计数、稳定帧复用、按序图元绘制、透明描边覆盖语义、MSAA、clip与显式readback。普通draw不强制等待GPU完成，也不自动读回图像。

最近教学阶段的已验证修复包括：不透明Stroke复用pass，M0场景44→3 passes；兼容Fill按状态和顺序合批，场图1211→48 fill draws；稳定轴装饰复用native模型；文字atlas与实例资源驻留、数字更新复用、采样边界及四向旋转修正。这些数值来自各自冻结场景，不能视为所有图的固定draw/pass数量。

### 4.4 文字和布局

text服务管理字体、metrics、glyph、raster和cache；resident overlay管理GPU文字资源及在途引用。Python MetricsRenderer与axis_layout桥接官方刻度和文字布局，numeric_math提供限定科学计数表达式布局。

本次已提交的优化将精确默认、独立线性轴的_update_ticks调用从典型场景每帧9次降至2次。缓存只存在于一次同步布局事务，异常时恢复；自定义ticker、共享轴和实例override保留普通路径。没有增加跨帧全局缓存。

### 4.5 桌面窗口

WindowLoop/TimerGX连接native WindowHost。窗口和事件循环按需创建；Surface与离屏复用已有renderer资源。已处理初次逻辑尺寸与后续物理resize的区分，Windows150%缩放有真实验证记录。

窗口绘制遇临时Surface不可用或文字队列busy时保留未提交状态并通过既有timer重试；离屏直接draw在容量满时会显式报FrameBusy。该限制仍存在。

## 5 主要目录树

以下树列出当前存在的关键目录和入口，深层实现作选择性展开。**树中有文件表示源码存在，验收和提交状态另见后文。** 完整产品源码树见[源码目录树](gx-kernel-development-source-tree.txt)。

```text
matplotlib-GX/
├── Cargo.toml                         Rust workspace
├── Cargo.lock                         Rust依赖锁定
├── pyproject.toml                     Python依赖与maturin打包配置
├── python/matplotlib_gx/
│   ├── __init__.py
│   ├── _native.pyi                     native接口声明
│   └── frontend/
│       ├── backend.py                  Canvas/Manager和draw入口
│       ├── windowing.py                WindowLoop和TimerGX
│       ├── events.py                   窗口事件到官方Canvas事件
│       ├── semantics.py                支持域校验与二维帧描述
│       ├── metrics.py                  文字metrics与字体校验
│       ├── axis_layout.py              一次draw内刻度布局复用
│       ├── numeric_math.py             限定科学计数文字
│       ├── scales.py                   基础对数变换与输入域
│       ├── errors.py
│       ├── artists/
│       │   ├── line2d.py / linemarker.py
│       │   ├── pathcollection.py       scatter适配
│       │   ├── paths.py / fillbetween.py
│       │   ├── rectangle.py
│       │   ├── axesimage.py / quadmesh.py
│       │   └── annotation.py / arrow.py / quiver.py
│       └── scene3d/
│           ├── lines.py
│           ├── collections.py
│           └── scene.py                三维快照、装配和成功提交发布
├── src-core/
│   ├── gx-python/                      PyO3 bridge
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs / bindings.rs / store.rs
│   │       ├── collections.rs / fills.rs / fills/ / images.rs
│   │       ├── rendering.rs
│   │       ├── render_decorations.rs / render_text.rs
│   │       ├── scene3d.rs
│   │       └── window.rs
│   └── gx-engine/
│       ├── Cargo.toml
│       └── src/
│           ├── lib.rs
│           ├── model/                  身份、数据、版本和显式引用
│           │   ├── line/ / path.rs / point_refs.rs
│           │   └── error.rs
│           ├── interaction/            原生选择、编辑与motion
│           │   ├── selection.rs / screen_index.rs
│           │   └── edit.rs / motion.rs
│           ├── solve/                  设备无关求解
│           │   ├── axes/ / axis/ / transform/
│           │   └── camera3d/ / scatter3d.rs
│           ├── draw/                   clip、frame、order
│           ├── geometry/
│           ├── text/                   字体、metrics、glyph、raster、cache
│           └── render/
│               ├── mod.rs / config.rs
│               ├── core/
│               │   ├── target/
│               │   ├── memory/
│               │   └── diagnostics/
│               ├── primitives/
│               │   ├── stroke/ / fill/ / rect/
│               │   ├── marker/ / image/ / text/
│               │   └── scatter3d/ / mesh3d/
│               ├── backends/
│               │   ├── offscreen/ / surface/ / readback/
│               │   ├── scene/ / scene3d/
│               │   └── figure_surface.rs
│               ├── chart/figure/
│               └── projection3d/
├── examples/
│   ├── interactive_math/               教学场景和控制器
│   │   ├── baseline.py / drag.py
│   │   └── statistics.py / fields.py / logarithmic.py
│   ├── math_integral_window.py
│   ├── math_statistics_window.py / math_fields_window.py
│   ├── math_log_window.py
│   └── math_3d_helix_window.py / math_3d_surface_window.py
├── tools/
│   ├── run_math_example.ps1 / run_math_3d_example.ps1
│   ├── math_window_check.py / math_gallery_window_check.py
│   ├── math_pixel_oracle.py / math_scenes_check.py
│   ├── math_log_reference.py / math_log_window_check.py
│   ├── math_3d_benchmark.py / math_3d_window_check.py
│   └── math_artifact_manifest.py        制品、源码与日志追溯
├── tests/
│   ├── python/                         标准Artist与教学产品契约
│   ├── unit/                           Rust CPU和显式GPU契约
│   └── api/ / baseline/ / fixtures/ / image/ / perf/ / resources/ / upstream/
├── experiments/
│   ├── 2026-12-05-gx-interaction-perf/  静态背景、分层计数、布局候选与窗口实验
│   └── 2026-12-06-gx-layout-revalidation/
├── docs/superpowers/plans/             总纲、模块路线、合入门与实验任务书
├── reports/                           接口卡、验收、风险和manifest
├── output/                            原始日志、数据、PNG、wheel和解包artifact
└── tmp/gradient-descent/
    ├── play.py                         顶层Python梯度下降玩具
    ├── preview.png                     示例预览
    └── stdout.log / stderr.log         本次启动日志
```

## 6 已有验证证据

下表来自不同阶段、不同源码或wheel身份的验收记录。**行与行之间不能直接相加当作当前版本总测试数。** 本次编写报告只核对现有文件和结果，没有重新启动这些测试。

| 批次 | 已有结果 | 结果的适用范围 |
|---|---|---|
| M0至M4 | 最终wheel 133项Python、零skip；native CPU343项，另有显式GPU40项；workspace、最小feature、相关fmt与bridge lint记录 | 对应v20交付及报告中注明继承/重验的原生版本 |
| M5 | Python141项、相关native GPU31项；三入口与官方布局/变换对照；真实对数与M4窗口验证 | 正实数基础对数轴声明域，v5 wheel |
| M6 | 最终产品3D专项9项；camera与managed scene原生契约；两份真实三维窗口；workspace/最小组合与二维保护 | v7的限定三维契约；历史性能异常另保留 |
| 交互性能实验 | 原版和诊断各28,800热帧；24张对应PNG字节一致；标准窗口与独立C10分报 | 静态背景归因与实验诊断，不能替代新产品放行 |
| 布局优化合入 | 当前验证wheel回归141项；34个像素/公开状态场景精确一致；真实窗口3批，720个热输入序号、750条move回执 | 当前M6 native加布局优化；额外同序号回调保留，性能例外在合入记录公开说明 |
| 梯度下降玩具 | 多子图烟测、下降损失断言、切换山谷与更新、PNG检查、真实窗口创建与可见性确认 | tmp应用演示，未做完整自动化鼠标/键盘覆盖 |

M0至M4和M6的core lint记录有37条既有诊断，使用同feature干净基线对照，不能写为全库strict lint通过。独立人员审查尚未完成，本机视觉检查属于执行者自审。

证据入口：

- [M4来源清单](math-m4-final-manifest.json)、[M5来源清单](math-m5-final-manifest.json)、[M6来源清单](math-m6-final-manifest.json)。
- [交互实验逐项审计](../output/interaction-perf-final-audit/results.json)与[实验哈希索引](../output/interaction-perf-final-audit/manifest.json)。
- [布局合入证据](../output/layout-integration-v1/manifest-v2.json)与[实际提交复核](../output/layout-integration-v1/postcommit.json)。

## 7 性能已经改善了什么

### 7.1 已证明的资源复用

控制点移动时，十万静态背景点没有重复准入native或重新上传。控制点本帧native扫描1点、坐标上传8B；背景坐标更新才出现100k扫描和800kB坐标上传。只改背景颜色没有坐标上传。稳定帧的几何、图片矩阵和轴装饰有相应零扫描/零上传证据。

这些结果证明已有驻留与独立失效在测量场景生效。GPU仍需要绘制背景，屏幕覆盖与overdraw成本不会随之消失。

### 7.2 尚在Python发生的工作

静态背景的有限值、mask与样式检查仍随N增长。非空背景的isfinite处理元素数，uniform为2N+18，vector为10N+2；这是调用处理元素累计，包含样式与重复遍历。

控制更新的轻量CPU提交端点中frontend prepare占约93%至94%。该比例描述被测CPU阶段，不能解释成GPU空闲比例。完整PathCollection数据/样式revision契约尚未建立，因此没有用裸数组地址替代版本来强行跨帧缓存。

### 7.3 布局优化的实测收益与例外

默认线性轴的刻度更新已从典型每帧9次降为2次。当前M6基线复测的零背景动态文本场景P95改善约20.38%至28.25%。十万点负载存在原版与候选共同触发的FrameBusy，以及较大批间波动。

本次用户在了解限制后明确授权合入，合入记录保留性能门例外：没有把旧实验的BLOCKED改写为全门通过，也没有宣称十万点尾延迟或FrameBusy已解决。

### 7.4 不能外推的速度结论

M0至M4报告中的完整M0更新P95约9.80ms、十万点压力约11.41ms，属于指定Iris Xe/DX12、尺寸和MSAA条件下的CPU提交端点。完整场图画廊换场P95约163.80ms，明显更重。

M6最终重放1446帧完整提交，螺旋线与规则曲面各热档P95在冻结场景预算内；早期同进程慢批次和超预算记录仍保留，长进程波动根因未完全解释。

普通draw为异步提交，GPU completion、GPU timestamp、present/scanout没有形成整条链路的完整独立测量。已有独立completion诊断不等于屏幕显示时延；不将这些CPU提交耗时换算为稳定显示FPS。

## 8 仍未完成的工作和风险

| 项目 | 当前事实 | 后续需要完成什么 |
|---|---|---|
| 文字队列背压 | atlas允许3个在途submission，非阻塞Poll后仍满则FrameBusy；原版和优化版均有复现 | 在backend调度层继续研究提交节奏、pending状态年龄、release末态与重试契约 |
| 长进程性能 | 同进程多场景存在阶段性慢帧；独立进程对照可改善隔离，未证明根因消失 | 固定长进程场景定位调度/队列/CPU阶段，保留原异常样本 |
| Python大集合扫描 | finite/mask/style仍有随N增长的处理 | 定义可靠revision与失效边界后，再实施可复用缓存 |
| 上游求解成本 | contour/streamplot/统计仍使用官方CPU求解 | 将求解、几何、上传与绘制分开优化，保持官方数值语义 |
| 字体和公式 | 首档DejaVu Sans Regular与限定数值公式 | 扩充字体、字重与MathText支持需专门设计和验收；当前示例按钮用常规字重 |
| 三维显示范围 | 线/点前景叠层、规则单色曲面、单Axes3D | 精确跨图元遮挡、透明、完整坐标轴样式及多三维子图另立范围 |
| 全参数兼容 | 能力表明确列出拒绝域 | 按教学价值逐项扩面，避免把API名称存在当作全部参数支持 |
| 发布和协作 | 主体仍为dirty工作树；本地制品，没有远程发布 | 整理主体提交、完整可重建版本、统一安装包、回滚与发行说明 |
| 平台和审查 | 主要Windows/Intel Iris Xe/DX12；未完成独立人员审查 | 跨GPU/驱动/系统验证和独立代码、视觉审查 |

## 9 当前提交和制品状态

| 层次 | 当前状态 |
|---|---|
| 本地Git HEAD | `20cb988333685468be66b3a0eded341396617f5d`，轴布局模块与合入记录两个文件 |
| 上一基础提交 | `2913d3b`，已有原生渲染能力基线 |
| M0至M6主体源码 | 本地工作树中已实现，仍含tracked修改和untracked新增；另有原有实验内容 |
| M0至M4封存包 | `output/math-engine/release-v20/` |
| M5封存包 | `output/math-m5/release-v5/` |
| M6封存包 | `output/math-m6/release-v7/` |
| 当前布局优化验证包 | `output/layout-revalidation-candidate-v1/`，M6 native加布局模块，正式产品源码已对应应用 |
| 远程与发行 | 本轮未推送远程、未发布到包仓库，现有封存包不因源码提交自动改变 |

二维启动脚本目前仍指向M5封存artifact，三维启动脚本指向M6-v7封存artifact。它们运行各自历史验收版本；本次布局合入不会重写这些wheel。梯度下降脚本显式使用当前源码frontend及已验证native扩展。

本报告附带[状态与源码清单](gx-kernel-development-status-snapshot.json)，记录生成时HEAD、dirty状态、产品源码哈希与关键证据身份。历史验收应以对应阶段manifest的版本为准，不能用当前源码直接替代。

## 10 可直接运行的演示

在仓库根目录运行：

```powershell
# 二维教学示例
./tools/run_math_example.ps1 integral
./tools/run_math_example.ps1 statistics
./tools/run_math_example.ps1 fields
./tools/run_math_example.ps1 log

# 三维示例
./tools/run_math_3d_example.ps1 helix
./tools/run_math_3d_example.ps1 surface

# 当前顶层Python多子图交互玩具
.venv-baseline/Scripts/python.exe tmp/gradient-descent/play.py
```

梯度下降玩具的左图展示等高线、下降路径和下一步方向，右图展示损失历史，下方提供播放、单步、重置、学习率滑块与山谷切换。控制由普通Rectangle、Text、Line2D和Canvas回调实现，GX负责绘制与窗口事件；没有额外UI组件库。

[玩具源码](../tmp/gradient-descent/play.py)和[预览图](../tmp/gradient-descent/preview.png)可直接查看。拖动/点击选择起点，空格播放暂停，右箭头单步，上下键调学习率，C切换山谷，R重置。

## 11 下一步交付顺序

1. 整理M0至M6主体源码提交，核对源码与wheel的完整对应，形成可以独立检出的版本；保留用户原有实验和未相关改动。
2. 固定当前版本的统一启动和打包入口，让用户安装或运行的包明确包含已经提交的优化。
3. 集中处理FrameBusy和长进程尾延迟，验证最终release状态、队列年龄和重试，避免只靠增加容量或隐藏等待改变语义。
4. 完成跨设备测试、独立审查及发行说明，再扩展教学API、字体和三维显示范围。

当前已经具备开发上层教学工具的基础；后续工作需要同时推进交付整理与运行稳定性，才能从本机演示进入可分发产品。
