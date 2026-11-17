# C05 / C06 基础切片收尾：执行任务书

日期：2026-11-17。派发对象：负责本仓库收尾的执行助手。

## 0. 接单后立即执行

你的任务是完成本文件规定的代码准备、状态整理和交接；用户明确要求运行后，再完成规定范围内的验证与修复。逐阶段推进，不要每完成一项就停下来等下一条指令。

本文件是任务定义，未授予测试运行权限。用户当前约束为“不允许启动测试，除非我要求”。仓库历史授权、旧任务书和示例命令不能覆盖当前约束。

当前直接执行 A → B → C → D → E 的准备部分。运行尚未获准时，将对应项标为 `NOT_RUN`，继续完成其他独立工作，最后一次性交接。不能把准备完成写为验收通过。

工作目录：`D:\project_2\matplotlib-GX-dev\matplotlib-GX`。

先读这些文件，按顺序读，不要遍历整个历史报告目录：

1. `reports/2026-11-17-c05-c06-resumption-audit.md`。
2. `reports/2026-11-16-chart-frame-integration.md`。
3. `docx/04-performance-code-standard.md`。
4. `docx/20-gx-t-text-and-layout-plan.md`。
5. `experiments/2026-11-16-chart-frame/README.md`。
6. `experiments/2026-11-16-c06-text/README.md`、`schema.md`。

历史报告冲突时，优先核对后续源码和对应原始证据，保留历史说明。不得仅凭一篇旧报告恢复已修正的限制。

## 1. 最终目标与禁止扩展范围

最终目标：锁定现有 C05/C06 基础图表切片，让布局、文字、Offscreen 和 Surface 的当前能力、失败边界、验证证据与接手入口一致。

本轮交付包含：

- 一张逐项可追踪的联合验收表。
- 复用现有实验的确定性场景与必要诊断输出。
- 对已确认的本范围缺陷进行模块内修复。
- 一套可复现的运行步骤，以及明确的运行状态。
- 更新后的文档入口、收尾报告和机器可读交接。

禁止扩展：

- 不实现 T4 持久 Glyph Instance、T5 数字快路、T6 Atlas 淘汰系统；仅记录前置缺口。
- 不开发 Python 薄绑定、3D、Marker、新 Fill/Image 算法。
- 不实现任意角度旋转；现有边界为 0°/90°/180°/270°。
- 不实现任意文字与其他 Primitive 交错排序；本轮保持最终 Text Overlay。
- 不另建轴求解器、字体系统、Renderer、Atlas 或上传池。
- 不清理全仓格式，不升级依赖，不迁移大目录，不自行提交或推送。
- 不隐藏标签、减少曲线点数、降低画质、扩大阈值来换取通过。

遇到范围外问题，写入 `out-of-scope.md`，附源码位置和影响；继续其他范围内任务。

## 2. 写入范围与模块职责

| 职责 | 允许落点 | 约束 |
|---|---|---|
| 轴布局、最终 Anchor、Furniture | `src-core/gx-engine/src/solve/axes/**` | 不依赖 GPU 或 glyphon |
| 布局到文字身份与请求 | `src-core/gx-engine/src/render/chart/**` | 不重复计算 locator/formatter/布局 |
| 文字 Placement、Clip、Rotation、Transaction | `src-core/gx-engine/src/render/primitives/text/**` | 不拥有整帧 Submit/Present |
| Offscreen/Surface 编排 | 两类 Backend 中直接相关的文字和有序帧代码 | 只改已证实缺陷；维持共享实现与提交边界 |
| 实验宿主与独立对照 | `experiments/2026-11-16-chart-frame/**`、`experiments/2026-11-16-c06-text/**` | Rust 调产品，Python 限官方对照 |
| 定向契约源码 | `tests/unit/c05*.rs`、`c06*.rs`、`gx_t1_text.rs`、`gx_t2_layout.rs`、`gx_t3_text_render.rs` | 只补缺失行为和缺陷回归；禁止镜像实现的测试 |
| 文档、交接、产物 | 本任务相关 README、`docx/20*`、`reports/`、`output/` | 历史报告追加修订，产物使用新目录 |

共享 Cargo 文件仅在新增必要目标或修复门控时做局部修改。不得覆盖当前 Fill/Image 的依赖与注册项。

修改范围外共享代码前，先在任务记录写清具体调用链、现有接口缺口和为何局部修复不成立。涉及算法或所有权重构时列为阻塞，继续独立项；禁止临时绕过边界。

修复前写清：问题属于哪一层、唯一状态 Owner、输入/输出单位、失效条件。坐标偏差应修正对应 Placement 规则，禁止在两个 Backend 分别叠加常数偏移。

## A. 工作树与证据盘点

