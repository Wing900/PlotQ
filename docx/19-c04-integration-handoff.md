# C04 接入交接：2026-11-15

## 当前结论与阅读顺序

C04已有可消费的GPU渲染、顺序/裁剪、透明合成、共享arena、实例合批和上传事务。当前统一入口已执行工程、定向GPU回归、真实Surface 20阶段、17帧图像、资源和五轮配对测速；正式状态仍为REVIEW_REQUIRED，图像/性能/内存预算待审。不要把“可开始接入”改写为“全部验收通过”。

先读根README → 本文 → [夜间报告](../reports/2026-11-15-c04-night-handoff.md) → [开发流程](03-development-workflow.md) → [代码规范](04-performance-code-standard.md) → [一个月计划](08-one-month-delivery-plan.md)。历史报告用于理解，当前源码身份以最新证据为准。

## 目录与边界

```text
src-core/gx-engine/src/
├── model/                    权威f64数据、样式、ID与Revision
├── solve/
│   ├── axis/                 既有locator/formatter
│   └── axes/                 既有轴组装求解；先核对已有实现再扩展
├── draw/                     帧顺序、slot、clip等设备无关协议
└── render/
    ├── config.rs             Offscreen/Surface共享构造配置
    ├── line/
    │   ├── prepare.rs        共享精度与点编码数学
    │   ├── renderer/
    │   │   ├── identities.rs 请求身份→带generation资源句柄缓存
    │   │   ├── layout.rs     逻辑FramePlan缓存
    │   │   ├── batch.rs      短线融合准备
    │   │   └── store.rs      资源所有者与slot/epoch
    │   ├── resources/
    │   │   └── short_cache.rs CPU派生编码；不代表GPU已提交
    │   ├── instanced/        两点短线批次与共享descriptor
    │   ├── curve/            既有曲线展开
    │   └── dash/             既有虚线计算
    ├── buffer_arena/         GPU常驻范围、shadow、退休与复用
    ├── upload/               上传事务、合并、重发与staging生命周期
    ├── depth/                ordered MSAA透明路线
    ├── composite/            coverage/composite支持路线
    ├── offscreen/            离屏目标与显式读回
    └── surface/              窗口目标；显示保持GPU内
```

填充、文字有自己的几何/纹理资源，接入共享帧与提交协议；不要复制line模块或为每个glyph/刻度另建一套renderer。

## 明早分工

| 角色 | 负责 | 文件边界 | 首次交付 |
|---|---|---|---|
| A：C05轴集成 | 复用axis/axes求解，把轴线、刻度和标签锚点交给既有帧接口 | solve/axes及所属实验/正式测试；不写render/line、arena、upload | 一个含x/y轴、主刻度、pan/zoom数据的场景；文字缺失必须显式列出 |
| B：C06文字切片 | 接续已有文字调研与实现，先普通标签、固定字体/DPI、字形缓存、绘制契约 | 独立文字职责与实验；公共render改动先交集成人 | 标题与轴标签最小闭环，记录font身份、缓存键和图像对照 |
| 唯一集成人 | 将A/B输出接入现有帧/renderer，审核共享接口和consumer | render/config、offscreen、surface、共享协议 | 同一场景静态/交互更新/显式导出，不混入新描边算法 |

直接同仓工作；不建worktree。开始前确认另外两人的文件边界；共享接口由一个人写。交付后停止写入，再由主审接手。每人先提交职责清单与当前源码基线，避免两个助手写回覆盖。

## 调度消费契约

1. 权威数据留在model的f64与Revision；GPU buffer和CPU编码都是派生资源。
2. 结构变化与数据变化分开：ID增删/请求重排/slot复用要重新解析身份；视图变化每次检查精度；稳定端点复用编码与GPU点驻留。
3. Painter order与clip决定批次barrier；不得全局按kind排序破坏透明混合。
4. 只有ordered-depth消费者可使用batch-only计划。coverage/composite与普通逐slot绘制必须拿到完整uniform/run资源。不要把两个prepare入口混用。
5. CPU缓存有效、shadow已写、上传已编码、提交成功、GPU完成是不同状态；failed prepare、abort、扩容与路由切换要分别覆盖。
6. 显示走GPU目标；readback仅用于明确导出与一致性检测，不加入日常显示帧测速。
7. 启用设置在集成层集中管理：SharedArena、LineInstancing::On、MSAA4，以及透明策略。当前merge/skip调试方法在Offscreen和底层LineRenderer可用，Surface现已补同名诊断包装；正常显示不调用wait，显式drain仅用于生命周期核对。下游图元模块不自行切策略或创建多个Device/Queue。
8. 静态、视图变化、样式变化、数据变化分别记录上传/扫描/创建/draw数量。不要只测一次最快帧或把减少copy当作已证明端到端加速。

## 每日交付

读计划和上次handoff → 明确一个用户可见结果 → 查现有模块和固定baseline → 定义职责及正负场景 → 写产品模块，由实验调用 → 用户要求后执行定向验证 → 记录源码/输入/字体/设备身份与原始结果 → 主审审核 → 保存Git检查点。

临时命令/草稿放tmp/<task>/；驱动放experiments/；正式验证规格放tests/；长期规则放docx/；事实报告放reports/；原始输出放output/。保留唯一证据与慢帧，不按“每天清空”删除。解耦按所有权和失效责任划分，避免一个模块同时管理源数据、GPU资源和验收策略。

## 有限的C04验收尾项

- 已执行真实Surface resize/suspend/restore与定向在途/abort回归；禁止默认启动全仓测试。
- 使用 `c04-shared-resources-v1` 已配置的资源入口，审核两项预算；该profile验证PerLine共享核心，不替代arena专项。
- 完整profile已接线，见[统一验收说明](21-c04-unified-acceptance.md)。继续审核C04图像Baseline/阈值与性能预算；预算为空保持REVIEW_REQUIRED。
- 审核后形成Git检查点。不得合入其他助手未知文件或删除未交接证据。

1 ms prepare / 2 ms完整帧继续作为专项目标；本轮全量更新约2.04 / 4.13 ms，尚未达到。明早先推进图表完整性与共享调度接入，不扩写新的GPU描边路线。

## 本轮集成事实

见[2026-11-15收口报告](../reports/2026-11-15-c04-root-close.md)。A/B已停止写入，T1/T2源码保留；C04检查点与未独立审核的文字/布局改动分别记录。后续先审核T1/T2，再进入T3原版glyphon GPU基线，不以短线优化实验代替文字性能证据。
