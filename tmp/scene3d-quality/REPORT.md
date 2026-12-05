# 不透明 3D 场景画质对照 · 2026-12-04

已输出 1920×1080 原图，三个共同视角：正面、侧面、俯视。
主对照为 Matplotlib mplot3d→Agg、WebGL2、PlotQ/wgpu；另附 Canvas、SVG 的
同一三角网格投影绘制。打开 index.html 可切换视角、后端和 400% 原像素放大。
所有实验代码、数据、输出均在 tmp 内，未修改 plotq-core 或 plotq。

## 场景与控制条件

青绿色环面、橙色穿绕细管、深灰球体，共 20,160 个三角形。
三者读取同一个 mesh.bin（float32 XYZ + RGB，stride 24，三角形列表）。
颜色为预先计算的每面 Lambert 明暗，同一三角形三个顶点同色；不启用各后端
自带光照、阴影或材质系统，避免把不同材质参数误判为光栅化差异。
表面的分面感来自这份公共几何和每面颜色，不代表引擎只能平面着色。
橙色管是有体积的三角网格，非普通 Line3D 请求。

统一使用 PlotQ 现有 Camera3dRequest 的正交相机，实际矩阵保存在 cameras.json。
按 1920:1080 调整投影范围，保持物体比例。Matplotlib 仅适配其二维 Axes 视口
映射，使同一投影落到相同像素；检查点的投影误差约 1.1～2.3×10⁻¹³ px。
这是浮点投影坐标核对，不能理解为五个渲染器逐像素输出完全一致。
相机、数据、颜色一致，抗锯齿算法保留各实现差异。

PlotQ：现有 managed Scene3d / Figure 绘制入口，Intel Iris Xe，DX12，4× MSAA，
Depth32Float，Less 深度比较。WebGL2：本机 Edge 158，ANGLE / Iris Xe / D3D11，
实际 4 samples，深度测试 Less，同一裁剪矩阵转换为 GL 深度区间。
不使用 PixiJS，WebGL 直接绘制公共三角形。

Matplotlib：mplot3d 单个 Poly3DCollection，汇总所有物体三角形进行平均深度排序，
不是简单将整个球/圆环按对象一次排序；这减轻了对象级排序的限制。
同时保留面抗锯齿关闭（agg）与开启（agg-aa）两种输出。均无描边、无额外阴影。
Canvas/SVG：投影同一顶点，按平均深度从远到近绘制三角形；采用浏览器默认填色抗锯齿。
它们在本实验中不提供逐像素三维深度缓冲，不能视作完整 3D 引擎。

## 本次观察

- 正常尺寸下，PlotQ 与 WebGL 的颜色、主要前后关系、整体形状非常接近。
  三个视角中，相对 PlotQ 的物体像素并集 RGB 平均差约 0.38～0.43/255。
  这描述相似程度，不能用 PlotQ 作为唯一真值宣布另一方错误。
- Agg 关闭面抗锯齿时，内部填色较干净，轮廓放大后呈现硬台阶。
  开启面抗锯齿后轮廓过渡不同，内部三角接缝纹理更明显；两种版本都可在页面选择。
- Canvas/SVG 的本次投影绘制结果接近，也出现细碎的网格接缝。
- 本场景没有显示出 PlotQ 比 WebGL 明显差的整体画质。上一轮二维细线差异不能直接
  外推到不透明三维表面；同样，本结果不能外推为 PlotQ 已全面超越 Agg。

## 尚未证明的能力

本轮只比较不透明网格、三个静态视角，未测帧率、连续旋转中的稳定性、透明排序、
真实动态光照、材质与阴影。当前原生 Mesh3D 接口仅提供 RGB 不透明网格。
现有 Scene3d 代码把 Line3D / Scatter3D 作为表面之后的前景绘制；本轮将橙色曲线
做成网格细管，因此不证明普通三维折线与表面的深度遮挡已经解决。
对任意相交、透明或极近共面几何的正确性仍需另外设计输入和验证。

页面用共同相机预先输出的 PNG 切换视角，不能当成五个后端同时实时旋转的演示。
400% 放大采用最近邻，原像素直接变成 4×4 方块；概览的缩略图只用于看整体。

## 文件与复现

- prepare.py / mesh.bin / scene.json：公共三角网格、颜色及 SHA-256。
- ../raster-quality/gx/src/bin/scene3d.rs：临时原生 PlotQ 工作进程，复用已有引擎。
- cameras.json：共同相机矩阵；gx-adapter.txt / browser-info.json：实际设备与配置。
- agg.py：真正的 Matplotlib mplot3d / Agg 输出与投影核对。
- browser.html / server.py / capture.py：浏览器输出，独立后台 Edge 配置，不使用登录会话。
- analyze.py / metrics.json：原图转换、概览、400% 裁剪、像素差与文件哈希。

依次运行 prepare.py → 构建并运行原生 scene3d 工作进程 → agg.py → server.py →
capture.py → analyze.py。Python 使用仓库 .venv-baseline。
Rust 构建复用 tmp/raster-quality/gx/Cargo.toml，bin 为 scene3d，目标目录仍在 tmp。
没有运行其他测试套件；本轮三维对照由用户明确要求。
