# PlotQ 带电粒子实验台

纯 Rust 原生窗口。物理、装置、控件均在此临时工程，使用现有 `plotq`，未改内核。

## 操作

- 右上“发射”或空格：发射；飞行中暂停，再按继续。
- “重置”或 R：保留参数，清空轨迹与测量记录。
- 下方三条细滑杆：初速度 100～300 km/s、电压 −350～350 V、磁场 −8～8 mT。
- 拖动源口附近的方向箭头：调整发射角；拖动场区改变位置；拖动探测屏的靶心调整目标。
- Q：电荷反号；B：磁场反向。更改实验条件会回到准备状态。
- 红色箭头为受力方向，蓝色箭头为速度；箭头用于示意，长度不作为标定读数。

运动被慢放：真实 1 秒对应模拟 1 微秒。粒子放大显示；图中的轨迹与两个曲线均来自
实际积分。默认初始条件可命中靶心。场中圆点表示磁场向纸外，叉号表示向纸内。
速度、动能图的纵轴根据已采样值调整，时间横轴固定 0～16 微秒。

正电荷采用质子质量和电荷；反号选项为保持相同质量的理想负电荷模型。
边界与算法说明见 [MODEL.md](MODEL.md)。本次属于独立实验交付，不是性能基准；
窗口沿用现有 API 的正常显示调度，未运行测试套件。

## 运行

从仓库根目录：

```powershell
cargo run --manifest-path tmp/em-lab/Cargo.toml --release --locked --offline --target-dir tmp/raster-quality/build --bin gx-electromagnet
```

已构建程序：`../raster-quality/build/release/gx-electromagnet.exe`。
字体读取本机 `Windows/Fonts/msyh.ttc`，不打包系统字体。

`src/physics.rs` 只含 SI 单位的物理模型；`src/main.rs` 负责装置、输入和 PlotQ 调用。
`src/preview.rs` 是默认飞行轨迹的无窗口导出入口；`preview.svg` 为模型推导阶段的
静态装置草图，不代表原生窗口截图。