执行只读命令：

```powershell
git status --short
git log -8 --oneline
git diff --stat
```

在 `output/<实际日期>/c05-c06-closure-<唯一编号>/` 建立本轮目录，后文称 RUN。不得复用或覆盖旧 Run。

生成以下文件：

- `workspace-before.txt`：HEAD、初始 Git 状态、相关既有修改。
- `source-map.md`：用“公开入口 → 核心实现 → 调用者”描述下面六条链路，每条列实际路径和符号。
- `evidence-inventory.json`：历史文件路径、SHA-256、对应源码身份是否已知、适用范围。

必须盘点的六条链路：

1. `ChartLayoutSolver` → 最终 PlotRect → Tick Anchor/Box/Visibility。
2. Furniture → Title/XName/YName/Offset Slot。
3. `ChartTextAdapter` → 稳定 ID → Shape 复用 → `TextBatchRequest`。
4. `TextBatchTransaction` → Prepare → Encode → Commit/Abort。
5. Offscreen 有序帧 → 文字 Overlay → Submit。
6. Surface 文字资源 → Resize/Acquire → Encode/Submit/Present。

历史证据至少检查 `chart-frame-final`、`chart-frame-offset` 和 T3 v3 对应目录。只确认文件存在不能填 `PASS`；源码身份缺失就写 `UNKNOWN`。

完成条件：六条链路可定位，初始修改被记录，历史与本轮证据分开。完成后直接进入 B。

## B. 状态入口与验收表

创建 RUN 下的 `checklist.json` 和 `checklist.md`。每行至少包含：

```text
id / requirement / input / expected / entrypoint / status
source_paths / evidence_paths / reason / next_action
```

状态限定为 `NOT_RUN`、`STATIC_READY`、`PASS`、`FAIL`、`REVIEW_REQUIRED`、`BLOCKED`。静态检查只可给 `STATIC_READY`。历史通过放在独立 `historical_status` 字段。

按下表逐项建立记录，不可合并成“全部正常”：

| ID | 固定输入或变化 | 必须观察的结果 |
|---|---|---|
| AX01 | 普通 800×600、100 DPI、X=[0,10]、Y=[-1,1] | PlotRect 合法；轴、刻度、文字均存在；范围外刻度不画 |
| AX02 | 同一请求重复求解 | 命中产品缓存；稳定 ID；无新增 Shape；记录实际计数 |
| AX03 | 固定视图只更新曲线 | 轴布局不重算；文字内容与身份稳定 |
| AX04 | X/Y 分别反向，再同时反向 | 刻度值与屏幕方向一致；Anchor 与变换一致 |
| AX05 | X 改为 [1e6,1e6+10] | Formatter 字符串与 Offset Slot 一致；不重复加偏移 |
| AX06 | 平移、缩放后恢复初始范围 | TickSet/Placement 正确失效；最终状态回到初始语义 |
| AX07 | 800×600 → 320×240 → 原尺寸 | 确定性降级；恢复后布局不沿用小尺寸缓存 |
| AX08 | 96/100/150/200 DPI；8/10/18/24 pt | pt→px 一次；Metrics/布局按需失效；无陈旧 Glyph 尺寸 |
| TX01 | Title/XName/YName 与 Offset | Placement 使用最终可见 Bounds；名称互不覆盖 |
| TX02 | Latin、负号 U+2212、中文、混合文字 | 字体 SHA 与 Fallback 明确；无静默缺字 |
| TX03 | Bearing 明显的字形、Left/Center/Right 与垂直对齐 | Anchor→Pen/Baseline 使用唯一规则；与布局 Box 一致 |
| TX04 | 0/90/180/270° | Pivot、方向、Glyph Y Offset 正确；无重复绘制 |
| TX05 | 45°、NaN 等非法旋转 | 按现有协议 Typed Reject；不发布 Resident 成功 |
| TX06 | 半透明彩色文字覆盖曲线 | Alpha/颜色空间符合当前目标契约；无额外解码 |
| TX07 | 普通/空/部分裁剪、visible=false | 可见片段正确；空项跳过；不显示旧文字 |
| TX08 | 内容/字号/颜色/位置分别更新 | 按现有协议复用或 Refresh；不宣称已达到 T4 增量上传 |
| ID01 | Allocate→Retire→复用、重复 Retire、过期句柄 | Generation 生效；Typed Error；旧 ID 不命中新标签 |
| TR01 | 未 Prepare/未 Encode 就 Commit | 拒绝发布；不暴露伪 Resident |
| TR02 | Encode 失败或取消，再提交合法帧 | 失败不污染逻辑发布；下一帧恢复 |
| SF01 | 窗口绘制、连续 Resize、最小化/恢复 | 无普通刷新 Readback；跳帧状态明确；恢复后文字尺寸正确 |
| SF02 | Acquire Skip/Outdated/失败路径 | 不误报提交或完成；资源和逻辑状态保持一致 |
| SC01 | 已有 Fill/Image Scene 与文字 Overlay | 使用现有混合入口；不绕开共享事务，不新建上传器 |
| OR01 | C06 独立 Scenes/Oracle/Candidate/Comparator | 身份、输入、输出结构一致；保留真实差异与拒绝分类 |

