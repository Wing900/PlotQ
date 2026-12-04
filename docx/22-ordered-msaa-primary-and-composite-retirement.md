# Ordered MSAA 主路线与 Composite 退役计划

日期：2026-11-15。状态：架构决定已确认，产品切换尚未执行。

## 1. 决定

PlotQ 的二维描边统一采用 Ordered MSAA Depth。现有 Coverage/Composite 完整帧路线立即冻结，只承担迁移期 Oracle；不再增加功能、性能补丁或公共接口。路线1通过预先定义的一致性与性能闸门后，删除路线2产品代码、配置、fallback及活跃验收入口。历史事实由Git与报告保存。

本决定针对二维线条、曲线描边、坐标轴和未来文字合成。多边形填充的 Non-Zero/Even-Odd、滤镜、Soft Clip、渐变等能力另立模块；不得为尚未实现的图元永久保留第二套完整Renderer。若某个已支持描边场景实测需要覆盖并集，先证明最小失败，再设计局部Mask/Tile算子；该算子共享路线1的PointArena、Artist顺序、上传事务和最终目标。

## 2. 当前证据

- 路线1已有MSAA4、稳定Painter Rank、硬矩形Clip、实线、Round/Square/Butt Cap、Miter/Bevel/Round Join、二次/三次Bezier、多子路径和闭合描边。
- 两点Butt实线已有Instancing；多点线、Round及曲线可走Depth，仍多为逐Artist Draw。
- 虚线几何和GPU Compute已在内核，`depth::check_support`仍显式返回`DepthUnsupported::Dash`。曲线虚线继续显式不支持。
- 路线1当前拒绝透明背景、`LayerPaint` override和超过65,536个Artist。
- 路线2当前使用Coverage Atlas：5层时一次Coverage Pass、一次Resolve、一次Composite Pass；仍有每Artist Coverage Draw和Composite Draw，并搬运大面积中间纹理。
- 现有17帧C04图像是Composite候选对Agg，无法证明Depth一致性。含虚线的场景更无法由当前Depth执行。
- A报告未运行Depth接管矩阵；它对Composite固定成本的调查保留为历史证据，不再派生Composite优化。

## 3. 与T1/T2/T3的关系

T1整形缓存和T2增量轴布局可以保留。T3 glyphon已经形成离屏功能原型，但当前有两个P0问题：

1. `TextOverlay::prepare`整批只接收一个`TextStyle`，`TextResources.buffers`仅按字符串建键；实验同时使用10pt刻度和14pt标题，glyphon Buffer可能按同一10pt样式构建。缓存键必须包含字体身份、字号/DPI、字重、Italic、Wrap及真实整形依赖，每个`TextAreaSpec`携带对应样式键。
2. T3热帧计时在`queue.submit`返回后结束，没有等待渲染目标完成。0.54–0.63ms代表CPU准备与提交节奏，不能作为完整帧完成时间。必须另报单帧完成端点；吞吐与完成延迟分开。

T3当前绘制到普通`Rgba8UnormSrgb` resolved target；路线1使用`Rgba8Unorm`编码Premultiplied场景和Present Bridge。切换前需建立统一FinalColorTarget：Depth Resolve → Present/Color Convert → Text Overlay → Surface或显式Readback。文字保持单独Overlay Pass，不使用Line Depth去重。

## 4. 实施阶段

### R1.0 冻结与Oracle

- 冻结`render/composite/`、`render/coverage/`及`draw_frame_composite`；只允许为迁移驱动读取，不接受优化。
- 固定现有Composite/Agg图像、原始输入、路线身份、设备和源码清单。
- 新建`ordered-frame-v1`实验与标准；每份候选证据必须记录实际Route，禁止Auto静默回退。
- 零Clip sentinel单列API契约：PlotQ Core的零面积Clip继续表示Empty；未来Matplotlib绑定如需复刻Agg全零sentinel，在C07边界显式转换，不污染GPU路线判断。

### R1.1 补齐描边能力

按以下顺序，每次只改变一个能力：

1. 虚线Depth Pipeline：复用现有Dash Compute输出和几何数学，增加Premultiplied Depth Fragment及同Artist Rank；Body/Cap/Join保持同一深度。先支持Line2D虚线，曲线虚线继续Typed Rejection。
2. 透明背景：Depth颜色目标以Premultiplied RGBA清零、混合、resolve和导出；固定浅/深背景合成后同时比较RGB与Alpha。
3. Paint语义收口：常规颜色/Alpha以Line2D/Path2D权威Style进入Artist描述符。删除仅服务Composite的`LayerPaint` override调用；若API确有帧级覆盖需求，设计共享`ArtistPaintTable`，不得回退第二Renderer。
4. 统一FinalColorTarget：Offscreen、Surface和Text Overlay消费同一最终颜色目标，显示无CPU回读。
5. 保持65,536 Artist typed limit；该上限不阻塞路线2退役，超限需未来稳定分段Painter Rank方案。

