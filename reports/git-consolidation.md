# 本地核心源码 Git 归档账本

## 归档结论

产品主体提交：`5c8ff6a`（`feat: consolidate M0-M6 interactive math kernel and contracts`）。该提交包含109个文件，保留原有目录和接口，纳入M0至M6本地实现、测试、示例和工具；未进行架构重构。

- `python/matplotlib_gx/`：窗口、事件、二维数学适配、基础对数轴、标准三维frontend及native类型声明。
- `src-core/`：Surface帧协调、managed scene3d、PyO3窗口与渲染桥、已有本地资源上传/文字/描边/填充修订。
- `tests/`：对应产品与原生契约；修正两条resident shader源码断言，验证当前glyph-local UV、边界保护和单通道`textureLoad`。
- `examples/`、`tools/`：教学场景、运行脚本和验证工具。
- `tmp/gradient-descent/play.py`及`preview.png`：保留报告已有链接和演示入口，明确纳入Git；同目录进程ID和运行日志继续忽略。
- 原有实验源码、设计文档、接口卡、历史manifest和评审资料随归档文档提交单独保存。历史文件中的dirty/HEAD/wheel身份维持原样，代表当时快照。

[源码与制品清单](git-consolidation-source-inventory.json)记录产品提交、Git tree、109个变更文件的工作树SHA256、新wheel身份及本次验证证据hash。当前提交可独立提供产品源码；构建仍需既定工具链和依赖。

## 本轮重新执行的验证

使用现有Python 3.12.1、Cargo 1.99.1、maturin 1.16.0；没有下载、安装或升级依赖。

| 验证 | 结果 |
|---|---|
| `cargo check --workspace --all-features --locked --offline` | 通过 |
| `maturin build --release --locked --offline --features window`，指定baseline解释器 | 新window wheel构建通过 |
| 既有`experiments/2026-12-05-gx-interaction-perf/regression.py`隔离入口 | 11组命令通过，141项测试 |
| 新wheel的`test_math_3d_product.py`独立进程 | 9项通过 |
| `cargo test -p matplotlib-gx-core --all-features --lib --locked --offline` | 343项通过，40项GPU测试默认ignored |
| 同一lib测试命令追加`-- --ignored` | 显式GPU40项通过 |
| 所选原生契约：figure fill、camera3d、resident ABI、resident overlay、managed scene3d | 分别5、6、13、35、1项通过 |
| `git diff --cached --check`（主体提交前） | 通过 |
| wheel包源码核对 | 28份`.py`/`.pyi`与工作树逐字节一致；与Git提交比较仅规范化CRLF/LF |

本轮wheel：`output/git-consolidation/wheels/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl`。

SHA256：`38e8090b1580498b66d7267df7978bd4e38db4b246322396ad63efe3108b7e8b`。

解包目录与原始验证日志：`output/git-consolidation/`。wheel、解包扩展和构建输出未纳入Git。

## 失败记录与验证范围

本次曾运行两个宽泛入口，两者均未全绿，原日志保留：

1. `python -m unittest discover -s tests/python -p 'test_*.py' -v`：230项，50个failure、37个error。日志包括缺少`GX_BINDING_ARTIFACT`和官方probe要求Agg backend的错误；同进程发现全部测试还混入GX产品测试。随后使用仓库既有隔离验收入口重新执行，结果见上表。该宽泛入口仍未修复，不能宣称Python全库测试通过。
2. `cargo test -p matplotlib-gx-core --no-default-features --locked --offline`：修正resident ABI两条旧断言后，继续在`scheduling_abi_contract`出现7项失败，其源码读取路径仍指向不存在的`src/render/line/`旧目录。未为本次归档扩展迁移这组历史测试，不能宣称Rust全部集成测试通过。

本轮未重新进行真实OS输入窗口验收、性能预算验收、跨设备测试、独立人员审查或全库strict lint。既有验收记录继续按各自历史manifest解释。

## 明确保留在Git之外的内容

- `output/`下wheel、native扩展、解包artifact、构建目录、原始运行输出。
- `.venv-baseline/`、`.venv-gx-build/`、缓存及临时进程日志。
- 工作区根目录的`_spec_tmp/`、`tmp/`旧patch、`.bak`、探针和会话文件：属于历史参考/备份，未将旧备份覆盖当前产品源码。
- 相邻`matplotlib`和`pygfx`仓库：盘点时工作树干净，本轮未修改。

候选源码与文档的常见私钥/token/硬编码凭证模式扫描未命中；该扫描不构成全面安全审计。

## 交付边界

本轮完成本地Git归档，没有远程push或包发布；`matplotlib-GX`当前没有配置remote。

现有二维和三维启动脚本仍分别选择历史M5/M6封存artifact；梯度下降示例仍使用当前frontend和既有验证native路径。本次新wheel独立保存在上述目录，未静默替换历史wheel或修改启动脚本的版本选择。统一安装/启动入口仍是后续交付任务。
