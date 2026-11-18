# 原生二维图元底座：单人执行任务书

> 运行授权更新：用户已另行要求开展测试、实验和速度比较。后续验证统一按 `tmp/native-primitives-closure/validation-task.md` 执行，授权仅覆盖该任务范围。当前任务的开发历史说明保留。

日期：2026-11-17。任务 ID：`native-primitives-closure`。

## 0. 接单指令

你负责接续当前 Checkpoint，收好 Fill/Image 产品路径，修正并接入 Marker，交付统一的原生二维图元底座。按 S0→S5 连续执行，完成一项立即推进下一项，禁止逐步等用户催促。

本任务允许修改明确列出的内核代码。所有共享文件由你串行维护，不派发其他助手同时改内核。

本任务不含 C07 Python 接入、C09 三维实现、T4–T6 文字重写、玩具窗口或动画性能。S5 只输出 C09 前置接口交接，三维功能另立任务。

用户当前规定“未经明确要求不启动测试”。本文件只授权开发准备、代码修改、静态构建与交接，不能当作测试/GPU/出图/测速授权。若后续用户明确要求运行，记录原话和覆盖范围，再执行相应组。历史文档中的默认授权不覆盖当前要求。

当前起点：Fill/Image 已存在产品实现；Marker 仍在实验目录。不得按旧报告假定三者都需要从零实现。

## 1. 先读清单与依赖图

工作目录：`D:\project_2\matplotlib-GX-dev\matplotlib-GX`。

依次阅读，按需定位源码，禁止把读完整个 reports 当作开工前提：

1. `reports/2026-11-17-workspace-checkpoint.md`：当前工作区与证据分界。
2. `reports/2026-11-17-kernel-finalization.md`：最新文字/Surface 修正与开放项。
3. `docx/04-performance-code-standard.md`：性能、失效、职责规则。
4. `docx/27-fill-product-integration.md`、`28-image-product-integration.md`。
5. `reports/2026-11-17-fill-product-validation.md`、`2026-11-17-image-product-integration.md`。
6. `reports/2026-11-17-marker-re-review.md` 与 Marker 当前源码。此报告是历史问题清单，不能替代当前源码判断。

依赖箭头表示调用/消费方向。产品不引用实验实现。

```mermaid
flowchart TD
    INPUT[原生调用者：数据 / Revision / View] --> SOLVE[solve：f64 Transform / Axes / Text Metrics]
    INPUT --> COLLECTION[Primitive Scene：CPU Authority / Handle Generation]
    SOLVE --> COLLECTION
    COLLECTION --> PLAN[Backend Scene Coordinator：排序 / Support / Frame Plan]
    PLAN --> FILL[Fill：Mesh / Resident Buffer / Encode]
    PLAN --> IMAGE[Image：Texture / LUT / Dirty Rect / Encode]
    PLAN --> MARKER[Marker：Resident Instance / Transform / Encode]
    PLAN --> STROKE[既有 Stroke：GPU Pulling / Join / Cap]
    FILL --> UPLOAD[Core FrameUploads：Token / Buffer Copy / Texture Copy]
    IMAGE --> UPLOAD
    MARKER --> UPLOAD
    STROKE --> UPLOAD
    UPLOAD --> ENCODE[同一 Encoder：Uploads → Compute → Ordered Draw]
    ENCODE --> TEXT[既有 Text：最终 Overlay]
    TEXT --> SUBMIT[Backend：Submit / Commit / Abort / Present]
    SUBMIT --> TARGET[Offscreen 或 Surface]
    EXP[实验 / Oracle / Tests] -.调用公开产品 API.-> PLAN
    C09[后续 C09：Camera / Projection / 3D Primitive] -.复用接口；本轮不实现.-> PLAN
```

唯一 Owner：

