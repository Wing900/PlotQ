# Atlas 集成只读复审

日期：2026-11-13。读取当前产品源码、B 交接及最终产品 A/B 原始 JSON；未运行测试、benchmark 或 GPU 实验，未修改产品，未 commit/push。

## 已确认

- `render/coverage/atlas.rs` 已进入产品；`render/composite/frame/encode.rs` 默认按维度/预算选 Atlas，内置 `LineCoverageSource` 接入 tile-aware 编码。
- 两负载各五轮最终 A/B 使用相同可执行文件，每次40帧；独立重算逐轮 p50 后，Atlas 均为5/5轮更快。
- 各臂轮次 p50 的中位数：alpha 1.5122 → 1.1197 ms；geometry 2.0495 → 1.7396 ms。按两个中位数的比值计算，分别下降约26%/15%；B 报告的配对差/百分比口径需与此区别，不能混用。
- B 记录了主负载边缘像素差异、最小场景、维度与低预算回退、空帧及 Surface 实显。当前复审未重新渲染这些图像。

## P1：公开 coverage 实现没有能力声明，默认会误入 Atlas

位置：`render/composite/frame/schedule.rs:59`、`render/composite/frame/encode.rs:89`。

`CoverageGeometry` 是公开 trait。新增的 `encode_coverage_at` 默认忽略 tile_y，并直接调用旧 `encode_coverage`；executor 的 Atlas 选路只检查诊断开关、维度和预算，未核对 geometry 是否实现 tile-aware 编码。

因此，一个合法的旧接口实现只提供 encode_coverage 仍能编译，但会自动进入共享大纹理。它无法按照 tile 原点设置 viewport/scissor，且 Atlas pass 本身也没有替它逐层配置相应状态，结果可能是错误缩放、coverage 混入其他 tile 或后续图层空白。这是代码控制流可见的接口风险，当前未启动GPU复现。内置 LineCoverageSource 已覆盖新方法，不受这一默认实现缺陷直接影响。

建议：在统一接口增加默认安全的 Atlas 能力声明，默认不支持，内置 tile-aware 源显式支持；参与本帧的所有 drawable source 都支持才选 Atlas，否则保留现有路径。或者明确修改接口使缺少 tile 支持在编译期暴露，不能保留静默忽略原点的默认行为。增加旧接口源和混合能力帧的相关回归。

## 其他收尾

- all-targets 严格 Clippy 尚有 upload/budget/tests.rs 的 assertions_on_constants 问题，B 已如实报告；不能描述为全目标检查全绿。
- 同进程图层增减未实际验证；应补5→6→5及进入/退出 Atlas 的资源与图像序列，再关闭布局切换验证项。
- wait 占比高只表示阻塞完成时间占比高，不直接证明纯 GPU 工作主导，更不能据此排除编码线程/驱动调度问题。
- 大规模500/2000/5000 Artist的实验仍是独立任务，不能由这份小场景结果外推。

判断：产品接入与当前内置场景收益成立；保留成果。公开扩展接口的安全选路需补齐，完整验收状态不自动升级。
