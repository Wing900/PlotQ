# C10 显式共享引用验收

**SHARED_REFERENCES_VERIFIED。** C10.5 的显式注册已接入三点一线示例。C10 仍开放，下一验收为规模拾取与拖动。

- `model::PointRefs` 使用两个有序表保存 ID→引用和引用→ID。注册以 `(kind, primitive, slot)` 为引用身份，坐标不参与判断。窗口最多注册 1,024 条链接；此数字约束链接数，不等于内存字节预算。未共享点不占 Registry 条目。
- `replace` 先检查剩余容量，再检查重复与已有归属，验证通过才更新两个表。解绑释放槽位归属，不授权复用数据 ID。接入层负责约束槽位范围和清理退役对象。Registry 能表达跨图元关系，但窗口只消费当前一条折线的引用；跨图元 GPU 原子提交未实现。
- 权威快照（包括外部更新）安装时更新已注册线槽的基线。拖动及待确认只覆盖显示，拒绝、取消、迟到确认不改基线；解绑后线槽保留最后的权威坐标。窗口只复制两个线槽，按旧 shadow 生成稀疏补丁。
- 查找 ID 为 O(log M)，应用该 ID 的 k 个链接为 O(k)；替换使用临时去重集合，成本取决于新旧链接数量及表大小，非百万点拖动性能证据。M 为有共享关系的 ID 数。

## 证据

先运行两轮预期编译失败（核心缺模块、窗口缺接口），再验证通过：核心 19、窗口 25、相机 5、GPU 10，共 59 项；all-features check、无 GPU 严格 Clippy 均通过。核心覆盖预算、重复、抢占、解绑、清空及跨图元 fanout；窗口控制器覆盖等坐标独立身份、双槽 fanout、接受／拒绝／取消／迟到、外部更新及解绑。双槽 fanout 为控制器验证，真实 GPU 烟测仍使用原单端点样例。

DX12 debug `--picking --smoke`：拖动一个已注册点，scatter 写 32 字节 source + 12 字节 index + 80 字节 uniform，线写 16 字节 source + 80 字节 uniform；两者均无新建 buffer / bind group。确认后至少 350 ms 受控空闲窗口提交、应用 redraw 和数据传输计数零增长。600.8 ms 为模拟 owner 定时观察，不是显示延迟。

日志：`output/c10-interaction/refs-{red,window-red,regression,window-smoke}.log`。下一阶段见 [规模拾取与拖动](../docs/superpowers/plans/2026-11-25-c10-scale-picking.md)。
