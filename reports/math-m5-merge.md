# M5 基础对数轴：本机限定范围验收

2026-12-02。M0–M5 声明域完成本机运行验收，进入产品评审。交付保留本地 dirty 工作树，未创建合入提交或远程发布。总纲与 API 决策范围保持原样；M6、全 Matplotlib 参数兼容、全设备支持未纳入本次结论。

## 行为与范围

旧 v20 对 semilogx 正实数输入明确拒绝，红灯见 `output/math-m5/old-v20-log-refusal.log`。新 v5 支持官方 `semilogx/semilogy/loglog` 返回的 Line2D、已有实线/虚线与 marker、base/subs、自动范围、反向轴、DPI/resize、标准 Setter、线性/对数切换及鼠标数据逆变换。默认指数刻度完整显示。

经过 log 的数据维度要求正有限实数；0、负数、NaN/Inf（包括 masked 转换出的 NaN）明确拒绝并保留上一成功帧，修正后可重试。线性维度继续保留既有断段语义。自定义 scale、symlog/logit、非官方非仿射 transform 拒绝。对数 Image/Fill/Quiver 的完整 Artist 矩阵、通用 MathText/TeX、无通知原地修改 Path 不在声明域。具体契约见 冻结卡（历史记录已归档：`reports/math-m5-api-card.md`）。

数值变换复用官方 TransformedPath；native 持有 log 空间点，view/reverse/resize 只更新仿射部分。Marker 单独使用原始顶点的 TransformedPath，避免 step 拐点误生 marker，float markevery 复用官方 helper。验证缓存按 Path 身份和 log 维度失效。公开数据仍以官方 Artist/Setter 为权威。

默认科学计数表达式由官方 MathTextParser 的 vector 布局提供字形、大小、位置。Matplotlib 3.11.2 的公开 parse 即使选择 vector 也会导入 backend_agg，因此使用同一 parser 的 `_parse_cached`，保持官方 NO_HINTING 及 rcParams 参数；产品测试确认未导入 Agg。此私有接口属于版本耦合风险，升级 Matplotlib 必须重跑布局对照。任意公式及不支持的字体仍明确拒绝。

性能修复按模块分离：numeric_math 避免对同一规范字体路径逐字形执行文件身份查询；axis_layout 仅在单次同步布局中复用内置 LogScale/LogLocator/LogFormatterSciNotation 的 tick 结果，finally 恢复方法。自定义 Locator/Formatter、Axis 类型和实例覆盖不进入此缓存，无跨帧状态。未减少采样、刻度或 MSAA。详见 停线解除记录（历史记录已归档：`reports/math-m5-perf-blocker.md`）。

解耦复核：按 [Core/Primitives规范](../docx/24-render-core-primitives-decoupling.md)，本批没有改变Rust model/interaction、native bridge ABI、图元依赖或Queue所有权。scales负责官方变换与输入域，numeric_math负责受限官方vector布局，axis_layout负责单帧布局生命周期，Artist适配器消费这些结果。图元没有新增相互依赖；提交/读回仍归backend；离屏对照无需创建窗口。M4 model/interaction独立CPU验证证据按源码身份继承。

## 正确性证据

以下路径相对仓库根目录，均使用 v5 wheel。新旧证据保留，失败日志未覆盖。

| 门 | 实际结果 |
|---|---|
| Python 回归 | 141 项通过、0 skip：drawing36、scatter9、bars9、images13＋owned ABI7、fills8、two-d16、alpha6、grid9、curves9、M0–M4教学11、M5专项8。`output/math-m5/regression-v5/*/evidence.json`、`math-regression-v5.log`、`log-final-subs-v5.log`；各目录 baseline inventory 未改变。 |
| M5 GPU 像素 | 三入口×普通/steps-post 曲线与相同官方预变换的线性参考 RGBA 完全相同；marker 使用原始顶点。stable/style/view/reverse/resize/DPI 的线与 marker 点扫描/上传为0。非法数据失败原子性及修复通过。 |
| 官方布局对照 | 三入口×initial/view/reverse-resize 共9场景，官方 ticks、labels、数据坐标变换、指数 vector metrics/glyph 布局完全一致。`reference-comparison.json` 与 `reference-gx-v5/`、`reference-agg/`；Agg 在独立进程运行。字体光栅不宣称跨后端逐像素一致。 |
| 失效与扩展 | base2/10/e、subs、自动范围、linear↔log、custom scale 拒绝；缓存/无缓存像素相同；字体校验失败后恢复；自定义 Locator 保留多次官方调用，float markevery 通过。见8项专项测试源码。 |
| 真实对数窗口 | `window-keys-v5/results.json` PASS：真实 OS 拖点、release 末态、Escape＋迟到 release、反向轴与resize；直接复用交付示例自身回调，X/Y/L 切换三种模式后拖动均正确。物理整数像素的官方逆变换容差1e-12。100 idle合并1提交、空闲0提交、close恰好一次，普通draw读回0。 |
| M4窗口保护 | `window-m4-v5/results.json`：原积分拖动、取消、缩放、事件断开、关闭后独立双窗重开全部通过。拖动控制器新增可选点位置回调，原 scatter 默认路径保留。 |
| 原生 GPU | `native-gpu-v5.log`：Frame14＋Marker9＋四向文字旋转8＝31通过，0 ignored；覆盖 sample1/4、透明顺序、clip、失败恢复及 T3 字体参考。 |

执行者视觉检查对数默认刻度、反向轴图和真实 Surface。真实 Surface 与显式读回 RGB 平均差0.00810、P99=0。Python Figure 固定4×MSAA；sample1由相关原生契约覆盖，无新增 Python sample 开关。