| 状态 | Owner | 禁止重复拥有 |
|---|---|---|
| 原始数据、Style、Revision、存活 Generation | 对应 Primitive Scene | Renderer 不成为第二份可变数据权威 |
| Locator/Formatter/轴布局 | `solve/axes` | Primitive/Backend 不另算 |
| Resident GPU Buffer/Texture/Binding、Pending 标记 | 对应 Primitive Renderer | 调用者不直接改资源 |
| Staging、FrameToken、提交后回收 | `render/core/memory/upload` | Marker 不自建上传池 |
| Painter Rank、批次屏障、帧成败 | `render/backends/scene` 与 Backend | 点序号不能消耗 Artist Rank |
| Encoder/Submit/Present/Readback | Backend | Primitive 不私自 Submit/Wait/Readback |

## 2. 写入范围与不变量

优先修改：

- `src-core/gx-engine/src/render/primitives/{fill,image,marker}/**`。
- `src-core/gx-engine/src/render/backends/scene/**`。
- Offscreen/Surface 的 `scene.rs` 与 Offscreen `depth/scene.rs`。
- 必要的 `mod.rs` 导出、Core Cargo Feature/Target 注册。
- 必要的 Core Upload 扩展：仅为新增真实 Operation/生命周期需求，不复制上传器。
- 定向 `tests/unit/gpu_{fill,image,marker}.rs` 与内核专用非交互验证驱动。
- 本任务文档、报告、RUN 产物。

禁止修改玩具 `experiments/2026-11-16-chart-frame/**`；禁止为了本任务推进 T4/C07/C09；禁止恢复 CPU Stroke 三角化；禁止增加全局 Renderer/Device 单例。

必须保持：

1. 同一帧有统一排序、Encoder 与提交 Owner。正常产品帧一次 Submit；恢复提交若存在则独立计数，不能隐藏。
2. 静态数据驻留；Pan/Zoom/Resize 改 Transform 参数，默认不逐点 CPU 映射再上传。
3. 数据变化的 O(N) 校验、精度编码、上传允许存在，必须按真实更新规模计量。
4. 禁止每 Marker 点一次 write_buffer/Draw、每 Artist 一份 Pipeline，或临时重建全量 Collection。
5. `f64 anchor + f32 local` 或已存在的等价精度协议；不能直接把大世界坐标强转 f32。
6. Frame Abort 不发布伪 Resident；下一合法帧能从 CPU Authority 恢复。
7. Text 继续最终 Overlay，不扩展任意文字与图元交错排序。
8. 数据空间坐标由 GPU View Transform 消费；普通 View 变化不能伪装成 Data Revision。

## S0. 建立当前状态，直接进入 S1

创建新目录 `output/<实际日期>/native-primitives-closure-<唯一编号>/`，以下称 RUN。

记录 HEAD、git status、源码/锁文件 SHA。先检查已存在实现：

| 项 | 实际起点 |
|---|---|
| Fill | `render/primitives/fill`、`FillScene`、共享 Mesh Arena、已有产品测试 |
| Image | `render/primitives/image`、`ImageScene`、Texture Upload、LUT、Dirty Rect |
| Scene | `SceneFrame` / `SceneItem` / `SceneResources` 与两个 Backend |
| Marker | `experiments/primitive-spikes/marker/src/candidate`，尚无产品目录 |
| 上传 | `render/core/memory/upload`，Buffer 与 Texture Operation 已有接入 |

生成 `state.md`：每项用“源码入口/当前支持/缺口/下一动作”四列说明。若内容已实现，记保留，不能重新搭一套。

生成 `checklist.json`，行 ID 固定为 F01–F04、I01–I05、M01–M06、X01–X05、H01–H02。字段：id、requirement、source、status、covered、missing、command、evidence、next_action。

状态：`TODO / IMPLEMENTED_NOT_RUN / STATIC_CHECKED / PASS / FAIL / BLOCKED / REVIEW_REQUIRED`。只有该行完整要求对应当前源码实际验证通过，才记 PASS。

## S1. 收好共享上传、排序和 Fill/Image 接口

沿实际调用顺序读 `SceneFrame → prepare → encode → submit → commit/abort`，逐项处理：

