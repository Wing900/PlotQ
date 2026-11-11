# 核心审核：线性变换与显示空间 stroke 几何

日期：2026-11-10。角色：受主代理委派的内置助手，负责 core 独占收尾。状态：experimental / ready-to-validate。

## 范围与实现

审核并收尾 `solve/{mod.rs,transform.rs}`、`geometry/{mod.rs,error.rs,stroke.rs}`、核心 crate 入口及依赖配置，补充 `tests/unit/stroke.rs`。根 workspace Cargo.toml 未由本助手修改。

公开接口保持主代理与实验助手约定：`LinearTransform::new`、`StrokeGenerator::new`、`generate`、GX Cap/Join/StrokeOptions、`StrokeMesh::positions/indices`。核心只依赖 lyon_tessellation，不依赖设备或实验。

## 执行命令与结果

证据目录：`output/2026-11-10/204552-geometry-core-review/`。

已记录 11 份 core 源码、核心 manifest 与未执行 stroke 测试源码快照；source manifest SHA-256：`f91f922131485f2cb17cfaf74563f5ecd8ee5537ab349dd2736e9abcaa03c085`。快照范围明确限定 core，根 workspace 配置与实验助手的独立产物由主代理统筹记录。

| 命令 | 结果 |
|---|---|
| `cargo fmt --all` | 成功，未执行任何测试 |
| `cargo build -p matplotlib-gx-core` | 首次失败：lyon VertexId 没有 `to_u32()`；保留 raw/build.log |
| 修复为 `VertexId::offset()` | 只修复内部 API 适配，公开 GX 接口不变 |
| `cargo build -p matplotlib-gx-core --locked` | 成功，raw/build-repaired.log |
| `cargo clippy -p matplotlib-gx-core --lib --locked -- -D warnings` | 成功，raw/clippy.log |
| 正式测试 target | NOT_RUN，未编译/执行 |
| 官方图像/性能对照 | 本助手未运行，由独立实验助手承担并单独报告 |

构建解析到 lyon_tessellation 1.0.23、lyon_path 1.0.19、lyon_geom 1.0.20、euclid 0.22.14、float_next_after 1.0.0。完整依赖由共享 Cargo.lock 维护；实验助手后续可添加其独立依赖。

构建/lint 完成后已通知主代理放行实验助手；按主代理要求，不再同时发起 Cargo 构建或全 workspace 格式化，避免争用和无关改动。

## 审核结论与证据边界

- 显示变换在 f64 中先减数据原点，支持反向范围，数值非法或溢出显式报错。该结构适合大偏移小范围输入；精度结论仍需相应用例与对照。
- 多 run 的 `VertexId` 由自定义 builder 根据全局 mesh 长度生成，索引使用原值，不对后续 run 重置为零。
- `add_triangle` 无 Result，使用 failure 锁存；即使末个 triangle 触发 index 限额，外层在第三方调用结束后仍检查 failure。顶点写入同样先检查逻辑限额。
- `abort_geometry` 清空所有 mesh；外层任何错误继续清空 mesh 和 transformed scratch，禁止把早先 subpath 或旧 mesh 作为成功结果返回。
- 原生 input/model 保持只读；本模块未增加 Python 回调、隐藏 GPU 初始化、缓存或默认降采样。
- 逻辑 count 限额、坐标/量化预算有实现；总内存硬上限、第三方内部 allocation failure 恢复尚无证明。
- 一般半透明、自交覆盖、AA、Clip 和实际像素输出由后续 renderer 解决；当前库级构建无法证明它们正确或更快。

以上为代码审核结论，尚未由正式测试执行确认。

## 正式契约源码

新增 11 个用例：大偏移映射、反向范围/离屏不 clamp、非法范围/viewport/输入、水平 Butt 解析 bounds/索引、Square cap/DPI、NaN 两侧三角隔离、空/单点/重复点、cap/join 有限网格矩阵、索引预算最后三角失败后再调用恢复、跨 run 顶点预算、f32 量化超预算。

用户要求未授权前不启动正式测试。用例只编写；bbox 精确断言、预算触发数量及全部用例能否通过均不能列为已获得证据。实验运行也不能冒充这些测试目标已通过。

## 交接

当前模块说明：[09-stroke-generator](../docx/09-stroke-generator.md)。原始目录保存已审核 core 源码快照、源码 SHA-256 manifest 和 run.json；GX 无 Git 元数据，因此不填写虚构 commit/dirty 值。实验助手后续可在相同公开 API 上编译运行调用器；图像结果由它的独立报告限定范围。

下一步审核实验助手对照：候选是否真正来自本模块、是否固定官方实际 import 与输入、是否清楚区分 CPU mesh 诊断与 GPU 路径、是否保留失败和未运行项。任何代码修改先通过主代理协调，防止并发修改已构建源码。
