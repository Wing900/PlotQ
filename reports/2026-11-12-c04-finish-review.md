# C03/C04 第三轮：四人交付审查

基点：`d663287`。日期：2026-11-12。四位助手均已停止写入。

**结论：可保存为实验性开发进度，C03/C04 尚未验收完成。** 本轮 reviewer 未运行测试、设备探针、渲染、官方出图、图像比较、benchmark 或 accept run/evaluate。所有静态检查结果仅证明对应目标可以编译，不能证明 shader 在设备上正确运行。

## 交付与剩余边界

| 角色 | 本轮源码交付 | 审查结论 |
|---|---|---|
| A | `cargo accept resources --execute` 受控执行、生产时 provenance、schema 2 七类资源场景 | 显式执行开关与固定命令存在；未运行新 probe，正式标准未配置、预算未批准，资源保持 NOT_RUN |
| B | renderer instance/generation/target 归属、prepared/compute/encoded 统计、逐 slot coverage 接口 | 进入产品实验实现；真实设备上的跨实例、空 clip、统计与生命周期回归待执行 |
| C | 中立场景、真实 GX PNG 驱动、官方 Agg PNG 与差图/ROI/负例比较入口 | 入口存在，尚无新像素证据；完整源码 provenance、真实 renderer 防错与同实例 resize 覆盖仍待补 |
| D | coverage → encoded scene 帧执行器、GPU present adapter、显式导出转换 | **部分交付**：缺少 B/D 之间的真实 resident geometry 适配器，以及公共 Offscreen/Surface 接线；alpha 实验 `--run` 仍拒绝执行 |

默认 opaque 入口继续拒绝透明输入。新合成模块只在 `experimental-composite` 下编译。没有修改原有 line/dash/curve 的 WGSL 描边数学，没有 CPU 三角化 fallback，没有放宽冻结阈值。

## 本轮修复

1. **整个 workspace 编译失败**：新增四类 `LineError` 后，旧 rejection 实验的穷尽 match 未同步。补齐明确分类，未增加吞错通配分支。
2. **逻辑探针必然失败**：第二份计划排序为 `[1,0]`，却以当前位置正确的 slot 1 请求 `StaleSlot`。改为查询旧计划位置 0 的 slot 0，预期 planned=1/current=0。它只证明 clip/slot 关联，不能冒充 renderer instance 检查。
3. **资源证据写入预期值**：remove/clear/a_clear 原先把 0/1 等常数写入记录。改为读取 renderer 的实际 line/path 驻留数；Offscreen 增加不读回的 `resident_path_count()`。
4. **曲线失败被当作驻留成功**：恢复活跃曲线 `status.bits == 0 && points >= 2` 检查。probe 的 draw 数改用 `last_frame_stats().encoded.draws_emitted`，prepared 上传/扫描统计继续单独读取。
5. **来源记录不足**：probe 启动前落盘 program SHA、argv、source inventory；核对执行后 standard hash；将 result/provenance 的 spec SHA 与执行前实际 spec SHA 绑定。回执属于本地内容关联记录，不提供密码学执行证明。
6. **资源 gate/fixture**：拒绝重复单次动作、要求 create/close 的 after_drop 记录；修复 healthy fixture 中 steady draw、空帧 curve_count、更新展开数与 a_clear 驻留数的矛盾。仅修改、编译测试源码，未执行。
7. **合成 allocation 错误**：uniform/binding 创建同时捕获 Validation/OutOfMemory，失败不发布新 binding。

## 解耦与目录

```text
render/line/
  renderer.rs                 resident owner、target/plan 防错、draw 编码
  renderer/prepare.rs         请求校验、prepare 与 resident 更新
  renderer/compute.rs         compute 编码及观察统计
  renderer/diagnostics.rs     显式诊断读回
  frame.rs                    plan 与统计类型
  frame/tests.rs              plan/统计回归源码
render/composite/
  frame/{mod,schedule,scene,encode,executor}.rs
  present.rs / present.wgsl   encoded scene 到 sRGB surface
  export.rs                   显式 straight-RGBA 转换
tools/gx-acceptance/src/resources/
  assess.rs                   provenance、总体计数与预算
  scenarios.rs                七类资源序列规则
experiments/2026-11-12-c03-resources/src/
  probe.rs                    输入、观察、基础生命周期与结果
  probe/scenarios.rs          七类扩展资源序列
```

保留单一 resident owner、单一逐 slot 描边实现和单一资源 gate 文本。重构只移动 Rust 职责，GPU 数学未重写。

## 实际检查

- workspace `cargo check --all-targets --all-features --locked --offline`。
- workspace 严格 Clippy，包含 all-targets/all-features。
- C03 resources、C04 GX image driver、C04 alpha 三个独立包的严格 Clippy，均使用 locked/offline。
- Rust formatting；官方参考与比较脚本只做 AST 语法解析，未导入或运行。
- Git diff whitespace 检查。

原始交接和日志归档：`output/2026-11-12/round3-c04-finish-review/`。助手交接中的旧行号/文件 SHA 属于其交付时版本，不能直接当作本轮修复后的身份。

D 的交接另记录曾运行 CPU contract/export/present 演示；这些属于助手既有记录，reviewer 未重跑，也不能换算成 GPU 或图像验收。

## 下一轮的明确目标

1. **优先完成 Alpha 接线**：一个 owner 统一 B/D 接口，在 `render/composite/frame/` 增加 resident geometry adapter；同一个 LineRenderer 只 prepare/compute 一次，覆盖 solid/Round/Dash/Curve，按原 slot/clip 编码。然后接显式实验 Offscreen/Surface 入口及 scene 导出，普通 opaque 快路径保持。首帧未含 Dash、后续首次加入 Dash 的布局/pipeline 更新也需定义。
2. **补齐验证入口身份与场景**：GX image driver 已记录 executable/编译锁文件 SHA；`--source-commit` 明确为调用者标签。后续补 content inventory、前后身份核验、真实 instance/stale plan 拒绝与同实例 resize/DPI。当前纯逻辑场景不能代替这些。
3. **执行验证另行授权**：按现行规则，用户明确要求后才启动测试、GPU 图像和资源实验。实际图像/负例、资源场景与完整端点配对性能都完成，再审核 Baseline 和预算；随后决定是否关闭 C03/C04。

当前不扩展 C05 等新能力，不自动批准任何数值预算，不把编译通过写成验收 PASS。
