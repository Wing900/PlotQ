# PlotQ 多波实验 HTML / WASM 体积试制

日期：2026-12-04。用户在轻量 EXE 工作期间进一步要求尝试 HTML，比较能否继续缩小。

## 结果与证据边界

已编译真实 PlotQ / wgpu WebGPU 版本，生成网页目录和单个内嵌 HTML。
曲线、路径、散点、排版与多波实验仍在 Rust 内，JavaScript 负责加载、帧调度和窗口尺寸。
未将绘图改写为 JavaScript Canvas 2D，也未用截图或视频代替交互。

**浏览器运行、画面和交互尚未验收。** 内置浏览器连接返回环境元数据错误；
BrowserSkill daemon 可连接但没有浏览器扩展上线；后续两次启动本机浏览器的操作被
自动审批拒绝，返回原因均只有 `blocked by policy`。未继续尝试其他浏览器启动方式。
本轮没有运行单元测试或性能基准。编译通过不等于 WebGPU 初始化与实际绘制通过。

| 项目 | 字节 | 口径 |
| --- | ---: | --- |
| WASM | 2,253,953 | wasm-bindgen 处理后的实际模块 |
| JavaScript 绑定 | 76,302 | 版本 0.2.130 |
| HTML 入口 | 446 | 外置加载版本 |
| JavaScript 加载与帧调度 | 1,056 | 不包含绘图实现 |
| 网页运行文件合计 | 2,331,757 | 约 2.22 MiB |
| 网页文件分别 Gzip 后合计 | 823,891 | 约 805 KiB；模拟 HTTP 压缩字节数 |
| 单个 HTML | 3,115,100 | 约 2.97 MiB；全部 JS/WASM 内嵌，Base64 增加原始大小 |
| 单个 HTML Gzip | 1,141,892 | 压缩字节数，非解压后的 HTML 大小 |
| 单个 HTML ZIP + 许可证 | 1,144,565 | 约 1.09 MiB；含 ZIP 封装 |

与此次原生单 EXE 的 4,915,200 字节比较，单个 HTML 原始体积减少约 37%。
原生完整 ZIP 为 2,273,600 字节。网页 Gzip 与 EXE 原始体积不可混为同一口径。
上表网页运行文件合计不含许可证；单 HTML 已内嵌 DejaVu 与 pygfx 许可证注释，ZIP 另附副本。
这些是本机文件实测，未通过浏览器网络请求确认服务器实际提供了 Gzip。

## 字体与按需能力

禁用图片、多边形填充、视频编码和默认完整字体。作品嵌入原生包同一份
4,884 字节的 DejaVu 子集，字体由 `FontManifest::with_face_bytes` 从内存加载。
第一版 Web 后端的完整字体兜底仍会留在模块内；编译关闭兜底后，
WASM 从 3,012,211 字节降到 2,253,953 字节。未使用 wasm-opt、Brotli 或动态引擎下载。
构建存在 Web 适配代码的 unused/missing-docs 警告，以及 wasm-bindgen 的
target_features section 缺失警告；这些仍需正式集成时处理。

## 隔离与复现

另一个会话正在 `D:/project_2/PlotCat-worktrees/plotq-web` 实现 Web 后端。
本次读取并冻结其当时源码为 `tmp/wave-web-probe/engine`，未修改该工作区。
随后在隔离副本中应用本轮 image/fill 能力边界，增加 bundled-font 开关，
用 web-time 适配浏览器时钟，解决桌面 winit WaitUntil 时钟类型不一致及浏览器
缺少标准库 Instant 实现的问题。应用源码来自 `tmp/wave-lab/src/main.rs`，
仅切换字体、宿主初始化和帧回调；保留同一实验逻辑。

该快照是临时构建输入，不作为另一套维护的内核，不合并其他会话的未完成改动。
新增通用适配仍纳入预算考虑，未借 tmp 排除；正式代码主预算为 5268 行。
隔离快照相对于主树逐文件累计正向净增物理行，再加作品的通用宿主桥接，
隔离适配正向净增 645 行，宿主桥接 24 行，保守合计 5937 / 7000 行；
明细记录于 `tmp/wave-web-probe/final-source-inventory.json`。
源码原始及最终 SHA-256 分别保存于 snapshot.json 和 final-source-inventory.json。

构建配置为 opt-level=s、fat LTO、codegen-units=1、panic=abort，目标
wasm32-unknown-unknown，使用 Rust 1.99.1 和 wasm-bindgen 0.2.130。

```text
cargo build --manifest-path tmp/wave-web-probe/Cargo.toml --target wasm32-unknown-unknown --release --locked --offline --target-dir output/build/wasm-probe
wasm-bindgen output/build/wasm-probe/wasm32-unknown-unknown/release/plotq_waves_web_probe.wasm --target web --out-dir tmp/wave-web-probe/dist --out-name waves
python tmp/wave-web-probe/package_web.py
```

预览页面：`http://127.0.0.1:8774/`，本机静态服务器只绑定 loopback。
单文件：`tmp/wave-web-probe/dist/PlotQ-Waves.html`。
压缩包：`tmp/wave-web-probe/dist/PlotQ-Waves-html.zip`。
精确大小：`tmp/wave-web-probe/dist/sizes.json`。
网页依赖浏览器提供 WebGPU；直接双击本地 HTML 的运行情况也尚未验证。
正式的一键 HTML 导出、浏览器兼容性及与另一工作区的集成仍待后续完成。
