# Figure-owned CPU TextService

2026-12-03。`FigureSessionState.text` 现在持有唯一 `TextAuthority`。CPU 查询与全部 `FigureRenderer` 共享同一 `Rc<RefCell<...>>`，内部只有一个 TextService / FontSystem。renderer 不再创建或拥有独立服务。

字体声明先完成完整资源校验，再原子替换服务并递增 font generation。重复声明保持 generation 与 shaping cache。renderer 在 prepare 入口观察 generation，清理其 GPU atlas/products；target DPI 单独保留，CPU 查询显式携带 DPI，互不覆盖。renderer close 释放 renderer 资源并保留 Figure 的 CPU 服务；Figure session close 清空服务，随后 CPU/renderer 查询均拒绝。

原 scientific / mixed-line 桥接提取到独立 CPU protocol。Renderer 原 ABI 保留为共享服务的转发接口。GX MetricsRenderer 通过 `TextQueries` 直接调用 Figure session，GPU renderer 不再作为测量前提。

证据：

- `cargo check --locked --offline -p matplotlib-gx-python --features render,window` 通过；默认 CPU strict Clippy 和 `--no-default-features` check 通过。
- 独立 CPU-only wheel 验证 font transaction、无效 SHA 原子失败、相同声明复用、两个 DPI、shape cache、scientific query、Figure close。无 GPU target。
- render/window wheel 重复上述验证，并创建两个 renderer；在未 configure_target 的情况下，两个 renderer 查询共享 CPU shape cache。关闭一个 renderer 不破坏 Figure 查询，关闭 Figure 后另一 renderer 查询失败。详见两个 `native-cpu-text-authority-*.json` 的真实 binary hash。
- 同一 render wheel 上现有 `test_native_text_layout.py` 和 `test_native_scientific.py` 共 4 项通过，包括实际像素绘制对照与禁用 Python MathText parser 的检查。
- 后续审查修复 close 失败原子性：先取得 text 可变借用，再关闭 inputs。专用 Rust 回归故意持有 text 借用，验证失败后仍能分配 view；释放借用后 close 成功。1 passed。两个 wheel JSON 对应该修复前的资源共享 snapshot；close 借用冲突修复由此 Rust 回归单独证明。

后续：public Text._get_layout 静态组合接线、native wrap、任意角 scientific glyph 绘制、标准 Logit/Eng 新数学产物，以及显式 FigureInputs Font-domain stamps 与 resident layout 产品联动。当前 font generation 用于字体资源/atlas 生命周期；不伪装成 FigureInputs domain revision，也不据此声明 C4 / C7 完成。
