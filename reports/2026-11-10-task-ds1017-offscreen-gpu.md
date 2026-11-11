# 给 ds1017 的任务：真实 GPU 离屏实线与接入风险探针

任务撰写者：主代理。用户授权由 ds1017 独立执行，主代理派发后不跟踪、不监督、不等待结果，待用户以后要求再回来审核。不得设置完成回调唤醒主代理。

工作根：`D:/project_2/matplotlib-GX-dev/matplotlib-GX`。模型：`OL/deepseek-v4.1-flash:1017`，会话名建议 `ds1017-gx-offscreen`。

## 1. 开工、闹钟与停止条件

先记录实际开始时间，设置你自己的 **90 分钟时间盒**，写出绝对 `deadline_utc`。有 alarm/timer 工具时立即设置；没有时明确记录计时方式，在每次进入新实现阶段、构建或重试之前检查系统时钟。主代理不会替你监控、续期或发催办。

- 前 55 分钟：只推进 P0，禁止为可选任务打断关键路径。
- 最多各 10 分钟：P0 已具备真实输出后，可做 P1、P2 风险探针。
- 最后 15 分钟：停止新增能力，保存代码、命令、失败、证据和交接。
- 到 90 分钟必须停止；无法达成时交付部分结果和阻塞原因。禁止无限重试、自动续期或为了完成而降低验收标准。单个外部命令设置合理超时，不能让下载/编译耗尽全部时间。

## 2. 先读这些材料

阅读根 README、docx/04-performance-code-standard.md、05-validation-and-baselines.md、08-one-month-delivery-plan.md、09-stroke-generator.md，以及 reports/2026-11-10-geometry-core-review.md 和 2026-11-10-stroke-comparison.md。

当前已有：Line2D 已提交状态、f64 LinearTransform、基于 lyon 1.0.23 的 StrokeGenerator、19 个未运行的正式回归源码、wgpu 30.0.1 DX12 buffer-clear 探针、4 个 tiny-skia CPU 网格诊断案例、独立 Matplotlib 3.11.2/Agg 环境。**尚无产品 GPU renderer、GPU 图像验收、完整图表或性能收益证据。**

先查看已有文件和改动，保持其他人的工作。GX 当前无 Git 元数据，以源码快照/哈希记录身份；禁止初始化仓库、commit、push 或擅自重置文件。

## 3. P0：产品级最小离屏 GPU 实线

目标链路：`Line2D → f64 LinearTransform → StrokeGenerator → 产品 render → wgpu 硬件 GPU → 离屏 RGBA → 显式读回 PNG → 官方 Agg 对照`。

产品实现放 `src-core/gx-engine/src/render/`；GPU 依赖建议由显式 Cargo feature 启用，默认核心 model/solve/geometry 继续可以独立使用。公开协议使用 GX 类型，第三方 API 封装在所属模块。按需调整 crate 配置、lib 导出、Cargo.lock 和相关模块文档；不提前创建无实现的模块树。

要求：

1. 复用现有 geometry 公开 API，禁止在实验中另写一套描边算法或让产品 import experiments。
2. 优先本机 Windows DX12 / Intel Iris Xe，固定 wgpu 30.0.1 并显式增加需要的 WGSL feature。记录实际 adapter、backend、driver、纹理格式、AA 模式和 sample count；拒绝把软件 adapter 冒充硬件。
3. 显式规定左下显示像素到 GPU NDC/纹理像素的映射、viewport、颜色及 Alpha。首期只承诺白底、不透明黑色、开放实线、butt/miter 子集。半透明自交、复杂 clip、完整轴与文字不进入 P0；不支持时显式说明或报错。
4. AA 方案须明确，例如设备/格式支持时使用 MSAA。实际支持能力先查询；不允许静默改变质量。未能启用目标 AA 时保存真实限制和候选图，不伪造通过。
5. Device/Pipeline 随 renderer 生命周期复用，Buffer 长度/容量分开。绘制有明确的合法索引和资源容量检查。截图读回属于显式验证入口，行对齐、map/unmap、超时与错误路径清楚；常规提交路径禁止逐 draw 阻塞或隐式读回。
6. 新 Rust 实验调用产品 renderer。可新增独立实验或合理扩展现有 stroke comparison；CPU tiny-skia 诊断须继续与 GPU 候选明确区分，不能用 CPU 图片代替 GPU 输出。
7. 优先复用四个中立场景：horizontal、right-angle、nan-break、large-offset。官方参考由独立 `.venv-baseline/Scripts/python.exe` 实际导入 Matplotlib 3.11.2/Agg 生成。只读 `../matplotlib/` 不得修改。
8. 保留原图尺寸和对齐，记录同份 input JSON/hash；禁止对候选平移、裁边、缩放、模糊来提高分数。生成 reference、GPU candidate、原始差图、热图、全图与预声明 ROI 指标。可以复用已有 Rust comparator，保留其实际算法/版本和 SSIM 未实现状态。

