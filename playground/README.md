# PlotQ 临时实验场

演示和实验与内核分开维护。本工程单向依赖 `plotq` / `plotq-core`；内核不依赖本目录。
这里的物理模型、按钮布局、拖动规则和轨迹记录均属于场景代码，不进入通用 API。

当前入口为 `examples/collision.rs`：黑白界面，少量青绿色；播放后拖动滑块撞球。
暂停时可拖动小球设置起点，重置回到初始位置，底部滑条调整碰撞弹性。
轨迹由实际运动位置采样，碰撞时有短暂扩散环；没有预计轨迹和坐标轴。

```powershell
cargo run --manifest-path playground/Cargo.toml --example collision --release --locked --offline
```

独立 EXE：`D:\project_2\exports\gx-collision\GX-Collision.exe`。无需 Python/Rust 开发环境，
需要 Windows、兼容的显卡驱动以及本机微软雅黑。字体未随文件分发。

其他入口：`pendulum`、`optics`、`projectile`、`interactive_perf`，为旧演示或诊断工具，
均已从 `src-core/plotq/examples` 移出。对应运行命令同上，替换 example 名称。
性能诊断的数据生成与控制脚本仍在 `tools/`，历史结果保存在 `reports/`。

碰撞模型采用无重力平面运动。滑块由鼠标驱动，视作受外力控制的刚性障碍；
小球按相对法向速度反弹，墙面同样反弹，运动含轻微阻尼。小时间步与速度上限用于
限制快速拖动时穿透；尚未运行碰撞边界的自动测试，不能视作通用高精度物理求解器。
整个场景在初始化时建立绘图对象，后续复用句柄更新。

迁移保持胶水层预算透明：独立演示的手写 Rust 行数仍保守计入原 5000 行约束，
不以目录变更规避统计。编译缓存与临时截图不进入本工程。

本轮用 Cargo clean 清除了两个专用构建缓存，共 4097 个文件；EXE 独立保留。
其他 Windows Temp 诊断输入、旧截图及 Python 缓存尚未删除：批量删除被自动审批
以 `blocked by policy` 拒绝。没有修改全局 Cargo 下载缓存或 Python 环境。