| ID | 要求 | 遇到问题时的固定动作 |
|---|---|---|
| F01 | 简单凸/凹多边形及已支持 Band；非法拓扑 Typed Reject | 已实现就保留；禁止增加 Holes/任意自交填充规则 |
| F02 | Style/View 更新不重新三角化、不上传未变几何 | 若更新表把 Style 当 Data，修正 Revision 依赖；禁止缓存旧画面假成功 |
| F03 | Grow/删除复用/Abort 后恢复 | 修正权威 Shadow、Generation 与提交边界，复用现有池 |
| F04 | Fill 前后穿插 Stroke/Image 时保持顺序 | 在 Scene 命令流设置 Barrier；禁止跨屏障合批 |
| I01 | Nearest RGBA8/R32Float、Norm/LUT、Origin/Extent | 复用现有实现；Bilinear 返回 Typed Reject，不升级支持范围 |
| I02 | View/Style/Data/LUT 分别失效 | View 不重传像素；Norm 改参数；LUT 只改 LUT；数据才改源纹理 |
| I03 | Dirty Rect 及尺寸/格式改变 | 校验越界与字节溢出；按现有 Texture Operation 上传并更新绑定 Generation |
| I04 | 准备后取消、提交后完成、资源删除复用 | 不把 Prepare 当正式发布；修正 Pending/Committed，不另建即时 Queue 写路线 |
| I05 | Nearest 非整数缩放、反向 Extent、Clip 的产品验证入口 | 搬运输入并调用产品，禁止把实验算法重新复制进产品验证驱动 |

S1 完成条件：已有产品代码去重保留，以上每行至少 `IMPLEMENTED_NOT_RUN`，缺失代码已经补齐；运行未授权时不填 PASS，继续 S2。

## S2. Marker 机制修正，先核对当前代码

先查 `candidate/pipeline.rs` 和三个 WGSL：当前已经出现“一 Collection 一 Rank + LessEqual”。因此先核对源码与最新证据指纹；旧报告提出的微深度问题若已修，不能再重复改一次。

本轮冻结 Marker 子集：Circle/Square/Triangle；s 单位 pt²，物理尺寸 `sqrt(s)*dpi/72`；填色、不透明/半透明；矩形 Clip；固定 Collection 内点顺序。空集合合法且不发 Draw。描边复用已有已验证实现；没有相应正确性证据时 Typed Reject，不默默忽略。

| ID | 操作与条件 |
|---|---|
| M01 | 全部点同一 Collection Rank，撤掉每点微深度。当前已修则记录来源，保留实现 |
| M02 | Marker 使用同平面可重复混合的既定 LessEqual 深度策略；不得直接套 Stroke 的 Less 自交去重 |
| M03 | 固定 2/3 点，同心/部分重叠、红绿蓝不同 Alpha、交换顺序；建立真实像素裁决入口 |
| M04 | Vertex/Instance 上限使用 checked 算术；超容量 Typed Reject，禁止静默 `min`/截断点数 |
| M05 | 数据坐标与 View 解耦；当前 `view` O(N) CPU 重建的代码只保留实验历史，不搬入产品 |
| M06 | 稳定/换色/View/Data/删除复用的 Revision 更新表与明确 counters |

M03 若未获运行授权：完成最小验证驱动、静态编译，记 `IMPLEMENTED_NOT_RUN`。可以继续 S3 生成默认关闭的 experimental 产品实现，不能启用默认 Feature 或宣布 Marker 已验收。

若授权后 M03 失败：保留像素/输入，只修 M01/M02/颜色契约的根因，禁止调阈值或减少 Alpha；最多一次定向修复复跑。同因仍失败，Marker 标 BLOCKED，继续 Fill/Image 独立工作与 S5 交接。

## S3. Marker 产品接入

新增 `gpu-marker` Feature，默认关闭；依赖现有 `experimental-depth`，不引入 Fill Tessellator。独立组合必须能编译。

按职责新增 `render/primitives/marker/`，入口导出 MarkerScene/MarkerHandle/MarkerStyle/必要输入类型；私有子模块分离：输入校验、精度编码、Resident Resources、Pipeline、Encode。可以合并很小且同职责的文件，禁止新增无职责的转发层。

