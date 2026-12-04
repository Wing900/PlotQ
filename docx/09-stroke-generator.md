# 已退役：显示空间折线几何生成器

**状态：2026-11-11 已删除。不要按本文旧 API 编写新代码。**

本文件曾记录 `geometry/stroke/` 的 CPU/lyon 实线三角化契约。该实现及其
公开类型已从产品源码中移除：

- `geometry/stroke/` 的 `StrokeGenerator`、`StrokeMesh`、`StrokeOptions`、
  `MeshLimits`、`LineCap`、`LineJoin`；
- `geometry/error.rs` 的 `GeometryError`；
- `lyon_tessellation = 1.0.23` 直接依赖及其 lock 条目；
- `render/stroke/` 的 mesh 打包、上传、pipeline 和 `stroke.wgsl`；
- 只验证该实现的 `tests/unit/stroke.rs`、`gx-stroke-comparison` 和
  `gx-gpu-offscreen` 可执行 target。

旧调用链（仅作历史记录，已不存在）：

```text
Line2D f64
  → LinearTransform f64 显示坐标
  → finite_runs
  → f32 量化校验
  → lyon_tessellation 三角化
  → StrokeMesh { positions: Vec<[f32; 2]>, indices: Vec<u32> }
  → 旧 render/stroke 上传并绘制
```

## 仍然保留

- `model::Line2D` 的 f64 权威数据、样式和 Revision 语义；
- `solve::LinearTransform` 的 f64 线性变换数学定义；
- `geometry::finite_runs` 的 NaN/Inf 分段语义；
- Surface、离屏目标、显式读回和通用诊断设施；
- 历史报告与 `output/` 原始证据（不篡改、不用于证明新管线）。

## 替代入口

新主路线是 `src-core/plotq-core/src/render/line/`：

- `prepare.rs`：数据 revision 变化时做 finite-run、f64 anchor、f32 local
  编码和精度 guard；视图变化只做 O(1) 精度复核。
- `resources.rs`：点/run-id/uniform buffer、容量、bind group 与 resident data revision。
- `pipeline.rs`：两条 triangle-strip pipeline 与 shader 创建/验证边界。
- `line.wgsl`：segment/join 两条 strip 的静态 2D 展开。

首版 GPU 绘制已实现；图像、性能和 shader 运行时验证仍需单独授权。
不保留 CPU mesh 兼容类型、隐藏 fallback、空白图伪成功或旧测试通过率声明。

迁移与验收契约见 [GPU 折线主路线](12-gpu-line-primary-route.md)，本次删除与
首版实现记录见 GPU 折线首版实现交接（历史记录已归档：`reports/2026-11-11-gpu-line-implementation.md`）。
