# C07 无 GUI 语义闸门执行报告

## 结论与范围

**SEMANTIC_GATES_PASS / GX_BINDING_NOT_IMPLEMENTED。** 已按 [实施计划](../docs/superpowers/plans/2026-11-27-c07-semantic-gates.md) 完成三组参考探针：更新9项、多Axes40项、draw7项，共 **56项唯一参考观察全部通过、零跳过**。累计 **20个不同unittest通过**，包括新进程CLI、错误退出、严格JSON与目录防覆盖。

该结果固定官方行为和绑定前置约束，**不代表GX已支持56个API，不代表Python绑定、GPU多视图或C07已经结项**。C09/C10继续保持原声明域结项；交互API仍后置。未运行GUI、发送桌面输入、安装/下载依赖、修改Cargo或产品Rust代码。

## 基线与证据

- CPython **3.12.1**；解释器为项目 `.venv-baseline/Scripts/python.exe`。
- 官方wheel **Matplotlib3.11.2 / NumPy2.5.4**，backend **Agg**，来自现有基线环境；没有使用全局Matplotlib3.10.8或仅有pip的旧Agg venv。
- 只读源码参考commit：`d3ca9172e392048ec242b90e8423e88d1a3000b2`，运行时核查tracked文件无修改。wheel与参考checkout身份分别记录，未推定wheel由该checkout构建。
- [原始JSON](c07-data/semantic-gates.json)：schema1、环境版本/路径、5个Matplotlib运行源码SHA、6个探针源码SHA、每项expected/observed/measurements、计算所得counts。
- [完整测试日志](c07-data/semantic-tests.txt)：20 tests、OK。日志末的单项PASS来自注入小样本的runner单元测试；正式CLI固定56项完整catalog，禁止以该小样本代替。
- 正式批次 `output/c07-semantics/run-001/evidence.json`，原始控制台 `run-001.log`。专用MPLCONFIGDIR位于输出父目录的临时子目录，采集后清理；证据记录的配置路径用于身份追溯，不承诺该临时目录长期存在。
- 图像差异在内存RGBA中比较，无固定临时PNG。Agg仅用于官方CPU参考，不是GX的产品fallback。

## 实际完成的三组观察

### A. 更新、Getter、所有权：9项

| 观察 | 实测结论 |
|---|---|
| set_data输入所有权 | 对被测ndarray，Setter存储的原始数组与输入不共享内存；之后修改输入不改变已存数据。 |
| orig Getter | 重复Getter返回同一个存储对象；通过该对象写入会改变原始数据。 |
| 缓存失效 | 原始数组经Getter修改后，已recache的processed数据保持旧值；recache_always后才体现该修改。原始数组发生变化与渲染缓存失效需要区分。 |
| 非连续输入 | 6元素float64 strided view与存储/processed数组不共享内存。未据此承诺所有dtype/容器行为。 |
| 空与非有限值 | 空xy形状[0,2]；NaN/Inf通过finite mask记录，不输出非法JSON数值。 |
| 样式与数据 | set_color/linewidth/visible保留原始x/y对象；set_data替换它们。重复set_color仍可置stale，不能假定官方有no-op revision抑制。 |
| 属性回调 | set_color/set_xdata没有触发add_callback订阅的pchanged；显式pchanged能触发。仅靠add_callback无法覆盖标准更新。 |
| animated | 临时stale_callback收到普通变化，animated情况下不传播。不能把普通stale链当成所有Artist的统一变更日志。 |
| shape错误时机 | x长度3/y长度2的set_data成功，get_xydata才抛ValueError；原始容器已改变，不能宣称Python Setter具备Rust事务回滚语义。 |

**协议决议：** 保留官方Setter/Getter，不采用旧ADR建议的自定义公开commit/快照Getter。内部revision、拥有型Rust快照和事务仍可使用，但不能改变Python公开对象行为。仅靠pchanged订阅的方案不进入实现。

**仍待验证的候选机制：** 在显式draw/提交边界，对已登记的支持对象做类型化状态解析，区分结构、数据、样式、变换。O(Artist数)枚举与O(数据量)复制分别计数；不在原生每个motion帧扫描整棵Python树。对象/路径身份能否充分识别支持范围内的数据更新，需要后续定向测试，不能由本次9项直接推导。任意可写数组原地修改与缓存语义须单列能力边界，不能静默换成每帧全数组hash。

### B. 多Axes、共享轴和生命周期：40项

- **8项形状：**1×1、1×3、3×1、2×2各有squeeze=True/False，保留scalar/ndarray维度、Axes身份及Figure归属。
- **25项共享模式：**sharex/sharey分别取none/all/row/col/True，检查共享关系矩阵、major/minor Ticker身份、程序化范围传播和刻度标签可见性。相同上下界触发warning并扩展为有限非零区间。
- **7项布局/生命周期：**2:1宽度比例、重叠Axes与zorder、尺寸变化、删除重建、Figure.clear、第二Figure隔离、部分越出画布的add_axes。
- Resize观察中，Figure由400×300变为800×600，normalized位置不变，pixel bbox加倍。该结果只验证官方对象状态，没有声称OS Resize或GX surface已通过。
- 全部采集前后Gcf管理器及rcParams保持一致；对象由测试独立创建，未操作用户现有窗口。

**协议决议：** 复用官方subplots/GridSpec构造和公开返回对象。基础多Axes及线性sharex/sharey进入基础API切片，不与跨视图选择/3Dshareview混为一项后置交互。

