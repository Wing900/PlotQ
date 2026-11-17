# Fill 产品共享调度接入记录

接线阶段状态：IMPLEMENTED / STATIC_CHECKED。用户随后授权的运行验证已完成，
最新结论见 [11 月 17 日验证报告](2026-11-17-fill-product-validation.md)：定向
CPU 3 + GPU 4 项通过，1000 区域静态完成 p50 0.3449 ms；完整验收仍待建立。
未 commit、未 push。下文保留初次静态接线阶段记录。

按用户指令直接接入产品调度。设计、目录、生命周期和已知限制见
[Fill 接入设计](../docx/27-fill-product-integration.md)。

- 新增 `gpu-fill` feature 和 Earcut 0.4.12 锁定依赖。
- 新增 `render/primitives/fill/`：简单环/Band、稳定句柄、集合共享资源、GPU
  anchor/local 变换、类型化精度预算及 Clip 合批。
- 新增 `render/backends/scene/`，Offscreen / Surface 共用原有 FrameUploads、
  Ordered MSAA 与显示出口。
- Stroke 仅增加共享 transport 借用与混合 rank 映射，描边公式不改。
- 新增定向回归源码和 `fill_product` 冷/热端点筛选程序。
- 清除 text/rotation.rs 中悬空且错误附着在 tests 上的旧 doc comment，修复
  all-targets strict Clippy 遇到的既有 lint；文字算法不改。
- 补齐旧 GPU line rejections 驱动对已有 `LineError::Arena` 的分类分支，使
  workspace all-features/all-targets 编译检查通过；未改其场景与判据。

设备对象规模由逐 Artist 配置收敛为集合级 4 Buffer + 1 BindGroup，同 Clip 的
连续 Fill 共用 Indexed Draw。稳定帧复用，View 不上传几何。实际运行计数及
毫秒耗时尚未测得，不宣称加速倍数或预算通过。

历史 230–520 ms 是旧候选冷启动 prepare，不能当作静态热帧成本。

已执行格式与编译/Clippy 静态检查。`--all-targets` 编译 tests/examples，不执行。
按用户“未经要求不启动测试”的约束，本轮没有 cargo test、GPU、PNG、窗口、
Agg 或 benchmark。最终静态日志保存到 output 的本轮检查目录。

未修改工兵原始实验、证据、正式阈值或验收标准。其他工兵未提交文件保留，
整个工作区目前仍含未提交改动。

## 最终静态结果

日志目录：`output/2026-11-16/fill-product-integration-static/`。

| 检查 | 结果 |
|---|---|
| core fmt check | exit 0 |
| core default all-targets strict Clippy | exit 0 |
| core gpu-fill all-targets strict Clippy | exit 0 |
| core gpu-fill,gpu-text all-targets strict Clippy | exit 0 |
| workspace all-features all-targets check --locked | exit 0 |

`tests/unit/gpu_fill.rs` 包含 3 项 CPU 与 4 项显式 ignored GPU 契约，本轮仅编译。
`SceneReport.cpu` 分别记录 prepare / encode / submit 三个不重叠区间；GPU 完成
等待属于独立端点，不与 CPU submit 混用。
