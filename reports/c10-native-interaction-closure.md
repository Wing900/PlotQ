# C10 原生交互首版结项审计

## 结论

**CLOSED / NATIVE_V1_DECLARED_DOMAIN。** C10.1–C10.7 在声明域的必做证据齐全：显式共享引用、实际百万点、真实 OS 输入矩阵、窗口事件到提交 P95、生命周期和 60 秒混合操作，以及最终范围内回归。原暂停点已解除，未以历史通过替代最终脚本复验。

C09 保持关闭，下一阶段为 **C07 Python 产品接入**。首版为 Rust-first、单窗口、正交屏幕平面点编辑及固定拓扑线端点联动；没有重开 Agg/完整 Painter 兼容，没有创建新 Python 绘图 API。权威坐标与业务 revision 属于拥有者，GX 保存显示快照、预览和提案；当前窗口使用 Rust 模拟拥有者。

## C10.1–C10.7 审计

| 阶段 | 结果与证据 |
|---|---|
| C10.1 两点一线 | PASS：正交拖动、上下方向、端点联动、确认/拒绝/取消；窗口协议（历史记录已归档：`reports/c10-window-protocol.md`）、[最终三点日志](c10-data/final-window-3.txt)、窗口和相机数值测试 |
| C10.2 身份/重叠 | PASS：数据 ID、CPU/GPU 槽位及 scatter 绘制秩分离；换选、重排/缓存失效、百万完整重叠 oracle 和非二次复杂度去重；规模报告（历史记录已归档：`reports/c10-scale-picking.md`）、最终三档 OS Tab 检查 |
| C10.3 拥有者协议 | PASS：单 pending、accept/correct/reject、外部版本更新、删除/取消/迟到确认；事务换场失败保旧状态，旧确认无法覆盖新编辑；核心/窗口测试与[实际 OS 迟到回复检查](c10-window-acceptance.md) |
| C10.4 输入/调度 | PASS：physical pixels、单槽移动、release 最终位置、按需重绘；最终三点/十万/百万各12项 OS 检查；实际 OS scale1.5，数值1/1.5/2；[Windows 验收](c10-window-acceptance.md)、调度（历史记录已归档：`reports/c10-demand-scheduling.md`） |
| C10.5 局部上传/引用 | PASS：显式 PointRefs、解绑权威基线、fanout/预算；单端点 scatter32+line16 source bytes；共享引用（历史记录已归档：`reports/c10-shared-references.md`）、局部上传（历史记录已归档：`reports/c10-local-upload.md`）、百万 GPU 合同 |
| C10.6 百万点 | PASS：2/10k/100k/1M CPU 对照、实际百万 GPU 数据、scan/tiles32 真窗口及最终百万 OS 矩阵；规模性能（历史记录已归档：`reports/c10-scale-picking.md`）、[grid](c10-data/final-window-million-grid.txt)/[scan](c10-data/final-window-million-scan.txt) 日志；无60Hz承诺 |
| C10.7 完整验收 | PASS：40轮生命周期、60秒窗口内部混合操作、进程/GPU内存观测、受控idle、最终69项不同测试及读取器回归；[资源报告](c10-resource-acceptance.md)、[回归原文](c10-data/final-regression.txt) |

PASS 只覆盖上述首版域；跨不同 DPI 物理显示器、其他 OS/GPU 和物理输入/显示端点没有冒称通过。

## 最终阻塞如何解除

初轮三档 OS 检查已通过。随后脚本增加 PID/前台/鼠标下方 HWND 校验、安全 MouseUp 路由、目录防覆盖及 ChecksOnly 模式。

