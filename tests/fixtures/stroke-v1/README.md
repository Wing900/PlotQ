# stroke-v1 中立输入集

本目录保存四个实线场景的输入 JSON，供官方参考与 PlotQ 候选共用。没有参考 PNG、候选 PNG、图像阈值或通过结论。中立指双方消费相同的、可核验的输入，无法据此推定第三方描边库、GPU 或官方输出已经正确。

`manifest.json` 的 `cases` 为固定 ID 字符串数组；`inputs` 记录各文件的相对路径、字节数与 SHA-256。机器验收标准的 `cases` 另行记录画布/DPI/ROI，并用同一输入哈希关联。

| Case | 输入范围 | 固定关键区域 |
|---|---|---|
| horizontal | 水平实线，butt cap | 左右端帽 |
| right-angle | 直角实线，miter join | 转角 |
| nan-break | 两段实线，中间 JSON null | 中央无描边空隙、两段端点 |
| large-offset | X 约 10¹²、范围 1 的小尺度折线 | 精度敏感路径 |

四项画布均为 640 × 480 像素、100 DPI；白底黑色不透明实线为当前专项对照协议。输入坐标和范围保持 f64。JSON null 明确表示 NaN 断点，任何实现不得删除断点后连接两侧。图像像素原点和 Y 方向的适配由执行边界显式处理。

## 来源与字节身份

2026-11-10 从 `output/2026-11-10/210214-ds1017-gpu/<case>/input.json` 逐字节复制；复制后对源文件与目标文件分别计算 SHA-256 并核对相同。迁移过程未重新序列化输入、改坐标、调整 ROI 或复制图像。

| 文件 | 字节数 | SHA-256 |
|---|---:|---|
| `horizontal/input.json` | 567 | `aeffa8239e3edc0711d4f525d7441433dd00dee398897919e7253e81fec091f5` |
| `right-angle/input.json` | 489 | `61a278a8f487c81d486574f9f0c8a6889afeb0fd2512700af12865db4857e280` |
| `nan-break/input.json` | 784 | `430fe67ecb4e7807c004bcb12b5315bb65dbd5f247f8f524a086a775ea13367b` |
| `large-offset/input.json` | 568 | `0dcf0f114d2333260d86b8b6b1beab18c26ef5374ce2c8934bcd900765f99377` |

历史 output 路径只记录来源；验收工具运行时只需读取本目录和已选择的标准文件。删除、移动或不分发历史 output 都不应影响这些输入的可用性。

## 版本与验收边界

本集合仅覆盖初始四个实线场景。透明自交、cap/join 全矩阵、dash、marker、clip、非线性 scale、文字、坐标轴和完整动态序列均未由此集合覆盖。

新增或修改输入、ROI、范围和画布需要可审查变更；显著语义变化建立新 fixture 版本，并同步对应 profile 与哈希。禁止修改输入迎合某个候选实现，或删除困难输入缩小失败范围。参考图必须经独立审核后进入单独的 Baseline 目录与清单；本次没有冻结图像。

配套标准见 [机器验收标准](../../../acceptance/standards/README.md)。该文档与 fixture 迁移不构成测试、绘图或 benchmark 执行授权。
