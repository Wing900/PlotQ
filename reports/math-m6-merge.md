# M6 standard mplot3d 接入记录

2026-12-02。状态：PASS（实现、正确性与最终冻结场景复测）；历史性能波动风险留档。用户已授权全部实现与验证。
交付保留现有 dirty 工作树，未提交或远程发布。

## 场景与边界

执行范围见 M6 计划（历史记录已归档：`docs/superpowers/plans/2026-12-04-m6-standard-3d.md`）。
单 Figure / 单 Axes3D，线性 XYZ；官方 Line3D、圆点 Path3DCollection、
规则 plot_surface；标准窗口旋转、缩放、resize、close。保留官方返回值与 Setter。
曲面内部深度测试，线与点为前景叠层。排除透明曲面排序和跨图元精确遮挡。

## 实现结构

- 新增 `frontend/scene3d/lines.py`，从公开 `get_data_3d()` 提取 XYZ，避免使用投影后的二维 Path。
- 数组由快照独立持有，float64 / C-contiguous / read-only；来源引用仅用于失效识别。
- 数据、样式与后续相机状态分离。非 stale 且来源相同的线复用几何；stale 数据重新校验，数值相同则复用几何标识。
- 提取无 native 状态变更；调用者仅在完整场景提交成功后发布快照。错误后可修正并重试。
- 空线、单点线保留为有效数据，由场景装配层跳过无边 Stroke。
- Canvas 已连接官方 Line3D / Path3DCollection / Poly3DCollection，公开 Getter/Setter 与返回值保留。
- backend/scene3d 分离描述、驻留和帧提交，按 Artist 身份维护多线、多组点和多个网格；一次提交包含网格深度、前景线/点、驻留文字和可选 M1 Surface。
- 相机使用 C09 f64 solver，投影 X/Y 映射到官方 Axes 显示范围，保留 W/depth。resize保留源几何，线改色/宽度复用XYZ；失败回滚场景，删除与关闭释放对象。
- Stroke复用既有圆角cap/join pipeline；压缩尾部run显式终止。二维/三维共用非阻塞文字completion Poll和在途容量检查。

依据：本地官方 `mpl_toolkits/mplot3d/art3d.py` 的 Line3D Getter/Setter；
旧原生单图元入口继续保留，新增managed scene负责多Artist事务。支持说明见API卡（历史记录已归档：`reports/math-m6-api-card.md`）。

## 解耦复核

新增依赖为 frontend → Matplotlib / NumPy、bridge → 类型化backend描述、backend → 各图元。
没有向原生 model / solve 引入 Python、窗口或 GPU 依赖；无 primitive 间依赖；
提交和读回归backend，离屏无需窗口。普通draw无GPU完成等待或读回。
现存工作区含大量二维未提交变更，本批不覆盖这些变更。

## 当前证据与剩余门

| 门 | 当前证据与缺口 |
|---|---|
| 旧版本基线 | M5标准3D创建明确拒绝：`output/math-m6-old-m5-refusal.log` |
| M6.1 | `output/math-m6/product-3d-v7.log`：官方Line3D列表、所有权、更新/改色/隐藏/删除、多线、空线/单点、错误后重试、二维/三维切换与像素变化 |
| M6.2 | 同日志：正交/透视各三视角XYZ地标对官方投影中心≤1.1px，公开散点Setter，拒绝与恢复，旋转/resize零几何上传，draw不增加readback |
| M6.3 | 同日志：平面/斜面落点、官方不等stride边界和三角数、sin/cos曲面连续删除重建、混排及场景计数；v7产品共9项通过，0 skip |
| 原生 | 最终`native-v7.log` camera6＋managed1通过；`camera-cpu.log` CPU6；`native-gpu.log` camera6＋projection3＋scatter/mesh11＋managed1通过，0 ignored，覆盖sample1/4及旧C09；修复后`native-final.log`二维Figure14＋managed1通过 |
| 真实窗口 | `window-v7/results.json`两份教案PASS：实际OS旋转/释放、滚轮、Space换数据、P切投影、DPI适配resize、100次idle合并1提交、空闲0提交、WM_CLOSE恰好一次 |
| 图像 | 同目录两组Surface/readback PNG；RGB平均差见JSON、P99=0。执行者已检查两图，标题可读；不宣称Agg逐像素一致 |
| 静态门 | `workspace-v7.log`、`minimal-{core,gpu,bridge}-v7.log`、`render-bridge-v7.log`均通过；`fmt-v7.log`/`diff-v7.log`通过；core lint冻结M5逐诊断37=37，bridge -D warnings通过 |
| M6.4 | v7二维产品11＋8项及M4/M5真实窗口通过；二维独立进程配对在5%线内；三维原序列最终重放达标；制品与证据见[manifest](math-m6-final-manifest.json) |

