# 线性轴刻度实验入口

状态：validation evidence present; not accepted。历史记录：axis 24/24、当时核心测试 43/43（含已删除的 stroke 用例）、验收入口 8/8、官方对照 15/15 MATCH；微基准已测量，阈值未冻结。2026-11-11 GPU line 骨架任务未运行测试。证据：`output/2026-11-11/110516-axis-ticks/`。

本 crate 只依赖产品 crate `matplotlib-gx-core`。它调用 `solve::axis` 的公开接口，不包含产品算法。官方 Python 脚本与 Rust 比较器分别记录官方输入和 GX 结果；运行产物必须写入新的 `output/YYYY-MM-DD/HHMMSS-.../`。

## 文件

- `official_ticks.py`：官方 Matplotlib 3.11.2 + Agg 对照数据生成器；使用 `_DummyAxis` 固定 `tick_space=9`，不进入字体/画布布局。
- `src/bin/official_compare.rs`：读取官方 JSON，调用产品模块并写出 `comparison.json` / `comparison.md`。
- `src/bin/bench.rs`：独立测速入口，初始化/输入构造在计时外，计时区间无文件 I/O。
- `analyze_bench.py`：聚合多个独立测速进程，输出 `benchmark-summary.json` / `.md`；不设阈值。
- `src/main.rs`：最小调用示例。

## 已执行命令与复现入口

以下命令本次已执行，保留为复现入口：

```powershell
cargo fmt --all -- --check
cargo build -p matplotlib-gx-core --locked
cargo build -p gx-axis-ticks --locked
cargo clippy -p matplotlib-gx-core --lib --bins -- -D warnings
cargo clippy -p gx-axis-ticks --all-targets -- -D warnings
cargo test -p matplotlib-gx-core --test axis_ticks_contract --locked

$date = Get-Date -Format yyyy-MM-dd
$run = "output/$date/" + (Get-Date -Format HHmmss) + '-axis-ticks'
New-Item -ItemType Directory -Force -Path $run | Out-Null
$env:MPLCONFIGDIR = Join-Path (Resolve-Path $run) '.mplconfig'
.venv-baseline\Scripts\python.exe experiments\2026-11-11-linear-axis-ticks\official_ticks.py `
  --output "$run\official-ticks.json" `
  --source-commit d3ca9172e392048ec242b90e8423e88d1a3000b2

cargo run -p gx-axis-ticks --bin official_compare --locked -- `
  "$run\official-ticks.json" "$run\rust-comparison"

cargo build --release -p gx-axis-ticks --locked

foreach ($i in 1..5) {
  output\build\cargo\release\bench.exe `
    --ranges 128 --repetitions 200 --warmup 20 --bins 9 `
    --output "$run\bench\small\round-$i.json"
  output\build\cargo\release\bench.exe `
    --ranges 4096 --repetitions 200 --warmup 20 --bins 9 `
    --output "$run\bench\medium\round-$i.json"
}

python experiments\2026-11-11-linear-axis-ticks\analyze_bench.py `
  --bench-dir "$run\bench" --output-dir "$run"
```

`cargo clippy --all-targets` 会编译测试 target；它不执行测试。若当前工作区存在与本任务无关的既有 Clippy 失败，应记录并单独处理，禁止把无关失败归因于本模块。

## 比较规则与报告格式

刻度数量必须相同；逐项比较：

```text
abs(rust - official) <= 32 * f64::EPSILON * max(|rust|, |official|, f64::MIN_POSITIVE)
```

标签与 offset 在官方脚本固定 `axes.unicode_minus=False` 后做精确字符串比较。`comparison.json` 记录每个 case 的状态（`MATCH` / `DIFF`）、最大绝对误差、差异类别和标签/offset 是否相等；比较器启用 `serde_json` 的 `float_roundtrip`，避免官方 f64 解析丢 1 ULP；`comparison.md` 提供同内容的表格。`MATCH` 只表示本次数值比较相等，不代表产品验收或性能通过。

## 性能口径

`bench` 在计时外构造 range 集、`AutoLocator` 与 `ScalarFormatter`，计时循环只包含 `tick_values` 与 `format`。输出记录 ranges、repetitions、warmup、bins、debug/release 构建模式、每轮耗时、中位数与 p95/p99。`analyze_bench.py` 聚合独立进程并输出 p50/p95/p99、ns/range 与 throughput。阈值未冻结，不输出 PASS/FAIL 性能结论。
