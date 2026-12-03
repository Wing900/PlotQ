# 只对标 Agg：原项目绘制缺口

2026-12-03。用户决定停止全面计算迁移，两个迁移工作目录压缩留存，不继续开发。
**千万不要做超过 Agg 以外的事情。**

## 检查边界与代码状态

这是一份源码检查，不是本次运行验证或新的开发承诺。原项目未提交的代码、报告和
实验已完整保存为 `a86f3a6`，并根据用户后续明确要求接入原项目 `main`。
提交是保存现状，不表示这批改动通过新的运行验收。本次未启动测试或基准测量。
迁移分支未合入；其兼容代码与大规模数值重写不属于下面的待办。

Agg 的职责是接收 Matplotlib 已准备的绘制命令并输出像素。范围、日期刻度、
自动布局、三维相机、求逆等不列为 Agg 绘制算法缺口。GPU 窗口呈现是产品使用
问题；Agg 本身不负责窗口事件和相机导航。

## 已有绘制基础

项目已有 GPU 描边、曲线、虚线、端点与连接样式、填充、图片、标记、文字及透明
合成代码。入口有较多支持范围限制，不能把底层模块存在等同于完整替代 Agg。
文字与数值布局仍可由原 Matplotlib 处理，无需为对标 Agg 重新实现。

## 确认的缺口

| 绘制能力 | 当前源码证据 | 结论 |
| --- | --- | --- |
| 任意形状裁剪及裁剪边缘覆盖 | `frontend/semantics.py::_clip` 遇 clip path 明确拒绝，仅接受矩形 | 未接入通用路径裁剪，需要绘制算法支持 |
| 通用路径与填充 | `frontend/artists/paths.py::_linear` 拒绝曲线、复合子路径；`render/primitives/fill/mesh.rs` 有 simple ring 和 compound，但单环拒绝自交 | 部分底层已有，仍缺入口衔接；通用自交路径覆盖尚未证明，不能称所有填充规则完成 |
| 通用标记和路径集合 | `frontend/artists/linemarker.py::profile` 仅 o/s/^/_/|，full/none；拒绝自定义 MarkerStyle 变换 | 缺一般路径实例绘制及完整标记样式接入 |
| 图像缩放与重采样 | `frontend/artists/axesimage.py::profile` 仅 nearest；`render/primitives/image/request.rs` 仅声明 Nearest，拒绝 bilinear | 缺双线性及其他重采样过滤器，任意仿射图像也未接入 |
| 网格平滑着色 | `frontend/artists/quadmesh.py::profile` 明确拒绝 Gouraud；可见网格边框也受限 | 缺渐变三角形颜色插值及相应绘制接入 |
| 文字绘制覆盖 | `frontend/metrics.py::check_font` 限 DejaVu Sans Regular；`frontend/semantics.py::_text` 限直角旋转，拒绝文字框和效果 | 缺广泛字体/样式、任意角度和部分文字效果接入；字体排版可继续用 Matplotlib，勿扩大为重造布局 |
| Hatch 图案填充 | rectangle/paths/quadmesh 等 profile 明确拒绝 hatch | 缺图案生成、平铺和裁剪合成 |
| 曲线与虚线等组合 | Rust stroke 有 curve/dash 模块，但 Python 路径适配拒绝部分曲线和虚线边框/集合 | 缺组合覆盖与入口接入；逐组合核对，避免重复实现已有底层算法 |
| 非抗锯齿与像素对齐选项 | 多个 profile 要求 antialiasing，拒绝 forced/automatic snap 的部分情况 | 缺部分像素对齐与覆盖规则，不能声称完整 Agg 样式覆盖 |
| 局部图像保存恢复与局部刷新 | GX backend `supports_blit=False`；官方 Agg 有 copy_from_bbox/restore_region | 缺相应缓冲复制/恢复接口，属于绘制性能功能，不要求重写计算 |
| 绘制过滤器与部分效果 | 多个 profile 拒绝 agg_filter/path effects/sketch；Agg 有 start_filter/stop_filter | 需先区分上层效果展开与底层像素过滤；缺接入不一律归为缺新 GPU 算法 |

上表依据原项目当前 Python 入口及 Rust 模块检查。官方参照为独立锁定环境中的
`.venv-baseline/Lib/site-packages/matplotlib/backends/backend_agg.py`，尤其是
RendererAgg 的 draw_path、draw_image、draw_markers、draw_path_collection、
draw_quad_mesh、draw_gouraud_triangles、字体绘制和区域保存恢复接口。
同一绘制原语可能被多个 Artist 共用，不能把每种图表都算成独立新算法。

## 尚未证实，避免直接开工

MSAA/覆盖精度与 Agg 抗锯齿的一致性、透明重叠与裁剪组合、超大路径的分块、
屏幕空间简化及像素对齐，需查旧报告并用同条件绘制对照确认。已有代码不能直接
算完成；没有找到完整证据也不能直接算算法全未实现。

速度仍需官方 Matplotlib+Agg 与 GX 的公平对照，区分完整绘图耗时和纯绘制耗时。
GX 要等待对应 GPU 工作完成，不能用异步提交返回时间对比 Agg 完成时间。
本次仅收尾归档与源码清单，不继续性能开发，不承诺普遍更快或 5 ms。

## 归档位置与恢复

工作区上层 `archives/migration-retired-20261203/` 存放两份压缩包、文件清单、
哈希及 `repository-history.bundle`。原始工作目录暂留，不自动删除。
迁移前未提交改动还可从 `archive/original-uncommitted-20261203` 找到；
特殊兼容实验保留在 `archive/compatibility-experiments`。
完整历史见共享仓库及 bundle，压缩包中的 `.git` 是工作树指针，不能当作独立仓库。
