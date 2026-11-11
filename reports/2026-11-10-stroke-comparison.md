# 首轮描边几何对照实验

日期：2026-11-10。状态：**REVIEW_REQUIRED**。执行主体：内置助手 AI `geometry_comparison`；主代理负责审查与集成。用户本轮授权手工对照实验，正式测试仍未启动。

## 问题与范围

验证首个显示空间几何生成器产出的描边三角网格能否表达基本实线形状，并与锁定官方 Matplotlib 3.11.2 / Agg 观察差异。用相同输入检查水平端帽、直角连接、NaN 断段和大偏移小范围坐标。

候选使用 `gx-engine` 生成三角网格，再由 **tiny-skia 0.12.0 CPU** 将所有三角形统一方向、合并为一次非零绕数填充。这是几何形状诊断。没有 wgpu 绘制、性能测量、完整图表、文字、透明度或裁剪验收；合并填充的覆盖行为也不能证明未来 GPU 三角形混色正确。

## 实现与执行

新增实验 crate：`experiments/2026-11-10-stroke-comparison/`。已加入 workspace；核心不依赖实验或 tiny-skia。

Rust `generate` 构造四份 case JSON，调用核心公开接口，生成 `candidate.png` 与网格记录。薄 Python `baseline.py` 只读取同份 JSON、调用官方 Line2D / Agg，并记录版本、导入路径及输入/输出哈希。Rust `compare` 验证身份后计算指标和差图。图像与度量算法位于 Rust。

实际命令均退出 0：

```powershell
cargo fmt --package gx-stroke-comparison
cargo build -p gx-stroke-comparison
cargo clippy -p gx-stroke-comparison --bin gx-stroke-comparison --locked -- -D warnings
output/build/cargo/debug/gx-stroke-comparison.exe generate output/2026-11-10/204816-stroke-diagnostic
$env:MPLCONFIGDIR = (Join-Path (Get-Location) 'output/baseline-mplconfig')
.venv-baseline/Scripts/python.exe -I experiments/2026-11-10-stroke-comparison/baseline.py output/2026-11-10/204816-stroke-diagnostic
output/build/cargo/debug/gx-stroke-comparison.exe compare output/2026-11-10/204816-stroke-diagnostic
```

首次 lint 提示固定 chunk 大小应使用 `as_chunks`，随后调整迭代方式；最终构建与严格 lint 成功。没有执行 cargo test、pytest 或正式回归目标。

## 环境与协议

- Rust 1.99.1，Windows/MSVC；依赖精确版本记录在 Cargo.lock。
- 官方 Python 使用独立 `.venv-baseline/`，CPython 3.12.1、Matplotlib 3.11.2 wheel、Agg；系统 Python 不参与参考生成。
- 640 × 480 像素、100 DPI、白底不透明黑线、butt cap、miter join；普通用例宽 6 point，大偏移用例宽 3 point。
- 全画布线性坐标轴且隐藏轴装饰；显式范围、位置，关闭路径简化、snap、Agg chunksize。此处隐藏坐标轴是描边专项实验的预先定义范围，无法作为完整图表加速证据。
- 核心保留 f64 数据，转换到显示空间后量化；候选只为 tiny-skia 的左上像素原点翻转 Y。没有对候选图像做配准、缩放、模糊或移动。
- 关键 ROI 写入 `input.json`，先于任何候选/参考图像生成；JSON `null` 明确映射为 NaN 断点。
- 官方/候选记录的输入 SHA-256、图像 SHA-256 均经 Rust compare 核验，四项 `identity_check=MATCH`。
- 仅接受不透明图像。SSIM 暂为 `NOT_IMPLEMENTED`；没有用其他统计量冒充 SSIM。

## 结果

MAE/RMSE 按原始 8-bit sRGB RGB 通道计算，值域 0–255；变化比例指至少一个 RGB 通道发生差异的像素占比。

| Case | 顶点 / 三角形 | 全图 MAE | 全图 RMSE | 变化像素占比 | 参考/候选前景 bbox |
|---|---:|---:|---:|---:|---|
| horizontal | 4 / 2 | 0.068337 | 1.183976 | 0.3333% | 均为 `[64,235,576,245]` |
| right-angle | 6 / 4 | 0.065013 | 1.163603 | 0.3125% | 均为 `[128,96,325,389]` |
| nan-break | 8 / 4 | 0.051250 | 1.025305 | 0.2500% | 均为 `[64,91,576,389]` |
| large-offset | 6 / 4 | 0.025365 | 0.424471 | 0.4508% | 均为 `[78,117,561,302]` |

bbox 为像素坐标 `[left,top,right,bottom]`，right/bottom 开区间。前景定义为任一 RGB 通道小于 250，仅作描述性统计，未校准为验收规则。

关键区域观察：

- NaN 中央空隙 ROI：双方前景像素均为 0，区域 MAE 为 0；本例没有跨断点连线的图像迹象。
- 水平线端帽和直角连接：前景 bbox 一致，局部覆盖数一致，仍存在边缘像素差异。
- 大偏移 ROI：参考前景 2885 像素、候选 2765 像素；bbox 相同，局部 MAE 约 0.07。差异原因尚未完全归因，不能仅凭低全图均值宣称保真通过。
- 最大 RGB 像素差依次为 21、32、21、17。差图和放大热图用于后续覆盖/抗锯齿分析，不参与修改输入或放宽阈值。

## 人工定性初查

主代理实际查看了：

1. `right-angle/candidate.png` 和 `right-angle/reference.png`。
2. `nan-break/candidate.png`。
3. `large-offset/candidate.png`、`large-offset/reference.png`、`large-offset/heatmap-x8.png`。

初步未见明显缺段、跨 NaN 连线或直角错位；大偏移热图差异沿描边边缘分布。该观察无法把全部差异归因为抗锯齿，也无法替代完整语义和图像验收。阈值尚未校准，机器指标继续 `REVIEW_REQUIRED`，human_review 保持待正式审核。

## 原始证据与源码身份

运行根目录：`output/2026-11-10/204816-stroke-diagnostic/`。

- `run.json`：真实命令、退出码、环境、源码/lock/可执行文件哈希及未运行项。
- `raw/source/` 和 `raw/source-manifest.json`：包含所有 workspace 成员的代码及构建/环境配置快照；当前 GX 无 Git 元数据，commit/dirty 明确留空。
- `raw/artifact-hashes.json`：输入、图像、度量和原始执行日志的 SHA-256。
- `generate.log`、`baseline.log`、`compare.log`：本轮实际输出。
- 每个 case 下有 `input.json`、`mesh.json`、`candidate.png`、`reference.png`、`baseline-identity.json`、`metrics.json`、`diff.png`、`heatmap-x8.png`。
- `comparison.json`：四项汇总，统一 `REVIEW_REQUIRED`；SSIM、正式测试、性能和 GPU 状态明确记录。

原始生成/参考/度量入口均拒绝覆盖已有目标，后续再运行应使用新的运行目录。

## 结论与下一步

首个几何模块已经能够被独立 Rust 实验调用，并生成这四种形状的可比较结果。该结果支持继续接入离屏 GPU 画笔；当前证据无法证明 GPU 输出正确、完整 Matplotlib Line2D 兼容或任何速度收益。

下一步检查更多 cap/join、退化边和裁剪契约，并把同份输入交给正式 wgpu 路径。透明自交覆盖需单独解决；随后按质量文档校准图像指标和关键区域门槛。正式测试执行仍需要用户明确要求。
