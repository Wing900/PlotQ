# GLM Ordered Route 集成返工静态复审

日期：2026-11-15。主审未运行测试、Benchmark 或 GPU 实验。

## 总评

整体质量：`7/10`。产品契约与 Frame Coordinator 修复质量较高；Acceptance Double Gate 存在一个 P0 逻辑错误和两个证据设计缺口。任务状态为 `PARTIAL / CORRECTION_REQUIRED`。

## 做得好的部分

1. `DEPTH_COLOR_REPRESENTATION` 固定为 `PremultipliedEncoded`，Output Contract 委托唯一真源。
2. Glyph Source / Hardware Blend / Premultiplied Destination 的文字契约已与实际行为对齐。
3. Encode Helper 中的私有 Abort 已删除，Coordinator 成为事务 Owner。
4. T3 Export 通过 Representation 选择模式，增加透明背景与半透明文字场景。
5. Evidence 目录采用 Create-New，旧 v5 证据主动降级，交接诚实。
6. Feature Gate、文档与公开接口同步程度明显优于前一轮。

## P0：Double Gate 在第一条不适用负例提前成功

`tools/gx-acceptance/src/evidence.rs:923-931`：

```rust
if !negative.applicable {
    // ...检查...
    return Ok(());
}
```

标准中的前两项正好是 `alpha-empty-frame` 的不适用负例。循环检查第一项后立即返回，后续 18 个适用负例全部没有核对。

应改为继续循环：

```rust
if !negative.applicable {
    // ...检查...
    continue;
}
```

必须增加回归：篡改第 3 条及最后一条负例的 `caught_*` 字段，两者都应使 Evaluate FAIL。现有“篡改 gates.json 哈希”只能证明文件哈希检查有效，无法覆盖循环逻辑。

## P1：冻结阈值字段没有参与 Evaluate

`DoubleGateStandard` 保存 16 项 Semantic 常量、7 族 AA Budget 和 Honest Maxima；`double_gate()` 当前只做：

- 五个文件 SHA-256。
- Gate Summary。
- Negative Catch Table。

Evaluator 没有把 Standard 中的阈值与 Python Gate 脚本、Calibration Metadata 或 Gates Metadata 逐项比较。当前“逐字冻结阈值”的效果只来自 Standard 文件自身 Hash；无法证明 Evidence 使用了这些阈值。

建议让 Gate 输出携带完整 Effective Config，再由 Evaluator 对 Standard 逐字段比较。脚本源码也应进入 Evidence Identity。

## P1：T3 Manifest 只锁定源码，没有最终产物清单

`manifest.json` 在运行开头写入，能锁定目录所有权和 `main.rs/png.rs` Hash。后续 PNG、Scene JSON、Summary 没有进入一个最终 Artifact Inventory。

建议运行末尾 Create-New 写入 `run.json`：

- Source Commit。
- 全部源码 Hash。
- 全部产物相对路径、大小和 SHA-256。
- Adapter/Backend/Driver。
- Completion 标记。

Manifest 继续承担目录锁；`run.json` 承担完整证据闭环。

## P2：Source Commit 仍可缺省

程序默认 `source_commit = "unknown"`。正式证据应要求 `--source-commit`，或明确生成 `UNTRUSTED` 状态，禁止进入冻结 Baseline。

## P2：模块依赖形成临时环

`depth::DEPTH_COLOR_REPRESENTATION` 的类型来自 `output::ColorRepresentation`，`output` 又引用 Depth 常量。Rust 可以编译，模块依赖形成概念环。后续解耦时应把 `ColorRepresentation` 移入 `render/core/target/contract.rs`。

## 判定

- 产品集成：`PASS_STATIC`。
- Frame Transaction：`PASS_STATIC`。
- T3 新场景：`NOT_RUN`。
- Double Gate：`FAIL_STATIC`。
- 统一验收：`REVIEW_REQUIRED`。
- Composite/Coverage 删除：继续阻断。
