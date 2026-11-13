# 调度产品接入：主代理收尾记录

日期：2026-11-13。接手起点 HEAD：07631c9944717a4f14c964964088dc67147757ef。

用户指定主代理完成余项，无需再派工兵。产品接入与四项P1源码修复已完成，保持experimental；本轮严格遵守“不允许启动测试，除非我要求”。未运行任何测试、GPU、图像生成、窗口、benchmark或验收runner。下列构建/Clippy只编译target。

## 本轮修复

1. depth resolve增加TEXTURE_BINDING，首次创建与resize共用同一目标构造，覆盖Surface bridge的采样用途。
2. 新增公开 `LineRenderer::commit_submission(queue, plan)` 及内部validated入口，将compute/upload提交确认与arena完成通知合为统一边界。7个产品帧提交调用点均已接入：普通/计时离屏、离屏composite/depth、窗口普通/composite/depth。显式readback提交只复制像素，不确认渲染plan。
3. 公开 `after_submit` 也校验owner并返回Result；外来plan在任何回调前失败，同实例旧generation不被当前generation条件拒绝。旧 `commit_compute` 保留compute-only语义，外部arena使用者应改用统一提交确认。
4. 同LineId的solid arena与dash independent切换使驻留revision、uniform key及arena上传generation失效，确保数据revision相同也会上传新buffer内容。
5. `CoverageGeometry::supports_atlas` 默认false，内置LineCoverageSource显式true；任何不支持tile映射的源使整帧安全回退，覆盖legacy及混合源。
6. 深度策略入口在失败/跳过/回退前清理旧深度报告，避免上一次结果被误当作本帧结果。
7. 移除无行为价值的运行时常量断言测试，修复ABI契约的expect lint；只在使用内部abort入口的feature中编译该入口，未增加lint豁免。

## 新增回归源码（编译通过，未执行）

- `tests/unit/scheduling/product_regressions.rs`：depth+arena多轮删除/空帧回收及容量收敛；同revision的solid→dash→solid重复切换，逐字节对照独立资源控制。
- `render/offscreen/scheduling_tests.rs`：legacy覆盖源保持独立target；depth resolve经过resize后可绑定至linear/sRGB两种呈现管线。后者是离屏bridge验证，无法替代真实窗口事件/呈现验证。
- `render/offscreen/upload_tests.rs`：扩展外来plan拒绝，覆盖commit_submission及after_submit，保留上传事务状态。

## 实际静态检查

以下最终检查均 exit 0：

```text
cargo fmt --all -- --check
cargo build --workspace --locked
cargo build -p matplotlib-gx-core --features experimental-depth,experimental-composite --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p matplotlib-gx-core --all-targets --features gpu --locked -- -D warnings
cargo clippy -p matplotlib-gx-core --all-targets --features experimental-depth --locked -- -D warnings
cargo clippy -p matplotlib-gx-core --all-targets --features experimental-composite --locked -- -D warnings
cargo clippy -p matplotlib-gx-core --all-targets --features experimental-depth,experimental-composite --locked -- -D warnings
cargo check --manifest-path experiments/2026-11-13-scheduling-product/Cargo.toml --features depth,arena --all-targets --locked --target-dir output/build/scheduling-product/c-all
```

workspace build完成后新增的报告状态清理只影响depth策略入口；该组合feature的build与严格Clippy已再次通过。相关test target由all-targets编译，未执行。格式与Git空白检查通过；保留现有CRLF文件策略，没有为换行而重写正式哈希材料。

## 证据及复现材料

原A/B/C报告与C的 `output/2026-11-13/213800-scheduling-product-c/` 保留。其5000透明短线19.02 ms、长线47.01 ms等数值属于修复前源码，未继承为本轮源码性能通过。

实验驱动 `experiments/2026-11-13-scheduling-product/` 保持独立Cargo包。保留C的两个原始输入生成器及 `tests/fixtures/scheduling/workloads-manifest.json` 中27个原始输入的SHA-256；不把约299 MiB生成JSON塞入Git。本轮只复制生成器、读取已有数据计算manifest，未执行输入生成或实验。正式Baseline/阈值未修改。

C报告的平坦区分类/“全部边缘”文字不完全一致，不能据此批准新路线的正式图像阈值；待授权后在定向图像复核中解释残余分类。能力纯函数已有公共入口 `render::depth::check_support`，无需为检查再增加重复API。

## 接下来

需用户明确授权后运行：新定向GPU回归、ordered-msaa/auto窗口真实resize、修复后图像及资源收敛；随后冻结修复后的性能对照。当前没有修复后PASS或新的速度宣称。

下一项开发为短线instancing合批；本轮保持描边数学和MSAA4。当前约10000次draw的调度成本仍在，4–8 ms属于目标，尚无兑现证据。raw/output/tmp与历史失败证据保留，不删除工兵材料、不push。
