# Coverage/Composite 产品路线退役

日期：2026-11-15。结论：完成。

## 1. 产品状态

透明 2D Stroke、Curve 与 Text 统一进入 Ordered MSAA4 Depth 路线。产品树已删除：

- `render/composite/`、`render/coverage/`、`render/line/coverage.rs`。
- Offscreen/Surface Composite 适配器与窗口 Demo 旧入口。
- `experimental-composite` Feature 与 `c04_composite_contract`。
- `TransparentStrategy`、`TransparentRoute`、`Auto/Fallback`、`LayerPaint` override。
- Coverage 专属 Pipeline、Atlas、Pool、Target、Shader 与统计。

历史报告、冻结图片和实验输出继续作为审计证据，不参与产品构建。

## 2. 同步收口

- `RendererConfig` 不再携带透明路线策略。
- Offscreen/Surface 只暴露 Ordered Depth 透明帧入口。
- LineRenderer 删除 Coverage Stage、Atlas tile viewport/scissor 平移和旧适配器。
- Feature Matrix 删除退役组合，保留 default、gpu、gpu+depth、gpu-text、gpu-text+depth。
- Window Demo 删除 `composite` Feature 与 `--composite` 参数。
- T3 探针修正交叉校验对象：比较两条 Straight Export 路径，禁止把 Premultiplied Stored bytes 与 Straight bytes 直接比较。

## 3. 验证

在用户明确授权后执行：

- `cargo fmt --all -- --check`：PASS。
- `python tools/feature_matrix.py all`：PASS。
- `cargo check --workspace --all-targets --locked`：PASS。
- `cargo clippy --workspace --all-targets --locked -- -D warnings`：PASS。
- `cargo test --workspace --locked`：PASS；核心库 177 passed / 26 ignored，其他 Workspace target 全绿。
- `GX_GPU_TESTS=1 ... depth_route_contract -- --ignored`：6 passed。
- `GX_GPU_TESTS=1 ... gx_t3_text_render_contract`：31 passed。

删除后 T3 证据：`output/2026-11-15/gx-t3-glyphon-post-retirement-194224/`。

- `depth_submits_per_frame = 1`。
- `hot_frame_completion p50 = 0.5643 ms`。
- `depth_frame_completion p50 = 0.8472 ms`。
- 三个透明场景 `invariants.holds = true`。
- `readback_export_max_diff = 0`。
- `alpha_differing_pixels = 0`。

运行目录记录的 Commit 为声明值；工作树包含本轮尚未提交的集成变更，因此 `source_commit_trust = DECLARED`。提交后需要由统一验收生成可信回执。

## 4. 环境清理

首次 Workspace 测试因 `output/build/cargo` 占满磁盘失败，最终错误为 `os error 112`；随后出现的 `rlib not found` 属连锁错误。使用 `cargo clean --target-dir output/build/cargo` 删除 53,176 个可再生构建文件，释放 27.8 GiB。实验证据、图片、JSON 与报告均保留。清理后从空缓存重跑 Workspace 测试通过。

## 5. 下一阶段

按 `docx/24-render-core-primitives-decoupling.md` 执行 D2–D5：Core → Primitives → Backends → 门面清理。该阶段只改模块边界，不改渲染行为。