表内参数用于确定性覆盖；若产品明确不支持某项，记录能力边界和 Typed Reject，不为通过新增范围外能力。场景输入中额外字段需保持已有 Schema 兼容。

更新文档时只处理以下矛盾：

1. README 的旧“样式键/颜色目标待修正”段落。
2. `docx/20*` 开头增加 T1–T6 当前阶段表和来源链接，保留原规格正文。
3. Chart README 统一实际 Present Mode 与 FPS 口径；区分已有 `--bench` 和仍缺的完整矩阵。
4. Chart 集成报告追加修订：已有人工窗口预览，自动交互验收待补。
5. 恢复核对报告链接本任务书与本轮收尾报告。

完成条件：每行都有执行入口或明确缺口，文档状态能追溯。直接进入 C。

## C. 补齐执行入口与修复确定性缺陷

逐项对照 B 表，优先复用已有正式契约和 Chart 实验。已有覆盖就链接已有用例，避免复制。

入口缺失时，在现有实验目录新增职责明确的私有模块：场景输入、场景驱动、证据写出分别组织。禁止把产品 Placement/Shape/Registry 逻辑复制进实验。

交互场景必须记录：输入事件、序号、请求视图/尺寸、实际呈现/跳过、最后完成状态。截图和诊断放在计时外。人工最小化需要操作人员时标记 `MANUAL_REQUIRED`，先完成自动可执行部分。

资源场景需记录逻辑对象数、现有可观察容量、提交/取消/完成边界。不可观察指标填 `null` 并注明原因；不要估算 Atlas 上传量填充空字段。

只对已定位的范围内缺陷改产品代码，每个修复在 `fixes.md` 写：

```text
问题 ID → 触发输入 → 根因层/Owner → 修复符号
→ 可验证预期 → 当前证据/未运行原因 → 兼容影响
```

本阶段可编辑代码和必要契约源码；当前禁止运行。不要为扩大可见性绕过私有状态，不把 unrelated 编译问题一并大改。

完成条件：每个未执行项有可运行入口，或明确依赖/人工阻塞；范围内已确认缺陷已修复或记录根因。直接进入 D。

## D. 静态检查与待授权运行清单

普通 `cargo check`、限定目标的 Clippy、格式检查允许执行，它们不得通过 Build Script 或包装脚本启动实验。若发现这种间接执行行为，先停止该命令。

按顺序执行，记录完整日志和退出码；失败先定位，修复后只重跑受影响项：

```powershell
git diff --check
cargo check --locked -p matplotlib-gx-core
cargo check --locked -p matplotlib-gx-core --features text
cargo check --locked -p matplotlib-gx-core --features "gpu-text experimental-depth"
cargo check --locked -p matplotlib-gx-core --features "gpu-text gpu-fill gpu-image"
cargo check --locked --manifest-path experiments/2026-11-16-chart-frame/Cargo.toml
cargo check --locked --manifest-path experiments/2026-11-16-c06-text/Cargo.toml --workspace
```

对修改的 Rust 文件执行限定文件/目标格式检查；禁止 `cargo fmt --all` 写入全仓。Clippy 限改动所属目标，保留实际命令；不要求顺手修复全仓既有 Warning。

检查依赖、字体、Python Baseline 是否存在时，先读文件和锁定环境声明。不得因旧 README 写“环境未准备”直接假定当前仍缺失；也不得自行更换官方 Matplotlib 版本、字体或源码 Commit。

创建 RUN 下 `runbook.md`，逐项写实际命令、工作目录、环境、预期产物、退出码含义、前置条件、授权状态。命令必须以当前 CLI 源码为准。

运行清单必须包含以下五组，当前只编写，不执行：

1. **CPU 契约**：`c05_axes_contract`、`c05_chart_layout_contract`、`gx_t1_text_contract`、`gx_t2_layout_contract`、`c06_text_primitives_contract`、`c06_text_transaction_contract`，Features 以 Cargo 注册为准。
2. **真实设备契约**：`gx_t3_text_render_contract` 与新增必要设备场景；明确 `GX_GPU_TESTS=1`，跳过不能记通过。
3. **独立 Oracle**：Validate Scenes → 官方 Oracle → Candidate → Comparator，四步串行；身份不符停止该组。
4. **Chart/Surface**：B 表中的图像、事件、取消恢复和混合场景；明确手工步骤与自动步骤。
5. **T3 补测**：仅补现有阶段闸门所缺同端点纯曲线/含文字对照和标签规模覆盖；本轮不开展 T4 实现。

