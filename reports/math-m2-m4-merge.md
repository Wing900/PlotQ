# M0–M4 本机交付验收：PASS（声明域）

2026-12-02。父提交 `2913d3bcfec6b839013a9ebd285bf466a691d434`，dirty工作树交付，未创建提交、未向远程发布。用户已明确授权所需测试。M5对数轴不在本批范围；全Matplotlib兼容不在本批承诺。

## 交付与运行

最终为v20 window release wheel，CPython3.12 / win_amd64，`output/math-engine/release-v20/`含wheel与解包artifact。使用现有隔离解释器，不安装或升级baseline环境。

```powershell
./tools/run_math_example.ps1 integral
./tools/run_math_example.ps1 statistics
./tools/run_math_example.ps1 fields
```

积分窗口拖控制点，Escape取消；统计窗口R重采样、V切换视图；场图窗口Space更新标量/方向/流线。公开入口仍为官方Figure/Axes/Artist/Setter。

- wheel SHA256：`6773dc0f8264901a8b261335fb1c441bbab1f161e0d04d1a4615182014bda8e7`
- native SHA256：`44274797ac13faf513215e91dcd4c86c47f146e0a8baa69a16afcb7defef411a`
- 来源：[最终manifest](math-m4-final-manifest.json)。记录precommit HEAD+dirty、全部本批源文件、wheel成员、Python逐文件匹配和原始证据hash；不以当前源码冒充历史wheel来源。
- 构建：固定maturin1.16，`CARGO_INCREMENTAL=0`、`--release --features window --locked --offline`，baseline CPython3.12.1 / Matplotlib3.11.2 / NumPy2.5.4。构建日志 `output/math-engine/build-window-v20.log`。

## 行为与所有权

[M1窗口报告](math-m1-merge.md)、[M2卡](math-m2-api-card.md)、[M3卡](math-m3-api-card.md)、[M4卡](math-m4-api-card.md)定义声明域。官方依据为本地锁定依赖中的backend_bases.py、lines.py、text.py、collections.py、quiver.py、streamplot.py、_axes.py；未替换分箱、ECDF、ContourPy或流线积分器。

AxLine消费官方视窗交点，支持水平/垂直/两点与反向轴。Annotation使用官方位置与clip逻辑，首档限data及显示偏移，无arrowprops/bbox。FillBetween零宽/零高区间成为空面，默认严格Polygon输入契约保持。统计使用官方容器与Setter；同样本view-only与重采样分测。Quiver保留官方_init/_make_verts/set_UVC及mask，缓存路径只在数据、配置、view或DPI变化时失效；无通知in-place数组修改不在声明域。FancyArrowPatch/streamplot复用官方组件Path。scalar mask转NaN并使用bad-color，Inf仍拒绝；set_clim只更新参数/LUT。

颜色与字体不会为了性能切换为Agg；产品进程检查未导入backend_agg。官方Agg只在独立参考进程运行。

## 性能修复与解耦复核

1. 不透明Stroke按slot复用普通pass，透明Stroke保留覆盖去重与painter顺序。M0从44 passes降至3；未取消透明正确性约束。
2. Polygon简单环增加源坐标AABB broad phase，保留原精确交叉谓词。相邻同clip Fill以已有object id合批，跨图元或clip边界断开；场图1211→48 fill draws。
3. Axis仍每帧调用官方locator/formatter，复用本帧tick布局及同target/DPI/font的MetricsRenderer。校验不再重复求FancyArrowPatch几何。
4. Decorations持有native Line2D模型，数据/style独立revision；稳定轴和restyle不扫描/重传点。ResidentText按chunk容量保留atlas，数字更新不重建资源。
5. 文字atlas采样改为字形局部整数texel及明确边界，消除邻字串色与插值边界误差；T3逐像素标准保持。非阻塞Poll只回收确认完成资源，在途满额在提交前返回FrameBusy；Surface保留stale并重试，离屏显式报忙，普通draw不wait/readback。
6. PoolBudget修正为真实GPU slot容量与状态总数；CPU暂存字节独立统计，未用虚构slot掩盖资源上限。

