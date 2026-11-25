# C09 3D 算法调查报告

# **Matplotlib-GX：3D 交互渲染算法选型调研**

**技术栈：** Python API + Rust + wgpu/WGSL\
**目标平台：** Windows / DX12\
**行为基准：** Matplotlib 3.11.2 `mplot3d`

## **一、核心结论**

建议采用以下技术路线：

| 模块     | 推荐方案                      | 优先级 |
| ------ | ------------------------- | --- |
| 固定相机   | 缓存投影结果和排序索引               | P0  |
| 连续旋转   | Order Checking，验证旧顺序      | P0  |
| 突然跳转   | GPU Radix Sort            | P0  |
| 小规模集合  | Workgroup Bitonic Sort    | P0  |
| 多个独立集合 | Segmented Sort            | P1  |
| 空间折线   | 齐次裁剪 + 复用二维描边             | P0  |
| 大坐标精度  | Camera-relative Rendering | P0  |

**核心原则：只优化计算过程，不改变 Matplotlib 的 Painter 排序语义。**

兼容模式必须保留：

- Artist 对象级顺序。
- Collection 内部点、面排序。
- 曲面 average/min/max 深度键。
- 相同键的实际排序规则。
- 排序索引与颜色、大小等样式的对应关系。
- 普通折线不做逐段深度排序。

Z-buffer、OIT 可以单独研究，但不能计入兼容模式的性能收益。

## **二、问题1：如何避免每帧全量排序？**

### **1.1 首选：Order Checking**

这是最值得优先验证的方案。

上一帧已经得到排序索引：

\\[ I=(i_0,i_1,\ldots,i\_{N-1}) \\]

相机旋转后，GPU 重新计算当前深度键：

\\[ K_i=f(P_i,C) \\]

按照旧索引读取：

\\[ S_j=K\_{I_j} \\]

检查：

\\[ S_0\leq S_1\leq\cdots\leq S\_{N-1} \\]

- 全部有序：直接复用旧索引。
- 存在逆序：启动完整排序。

复杂度为 \\(O(N)\\)，而不是重新执行完整排序。

注意：必须将参考实现的 tie-breaking 规则纳入验证，不能仅检查深度值。

**参考项目：**