已有命令中的注意点：

- `cargo run` 的 Cargo 参数置于 `--` 前，应用参数置于 `--` 后。旧 C06 README 的 compare 示例把 `-p text-compare` 放在 `--` 后，需要修正文档。
- C06 Candidate 源码 Usage 含 `--manifest`；核实默认值，Runbook 显式给出当前 Fixture Manifest 路径。
- 独立 Workspace 使用各自锁文件；不可因构建失败直接删除或重生成全部 Lock。
- 官方 Oracle 的 Version/Commit/Font 校验失败必须保留失败，禁止放宽约束。

### 获得明确运行要求后的执行规则

只执行授权覆盖的组；不将“运行 CPU 契约”扩展为 GPU、窗口或性能实验。明确授权全部五组时连续完成全部组及范围内修复，无需每组重新确认。

默认每个普通用例失败后，只进行一次根因修复和一次定向复跑；同一原因再次失败就记录 `BLOCKED`，继续其他独立用例。不得循环重跑等待偶然通过。

性能实验全局串行，计时期间不并行构建或跑其他 GPU 任务。输入、字体、DPI、输出语义和端点对齐后才能比较；记录预热、原始样本、p50/p95 与来源身份。吞吐与单帧完成延迟分开，Readback/PNG 不进入主绘制计时。

Comparator 的 MATCH 只表示该组比较结果；阈值未审核时总体仍为 `REVIEW_REQUIRED`。不调整阈值、减少场景或忽略失败。

## E. 收尾交付与判定

必须交付：

| 文件 | 必须内容 |
|---|---|
| `reports/<实际日期>-c05-c06-closure.md` | 当前结论、修改原因、验证范围、未完成项、证据路径、T3 前置缺口 |
| RUN `/checklist.json`、`checklist.md` | B 表所有 ID；每项真实状态 |
| RUN `/runbook.md` | 能直接复制执行的命令及明确前置条件 |
| RUN `/source-map.md`、`fixes.md` | 模块边界、每个修复的根因与作用范围；无修复时明确写无 |
| RUN `/evidence-inventory.json` | 历史与当前证据、SHA-256、适用源码身份 |
| RUN `/out-of-scope.md` | 范围外问题；无则写无 |
| RUN `/handoff.json` | 下列机器可读字段 |

`handoff.json` 至少包含：

```json
{
  "task": "c05-c06-closure",
  "head": "实际 HEAD",
  "workspace_dirty": true,
  "overall": "STATIC_READY",
  "runtime_authorization": "NOT_GRANTED",
  "completed": [],
  "changed_files": [],
  "checks": [],
  "not_run": [],
  "blocked": [],
  "evidence_root": "实际 RUN 路径",
  "next_action": "具体到入口与命令"
}
```

判定规则：

- 代码准备和静态检查完成、运行未获准：`STATIC_READY / RUNTIME_NOT_RUN`。
- 存在实际行为失败：`FAIL`；无法继续的对应项为 `BLOCKED`。
- 执行完成但图像阈值/能力审核未闭合：`REVIEW_REQUIRED`。
- 只有本轮要求全部完成、证据对应当前源码、运行无跳过冒充通过且审核闸门满足，才允许申请基础切片验收结论。
- 无论本轮结果如何，T4/T5/T6 分别维护状态，不随基础切片通过自动变为完成。

结束前重新读 Git Diff，确认没有覆盖别人的改动，没有全仓格式噪声，没有产品依赖实验目录。只新增本轮归属改动；不要清理其他工作树文件。

最终回复固定包含五点：做了什么；改了哪些模块；实际执行了哪些检查；哪些项未运行/失败及原因；下一步的具体入口。禁止只回复“完成”或“建议继续验证”。

## 3. 自主推进与停止条件

无需询问即可处理：现有接口适配、局部确定性修复、实验场景拆分、文档纠错、静态检查、完整交接。

只有以下情况暂停依赖该条件的工作：运行授权缺失；锁定官方环境/字体无法获得；需要改变已冻结语义或阈值；必须改动明确范围外的算法/所有权；人工操作无法自动完成。

暂停一个用例时继续其他独立项。把问题集中写进最终报告，附已完成工作和具体缺口。不要因一个 GPU 用例未获准就停止文档、代码准备和静态检查。

完成 A–E 后结束本任务。T4–T6 需要独立任务定义和前置闸门，不自动进入。
