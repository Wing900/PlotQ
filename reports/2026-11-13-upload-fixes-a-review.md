# A 上传修复复审与补改

用户要求主代理审查并补齐遗漏。本轮未启动测试、benchmark 或 GPU 实验，未 commit/push。

## A 的修复评估

原先两个 P1 的主要设计已落地：

- `FrameToken` 绑定上传事务；旧帧 commit/abort 不再无条件清理新帧数据。
- 槽位总数最多 8、池持有容量最多 16 MiB，Lost 也计入；稳定 slot ID + hand-off generation 隔离迟到回调，空间不足可淘汰 Lost/Free 或回退 native 写入。
- 事务与预算策略拆为独立模块，未改描边 WGSL 数学。

按 A 的 source_hash.py 规则核对复审前源码：113 文件，`b88bd62a3a5f5f0fb203f4e725cde6615ee2358fe51fc51b6b7ca50f6ba1f32a`，与交接报告一致。

实际读取 `output/2026-11-13/105011-upload-fixes-a/gpu-upload-tests.log` 和 `gpu-abort-retry.log`：前者 6 passed，后者 1 passed；迟到 commit、64 次取消、超单槽容量回退与 clear/重建图像记录均一致。该证据属于补改前源码，GPU 用例在 release 执行。

## 主代理发现并修复

### 1. 旧 token 的 Debug 断言先于身份校验

`FrameUploads::commit` 原来先断言当前事务已经 encode，再核对传入 token。合法的旧 A 迟到确认遇到正在 prepare 的 B，B 尚未 flush 且有 spans 时，Debug 构建会 panic；Release 禁用该断言，A 的 GPU 回归未覆盖此构建差异。

已改为先拒绝不匹配 token，再检查所属事务的提交前置条件。断言改用 pending arena 判断，让无设备回归也能构造未 flush 的有效 payload 状态。

现有 `old_frame_commit_keeps_current_arena_and_token` 回归增加注释与“新事务仍为 Open”的检查，合法当前帧确认前显式 mark_flushed；重复确认回归也遵循该状态序列。若将断言重新移到 token guard 之前，该 Debug 回归会暴露问题。未创建平行的状态机或局部补丁开关。

### 2. Lost 容量回归没有使用 Lost

原 `lost_capacity_counts_towards_the_total_budget` 实际构造两个 Free 槽，无法专门捕获“Lost 被遗漏计账”。现改为一个 Lost 8 MiB + 一个 Submitted 8 MiB，要求新槽申请选择淘汰 Lost；若预算忽略 Lost 将错误返回 Ready，此回归可以识别。

修改仅涉及：

- `src-core/gx-engine/src/render/upload/mod.rs`
- `src-core/gx-engine/src/render/upload/tests.rs`
- `src-core/gx-engine/src/render/upload/budget/tests.rs`

## 当前验证状态

- 三份修改文件 `rustfmt --check --edition 2024` exit 0。
- 未启动 cargo test/pytest、构建或 GPU 实验。用户未要求本轮启动测试，且 B 的 GPU 占用标记仍存在；没有删除或覆盖其标记。
- 当前源码：113 文件，`5416bb15d771783171f0d2d247480a5eb53cda6ad8b2dfc7bc1381f79a3c5ba5`。
- 代码审查层面的两个原 P1 已有对应修复；本轮补改仍需后续定向执行确认，不能沿用补改前证据宣称当前源码全绿。

后续获准验证时，优先 Debug 执行 upload 无设备回归，以及 `upload_late_commit_of_previous_frame_matches_control` 的真实设备 Debug 用例，确保此次断言顺序问题受到覆盖；再按影响运行既有相关检查。无需因此重做整个性能调查。
