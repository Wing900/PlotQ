# PlotQ 示例 · Examples

在仓库根目录运行。Run from the repository root.

```powershell
cargo run --locked --release --manifest-path playground/Cargo.toml --example figure_eight
```

替换 `figure_eight` 可运行其他窗口示例。Replace `figure_eight` with any window example below.

| Name | 场景 | Scene |
| --- | --- | --- |
| [figure_eight](examples/figure_eight.rs) | 沿固定轨迹移动一个点 | Animate a point along a fixed path |
| [primitives](examples/primitives.rs) | 绘图原语 | Drawing primitives |
| [pendulum](examples/pendulum.rs) | 单摆 | Pendulum |
| [projectile](examples/projectile.rs) | 斜抛运动 | Projectile motion |
| [optics](examples/optics.rs) | 光学 | Optics |
| [collision](examples/collision.rs) | 拖动滑块撞球，调节碰撞弹性 | Drag a slider to strike a ball and adjust restitution |

## 离屏绘制 · Offscreen rendering

[video](examples/video.rs) · [圆锥曲线 / Conic sections](examples/conics/main.rs) · [首页头图 / Banner](examples/brand.rs)

这些示例需要 `video` 功能。See the [build instructions](../docs/plotq-video.md#构建) for the optional `video` feature.

[中文首页](../README.md) · [English](../README.en.md)
