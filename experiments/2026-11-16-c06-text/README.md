# 2026-11-16 C06 text-label first slice: input, oracle, candidate adapter, comparator

Status: input, thin candidate adapter and comparator are written and statically
checked. Nothing has been executed: no product test, no oracle run, no candidate
run, no comparison, no image. C06 is not accepted. No glyph, layout, image or
performance claim is made here.

2026-11-17 revision: the baseline venv `.venv-baseline/` is present and reports
matplotlib 3.11.2, so the oracle step is runnable once authorized. The compare
command now places `-p text-compare` before `--`, the adapter usage no longer
mentions a `--manifest` flag, and the output paths point at the closure run
directory. Steps 1-4 remain unexecuted.

This experiment is the B side of the parallel C06 round. It owns the neutral
input, the official Matplotlib oracle draft, the candidate adapter and the
independent comparator. It does not modify the product crate, the shared Cargo
root, acceptance standards, render code, C04 files or C05 files.

## Contents

| Path | Role |
|---|---|
| `schema.md` | Frozen input/output contract, units, identity fields, reject categories, proposed tolerances and explicit non-goals |
| `scenes.json` | One neutral input file: 23 deterministic label scenes and 11 explicit rejects |
| `crates/gx-text-candidate-adapter/` | Thin adapter from `scenes.json` to `text::TextService` and back to candidate JSON |
| `crates/text-compare/` | Rust workspace member: scene/oracle/candidate gates, comparison |
| `candidate/adapter.md` | Field mapping, identity blocks, reject mapping and comparator contract |
| `oracle/official_text_oracle.py` | Draft entry point for the Matplotlib 3.11.2 Agg oracle |
| `oracle/README.md` | Authorized run command and per-file hashes |

## Coverage of `scenes.json`

- Simple digit tick labels: "0", "1", "5", "10", "-1", "100".
- Unicode minus (U+2212): "−1".
- Decimal and negative decimal: "3.14", "-2.5".
- Scientific notation string: "1.5e+06".
- Large integer: "1000000".
- Empty string (zero advance, no ink) and single whitespace (advance, no ink).
- Axis labels: "Time (s)", "Value" at 12 pt.
- Figure title: "My Plot Title" at 14 pt.
- Font size sweep: 8, 10, 18, 24 pt at 96 dpi.
- DPI sweep: 96, 150, 200 dpi at 10 pt.
- CJK through SimHei fallback: "你好".
- Mixed Latin + CJK: "Hello 你好".

Rejects cover non-finite font size ("nan", "inf"), zero and negative font size,
non-finite / zero / negative DPI, non-finite / zero / negative wrap width, and
multi-line text with a newline.

## Ordered runbook

Every command below is a draft. Steps 1-4 need explicit user authorization;
none has been run in this round. Run them from the GX repository root.

### 0. Preflight: neutral input

```powershell
cargo run --manifest-path experiments\2026-11-16-c06-text\Cargo.toml --locked --offline `
  -p text-compare -- validate-scenes `
  --scenes experiments\2026-11-16-c06-text\scenes.json
```

Exit `0` means the input schema and frozen block agree; `4` means the input is
invalid. This is a static gate, not a result.

### 1. Product regression

```powershell
cargo test -p matplotlib-gx-core --test gx_t1_text_contract --locked --features text
```

The test target is registered in `src-core/gx-engine/Cargo.toml` with
`required-features = ["text"]`. A failure here stops the sequence: comparing
against a product that fails its own contract would measure the wrong thing.

### 2. Official oracle

```powershell
.venv-baseline\Scripts\python.exe experiments\2026-11-16-c06-text\oracle\official_text_oracle.py `
  --scenes experiments\2026-11-16-c06-text\scenes.json `
  --output output\2026-11-17\c05-c06-closure-160937\c06-oracle\oracle.json `
  --source-commit d3ca9172e39204ec242b90e8423e88d1a3000b2 `
  --source-tree ..\matplotlib
```

Exit `0` writes the reference; any version, commit, dirty-tree, font or input
failure stops the sequence. The baseline venv at `.venv-baseline/` is present
and reports matplotlib 3.11.2; the earlier "not materialized" note in this
file is superseded. The output directory must exist first.

### 3. Candidate adapter

```powershell
cargo build --manifest-path experiments\2026-11-16-c06-text\Cargo.toml --locked --offline `
  -p gx-text-candidate-adapter
experiments\2026-11-16-c06-text\target\debug\gx-text-candidate-adapter.exe `
  --scenes experiments\2026-11-16-c06-text\scenes.json `
  --output output\2026-11-17\c05-c06-closure-160937\c06-candidate\candidate.json `
  --overwrite
```

The adapter takes `--scenes` and `--output` only; the font manifest path comes
from `frozen.font_manifest_path` inside `scenes.json`, so there is no
`--manifest` flag. The build comes first so the binary that runs is the one the
locked build produced. Exit `0` writes the candidate; `1` means a schema,
identity, product or reject mismatch. The adapter captures product, adapter,
input, lock and font-manifest digests before the measure loop and again
afterwards; any difference aborts before the output file is created.

### 4. Comparison

```powershell
cargo run --manifest-path experiments\2026-11-16-c06-text\Cargo.toml --locked --offline `
  -p text-compare -- compare `
  --scenes experiments\2026-11-16-c06-text\scenes.json `
  --oracle output\2026-11-17\c05-c06-closure-160937\c06-oracle\oracle.json `
  --candidate output\2026-11-17\c05-c06-closure-160937\c06-candidate\candidate.json `
  --out output\2026-11-17\c05-c06-closure-160937\c06-compare\report.json
```

`-p text-compare` belongs before `--`; everything after `--` is the program's
own argument list, which starts with the subcommand. The earlier example in
this file placed `-p` after `--` and was wrong.

Exit codes: `0 MATCH`, `2 DIFF`, `3 NOT_RUN`, `4 FAIL_STRUCTURE`,
`5 REVIEW_REQUIRED`. The report always carries `acceptance: NOT_CLAIMED` and
`thresholds: PROPOSED_NOT_FROZEN`.

## Static checks performed

```text
cargo check   --manifest-path experiments/2026-11-16-c06-text/Cargo.toml --offline --all-targets
cargo clippy  --manifest-path experiments/2026-11-16-c06-text/Cargo.toml --offline --all-targets -- -D warnings
cargo fmt     --manifest-path experiments/2026-11-16-c06-text/Cargo.toml --all -- --check
python        ast.parse(official_text_oracle.py)      # static parse only
python        json.load(scenes.json)
```

## Not run

- Official oracle execution and `fig.canvas.draw()`.
- Candidate adapter execution.
- Any comparison execution.
- GPU text drawing, glyph atlas upload, image generation.
- Threshold freezing.

## Boundary

Label anchors from C05 are transform outputs, not glyph placements. This
adapter consumes the label strings and styles C05 declared frozen; it does
not consume C05 anchor geometry as a placement input. A `MATCH` here is a
statement about text shaping and metrics only; it is not C05 acceptance, and
C05 `MATCH` is not evidence that text matches.