Rust侧必须消费各Axes的独立bbox/范围/clip及明确资源归属，最后组装Figure帧。官方允许部分越界Axes，当前Rust AxesRequest的画布内准入不能直接作为兼容层的同义检查。重叠Axes的层次与各自Artist顺序需要分开维护。本次记录参考排序属性，尚未验证GX的多Axes像素合成。

### C. draw与测量：7项

| 观察 | 实测结论 |
|---|---|
| 延迟范围 | 未先调用get_xlim时，内部诊断区间为[0,1]且viewlim待更新；draw后xlim为[9.5,20.5]，覆盖[10,20]数据。私有诊断字段已明确标识。 |
| processed数据 | set_data后draw更新processed xy并清Line2D stale；不据此宣称set_data自动完成relim/autoscale。 |
| DrawEvent | 每次draw收到一次事件，canvas/Figure/renderer身份匹配，disconnect后不再收到。 |
| Figure stale | draw后clean，样式修改传播stale，下次draw清除。 |
| 可见输出 | 红线改蓝后200×200 uint8 RGBA发生变化，前后SHA记录。没有做GX与Agg像素对照。 |
| Agg draw_idle | 两次顺序调用产生两个draw事件。未验证GUI事件循环合并，也未宣称该结果适用于GUI backend。 |
| DPI/字体 | 打包DejaVuSans、12pt、文本“GX C07”：72/144DPI时10pt对应10/20px；宽/高/下伸分别[45,9,0]/[90,18,0]。这组数值不推广到其他字符串、字体或Rust文字实现。 |

字体SHA256：`3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22`。宽/高要求非零，下伸允许0。

**协议决议：** draw必须承担已冻结范围内的延迟语义工作和事件责任，不能缩减成present一个旧GPU帧。布局/轴/文字的权威与原生处理边界必须明确，以免双重布局/投影。公开回调只在合适的宿主边界触发，不能在Rust图元热循环逐点回调Python。GPU submit、completion和显式像素读回继续分开。

## 测试装置与失败记录

1. 三个任务分别先写测试，红测均为缺少对应模块；原始日志保留在`output/c07-semantics/task{1,2,3}-red.log`。
2. Task2首次绿测命令实际报错：RcParams.copy仍为受限映射，pop backend抛KeyError。修复为构造不含backend的普通dict，再进入rc_context；未改语义预期或减少40项。失败记录`task2-green.log`，修后`task2-green-2.log`通过。
3. Task3累计`task3-green.log`及加固断言后的`task3-final.log`均为20个unittest通过，包括：错误baseline不执行collector、失败case/异常退出1、重复/空catalog及非有限JSON拒绝、旧目录字节不变、新进程完整CLI与复用拒绝、环境变量恢复。
4. 正式证据哈希复核第一次shell命令返回非零；字节检查确认Windows jq给TSV值附加CR，6个十六进制SHA内容均一致。移除传输行尾CR后全部匹配；未修改JSON或探针来迎合哈希。
5. Task1提交`9b5a906`，Task2提交`8795d21`；Task3的原始运行通过源码SHA绑定本次实现。临时失败路径测试与正式56项参考观察分开计数。

## 后续最小绑定切片建议

保持 [调查报告](c07-api-integration-investigation.md) 的顺序，下一份计划聚焦 **标准Figure/Axes/Line2D的无GUI薄绑定**：

1. 入口沿标准Matplotlib backend与现有对象，不新增plot API；绑定构建方式、依赖版本/锁文件、Python支持范围先定案。当前只验证固定参考环境，不等于产品只支持该Python patch版本。
2. 初始登记Figure/Axes/Artist身份与关闭责任，单Axes线闭环即可预留多Axes归属；不写全局可变Renderer单例。
3. 针对原生支持的线性/Line2D子集，验证创建→数据/样式更新→draw→Getter/错误→销毁；拒绝未支持Artist/参数应在部分提交之前发生。
4. 原生数据与样式失效分别测量；把官方Setter复制、NumPy规范化、FFI复制、native prepare/encode/submit列为不同成本，不能宣称NumPy自动零复制或整帧O(1)。
5. 先核查现有per-line请求如何承载独立变换/clip，避免为最小线切片先重构所有fill/image/marker路径。多Axes组装、轴/文字权威仍需验证，不能用本次官方参考的40项替代。
6. 后续窗口show/block/pause、多Figure、Resize/close、线程/GIL必做契约保持登记；无GUI首个绑定切片不会删除它们。3D保持必做，公开编辑/联动继续后置。

**本轮尚未验证：**PyO3/NumPy边界、GIL/借用/异常映射、GX API返回值、native多视图合成、GUI事件循环、Rust文字一致性及任何端到端性能。二维图元/ink历史待复核与35条GPU lint旧债继续独立记录。

下一步可据本报告写最小绑定实施计划；新增依赖下载/安装须另行征得博士同意。没有独立子代理评审，本轮为Native执行、测试和自审。

## 复跑

仓库根目录Bash，使用已有环境；OutputDir必须为新目录。

```bash
MPLBACKEND=Agg MPLCONFIGDIR=output/c07-semantics/test-config PYTHONNOUSERSITE=1 \
  .venv-baseline/Scripts/python.exe -m unittest discover -s tests/python -p 'test_c07_*.py' -v
PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe -m tools.c07_api_probe \
  --output output/c07-semantics/run-new
```

CLI退出0、strict JSON中counts为56/56/0/0是本参考闸门通过条件；任何case失败、版本不符、collector异常或目录复用返回非零，不安装依赖自愈。