最终v7使用固定build venv、locked/offline release构建；命令和日志见`output/math-m6/build-v7.log`。
同一wheel位于`output/math-m6/release-v7/`，验证脚本为`verify-v7.ps1`和`static-v7.ps1`。
验证采用解包wheel的隔离PYTHONPATH及PYTHONNOUSERSITE=1，无pip安装升级。
v1 shader参数区错误、v5连续文字提交错误、初始窗口脚本固定DPI断言失败均保留日志。

## 性能

冻结卡（历史记录已归档：`reports/math-m6-scene-card.md`）：Intel Iris Xe / DX12 / 驱动31.0.101.4502，960×720 / 100 DPI / 4×MSAA。
最终同协议重放`benchmark-v7-replay.json`两场景三轮合计1446帧完整提交，stable/view共720帧geometry_upload_bytes=0。
每帧一次submit，普通draw readback_count=0；原超预算批次`benchmark-v7.json`完整保留，见下方风险。

| 场景 | stable P50/P95/P99 ms | view P50/P95/P99 ms | data P50/P95/P99 ms |
|---|---|---|---|
| 1024顶点螺旋线＋3圆点 | 1.530 / 8.121 / 10.696 | 1.617 / 2.719 / 3.176 | 3.194 / 4.350 / 5.078 |
| 49×49函数曲面 | 1.334 / 5.483 / 6.896 | 1.229 / 2.129 / 2.603 | 3.074 / 4.030 / 4.480 |

最终重放所有热档P95低于16.67ms；螺旋线stable有1/180帧超预算，其余热档0帧，合计1/1440。
冷初始化P95分别1564.757/1536.117ms，含设备、pipeline和字库准备。
螺旋线cold源几何16608B，data为96或16480B；曲面cold276608B，data276480B。
相机uniform每帧分别240/160B；螺旋线view另有12B索引排序，曲面0B。
这些是source geometry/index/camera计数，未冒充包含文字及scratch的总总线流量。
端点是Setter→queue submit；GPU completion、present/scanout未测，不据此声称显示帧率。
同机其他实验通过消息错峰。文字在途回收问题在v6解除，见[停线记录](math-m6-perf-blocker.md)。

M5两个顺序各三轮汇总`m5-paired-six-rounds.json`，stable/view/data P95变化+0.12%/+9.20%/+6.11%。
原同进程后两项超过5%调查线，旧版单独复现跨轮放慢，完整诊断见停线记录。
最终v7独立进程交错配对旧/新各723帧全部submitted；stable/view/data P95变化
+4.59%/+0.56%/−1.48%，均在5%线内。场景/画质/帧数/端点不变，保留全部早期数据。
二维保护调查解除，未宣称修复既有长进程尾延迟。

v7原组合连续基准1446帧全部submitted，但曲面stable/data P95=19.008/45.251ms，
该批未达16.67ms冻结预算。单独曲面三轮v6/v7对照data P95=4.378/4.248ms，均达标；
随后原组合序列完整重放为上表结果，未改变预算、负载、画质或普通draw语义。
细分回执表明异常主要在native_draw，曲面data P95曾42.404ms，最终重放2.480ms。
波动根因未确定，没有声称代码修复了此尾延迟；异常批次与复测分别列示，未删除或混作稳定60Hz保证。
最终功能和场景复测通过；批次间性能稳定性作为已知限制保留，若再稳定复现则按停线规则重开调查。
独立人员审查未做；仅本机Windows/DX12实测。回滚使用旧M5 release-v5 artifact，源码按文件清单逐项恢复，禁止全树reset/clean。

## 使用与追溯

运行 `./tools/run_math_3d_example.ps1 helix` 或 `./tools/run_math_3d_example.ps1 surface`。
Space换数据，左键旋转，滚轮缩放；曲面P切投影。支持域见API卡（历史记录已归档：`reports/math-m6-api-card.md`）。
wheel和解包目录：`output/math-m6/release-v7/`；native SHA256：
`a699fa50f6dd92906c797f81cdd0b8cc5e7dd3ad63a401d651b530e0a855cd39`。
[最终manifest](math-m6-final-manifest.json)记录HEAD＋dirty、源码、wheel成员、Python对应关系、原始日志和图像hash。
`environment-v7.json`、`toolchain-v7.txt`记录解释器与工具版本；baseline venv未安装升级。

Lint基线来自同机冻结M5源码副本，撤销diagnostic.patch；用同工具链、all-features、lib、no-deps逐诊断对照。
首次复制误排除名为target的源码模块，补齐后重跑；失败日志留存。37条旧提示没有新增或删除。
v7两处Clippy修订为Scatter枚举使用Box、矩阵行按迭代器更新；GPU/像素与原生契约重验通过。
执行者自审覆盖依赖方向、异常原子性、截图与最终证据；独立审查未执行。没有提交或远程发布。