- 两轮百万复验超时，记录中出现脚本尚未发送的 wheel、按键及额外移动。seq17轮在捕获前收到 wheel，首点投影从x311变到x330，随后press保持Idle。未将此类非受控输入归因为引擎故障；原始记录保留。
- 授权后的复验又出现 `seq="Pending"` 的实时 CSV 解析错误；结束后的文件结构完整。原读取路径直接消费增长中的文件，也允许尚未完成的记录进入等待条件。
- `tools/c10_trace_reader.ps1` 改为共享文件的一次文本快照，仅解析换行结束的完整记录；未完成尾行留到下次读取。完整非法 header/record/phase/sequence 直接报错，不静默丢弃。
- 先红测缺失接口，再以 LF/CRLF 下每个字节截断点、CSV 引号/逗号、UTF-8、缺失文件和完整非法记录跑绿；[读取器结果](c10-data/final-trace-reader.txt)。
- 修后最终脚本在三点、十万、百万各完成12项检查；[最终三点](c10-data/os-input/final-3-summary.json)、[十万](c10-data/os-input/final-100000-summary.json)、[百万](c10-data/os-input/final-1000000-summary.json)。逐行复核19列、单调序号和检查结果。该次 ChecksOnly 不生成 P95，也没有用它替换已有性能样本。

输入/初轮证据提交 `c43f799`，最终 CPU 样本 `bde8164`，脚本保护/快照读取及最终三档证据 `9911957`。旧失败目录保留，未删除百万点行或降低验收规模。

## 实现和资源准入

- 核心 `interaction/` 提供 Editor、Candidates、MotionMailbox、ScreenIndex/linear oracle；`model::PointRefs` 提供显式引用。核心无 winit、Python 回调、计时器或同步 GPU readback 依赖。
- 原计划 PointScene 职责保留在示例 Demo 内：snapshot Vec、ID→slot、独立 generation、投影缓存、稀疏脏槽和退役 ID；没有导出同名 API。拖动热路径不克隆整份快照。
- 场景2..=1,000,000点；退役ID会话上限2,000,000；示例显式链接1,024；模拟回复队列8。非法/超限换场及渲染器安装失败保留原场景和pending。连续存在ID保留，退役ID不重用。
- 一个Editor、一个单槽MotionMailbox、一个当前投影缓存。换场取消旧capture、清候选/缓存并解绑引用。业务revision与host generation分离。
- ScreenIndex的128MiB准入包含owned point capacity、offsets、单查询最坏scratch/result payload；不包含allocator、host snapshot、Candidates、渲染器副本或驱动。该值不代表整个窗口RAM/VRAM上限。
- 零新buffer/binding结论针对被测数据primitive的resident patch；轴、文字、选择提示有各自生命周期。没有宣称跨primitive GPU原子性或完整Matplotlib Painter。

## 性能：端点分开

### 初轮真实 OS 拖动基线

Windows11 22631、i9-12900H；系统枚举Intel Iris Xe及GameViewer虚拟显示适配器，未映射计数器LUID到具体设备。DX12、framebuffer960×720 physical pixels、4×MSAA、22px散点；OS只枚举一个144DPI / scale1.5显示路径。

| 点数 | Picker | 注入间隔 | handler→submit P50 | P95 |
|---:|---|---:|---:|---:|
| 3 | scan | 35ms | 5.810ms | 8.310ms |
| 100,000 | tiles32 | 100ms | 6.842ms | 11.373ms |
| 1,000,000 | tiles32 | 300ms | 41.340ms | 47.023ms |

每档一批，12个预热提交移动帧后取120样本，nearest-rank P50/P95；含Trace开销，后台负载未隔离。端点为收到winit move的处理入口到surface成功提交后，排除首次冷拾取、OS投递排队与scanout。不同注入节奏不可用作统一吞吐比较。120样本全部按input_seq与时间差匹配，见[初轮原始数据](c10-data/os-input/)。

后续同机十万点批次P95为17.2545ms，表明初轮数值不构成稳定延迟保证；该次记录保留。最终脚本功能矩阵与性能基线分开归档；后续修复只在测试脚本，Rust窗口二进制未变。

### CPU 与离屏端点