model/interaction无Python、window依赖，可独立CPU验证；图元无相互直接依赖；Surface、submit、present、readback保持在backend。PyO3仅桥接所有权与宿主；Python Artist为公开数据权威。离屏不创建窗口。依赖只增加gx-python→已锁定winit0.30.12，未增加外部算法库。

v20在v19之后仅修复首次窗口尺寸：winit创建使用LogicalSize，后续resize仍接收PhysicalSize；Python创建传逻辑尺寸。Windows150%缩放下保持原12×7.2英寸，画廊1800×1080，消除标题/说明截断。实际脚本窗口增加英寸不变断言并视觉复验。v19离屏渲染算法、shader、数值适配和以下离屏画廊性能证据仍适用于相同源码；最终wheel另复跑全133项Python、真实窗口、完整/压力M0和FIFO窗口基线。

## 正确性与回归证据

| 门 | 实际结果与来源 |
|---|---|
| 最终wheel Python | 133项通过、0 skip：standard36、scatter9、bars9、images13＋owned ABI7、fills8、two-d16、alpha6、grid9、curves9、教学专项11。`output/math-engine/regression-v20-*/evidence.json` 与 `math-contracts-v20.log`；每个精确目录核对baseline inventory未改变。 |
| native CPU | 343通过；默认40 ignored随后全部显式运行。`core-cpu-tests-v18.log`。之后仅shader修复和rustfmt，CPU逻辑未改变。 |
| native GPU | 40/40显式ignored硬件测试通过，`core-gpu-tests-v18.log`。最终shader的Figure Fill5/Frame14/Image7/Marker9全部通过，`figure-gpu-v19.log`，包含sample1/4、alpha、clip、顺序、失败后重试。 |
| 驻留文字 | Overlay35通过；最终shader的reuse6、rotation8通过，含T3逐像素、四向旋转、字体大小/颜色、fractional位置及atlas增长。`resident-figure-gpu-v18.log`前段和`resident-round-sampling.log`。200次数字更新及字体/旋转切换冷热完全一致见v20教学专项。 |
| 真实窗口 | `window-v20/results.json`：release末态1.5010752688172049，取消/迟到release、DPR1.5、resize1200×900、100 idle→1提交、250ms空闲0帧、close恰好1次、关闭后双窗重新打开并独立绘制。普通draw readback0。 |
| 真实示例 | `window-gallery-v20/results.json`：交付脚本自己的回调收到OS R/V/Space，样本/视图/场数据正确更新；空闲0帧、关闭释放，未导入Agg。首次未聚焦导致测试键未命中，v19失败记录保留，工具增加显式点击聚焦后复验。 |
| 官方数值与像素 | hist weights/density/右端点/返回BarContainer，ECDF重复值/权重/互补/水平/返回Line2D；Quiver方向、mask、offset、angles数组、set_UVC、DPI/reverse；标量mask/bad-color/clim、contour孔洞。三组场图159564个标量/等值线颜色内部像素与Agg完全一致：`scalar-oracle-v19-reproducible.json`，由`tools/math_pixel_oracle.py`重放，明确排除边缘AA和字体。 |
| 编译与静态门 | workspace all-features/all-targets通过；六组最小features通过；29个已改Rust文件fmt通过；Python AST通过；bridge strict Clippy通过。core同feature干净HEAD和候选各37条既有诊断，逐code/message/path multiset无新增，保留债务，未宣称全库strict绿。 |

执行者已视觉自审最终场图与Agg、统计更新图、真实Surface积分图及两种画廊窗口截图。Surface与显式GPU读回RGB平均差0.00813、P99=0。没有独立人员审查，未宣称独立审查通过。

## 性能：端点和限制

Intel Iris Xe / DX12，驱动31.0.101.4502，4×MSAA，驱动inventory见`output/math-engine/gpu-driver.json`。离屏M0为960×720/100DPI；真实FIFO窗口为1440×1080物理像素、150DPI/DPR1.5，分别记录。场景卡：[M0](math-m0-scene-card.md)、[画廊](math-gallery-scene-card.md)。

