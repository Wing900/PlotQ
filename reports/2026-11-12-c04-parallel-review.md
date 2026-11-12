# C04 三工兵交付审查与下一轮任务

日期：2026-11-12。范围：B 顺序、C 矩形裁剪、D Alpha 原型。A 的 C03 收尾仍在进行，用户明确要求保留，本轮不修改、不提交、不清理 A 的文件。

结论：B/C 的独立模块可接入静态编译，尚未完成 renderer 接线或行为验收。D 的覆盖率再合成方向可以继续研究，但有阻塞问题，原接线建议不得直接应用。C04 状态仍为 IMPLEMENTING，不能报告图像/资源/性能 PASS。

## 1. 已完成的审查与集成

- 读取 B/C/D 的产品文件、测试源码、独立驱动与交接说明；对照本地 Matplotlib 3.11.2，commit `d3ca9172e392048ec242b90e8423e88d1a3000b2`。
- B：有限 zorder 校验、signed zero 相等、insertion_index 和 slot 明确 tie-break；输入保持只读，Artist 子 pass 不在排序模块中拆开。重复 insertion_index 的 slot fallback 是明确的 GX 规则；复现 Matplotlib 稳定排序时调用方仍须提供正确列表位置。
- C：f64 display pixels、画布求交、y 翻转、`floor(v+0.5)`、空裁剪和 Unclipped 恢复状态具有独立契约。源码依据 `RendererAgg::set_clipbox`；GPU/MSAA 边界图像仍待验证。
- 集成 owner 新建 `draw/mod.rs` 并从核心 `lib.rs` 导出 order/clip，保持无设备依赖；核心 Cargo 登记 `c04_order_contract` 与 `c04_clip_contract`。它们已进入真实核心库和测试目标的静态编译。
- 尚未应用 B/C 的 renderer patch。新的 frame slot、Line/Path 交错顺序、逐项 scissor 与窗口/离屏共享接线交下一轮 B 独占。
- D 的 coverage/composite 保留为未接线 prototype 源码，未从产品 render 模块导出；现有透明输入继续拒绝。保存原型不代表批准默认运行。

## 2. D 的阻塞项

### P1：scene MSAA attachment 被 Discard 后再次 Load

`tmp/c04-alpha/wiring.md:289–295` 建议每层 resolve，并始终 Discard scene MSAA attachment；但前文 frame loop 又要求后续层 Load 该 attachment。Resolve texture 保留了结果不代表 MSAA attachment 内容也有效，下一 pass 无法据此累积前一层。

coverage scratch 的 MSAA resolve 后 discard 与此不同，因为下一 Artist 会重新 clear scratch。修复应明确 scene 跨层的有效存储：中间 Store 最后 resolve，或单采样 scene 累积等。不能以理论字节数宣布错误生命周期“更快”。

### P1：Artist alpha 与颜色 alpha 的兼容语义错误

`render/composite/layer.rs::ArtistLayer::effective_alpha` 将两者相乘；`tests/unit/c04_composite.rs::effective_alpha_stays_a_single_multiply` 固化了这一规则。

官方 `Line2D.draw` 调 `to_rgba(self._color,self._alpha)`，`colors.py` 在 alpha 非 None 时替换颜色 alpha；`backend_bases.py` 也有 forced alpha 契约。显式 0.5 配颜色 alpha 0.5 时 Line2D 应解析为 0.5，再乘 coverage，当前层输出约 0.25。需用 Option 或已解析的 source alpha 区分覆盖与继承，分别核查 Path/Dash。

### P1：两个 clip 系统给出不同边界

正式 `draw/clip` 采用 f64 与最近整数边；D 的 `coverage/clip.rs` 又定义 f32 ClipRect/ScissorRect，向外取整后用像素中心比较。比如右边界恰在半像素，中心 inclusive 判定和整数 scissor 可保留不同像素。同一 Artist 的 coverage/composite/opaque 路径无法共享正确状态。

应复用 `draw::clip` 的已解析整数结果，禁止复制解析器或分别选择不一致的 rounding。

### P1：标量 max 不能作为 MSAA 覆盖并集 oracle

`composite/reference.rs::union_coverage` 取每个 primitive 标量 coverage 的最大值。两个互补的 MSAA4 样本集合各覆盖 2/4，真实并集 4/4，但 max 仍为 2/4。此函数无法证明 GPU REPLACE 的逐样本 union 正确，需要逐样本 bitmask oracle 或明确收窄其结论。

### P1：颜色兼容与透明导出方案尚未成立

