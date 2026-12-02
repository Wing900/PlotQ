# M6 标准三维 API 与显示契约

实现入口是 `module://matplotlib_gx.frontend.backend`。使用官方
`fig.add_subplot(projection='3d')`，单 Figure 单 Axes3D，XYZ 为线性轴。
状态：实现已接通，最终验收结果以 [合入记录](math-m6-merge.md) 为准。

| 入口 | 当前支持域与更新方式 |
|---|---|
| `ax.plot(x,y,z)` | 有限等长一维实数；实线、统一不透明颜色与宽度；标准 cap/join；返回官方 Line3D 列表；`set_data_3d`、`set_color`、`set_visible`、`remove` |
| `ax.scatter(x,y,z,s=...,color=...,depthshade=False)` | 单一圆点大小、不透明统一颜色；边缘同色或 `edgecolors='none'`；返回 Path3DCollection；用 `set_offsets` 然后 `set_3d_properties(...,zdir='z')` 更新 |
| `ax.plot_surface(X,Y,Z,color=...,shade=False)` | 同形有限规则网格，单色不透明，无 polygon edges；直接消费官方选出的面边界，遵守 `rstride/cstride/rcount/ccount`；返回 Poly3DCollection；更新走 remove 后同轴重建 |
| `view_init(elev,azim)` | roll=0、竖轴为 z；相机改变保留几何；支持反向范围、box aspect |
| `set_proj_type` | ortho 或默认焦距 persp |
| 标签与窗口 | `set_xlabel/ylabel/zlabel` 普通文本、XYZ limits；`plt.show/close`、resize、DPI；左键 azel 旋转、滚轮缩放；事件由官方 Canvas 分发 |

显示遵循 C09：固定角点三轴与水平标题；本期不宣称官方 pane/grid/tick 布局逐项一致。
曲面内部做深度测试；空间线与圆点为前景叠层。用线面遮挡关系作严格几何判定的教案不在支持域。
圆点外边缘采用解析抗锯齿；不承诺 Agg 像素逐点一致。三维例子在模块说明中重复标明此契约。

默认保留 Axes clipping 与抗锯齿。有效但未支持的 depthshade、marker 形状、逐点大小/颜色、cmap、
透明色、曲面边线、roll、非默认焦距、非线性轴、额外 Artist/文字、legend、title、
自定义 transform/clip/effects 明确拒绝。错误保留上一成功图，修正后重试。
直接修改源数组且不调用官方 Setter，沿用 Matplotlib 的缓存失效限制。
数值需能表示为native锚点相对坐标，数据量受GPU缓冲容量约束；超域明确拒绝并保留上一成功帧。

frontend 的快照独立持有 float64 XYZ；不暴露 GX 绘图对象给用户。
backend 驻留集合按 Artist 独立维护，提交成功后才发布 frontend 快照。
关闭清空 Python 快照和 native scene；二维/三维 Axes 替换释放旧场景。
普通 draw 单次 queue submit，无强制完成等待或读回；`buffer_rgba` 为显式诊断入口。

私有耦合集中在 scene3d 包：Path3DCollection `_offsets3d`、Poly3DCollection `_faces` /
`_invalid_vertices` / `_facecolor3d`，以及 Axes3D 相机字段。用户无需写私有字段。
依据固定 Matplotlib 3.11.2，升级时必须重验。

交付后运行 `./tools/run_math_3d_example.ps1 helix` 或 `surface`。
Space更新数据，鼠标左键旋转，滚轮缩放；surface中的P切换正交/透视。
