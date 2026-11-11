# 验收标准与中立输入集迁移

日期：2026-11-10。执行主体：内置助手 AI `geometry_comparison`。范围：机器标准文件和中立 fixture 建设；本轮未启动测试、绘图、benchmark 或构建。

## 已落地

- `acceptance/standards/stroke-gpu-v1.json`：五个 required gate，固定四 case、wgpu renderer 身份、中立 fixture 根、输入 SHA-256、画布/DPI 与预声明 ROI。
- `acceptance/standards/engineering-v1.json`：只要求 engineering，无场景、无 renderer；同一 schema 的所有字段完整保留。
- `acceptance/standards/README.md`：schema、闸门、范围、版本修改、缺失证据、校准审核和独立配对性能协议。
- `tests/fixtures/stroke-v1/<case>/input.json`：四个既有输入的字节副本。
- `tests/fixtures/stroke-v1/manifest.json`：cases ID 数组与逐输入路径/字节数/哈希；历史 output 仅记为 provenance，无运行时依赖。
- `tests/fixtures/stroke-v1/README.md`：来源、身份、输入语义、覆盖边界和版本规则。

## 固定条件与未完成项

两个标准均为 schema_version 1。GPU 标准要求 engineering、semantics、image、resources、performance；engineering 标准只要求 engineering。局部工程 PASS 无法代表模块或项目验收。

目前没有已批准 Baseline manifest 或已校准阈值。`baseline_manifest=null`、`thresholds_calibrated=false`，所有图像数值门槛、性能目标、小图回归上限和内存预算保持 null。只登记 `min_paired_rounds=5` 协议要求。缺少条件继续 NOT_RUN / REVIEW_REQUIRED，禁止默认通过。

现有 input.regions 自动转为标准 rois：`gap-must-stay-empty` 登记 empty，其余为 compare。没有修改原始 input.json 的 regions 字段或添加验收判定。图像没有迁入 fixtures，首次 Baseline 和阈值校准仍待显式审核。

## 字节迁移核对

源目录：`output/2026-11-10/210214-ds1017-gpu/`。使用 PowerShell Copy-Item 逐文件复制，随后分别计算源/目标 SHA-256；四项一致。以下是静态输入身份记录，无法代替任何运行或测试结果。

| Case | 字节数 | SHA-256 |
|---|---:|---|
| horizontal | 567 | `aeffa8239e3edc0711d4f525d7441433dd00dee398897919e7253e81fec091f5` |
| right-angle | 489 | `61a278a8f487c81d486574f9f0c8a6889afeb0fd2512700af12865db4857e280` |
| nan-break | 784 | `430fe67ecb4e7807c004bcb12b5315bb65dbd5f247f8f524a086a775ea13367b` |
| large-offset | 568 | `0dcf0f114d2333260d86b8b6b1beab18c26ef5374ce2c8934bcd900765f99377` |

输入 JSON 的尺寸、DPI、ID 与 regions 直接读取到标准 case 记录；标准文件采用相对 GX 根的 fixture_root。后续验收 CLI 无需访问这次历史 output。

## 后续集成

主实现助手负责 Rust CLI 解析、记录标准哈希、读取 fixtures 并按 profile 收集证据；主代理审核集成。禁止通过调整分母、删失败例、候选覆盖参考或放宽阈值获取绿色状态。

本轮没有编辑 Cargo、CLI 源码或其他开发手册，没有执行程序验证。CLI 的真实运行、图像审核、资源与性能证据均需另行记录。