- 固定视图已投影百万点热查询：tiles32 P95 0.148–0.192ms，scan5.621–6.825ms；不含投影/排序、候选构造、渲染。
- 最终相机变化冷路径3批×(12预热+120样本)：百万scan P95 **101.885–107.710ms**，tiles32 **172.450–174.822ms**，tiles64 **166.627–170.381ms**。包括相机/排序、投影、建表和查询，不含诊断克隆、Candidates或GPU。
- 百万完全重叠CPU完整返回百万ID：scan query P95 **11.813–13.376ms**，tiles32 **11.238–12.359ms**；Candidates构造另为 **40.804–44.967ms**。未做百万完全重叠GPU overdraw验收。
- 固定视图热查询建议2点并列留scan，10k/100k/1M用tiles32；窗口实际默认仍为scan，避免热查询优势掩盖移动相机冷成本。
- 离屏百万drag3批×(12+120)、单采样：update→submit P95 **45.887–108.531ms**，update→queue completion **82.991–149.121ms**。完成端点包含CPU和等待，无法代替GPU时间，不能与OS窗口数据拼接为一条链。
- 单点source32bytes，仍有一次全量CPU sort、**4,000,000 bytes index**、80bytes uniform；source局部不使整帧O(1)。

所有数据与条件见规模报告（历史记录已归档：`reports/c10-scale-picking.md`）。百万点不承诺60Hz、16.7ms或持续流畅拖动；烟测单次值不替代P95。

## 资源与最终回归

[资源报告](c10-resource-acceptance.md)：40轮install/draw/wait/patch/draw/wait/remove，5个renderer在批末drop；另有100k点、60,000ms窗口内部注入混合操作，87次提交/应用请求，移动输入/消费各25次，owner队列峰值1、拒绝0。12次重排解释scatter累计39 buffers/13 bindings。

60秒采样31次：Private Bytes峰值175.9MiB、Working Set185.1MiB；GPU内存6次查询，每次2个LUID实例，Dedicated均0，有用Shared实例末值100.617MiB、峰100.621MiB。短时观测不证明长期无泄漏；未采集百万点进程/显存峰值。API字节/对象计数不代表驱动驻留。60秒内部注入与最终真实OS矩阵为独立证据。

最终范围内回归：**核心22 + 窗口31 + 相机5 + GPU11 =69项不同测试通过**；all-features check、无GPU核心及CPU probe严格Clippy通过。最终脚本后再次跑三点/百万scan/grid smoke，确认至少350ms零提交、零应用请求、零data-line/scatter传输。CSV128→256同窗口更新、suspend/resize/zoom亦通过。

[回归原文](c10-data/final-regression.txt) · [CSV日志](c10-data/final-window-csv.txt)。另有PowerShell读取器回归；未冒称全仓库所有特性测试已跑。

全GPU严格Clippy仍为**exit101、35条主诊断**，保留为既有render/text债务；[逐条TSV](c10-data/final-gpu-clippy.tsv)。未将其标为通过，也未混改无关模块。

## 保留边界与下一阶段

- 当前只有一个144DPI OS显示路径，环境含虚拟显示驱动；数值scale1/1.5/2及边界取消测试通过，跨真实不同DPI显示器迁移仍缺测。未改变系统缩放。
- GPU timestamp、物理scanout、物理鼠标采样、注入到winit收件的OS延迟缺测。
- 多OS/不同GPU兼容矩阵、长期无泄漏证明、百万完全重叠GPU overdraw不属于已有验证承诺。
- 透视拖动、复杂选择/控件/多视图、透明曲面拾取及浏览器产品化后续处理。
- **C07**复用当前快照/编辑提案/关联回复和显式引用，接入真实Python拥有者；不让核心静默改业务数组，不另造绘图API。

无关`experiments/2026-11-20-gx-text-core-route/`保留且未提交；已有演示进程未关闭。
