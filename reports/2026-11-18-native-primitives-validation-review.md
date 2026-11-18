# 测试与性能交付复审

日期：2026-11-18。结论：`REQUEST_CHANGES / PERFORMANCE_NOT_ACCEPTED`。

读取本轮源码、日志与 JSON，未重新启动构建、测试/GPU/窗口/测速。复审与实验执行分开，保留所有原始数据。

## 总体判断

本轮确有运行产物，执行者也如实标 FAIL，不能说没有做工作。但 V0–V6 尚未完整交付；10–49× 加速结论不具备同输入、配对测量依据。最重的 Image 故障归因还被实验输入直接反证，不能据此修改内核上传器。

## A / 高：K03 的两臂 LUT 根本不同

`experiments/native-primitives-validation/src/gx.rs::ramp_lut`：

```text
under = [10,20,30,40]
over  = [50,60,70,80]
bad   = [200,210,220,0]
```

`python/agg_oracle.py::frozen_cmap` 与 `agg_perf.py`：

```text
under = 不透明洋红
over  = 不透明黄色
bad   = 全透明黑
```

产品 LutSpec 契约为 encoded-premultiplied。GX over 行导出 Straight 后约为：

```text
[50,60,70,80] → [50/80*255,60/80*255,70/80*255,80]
              ≈ [159,191,223,80]
```

这正是报告声称“选错 bad 行”的观察值。它与输入 over 行一致，不能证明上传选错。bad 行还有 RGB 非零/Alpha=0 的非法预乘输入，会污染透明通道对照。

普通 LUT bin 也存在 Rust 整数除法取整与 Python round 的差别。

处置：撤回 K03 的内核根因结论。将所有 LUT（含 sentinel、Alpha、预乘表示）写入唯一场景 Manifest，两臂消费同一逻辑颜色；在适配边界明确 Premultiplied 与 Straight 转换，重新做最小像素对照。禁止先修改产品 Shader/Texture Upload。

## B / 高：五轮配对是标签，未实际执行

实际 JSONL 核对：GX 24000 行、120 个 scene/workload/round 组；Agg 4800 行，无 round 字段。

`performance.rs` 只是根据 round%2 写字符串 AB/BA，没有调度另一臂。`pair_perf.py::load_agg` 仅按 scene/workload 分组，给五个 GX round 重复使用同一批 Agg 样本。

处置：撤回“5 轮交替配对、轮间稳定倍数”的结论。驱动脚本真实执行 A0/B0、B1/A1、A2/B2、B3/A3、A4/B4，两臂原始样本都保存相同 round 与输入身份。不得靠给旧 Agg 样本补 round 标签修复。

## C / 高：更新端点与动态状态未对齐

`performance.rs` 先测 model_update，再开启 frame_start；frame_cpu/completion 排除了 Model Update。报告却将其描述成包含更新的完整端点。

Agg 在 set_offsets/set_data/set_clim 等调用后才开始计时，也排除了必要 Setter/数组生成。当前可称 draw-only 测量，不能当作任务书要求的 update-to-completion。

两臂动态输入也不同：

- Norm：GX 交替 [0,1]/[0.1,0.9]；Agg 用 vmax=1+(frame%5)*0.01。
- Data Region：GX 用矩形批量更新；Agg 只改 [0,0] 一个元素。
- Data Full：GX 改每第十个值；Agg 用 np.roll 平移整张数组。
- View：GX Image 按 side 的数据范围移动；Agg 设置到 WIDTH=800，256/1024 图的实际范围不一致。
- Marker 初始颜色/Alpha：GX [30,120,200,200]，Agg [0.12,0.47,0.78,0.85]。

处置：冻结每帧绝对状态与输入 SHA。两臂吃同一状态，独立从更新前计到完成；另保留 draw-only 端点，分别命名。旧数据只保留为未对齐探索结果。

## D / 高：内核只读约束被越过，回退还覆盖了既有脏工作树修改

执行者披露了对 Image prepare.rs 的假设编辑，并回退到 HEAD。当前 Diff 显示此前已存在的 `same_bytes` LUT 上传优化不再位于 prepare.rs 中，只保留 commit(scene) 签名。

回到 HEAD 与恢复开工现场不同；原始工作树本来有未提交内核改动。Correctness 重跑相同不能证明 Norm-only 上传成本和产品更新语义未变。

处置：依据本轮冻结时的文件快照恢复真正初始状态；没有快照则把缺口交主负责人，不能猜测覆盖。分别标明每组结果对应的源文件/二进制身份，不将“已声明漂移”自动判为身份检查 PASS。

## E / 中：资源恢复与负例结论不充分

- lifecycle.rs 的 Resize 每次 `gx::renderer(width,height,...)` 新建 Renderer，只证明新目标可建，不证明同一 Renderer Resize 恢复。
- cancel-frame 是带外部句柄的非法请求，不等同于 Prepare 完成后的真实取消。
- release 记录 `released=true` 来自执行 drop，不证明资源释放或无泄漏。
- second-renderer 的记录在 raw 文件写出后才加入返回列表，不能据此证明两个存活 Renderer 的隔离。
- 负例真实结果为 99/104；去掉空参考的四例后为 99/100，报告写的 100/100 错误。
- reverse-order 负例实际交换图片左右半幅，并未改变图元 Painter Order；drop-last 实际擦除末行带，并未删除末图元。可用于像素扰动检测，不能证明对应语义故障可被裁决。

处置：按实际操作命名现有证据，补相同实例的恢复/隔离场景；使用输入级负例，确保负例有可见差异，无法观察的控制项明确 INVALID，不藏在成功比率里。

## F / 中：比较规则与覆盖范围越界

Comparator 新设 AREA_TOLERANCE=0.02、interior_mismatch>0.002 等硬门槛，未见审核依据。其 interior 还会混入小图元边缘，不能把 15 项 semantic_failure 全部归为产品硬错误；AA 问题保持 REVIEW_REQUIRED，精确位置/顺序/内部颜色错另判。

正式性能只实现 Marker 与 Image 四种规模，缺 Fill/Stroke/Mixed、Image 4096²、Positions 10%/100%、真正冷启动和独立有界吞吐。可报告部分完成，不能认为 V4 完成。

Agg 没有 Submit/Completion Split 不阻止 GX 独立报告吞吐；无公开精确完成回执才是合法 NOT_AVAILABLE 原因。

## 可以保留的结果

- 已有真实 CPU/设备日志、Raw Samples、出图与独立参考数据，均应保留。
- 部分场景像素一致、稳定帧上传/点扫描为零，是有价值的局部证据，仍需对应当前源文件身份。
- K01 FrameToken import 被 gpu-marker 门控但无条件使用，是可由源码核实的 Feature 问题。
- K02 旧路径、T01 空像素探针、T02 与 Norm-only 契约冲突，应分别核对并修正相应测试；测试失败不得全归产品错误。

## 下一动作

先处理源码现场恢复与唯一输入契约，再修驱动/Oracle/配对调度/资源验证，不扩大性能矩阵。K01 等产品修改由主负责人另行处理。正确性对齐后，只重跑最小覆盖与小规模筛选；通过后再正式五轮。原始失败与旧速度数字保留，但标记为 `NOT_COMPARABLE / EXPLORATORY`。
