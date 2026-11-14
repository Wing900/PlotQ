# 短线合批：补证据复审

日期：2026-11-14。主代理只读实验源码、交接、已有JSON/RGBA和二进制哈希；未运行构建、测试、GPU、窗口或测速。仅修改接入设计中的错误及本审查记录，产品源码保持冻结。

## 结论

**实验补证据通过，可进入首个depth短线产品接入任务。** 认可批量提交机制、受控动态画面和连续混合命令流，不将其等同为产品性能或完整异步生命周期PASS。不要求重跑原384行测速矩阵。

## 实际复核

- `output/2026-11-14/capture/images/`：直接逐字节比较8个场景的A/B/A2，C0分别对E1/E2，共48组，零差异；该检查包含更新后的B状态。
- lifecycle trace有47步、converged=true，收缩前与再增长后的512-Artist图像SHA-256一致。尾部实际包含abandon、越界命令拒绝、两次不等待提交、一次等待及final。
- ordered planner遇Legacy会结束当前Batch；命令流可表达中间Artist屏障，原先过滤后跨Artist合并的问题已在协议中补齐。
- 实验程序的Legacy仍是分段instance近似，不保留完整join/cap。混合示例一致证明该示例的顺序，不证明此近似可覆盖任意折线。产品必须调用现有逐Artist编码，保留既有数学。
- capture identity manifest中的package源文件均与当前磁盘SHA-256一致；manifest记录的二进制哈希也与现有二进制一致。此身份对应补证据版本，原测速版本与其分开记录，不把新阶段口径追溯套用旧样本。
- timestep采用frame级等待、固定Renderer的大buffer复用。双提交有记录，仍不足以证明持续异步在途压力、逐租约回收和产品提交缓存协议；这些作为产品接入的定向验证范围。

## 已直接校正的接入设计

1. ABI表原来把scale写成单f32，导致viewport及后续字段偏移错误。按真实64 B Rust/WGSL布局校正为scale vec2@8、viewport@16、half_width@24、point_base@28、color@32、rank@48、padding@52/56/60；anchor_offset单位为数据单位。
2. 深度公式补回 `rank+1`；rank0若输出1.0，将在clear=1、Less条件下被丢弃。
3. 明确owner检查无法发现同实例的策略变化。prepare必须冻结策略快照或策略generation，描述符缓存关联正确的buffer/策略身份。
4. 区分FrameUploads staging事务与LineArena存储租约，统一commit_submission并不意味着二者是同一个池。

## 接入时由主代理确定的实现边界

- 首切片仅depth路线；opaque的颜色/resolve域保持现有行为。
- descriptor存储随LineRenderer/device生命周期管理，与点arena共享资源所有权边界；尺寸变化使视图参数失效，无需仅因resize创建第二个descriptor池。
- 支持判断结合既有prepare/preflight、可见性、精度和解析后的clip。消费已验证prepared数据，禁止新快路径绕开精度guard。
- Legacy命令保存原slot/draw_index/rank并调用现有encode_slot_depth，禁止照搬实验分段近似。恢复相应pipeline/bind group及viewport/scissor状态，后续Batch同样显式恢复0..1 viewport深度。
- Dash继续现有策略：Auto在prepare之前整帧composite回退；强制OrderedMsaa显式拒绝。不得新增静默逐Artist丢弃。
- 使用FrameUploads和commit_submission/abort_compute，不复制实验Device、每帧wait或新建上传池。pending/resident与策略切换必须有单一状态owner。
- 保留同构Off/On产品开关，先定向验证动态状态、混合几何、取消/重试、扩容/删除与真实Surface，再在产品上复测有代表性的500/2000/5000场景。未经用户明确要求不启动测试。

## 文档残留

原报告NOT_RUN仍有“GPU contribution visible as wait”的旧句，应以本次交接及设计明确的限制为准：wait只是CPU完成等待，timestamp未运行。旧实验main.rs超过千行并继续增长，禁止整体搬进内核；产品按batch规划、descriptor状态、管线/shader和encode职责拆分，实验脚手架清理可单独安排。