| 场景与样本 | 更新P50 / P95 / P99 ms | 稳定P95 ms | 16.67ms预算外 |
|---|---|---|---|
| v20完整M0，3×242更新＋3×60稳定 | 8.6513 / 9.803175 / 11.067425 | 7.95582 | 更新0/726，稳定1/180 |
| v20十万点压力，同轮次 | 9.599 / 11.4098 / 13.4628 | 9.15432 | 更新3/726，稳定0/180 |
| 旧HEAD共有域，3×240更新 | 32.07825 / 35.111375 / 60.381209 | 14.66171 | 更新720/720 |
| v19同共有域 | 9.24175 / 10.74096 / 13.889632 | 8.281585 | 更新2/720 |
| 官方Agg完整M0 | 19.14755 / 21.6508 / 23.399425 | 20.41872 | 更新725/726 |
| v20真实FIFO窗口，3×242更新 | 16.6398 / 17.12175 / 18.34195 | 17.070845 | 更新322/726，稳定81/180；端点含FIFO等待 |

M0完整与压力卡CPU P95满足冻结的60Hz预算；stable点扫描、点上传、fill几何上传、image矩阵上传均0。旧HEAD精确a=0拒绝的原始失败保留，配对仅过滤两个零端点，不能替代完整新卡。窗口端点含acquire/present调用；不宣称窗口P95低于16.67ms，不将其与离屏同算。离屏冷帧v20中位415.815ms；窗口cold包含固定200ms事件泵，不与离屏冷启动比较。

画廊先测三轮，再因统计冷帧首次P95回退5.4%触发调查，完整同条件复测三轮；首轮原始数据未覆盖。复测统计cold旧513.012/new510.217ms；合并六次cold P95旧512.990475/new525.7643（+2.49%，在原5%容差内），未证实持续回退。其余六轮统计stable/view/update P95：旧59.391/63.772/81.545，新48.455/52.348/65.917ms。

六轮场图stable/view/update总P95：旧126.587/110.919/221.162，新65.933/57.494/163.803ms。首轮新换场draw P95为81.968ms，官方采样/Setter/ContourPy/积分合计P95为88.653ms；不同分位数不能相加当总P95。完整六图画廊用于按键换场，未承诺60Hz动画。算法、采样量、字体、MSAA和mask未降级。原始`gallery-v6/v19/agg*.json`及`gallery-combined-six-rounds.json`保留。

GX普通draw端点为Setter→queue submit，Agg为Setter→CPU raster；GPU完成、timestamp、present/scanout耗时均NOT_MEASURED。因此不声称同画质GPU加速倍数或输入到显示延迟保证。性能停线调查和解除依据见[停线记录](math-engine-perf-blocker.md)。

## 残余风险、自审决定与回滚

声明域M0–M4本机实现与运行验收完成。最终workspace/bridge检查见workspace-check-v20.log及clippy-bridge-v20.log。仅验Windows/Intel DX12，其他平台设备未验；Gallery大规模求解仍受官方算法和Python Artist处理成本限制。窗口首次GPU初始化约数百ms；GPU在途饱和的离屏调用显式拒绝。全参数兼容、任意Marker、非线性轴、复杂MathText/TeX、全GUI工具栏/导出矩阵及M5保持范围外。

Matplotlib3.11.2加权重复x的ECDF compress=True有既有行为限制，详见M3卡；GX保持官方结果，教学可用compress=False。T3字体参考通过，但未承诺与Agg字体光栅逐像素相同。

执行者完成自审，独立审查未做。此PASS仅指已声明的本机交付门；未将未测项标绿。交付保留dirty状态和所有失败证据，不修改用户既有untracked计划、marker验证与text实验。回滚使用最终manifest源清单，恢复本批tracked文件到父提交，移除本批新增文件及可选release包；逐文件审核，禁止全树reset/clean。仓库尚未合入提交，后续若合入须再记录真实提交号及解耦复核。