### R1.2 一致性矩阵

同一中立输入同时运行Depth、迁移期Composite Oracle和Matplotlib 3.11.2/Agg。至少覆盖：

- Butt/Square/Round Cap；Miter/Bevel/Round Join；miter limit。
- 短段、锐角、170°折返、重复点、NaN断线、大偏移和反向轴。
- 自交透明折线、闭合接缝、Round重叠、多个透明Artist交叉。
- 二次/三次Bezier、多子路径、闭合曲线。
- 偶数/奇数Dash、offset、短run、Round/Square Dash Cap。
- Clip边界、空Clip、Resize/DPI、透明背景。
- Painter Order、相同zorder、负zorder、隐藏及Alpha=0。

判定包含语义、ROI、前景BBox、MAE/RMSE、变化像素、SSIM和Alpha。几何桥接、断线、顺序、错误Clip、重复Alpha变深属于Hard Failure。AA边缘差异按预先冻结阈值评估；候选运行后不得反向放宽。Depth与Agg直接生成候选，Composite图片不能代替。

### R1.3 性能矩阵

端点固定为模型更新 → Prepare → Upload/Compute → Draw → Render Target Completion，Pixel Readback=0。Release、同输入、同MSAA4、同画布，至少5轮AB/BA交替，保留所有慢帧。

负载：5个混合Artist；128/500/2,000/5,000两点线；多点线；Round；Dash；Curve；静态、Pan、Scale、Alpha、Geometry Update。分别报告CPU Prepare/Encode/Submit/Wait、GPU可测区间、Draw/Pass、上传字节、创建数、p50/p95及RSS。

建议GO门槛，在正式运行前冻结：

- 所有匹配场景Depth相对Composite的p50耗时比不高于0.80，p95不高于1.00；至少4/5轮改善。
- 500/2,000/5,000主交互负载Depth p50不高于Agg，p95不高于Agg的1.05倍。
- 5 Artist小场景若仍受固定成本限制，p50不高于Agg的1.10倍；超出就继续定位，不能以GPU天然固定开销关闭任务。
- 稳定帧无点上传、无Buffer/BindGroup创建；仅Alpha变化无点上传和曲线展开；数据更新不产生逐Artist提交爆炸。

这些是工程目标。若设备噪声使门槛不稳定，增加轮次并报告置信区间，禁止择优轮次。

### R1.4 产品切换与删除

一致性和性能同时GO后，在一个受审提交完成切换：

- 将Ordered MSAA从`experimental-depth`提升为GPU默认帧路线，并按职责重命名为`render/frame/`或`render/ordered/`。
- `draw_frame_transparent`收敛为唯一有序帧入口；移除`TransparentStrategy`、`TransparentRoute::Composite`、`Auto`及fallback字段。调用方无路线开关。
- 删除`experimental-composite` feature、`render/composite/`、`render/coverage/`、Offscreen/Surface Composite入口、`LayerPaint`及专属资源。
- 删除或迁移只验证旧实现的测试、demo、实验和活跃标准；Painter Order、Clip、Alpha、资源生命周期契约迁入新路线测试。历史报告与Git保留。
- C04验收升级为`ordered-frame-v1`；旧`c04-frame-v1`退出活跃README和命令计划。
- 更新README、模块树、代码规范和一个月计划；运行调用方搜索，确保产品源码零Composite依赖。

切换提交后重新执行完整路线1图像、性能、资源、Surface和文字叠加验证。旧代码删除发生在最终验证前，避免“新路线PASS”仍依赖旧模块。

## 5. 文件所有权与并行规则

- 工兵A：`render/depth/`、Dash Depth适配、路线1实验/标准；不动Text与Composite实现。
- 工兵B：先修T3样式键与完成端点，仅动`text/`、`render/text/`、T3实验；A采样窗口内停止源码写入。
- 唯一集成人：公共Renderer、FinalColorTarget、Cargo feature、Surface/Offscreen入口及最终删除。

两人都完成局部交付并停止写入后，唯一集成人执行共享接线。禁止两个工兵同时修改`render/mod.rs`、Offscreen/Surface结构、根Cargo/lock。GPU任务串行持锁。

## 6. 下一步

第一步只做R1.1虚线Depth与R1.2直接图像矩阵，不删除路线2。该轮通过后再做透明背景和FinalColorTarget。完整一致性与性能GO后执行R1.4删除。这样路线2没有新增投资，也不会在证据不足时失去Oracle。