D GPU 原型执行 linear-light Source-over，官方 Agg 使用 encoded-byte 混合；这已是已知语义差异，尚未批准为默认容差。本轮为后续实现选择的目标是 Agg 兼容 encoded-byte 合成；Linear 可以独立实验，不默认取代兼容路径。

`tmp/c04-alpha/wiring.md:334` 又建议直接在 sRGB 编码后的 premultiplied 像素字节上除 alpha。对线性 premultiplied 存储，这不是逆运算：线性 0.5、alpha 0.5 对应编码约 137，编码域直接除 alpha 会远离正确 straight 编码约 188。线性模式须 decode→线性 demultiply→encode；encoded 模式按自己的协议处理。背景 clear 也需符合所选 premult 表示。

### 其他必须处理的边界

- `CompositeBinding::new` 静默 clamp 容量，draw 不校验 slot，wiring 又建议取模复用。一个 submit 内重复写同一 uniform slot 会让多层使用最后值；应提前分配唯一 slot，超限 typed error。
- `CoverageTargets::ensure` 的新旧纹理、绑定和在途命令可能重叠持有，当前“峰值只有一对”与 pool 字节记账不能代表实际 GPU 驻留峰值；资源创建失败与状态提交需对应。
- sample_count=1 当前仍创建两张纹理，但只消费 resolved，存在无用分配；格式/采样能力须核对设备限制。
- “4x MSAA 匹配 Agg 面积 AA”“Max 破坏幂等”“Load 旧 view 会读取已释放内存”等原交接表述缺少依据或不准确。旧 bind group 会保留资源引用，错误更多是采样旧分配内容，不能直接声称 use-after-free。
- 完整 Alpha 路线还有 Dash coverage pipeline、颜色/精度和多 Artist 成本等集成缺项。

上述问题均由静态代码/契约和数学推导发现，本轮没有运行对应 GPU 场景。它们是 prototype 的修改要求；当前产品透明入口仍关闭，不声称已影响正常 opaque 路径。

## 3. 本轮检查与证据

实际执行：

- B 独立驱动 `cargo clippy --manifest-path tmp/c04-order/driver/Cargo.toml --all-targets --offline -- -D warnings`：通过。
- C 独立驱动同等严格 Clippy：通过。
- D `tmp/c04-alpha/test-driver` 的 `--all-targets --features gpu` 严格 Clippy：通过，仅类型/静态编译。
- 接入 order/clip 后 `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`：通过。
- 工作区 fmt check 与 build：按本轮日志记录。

所有测试源码均未执行。未启动设备创建、GPU 渲染、图像生成、benchmark 或统一验收 run/evaluate。静态通过不能证明 D 的 shader、上述 pass 草案或最终图像正确。

日志与原始交接保存于 `output/2026-11-12/110026-c04-review/`；临时新命令在 `tmp/c04-review-next/`。旧 output、Baseline、实验参考仓库不清理。

## 4. 下一轮三人命令

每人 T0+4h 硬截止，30min 固定接口，2h 交可编译版本，3.5h 收口，到点交接；未验证保持 NOT_RUN。当前没有新增测试/GPU 运行授权。

| 人员 | 任务与独占范围 | 不得修改 |
|---|---|---|
| B | 统一 frame plan、公共 renderer/offscreen/surface 的顺序＋clip 接线；公共接线唯一 owner | 描边 WGSL、Alpha、A 的资源代码 |
| C | clip 维护、共享 slot/clip 的跨模块用例、固定中立场景和官方对照入口准备 | 公共 renderer、B 的 frame、D 的 Alpha |
| D | Alpha 的上述 P1、颜色/生命周期协议与独立原型修复 | 公共接线、line/dash/curve、readback、正式标准 |

命令全文分别为 `tmp/c04-review-next/B-command.md`、`C-command.md`、`D-command.md`。这三份指令由用户转发，本轮没有自动启动或发送给其他代理。

## 5. Git 与文件整理边界

本轮保存已审查的 ClosePath 修复、必做 C09 计划和 C04 的静态模块/原型检查点。根部临时 `tmp_readme.txt` 原字节移入 tmp，不丢弃内容。Alpha 原型保留问题清单，未开默认功能。

A 仍在工作，其 `experiments/2026-11-12-c03-resources/`、`tools/gx-acceptance/src/resources/`、`tests/unit/c03_resources.rs` 与 tmp 内容一律保留、排除本轮提交。因此全工作区可能仍有 A 的未跟踪/进行中产物，不能以清空它们制造“干净”。下一轮 B/C/D 开工前读取 Git 状态并保持同一文件单 owner。
