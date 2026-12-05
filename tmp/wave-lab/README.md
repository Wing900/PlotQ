# PlotQ 多波交互实验

独立临时场景，复用 plotq；未把波模型和交互逻辑放进内核。

界面仅包含实验图形和必要的数学/操作符号：

- 上：当前选中向量、圆周及对应波形。
- 下：各分量首尾相接、合向量、各分量曲线和叠加曲线。
- 鼠标松开时持续运动；按住鼠标左键时暂停。
- 颜色点选择分量，`+`/`−` 增减分量，最多六个。
- 按住上方圆周区域拖动，调整选中分量的幅值/相位。
- `sin`/`cos` 选择基函数，`ω` 滑杆调整频率。
- 下方向量端点可点击选中；编辑在上方进行。
- 右上下载图标导出当前参数下的 10 秒、60 FPS 视频，保存到 EXE 旁 `exports/`。
  灰色表示正在导出，绿色表示完成，红色表示失败。

波形向右显示过去九秒的函数值；修改参数后按新参数重算整条曲线。
合向量与合成曲线使用相同尺度，随总幅值归一化以保持在画面内。

## 构建

从仓库根目录执行；NASM 与 ASCII Cargo 缓存别名配置沿用 docs/plotq-video.md：

```powershell
cargo build --manifest-path tmp/wave-lab/Cargo.toml --release --locked --offline
cargo build --manifest-path tmp/wave-lab/Cargo.toml --release --locked --offline --no-default-features
```

默认含视频导出。第二个命令用于测量不含编码能力的同场景体积。
实际导出函数位于 `src/main.rs` 的 `export_video`，窗口和离屏复用 setup/paint。

当前仅制作和运行演示，不把它当作专项测试通过的证据。