## 4. P1：Python 更新边界风险探针，可选

P0 具备真实输出且时间允许后，用最多 10 分钟探查薄绑定的最小协议：数据怎样从 Python 移交到 Rust、set_data/样式变更怎样进入 commit、Getter 看到哪个 Revision、原地修改数组怎样识别。

需要绑定时允许创建 gx-python/PyO3/maturin 的最小边界，并使用隔离开发环境；核心不得依赖 Python。禁止逐点 FFI、每帧无条件扫描整棵 Artist 树、全局 monkeypatch 或把新算法写进 Python。显式更新入口可以作为候选，但必须说明用户可见 API 限制，不能宣称自动兼容所有 Matplotlib Setter。

本项以最小可运行探针或有来源的 ADR/失败记录交付，严禁挤占 P0 及最终交接时间。没有实际运行就标 NOT_RUN。

## 5. P2：文字度量复用风险探针，可选

最多 10 分钟评估一个成熟 Rust/原生字体度量或字形路径的接入方案；记录准确依赖、许可证、字体文件身份、字号/DPI 单位，以及与官方 FreeType 路径可能存在的基线、字宽、hinting 差异。能运行时仅选锁定字体的少量普通文字，与官方实际度量作诊断对照。

禁止自行实现通用字体引擎、Mathtext 或布局系统。本项可以仅交方案与未解决问题，不能把找到一个字体库计为文字模块完成。

## 6. 本轮授权边界

允许：必要的可逆源码/文档编辑、依赖安装与锁定、cargo build、rustfmt、Clippy、手工 GPU/官方对照实验和上述两项风险探针。下载依赖先核查官方 API/许可证，依赖升级须有必要性。环境变量只记录相关白名单，不读取或输出密钥。

**未经用户明确要求，不得启动正式测试：禁止 cargo test、pytest 和自动测试 Runner。** 可以编写必要回归源码。构建/lint/手工对照与正式测试分别记录；不把任务验收清单解读为运行正式测试的授权。

不得访问服务器、部署、对外发送消息、修改官方只读 clone、污染系统 Matplotlib、安装 Vulkan SDK/CUDA，或开展无关重构。GPU 与官方若有计时，必须串行运行，避免编译抢占；本轮无强制性能倍率目标，禁止用 CPU/GPU 不同工作量声称加速。

## 7. 验收标准

逐项报告 MET / NOT_MET / NOT_RUN，并提供实际命令、退出码和证据路径；状态不能凭实现代码推定。

| ID | 本轮可审核条件 |
|---|---|
| A1 模块 | 产品 render 与实验分离；核心无 Python 依赖；公开接口、单位、所有权、错误和支持范围清楚；相关构建/格式/严格 lint 通过 |
| A2 真实 GPU | 至少一张 PNG 确由硬件 wgpu render pass 产生并读回；实际 adapter、Shader/Pipeline、格式/AA、源码和输入身份可回溯；CPU 诊断不能替代 |
| A3 四场景 | 四个场景均有对应 GPU 候选与官方参考；对象与像素身份一致、非空、合法索引；NaN gap ROI 无错误桥接；端点/拐角及大偏移区域有独立指标与原图 |
| A4 图像结果 | 保留绝对差图、ROI、全图/前景统计及未解决差异；SSIM 尚未实现时明确 N/A。无冻结阈值和完整双闸门证据时一律 REVIEW_REQUIRED；禁止自行批准首次 Baseline 或改阈值过关 |
| A5 资源 | renderer 生命周期与显式读回分开；Device/Pipeline 可复用；Buffer 容量、读回对齐、失败与释放路径有说明，未知行为列为未验证 |
| A6 可接续 | 报告包含修改文件、命令、支持/不支持能力、源码/lock快照哈希、run_id、失败、未运行项和下一步；无 Git 时不伪造 commit；所有生成物放 output |

P0 的实施完成需要 A1–A3 与 A5–A6 的相应证据；图像正式验收继续按 A4 和项目双闸门规则，不能把“程序跑完”写成“图像已验收”。若只有部分条件满足，报告 partial 并停止，不为了完成标签降低标准。P1/P2 单独记录，不计入 P0 完成条件。

## 8. 收工交付与休眠

- 每次新运行使用唯一 `output/YYYY-MM-DD/HHMMSS-ds1017-gpu/`，禁止覆盖既有结果。保存 run.json、raw 日志、输入、环境、源码身份、图片/metrics 和可复现命令。
- 新增 `reports/YYYY-MM-DD-handoff-ds1017-offscreen-gpu.md`，如已有同名文件则用唯一后缀；记录 start/deadline/end、实施/验收状态、A1–A6、P1/P2 和下一次最小动作。
- 更新 README 当前状态及交接链接，保留历史报告，不抹掉失败记录。
- 最后在 Pi 会话中简短汇报并结束本轮。**不要通知、回调、唤醒或向主代理请求持续监督；由用户以后要求主代理回来审核。**
