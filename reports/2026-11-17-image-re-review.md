# C Image 定向收口复审

结论：本轮两项收口已完成，Nearest / RGBA8 / Scalar LUT 子集允许进入产品
接入阶段。该结论接受实验成果与接入范围，不等于已接入内核或统一验收 PASS。
B Marker 的返工状态不受此结论影响。

## 审查范围

读取最新源码、交接、测试日志与独立 Agg 产物，并重新运行只读 audit。
本轮未重新执行测试、GPU 或 benchmark，以下运行数字来自 C 的冻结证据。

证据目录：`output/2026-11-16-primitive-spike-image/`。
当前 audit：READY_FOR_REVIEW、failures=[]。
源码指纹：`65d13da121ce0c6cfe01e97b11864478b82c6f3172e156a26b268c19dc3a8953`。

## 两项关闭

### RGBA8 通用校验：CLOSED

`candidate/request.rs::validate_layout` 集中检查非零尺寸、LUT、Norm、Alpha
及输入/插值组合。`validate_rgba8` 先调用同一校验，再检查经过 checked_mul
计算的 payload 长度；不再让 `(0,0)+[]` 进入 Texture 创建。

两个 RGBA 路径请求 Bilinear 会返回 UnsupportedPathInterp，不再静默绘制
Nearest。通用校验采用共享入口，满足长期维护要求。

### Nearest 非整数缩放：CLOSED（本轮定向范围）

GPU 与 CPU 参考改为目标像素中心采样，并处理官方 nearest 在精确边界上的
左侧选择。公式来源包含官方 `_image_resample.h`、AGG filter offset 0.5，
以及 `image.py::_resample` 对 nearest 的翻转规则。

这比仅写通用 floor 公式完整：官方精确边界选择需要单独处理。当前 reference
使用 `ceil((p+0.5)*src/dst)-1`，Shader 在 texel-centre 坐标执行相应 ceil。

最关键证据是 `agg/agg_comparison.json::non_integer_device_vs_agg`：

| 缩放 | 比较对象 | mismatches | max diff |
|---|---|---:|---:|
| 3→5 | 真实 GPU vs 官方 3.11.2 Agg PNG | 0 | 0 |
| 5→3 | 同上 | 0 | 0 |
| 3→7 | 同上 | 0 | 0 |

CPU/GPU 同公式参考不再是唯一依据，外部对照能够裁决之前的像素中心问题。
其余测量比例记录在 agg_note 中。此处不扩展为任意尺寸、任意 extent 的完整
兼容性认证，产品接入仍需自身的回归矩阵。

## 交付质量与保留范围

- CPU 日志：55 passed、0 failed。
- 图像摘要：21 行，15 hard、4 negative/review、2 experimental；hard 语义失败 0，
  负例 4/4 检出。两条 experimental 不计作已通过能力。
- RGBA8 原始输入、CPU 映射输入、Scalar GPU 路径的边界已明确。
- integration-needs 已撤回“Texture 必须采用与 Buffer 相反的 Abort 政策”，
  改为待产品统一事务验证的假设。

## 产品接入的工作边界

1. 首版接 Nearest、规则 RGBA8 和 R32Float、Origin/Extent、GPU Normalize/LUT、
   Dirty Rect。Bilinear 不升级为正式支持。
2. 在现有 FrameUploads 中增加 Texture Operation，复用 staging pool、frame
   token、Ordered Scene 与单一 Submit；不新建 Queue 或私有上传调度器。
3. 设计纹理、LUT、绑定的独立 generation 和 pending/submitted 状态。候选
   prepare 立即发布资源，commit_staging 只保护部分数据，不能原样搬进内核。
4. 明确 Scalar+Norm+LUT 与用户 premultiplied RGBA8 的不同缓存依赖，遵循现有
   encoded-premultiplied 目标契约。
5. 产品级验证包括未提交中止、恢复、删除复用、局部上传、Resize、非整数缩放
   和与 Fill/Stroke/Text 的顺序。使用产品真实路径重新测冷启动、静态、视图、
   样式和数据更新，不能用 Spike 数字替代。

## 性能口径

C 报告 4096² full-data CPU prepare+encode p50 为 250.1→43.6 ms，GPU 完成
不在这个端点内；保留为该算法臂的实验结果，不称整帧 5.73×。Style 0.179 ms
仍未达到 0.1 ms 挑战预算。Bilinear 透明桶的已知残差继续公开。

建议 C 停止为这两项已闭合问题反复跑完整大矩阵；后续主要工作转向产品事务
和共享上传接入。候选算法保留，未删除实验、证据或其他助手文件。
