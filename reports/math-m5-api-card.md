# M5 基础对数轴与交付验收卡

开测前冻结。入口semilogx、semilogy、loglog，复用官方Line2D/Path/Locator/Formatter/Transform；支持既有实线/虚线、line markers、Text、线性/对数轴切换、base/subs、自动范围、反向轴、DPI/resize及标准鼠标事件逆变换。基本档不新增对数Image/Fill/Quiver等全Artist矩阵，已有线性能力全部保护。

对经过log的坐标要求正有限实数；零、负、NaN/Inf明确拒绝，保留上一成功帧，修正后可重试。Matplotlib自行屏蔽的masked值作为断段保留与否须另验，初档不承诺。非log坐标保留已有非有限断段语义。自定义scale及非官方非仿射变换拒绝。无通知in-place Path修改沿用既有边界。

非仿射转换复用官方TransformedPath，native持有log空间点；pan/zoom/reverse/resize只改变仿射视图，stable和view不得重新扫描/上传点。scale/base/data变化允许一次O(N)变换。线性旧快路保持原Path与上传协议。默认指数刻度通过官方MathTextParser的vector布局提取数字字形，限制科学计数数值表达式与已支持字体；不引入通用MathText/TeX或Agg回退。

正确性门：三入口与官方返回对象；官方tick位置/字符串及指数布局；base2/10/e；Setter更新、linear↔log、reverse/resize、非正输入失败原子性；marker原始顶点与markevery；数据↔显示逆变换和真实OS拖点最终release/Escape；独立窗口与close；默认log刻度完整可读。GPU像素以显式读回比较官方显示坐标和相同预变换线性参考，AA不降级。

性能门：沿M0固定960×720/100DPI/4×MSAA、1024点，三轮完整轨迹与十万点压力保护，CPU P95≤16.67ms、同条件旧/新P95回退>5%调查。log卡1024点、固定输入view/data序列、三轮，cold/stable/view/data分列，目标CPU热帧P95≤16.67ms；普通draw无wait/readback，GPU完成/scanout单列未测。旧v20对数拒绝作为红灯，共有线性域按同runner配对。

交付门：fresh window release wheel、作用域回归与真实窗口、支持表、示例、端到端报告、source/wheel/hash及失败记录、残余风险与回滚、执行者自审与独立审查分列。进入产品评审，不把M5等同全API/全设备兼容；外部发布无目标，不擅自上传服务。

log-v1具体序列：examples/interactive_math/logarithmic.py，960×720、1024点、默认loglog刻度与grid；每轮cold1/stable60/view60/data120。view xlim乘1+0.2*sin(i*pi/30)，data指数0.45+0.05*sin(i*pi/60)，三轮；公式、样本与标签固定，开测前冻结。

验收补记：log维度的masked值经官方Path转换为NaN，遵循上述正有限检查并拒绝；不承诺log断段。最终证据与未测项见[端到端报告](math-m5-merge.md)，冻结门未放宽。