逐项实现：

1. CPU Scene 保存真实数据与 Style，Handle 含 Owner/Slot/Generation；旧句柄不能访问复用槽。
2. Resident Instance 保存 anchor-local 数据坐标、大小与必要属性，统一 Collection 参数保存 Transform/Clip/Rank；不能每次 View 变化重写 Instance。
3. Precision Budget 随视图验证。超预算返回明确错误；禁止静默改 Anchor 再声称零上传。
4. Shared Uploads 接收 Instance/参数 Dirty Range，按 FrameToken 跟随统一 Prepare/Encode/Submit/Abort；热帧复用容量。
5. `SceneItem::Marker` 加对应 cfg，SceneFrame 借用 Collection/Order/Draw 数据；不把原始点复制进 Frame。
6. SceneResources 持有 Marker Renderer，复用共享排序；Marker 作为 Fill/Stroke/Image 的合批屏障。
7. Offscreen 与 Surface 调用同一 Prepare/Encode 机制，Backend 独占 Submit/Present；保持 Text 最终 Overlay。
8. SceneReport 增加真实 Marker 统计：实例数、Draw 数、Instance/参数上传字节、Buffer/Binding 创建数。无法观测的指标保留空值。

产品禁止 `use experiments`、文件路径导入候选代码或从 output 加载运行实现。复用候选公式时移入正式私有模块，并保留来源/许可证说明。

## S4. 联合契约与静态检查

| ID | 必须具备的行为 |
|---|---|
| X01 | Fill→Marker→Stroke→Image→Marker，再 Text Overlay；Painter Order 清晰，屏障正确 |
| X02 | 同一对象 A→B→A，保留同一 Renderer/Scene；静态重画、View、Color 分别测 |
| X03 | Prepare 后 Abort、失败帧后合法帧、删除再复用、Grow；无旧句柄/旧绑定/旧统计污染 |
| X04 | 同一 Renderer Resize 小→大→原尺寸；资源存活，最终画面与对应基准一致 |
| X05 | 静态点/几何/纹理零重复上传；View 只更新必要参数；普通显示零 Readback |

联合验证必须调用产品 API。只新增非交互、确定性内核验证驱动；禁止恢复玩具窗口开发。

先做静态检查，逐项记录日志和退出码：

```powershell
git diff --check
cargo check --locked -p matplotlib-gx-core
cargo check --locked -p matplotlib-gx-core --features text
cargo check --locked -p matplotlib-gx-core --features gpu-fill
cargo check --locked -p matplotlib-gx-core --features gpu-image
cargo check --locked -p matplotlib-gx-core --features gpu-marker
cargo check --locked -p matplotlib-gx-core --features "gpu-text gpu-fill gpu-image gpu-marker"
cargo clippy --locked -p matplotlib-gx-core --lib --features "gpu-text gpu-fill gpu-image gpu-marker" -- -D warnings
```

新增测试 Target 按真实 Feature 注册并静态编译。不要把 Image 专属 import 放进 Fill-only Target 且忘记 cfg；不要通过让 gpu-fill 强依赖 gpu-image 掩盖门控缺陷。

若编译错误来自本轮改动：修后重查受影响组合。若来自已有不相关代码：记录具体错误和基线差异，只做最小必要兼容修正；禁止全仓格式化/升级依赖。必要依赖已在锁文件则直接复用；无必要不得新增第三方依赖。

运行阶段只有用户明确要求后启动，按范围执行：CPU 契约 → 2/3 点 Marker 像素 → 小型混合帧与生命周期 → 官方固定版本对照 → 最后性能。上游正确性失败就不跑大规模性能矩阵。

性能先用 1k/100k Marker，静态/View/Style/Data 四类独立汇总；两臂消费同一冻结状态；Model Update、Prepare、Encode、Submit、Completion 端点分开。必要 CPU 工作不得放到计时外。没有 Raw Samples 不填性能 PASS。