- [WebGPU-Radix-Sort](https://github.com/kishimisu/WebGPU-Radix-Sort?utm_source=chatgpt.com)：WGSL Radix Sort，包含 Order Checking 思路。
- [GPU Gems 2：Improved GPU Sorting](https://developer.nvidia.com/gpugems/gpugems2/part-vi-simulation-and-numerical-algorithms/chapter-46-improved-gpu-sorting?utm_source=chatgpt.com)：2005 年，研究 GPU 排序及有序输入优化。

### **1.2 不同场景的处理**

| 场景       | 策略            |
| -------- | ------------- |
| 固定相机     | 完全复用投影和索引     |
| 小角度旋转    | 重新计算键，验证旧顺序   |
| 突然跳转     | 全量 GPU 排序     |
| 只修改颜色、大小 | 不排序           |
| 局部几何更新   | 局部投影 + 全局顺序验证 |
| 全量数据更新   | 全量投影和排序       |

### **1.3 暂不推荐：复杂增量排序**

局部交换、逆序修复理论上可以降低连续旋转的排序成本，但存在跨区间逆序、同键和最坏情况退化问题。

可以作为后续研究，但必须有严格正确性保证。

**禁止在兼容模式中使用：**

- 相机旋转角度阈值跳过排序。
- 近似深度桶排序。
- 每隔几帧才重新排序。
- 仅修复部分逆序而不验证结果。

## **三、问题2：必须排序时，如何降低成本？**

### **2.1 核心设计：只排序 Key-Index**

不要搬运完整几何和样式数据。

```
struct SortEntry {
    key: u32,
    index: u32,
}
```

每个元素仅 8 字节。

推荐流水线：

```
GPU 驻留几何
      ↓
Projection Compute
      ↓
生成屏幕坐标、深度键、有效性
      ↓
Key-Index Buffer
      ↓
GPU Sort
      ↓
Sorted Index
      ↓
读取驻留属性并绘制
```

投影结果和排序结果分开存储，通过 index 关联。

这样可以避免：

- 每帧上传原始几何。
- 排序时搬运颜色、位置、大小等属性。
- GPU 中间结果读回 CPU。

### **2.2 排序算法选择**

| 算法             | 适用范围           | 特点                |
| -------------- | -------------- | ----------------- |
| Bitonic Sort   | 小集合，建议测试32～512 | Workgroup 内排序     |
| Radix Sort     | 大集合，重点测试10K～1M | 适合大规模 Key-Index   |
| Segmented Sort | 多个独立集合         | 保留集合边界            |
| OneSweep       | 大规模排序          | CUDA 优化思路，不建议直接移植 |

**优先研究两个项目：**

1. [wgpu_sort](https://github.com/KeKsBoTer/wgpu_sort?utm_source=chatgpt.com)
   - Rust + wgpu。
   - BSD-2-Clause。
   - GPU Radix Sort、Key-Value、Indirect Dispatch。
   - 有 RTX A5000、Radeon R9 380 等设备的排序 benchmark。
   - 最贴近 GX 技术栈。
2. [vis.gl GPUSort](https://github.com/visgl/fast-splat?utm_source=chatgpt.com)
   - Bitonic + Radix。
   - 稳定 Key-Value 排序。
   - 支持分段排序。
   - 适合研究小集合与大集合的算法分流。
   - 许可证以对应仓库版本为准。

### **2.3 GPU 特性要求**

| 特性                | 首版策略    |
| ----------------- | ------- |
| Compute Shader    | 必须      |
| Storage Buffer    | 必须      |
| Atomic Operations | 可使用     |
| Workgroup Barrier | 必须      |
| Subgroup          | 可选，不能依赖 |
| Indirect Draw     | 推荐      |
| GPU Readback      | 禁止进入主路径 |

OneSweep 论文（2022）主要基于 CUDA，不能直接外推到 WGSL。

WGSL 没有跨 workgroup 的通用全局同步机制。首版应采用多个 dispatch：

```
Histogram → Prefix Scan → Scatter
```

利用 dispatch 之间的执行顺序建立阶段依赖。

### **2.4 投影与排序键合并**

建议一次投影同时输出：

- 屏幕坐标。
- 深度键。
- 有效性。
- 必要的辅助属性。

对于三角网格，先投影共享顶点，再根据面片索引计算 average/min/max 深度键，避免重复投影。

注意：排序键必须保留参考实现的同键行为，不能为了压缩位宽改变语义。

## **四、问题3：空间折线如何复用二维描边？**

**建议保留现有二维描边算法，只增加三维前处理。**

推荐流水线：

```
f64 世界坐标
      ↓
Camera-relative
      ↓
Homogeneous Clipping
      ↓
Perspective Divide
      ↓
Screen-space Stroke Extrusion
      ↓
Join / Cap
      ↓
GPU 绘制
```

### **4.1 三个关键技术**

| 技术              | 解决的问题       |
| --------------- | ----------- |
| 齐次裁剪            | 近平面穿越、视锥裁剪  |
| 屏幕空间扩展          | 线宽、Join、Cap |
| Camera-relative | 大坐标精度       |

齐次裁剪必须在屏幕空间扩展之前，否则近平面附近可能产生极大坐标和错误描边。

NaN 必须先转换为路径断段，不能直接进入矩阵运算。

### **4.2 值得参考的项目**

[webgpu-instanced-lines](https://github.com/rreusser/webgpu-instanced-lines?utm_source=chatgpt.com)

- MIT 许可证。
- WebGPU + WGSL。
- 支持 Bevel、Miter、Round Join。
- 支持 Round、Square、Butt Cap。
- 支持断段标记和 SDF 描边。

适合复用二维描边数学，但并未完整解决自交路径等复杂情况。

### **4.3 大坐标精度**

不能直接将绝对世界坐标转成 f32。

正确处理：

\\[ P\_{\mathrm{relative}}=P\_{f64}-C\_{f64} \\]

\\[ P\_{\mathrm{GPU}}=\operatorname{f32}(P\_{\mathrm{relative}}) \\]

即先在 Rust 中进行 f64 相减，再传给 GPU。

这样可以避免大坐标偏移导致低位精度丢失。

## **五、Benchmark 设计**

目前没有 GX 的 3D 性能数据，不能提前承诺性能提升。

### **测试规模**

| 对象 | 数量                   |
| -- | -------------------- |
| 散点 | 1K / 10K / 100K / 1M |
| 面片 | 1K / 10K / 100K / 1M |

测试场景：

1. 固定相机。
2. 连续小角度旋转。
3. 相机突然跳转。
4. 局部数据更新。
5. 全量数据更新。
6. 大量相同深度键。
7. 大量逆序。
8. average/min/max 曲面排序。
9. 大坐标偏移。
10. 近平面穿越。

### **性能指标**

**主指标：**

\- 更新到 GPU 渲染完成的 p50/p95。

**辅助指标：**

- Projection / Sort / Draw 时间。
- Dispatch 数量。
- 临时显存。
- 上传字节数。
- GPU Buffer 分配次数。

排除 readback 和 vsync，使用 GPU timestamps 分析阶段耗时。

正确性必须对比 Matplotlib 3.11.2 官方排序索引及关键遮挡区域。

整体性能再与官方 `canvas.draw()` 对比，不能拿单个 GPU kernel 与完整 Python 绘制流程直接比较。

## **六、最终推荐：三个最小原型**

| 原型 | 内容                                 | 优先级 |
| -- | ---------------------------------- | --- |
| P1 | Order Checking + Radix Sort        | P0  |
| P2 | Bitonic vs Radix vs Segmented Sort | P0  |
| P3 | 3D 投影裁剪 + 复用二维描边                   | P1  |

**P1 胜出条件：** 连续旋转时验证成本明显低于全量排序，且结果严格匹配官方索引。

**P2 胜出条件：** 找到 DX12 上小集合与大集合的实际算法分界点，不依赖 subgroup。

**P3 胜出条件：** 保留现有二维描边数学，正确处理近平面、NaN 和大坐标。

## **七、最终决策**

我建议 GX 首版坚持三条原则：

1. **数据驻留 GPU：** 相机旋转不重新上传原始几何，不逐点 CPU 投影。
2. **排序只处理 Key-Index：** 小集合 Bitonic，大集合 Radix，固定相机直接复用。
3. **三维折线复用二维描边：** 只增加相机相对化、齐次裁剪和投影。

最值得优先验证的是 **Order Checking**：它有机会在保持严格 Painter 顺序的前提下，将连续旋转时的排序工作从全量排序降低为线性验证。

先完成 P1、P2，取得真实 DX12 benchmark，再决定是否投入复杂增量排序。
