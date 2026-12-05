# 五种二维绘制输出的画质实验

已完成：五种后端，每种四个亚像素位置，共 20 张 1920×1080 原图；
六类局部 400% 最近邻放大图；可切换后端、同步滚动的 index.html 对照页。
所有内容只在 tmp/raster-quality，内核没有修改，也没有运行其他测试套件。

## 本次观察

- Agg 的细斜线、曲线灰度过渡更连续。PlotQ 和 PixiJS/WebGL2 在 400% 下呈现更明显的
  明暗台阶；两者均为本机核显上的 4× MSAA。这是现有实现与配置的表现。
- Canvas 与 SVG 的几何结果非常接近；完成字体、空白保留和灰度抗锯齿控制后，
  文本区域与 Canvas 逐像素一致。因此不能把所有 Web 绘制器归为一种画质。
- 在这份 0.5 px 水平细线样本中，Agg/PlotQ/PixiJS 的四个纵向位置的等效覆盖宽度约
  0.502 px；Canvas/SVG 为约 0.377～0.503 px，有些位置更淡。不能据此宣布某一种
  在所有图形上都更好。
- 四个水平偏移的曲线区域总墨量变化范围：Agg 0.0056%，Canvas 0.3446%，
  SVG 0.3441%，PixiJS 0.3274%，PlotQ 0.3898%。这是区域平均指标，无法单独证明
  局部闪烁或连续动画体验。密集曲线的对应变化见 metrics.json。
- 数学区采用普通 Unicode 数学符号和希腊字母，未调用 MathText、TeX 或 MathJax；
  本轮不评价完整公式的分式、上下标布局和字体选择能力。

## 控制条件

统一 scene.json，画布 1920×1080，DPR=1，sRGB 白底，相同颜色、坐标和数据。
同一 DejaVu Sans 文件（font.json 记录 SHA-256），字号按物理像素；0.5/1/1.5 px
线宽，Butt cap，Miter join，miter limit 4，虚线 7/4 px。Agg DPI=72，关闭 snap
及路径简化。圆弧使用同一组圆弧近似 cubic 控制点；各后端各自展开 Bézier。
PlotQ 使用原生 GPU 曲线接口，默认 0.25 px 展开容差；没有用 Python 替 PlotQ 求曲线。
所有形状只做水平 0/0.25/0.5/0.75 px 偏移；水平细线另外包括四个 Y 亚像素位置。

后端：Matplotlib Agg 3.11.2；Edge 158.0.4370.45 Canvas 2D / SVG DOM；
PixiJS 8.14.0，强制 WebGL2，实际 ANGLE Intel Iris Xe / D3D11，4 samples；
PlotQ 原生 Rust/wgpu，Intel Iris Xe / DX12，4× MSAA，常驻文字渲染。
浏览器配置见 browser-metadata.json，SVG 字体验证见 svg-dom-phase*.json。

WebGL 自身没有字体排版器；本例明确采用 Canvas 生成的透明文字贴图，再由
WebGL 合成，因此 WebGL 的文字结果不能作为独立文字光栅化方案的证据。
SVG 使用直接 DOM 截图；主比较关闭 LCD 文字抗锯齿，与其他 RGBA 灰度输出对齐。
默认 LCD 截图以及最初 SVG-as-image 的诊断图另行保存，不混入主比较。
SVG 文字显式保留空格，避免 XML 默认空白折叠改变原始文本。
32 px 字体验证中，Canvas 与 SVG 的相同文本宽度均为 273.625 px。

## 数据的解释边界

400% 图来自原始 PNG 的最近邻放大，没有在更大画布重绘，也没有平滑插值。
metrics.json 保存指定 ROI、像素差、薄线覆盖宽度、四个偏移的墨量及文件哈希。
与 Agg 的像素差描述实现差异，不能直接当作质量分数。
另有 4× 分辨率 Agg 降采样的辅助参考；它仍来自 Agg，有方法偏向，不能当独立真值。
当前结果没有用硬件计数器拆分抗锯齿与曲线展开对画质的各自贡献。
本轮没有修改任何后端算法，不代表 GPU 或浏览器技术的理论画质上限。

## 文件与复现

- index.html：双栏原图、同步滚动、100%/400%、后端和亚像素偏移选择。
- compare-*-400.png：五列依次为 Agg / Canvas / SVG / PixiJS-WebGL / PlotQ。
- scene.json / font.json / pixi-source.json：输入、字体与第三方库来源。
- prepare.py：公共场景、Agg 输出；browser.html：Canvas 与 PixiJS/WebGL 输出。
- svg-capture.html / capture_svg.py：共享字体的直接 SVG DOM 截图。
- gx/：仅用于本实验的独立原生绘制程序；analyze.py：原图转换与指标、对照页生成。
- server.py：127.0.0.1:8741 的本地文件服务与图像收集，不向外部服务上传实验结果。

运行顺序：prepare.py → server.py → Edge 后台访问 browser.html → capture_svg.py →
cargo run --manifest-path gx/Cargo.toml --release -- <本目录绝对路径> → analyze.py。
Python 使用仓库 .venv-baseline。构建输出与独立 Edge 用户目录也在本临时目录。
若重新运行 analyze.py，会按脚本模板重建 index.html。

参考：[PixiJS Application 配置](https://pixijs.com/8.x/guides/components/application)、
[PixiJS 8.14.0 固定分发文件](https://cdn.jsdelivr.net/npm/pixi.js@8.14.0/dist/pixi.min.js)。