## S5. 最终交接与结束

| ID | 交付 |
|---|---|
| H01 | 更新 README/docx 索引、支持表、失败边界、唯一报告与源码身份 |
| H02 | `c09-readiness.md`：列出可复用 Target/Upload/Scene/Text 接口和三维仍缺的 Camera/Projection/Geometry；本轮停止在这里 |

生成 `reports/<日期>-native-primitives-closure.md` 与 RUN 下：

- `checklist.json` / `checklist.md`：22 项逐行真实状态。
- `changes.md`：文件职责、唯一 Owner、每项变更原因、热路径工作表。
- `runbook.md`：可复制命令、Feature、运行授权状态、产物路径与退出码。
- `identity.json`：HEAD、锁文件/源码/字体/实际 Binary 哈希；无 Binary 则说明未构建。
- `handoff.json`：本轮状态、已完成、未运行、失败、阻塞、风险、下一条具体动作。
- `c09-readiness.md`。

收尾判定：

- 代码与静态组合全部完成、运行未授权：`IMPLEMENTATION_COMPLETE / RUNTIME_NOT_RUN`。
- 运行过但缺正式对照/阈值审核：`REVIEW_REQUIRED`。
- 有实际失败：对应行 FAIL/BLOCKED，保留其他已完成项，禁止宣布总体 PASS。
- 只有所有要求、当前源码证据与审核闸门齐备才申请完整验收结论。

完成后不要自动进入 C09/T4/C07，不自动提交或推送，交付可审查 Diff。不得用“建议后续验证”代替完整 Runbook 和逐项缺口。

## 3. 遇到 A，就执行 B

| 遇到 A | 执行 B |
|---|---|
| Git 初始有新改动 | 记录归属，局部接续；不 reset/stash/clean，不覆盖 |
| 旧报告说缺类型，源码已经有 | 用当前调用链核实，保留实现，更新状态；不重复造类型 |
| Marker 微深度已改为一 Collection 一 Rank | 核对 Pipeline/WGSL 一致性与证据，跳过重复修正 |
| 未获得测试/GPU授权 | 完成代码、驱动、静态编译和交接；状态 NOT_RUN；继续独立开发 |
| 透明点覆盖颜色错误 | 先查 Rank/Depth Compare/Depth Write，再查颜色空间/Alpha；不得减少点数 |
| View 导致逐点重传 | 查坐标是否提前变显示像素；恢复数据坐标+GPU Transform，分离 Revision |
| 数据实际改变 | 推进 Data Revision 并上传必要区间，不能沿用旧 Revision 假装命中 |
| 静态仍有大上传 | 从统计定位源数据/参数/绑定变化，修失效根因；禁止屏蔽计数 |
| Marker 点数超 Device Limit | Checked Error，附请求/上限；禁止截断后成功返回 |
| 少数子集不支持 | Typed Reject 并更新支持表，不用旧像素/旧帧兜底 |
| Frame Encode 失败 | 丢弃 Encoder、Abort Pending、不发布新报告；验证下一合法帧恢复入口 |
| 需要共享上传新操作 | 扩展 Core Operation 并沿用 Token；禁止 Primitive 新建上传池 |
| 无法观察 Atlas/GPU指标 | 填 null/NOT_AVAILABLE；不估算数字 |
| 比较器测的是不同物理量 | 先冻结量与单位；保持 REVIEW_REQUIRED；不得自行放宽阈值 |
| 某条测试无匹配用例或被跳过 | 记 NOT_RUN，修命令/Feature/门控；不能记 PASS |
| 同一缺陷定向修复后仍失败 | 记录根因与最小输入，停止该分支大测，继续其他独立项 |
| 发现需改 T4/C07/C09 才能完成的需求 | 写进范围外清单，维持当前明确子集；本轮不扩展 |
| 阶段完成 | 直接进入下一阶段，不等用户逐步推动 |
| S0–S5 完成 | 一次性交接：实际代码、静态检查、运行状态、缺口、C09接口准备 |
