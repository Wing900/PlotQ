# C10 首轮交互协议实验

## 状态

**首轮协议实验通过；正式 `interaction/` 模块尚未集成。** C09 维持结项，C07 Python 产品接入排在 C10 之后。边界见 [C10 专项计划](../docx/32-c10-native-interaction.md)，用户研究资料见 [设计输入](c10-interaction-design-input.md)。

## 本轮改动与执行

- 更新架构计划、交付总计划和手册入口，加入 C10。
- 新增无依赖 Rust 实验 `experiments/c10-interaction-contract/main.rs`；不修改内核公共 API，不新增依赖。
- 按测试先行执行：缺少协议类型时编译失败；补实现后 **12 项通过**。
- 复跑原生 GX 窗口示例测试 **3 项通过**，含 GPU 视口 Y 方向的独立公式对照。
- DX12 release 窗口 `--picking --smoke` 通过接受、拒绝、过期提案的帧提交及零尺寸暂停、恢复、Resize 和缩放。烟测程序直接调用控制器；不模拟真实鼠标输入。

## 协议测试覆盖

1. 拖动与松手均不改拥有者数据；待确认时禁止新编辑。
2. 拥有者可以确认不同于预览的修正坐标。
3. 拒绝后保留权威坐标。
4. 拥有者版本更新优先，旧提案不能覆盖。
5. 目标删除或替换为不同 ID，提案无效。
6. 取消后旧确认不能结束或覆盖新请求。
7. 拖动期间的未知确认不影响捕获。
8. 非有限预览/修正坐标不能写入权威状态。
9. 版本溢出不修改坐标。
10. 取消预览不改变拥有者。
11. 显式 Painter 候选顺序变化不改稳定数据身份；循环换选。
12. 空候选及重复 ID 安全处理。

T2 本轮只验证“已知命中候选”的选择策略。尚未将重叠场景的实际命中、排序结果和窗口输入接起来；不能称作完整 T2 验收。T7 本轮在独立协议中支持待确认与修正；原窗口仍使用原来的同步拥有者模拟，不代表异步协议已经贯通。

## 决策与下一步

初步保留单个稀疏预览、显式请求 ID、拥有者版本检查与一次在途编辑的结构。ID 由拥有者分配且不复用，实验不使用 GPU 槽位作为数据身份。

下一切片：把协议适配进 GX 窗口，真实演示延迟确认/坐标修正/取消后的迟到结果；接实际重叠候选与换选，再按验证过的边界建立设备无关 `interaction/` 模块。不得直接把带 winit/GPU 的示例控制器搬入核心。

原窗口上传仍调用整组 `set_line3d`、`set_scatter3d`。**局部上传、共享数据索引、百万点性能、P95 输入到显示延迟和独立显存增量均未测量。** 本轮不给出 GPU 吞吐或大规模性能结论，不进入正式排行榜。

## 复跑

见 [实验 README](../experiments/c10-interaction-contract/README.md)。协议日志：`output/c10-interaction/{red,contracts,replay}.log`。

```bash
cargo test -p matplotlib-gx-core --offline --features gpu-text --example native3d_window
cargo run -p matplotlib-gx-core --offline --release --features gpu-text --example native3d_window -- --picking --smoke
```