## 性能与停线

Intel Iris Xe / DX12，驱动31.0.101.4502；Python3.12.1、Matplotlib3.11.2、NumPy2.5.4。log-v1：960×720/100DPI/4×MSAA、1024点、默认ticks/grid，三轮，每轮cold1/stable60/view60/data120。数据与序列开测前冻结。

| 场景 | P50 / P95 / P99 ms | 超16.67ms |
|---|---|---|
| v5 log stable，180帧 | 10.894 / 12.607 / 13.439 | 0 |
| v5 log view，180帧 | 10.980 / 12.659 / 13.443 | 0 |
| v5 log data，360帧 | 11.302 / 13.025 / 14.940 | 3 |
| v5 log cold，3帧 | 397.806 / 518.418 / 529.139 | 3 |
| 官方Agg log stable/view/data P95 | 34.240 / 33.671 / 34.488 | 180/180、180/180、360/360 |
| v5 M0十万点更新，726帧 | 9.107 / 10.432 / 12.586 | 1 |

原始 `log-benchmark-v3/v4/v5.json`、`log-benchmark-agg.json` 全部保留。v3超预算触发停线，v4仍有两项不满足，v5三项热帧P95全部低于16.67ms。

旧M4/新M5的完整M0首轮 stable P95 7.196085→7.581285ms（+5.35%）触发调查；倒序同条件复测为7.77194→7.750485ms（-0.28%）。合并两次各三轮全部原始样本，无剔除：stable P95 7.49542→7.58993ms（+1.26%，各360帧）；update 9.635565→9.69197ms（+0.59%，各1452帧）；cold +0.28%。见 `m0-paired-six-rounds.json` 及四份原始 JSON。未证实持续超5%回退。完整与十万点稳定帧 stroke/marker 点扫描、点上传、fill_geometry_bytes、image_matrix_bytes 全部0。

GX端点为 Setter→queue submit，Agg为 Setter→CPU raster；GPU完成、timestamp、present/scanout、输入到显示延迟未测，不能以本表宣称等画质加速倍数或实际窗口60Hz保证。M4完整画廊既有性能限制继续有效，见 历史报告（历史记录已归档：`reports/math-m2-m4-merge.md`）。

## 交付、静态门与回滚

最终包：`output/math-m5/release-v5/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl`。

precommit HEAD为`2913d3bcfec6b839013a9ebd285bf466a691d434`，完整dirty状态见manifest。构建命令：设`CARGO_INCREMENTAL=0`，运行`.venv-gx-build/Scripts/python.exe -m maturin build --release --features window --locked --offline --interpreter .venv-baseline/Scripts/python.exe --out output/math-m5/wheels-v5`；日志`build-v5.log`。使用隔离PYTHONPATH与PYTHONNOUSERSITE=1，无pip安装。

复现入口：`-m tools.c07_drawing_check --wheel <wheel> --output <fresh-dir>`，分目录追加`--scatter/--bars/--images/--fills/--two-d`；alpha/grid/curves分别使用同名`tools.c07_*_check`。教学专项使用unittest discover指定`test_math_engine_product.py`与`test_math_log_product.py`。官方对照、性能、真实窗口分别为`tools/math_log_reference.py`、`tools/math_log_benchmark.py`、`tools/math_log_window_check.py`，均要求新的output路径。原生命令为`cargo test -p matplotlib-gx-core --all-features --locked --offline --target-dir output/build/cargo --test c07_figure_frame_contract --test c07_figure_marker_contract --test gx_resident_rotation_contract -- --include-ignored --test-threads=1`，同时设`GX_GPU_TESTS=1`与`CARGO_INCREMENTAL=0`。

- wheel SHA256：`8059cf622467c90aa0544e08ebcc86b546f5a8c50fbe44a3dbb46bd02836f8c1`。
- native SHA256：`44274797ac13faf513215e91dcd4c86c47f146e0a8baa69a16afcb7defef411a`，与M4 v20逐字节相同。
- [最终来源清单](math-m5-final-manifest.json) 包含源码、wheel成员、证据hash、Python源码匹配；`release-identity.json` 核对发布副本与解包内容，M4 manifest中的30个Rust/Cargo路径hash保持一致。
- M4 CPU343、最小features/workspace/bridge Clippy证据按上述原生身份继承，未冒充M5新跑。core既有lint债务仍保留。M5新增Python源码做AST检查；相关原生GPU31项为本批新跑。

运行 `./tools/run_math_example.ps1 log`；X→semilogx，Y→semilogy，L→loglog，拖动红点，Escape取消。参数 integral/statistics/fields 继续可用，统一使用已验v5包；baseline环境未安装升级。旧M4 release-v20保留，可将 PYTHONPATH 指向其artifact运行旧示例。

回滚M5运行时只需切回旧v20 artifact。源码回滚以本清单和旧M4 wheel对照，逐个恢复7个frontend模块（新文件从当前目录移出，旧文件取旧wheel对应内容），恢复示例launcher的旧artifact路径及drag的默认版本；保留用户原有计划/实验/marker验证。禁止全树reset/clean，HEAD并非M4交付快照，不能用HEAD一键替代M4。尚未合入提交，后续实际合入须记录真实commit并复核来源。

执行者自审完成；独立人员审查未做。仅Windows/Intel DX12实测，其他设备/平台未测。依赖官方私有Transform/MathText布局接口，未来升级需重验。支持表、示例、端到端证据齐备，M5本机限定范围验收通过，进入产品评审。
