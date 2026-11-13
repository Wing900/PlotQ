# 2026-11-12 C05 linear-axis first slice: input, oracle, candidate adapter, comparator

Status: input, split oracle, thin candidate adapter and comparator are written
and statically checked. Nothing has been executed: no product test, no oracle
run, no candidate run, no comparison, no negative case, no image. C05 is not
accepted. No glyph, layout, image or performance claim is made here.

This experiment is the B side of the parallel C05 round. It owns the neutral
input, the official Matplotlib oracle, the candidate adapter and the
independent comparator. It does not modify the product crate, the shared Cargo
root, acceptance standards, render code or C04 files.

## Contents

| Path | Role |
|---|---|
| `schema.md` | Frozen input/output contract, units, identity fields, reject categories, proposed tolerances and explicit non-goals |
| `scenes.json` | One neutral input file: 26 deterministic solved scenes and 14 explicit rejects |
| `oracle/official_axes_oracle.py` | 27-line entry point for the Matplotlib 3.11.2 Agg oracle |
| `oracle/c05_oracle/` | Oracle package: input, identity, official-object extraction, CLI |
| `oracle/README.md` | Authorized run command, split layout and per-file hashes |
| `crates/axis-compare/` | Rust workspace member: scene/oracle/candidate gates, comparison, `negative` runner |
| `crates/gx-candidate-adapter/` | Thin adapter from `scenes.json` to `solve::axes` and back to candidate JSON |
| `candidate/adapter.md` | Field mapping, identity blocks, anchor derivation and reject mapping |
| `negative-cases.md` | Runnable negative cases plus design-only cases |
| `negative-mutations.json` | Machine-readable case list with `runnable` / `design_only` state |

## Coverage of `scenes.json`

- Normal ranges, reversed x, reversed both axes, negative ranges.
- Large offsets, negative large offsets, narrow span over a large offset, small
  scientific ranges.
- `nbins` 3, 15 and asymmetric x/y.
- DPI 96/100/150/200, tall, wide and odd-sized canvases, tiny Axes and
  full-canvas Axes.
- Tick directions `out`, `in`, `inout` and mixed per axis; large tick/label
  styles; zero tick length as a legal degenerate tick.
- Formatter auto offset, fixed offset, disabled offset, disabled scientific
  notation and fixed power limits.
- `out-of-range-ticks`: ranges chosen so the locator's boundary values fall
  outside the view, giving the `draw-out-of-range-ticks` negative case real
  undrawn ticks to mutate.

Rejects cover zero span, non-finite limits, non-finite DPI, non-positive
canvas, rect outside the canvas, non-finite rect, zero/non-positive Axes size,
bad tick direction, negative tick length, negative width/pad, non-positive
label size and zero `nbins`.

## Ordered runbook

Every command below is a draft. Steps 1-5 need explicit user authorization;
none has been run in this round. Run them from the GX repository root.

### 0. Preflight: neutral input

```powershell
cargo run --manifest-path experiments\2026-11-12-c05-linear-axes\Cargo.toml --locked --offline `
  -p axis-compare -- validate-scenes `
  --scenes experiments\2026-11-12-c05-linear-axes\scenes.json
```

Exit `0` means the input schema and frozen block agree; `4` means the input is
invalid. This is a static gate, not a result. Every Cargo command below passes
`--locked`: acceptance runs must resolve against the committed lock instead of
rewriting it.

### 1. Product regression

```powershell
cargo test -p matplotlib-gx-core --test c05_axes_contract --locked
```

The test target is registered in `src-core/gx-engine/Cargo.toml`; it has not
been executed. A failure here stops the sequence: comparing against a product
that fails its own contract would measure the wrong thing.

### 2. Official oracle

```powershell
.venv-baseline\Scripts\python.exe experiments\2026-11-12-c05-linear-axes\oracle\official_axes_oracle.py `
  --scenes experiments\2026-11-12-c05-linear-axes\scenes.json `
  --output output\2026-11-12\c05-oracle\oracle.json `
  --source-commit d3ca9172e392048ec242b90e8423e88d1a3000b2 `
  --source-tree ..\matplotlib
```

Exit `0` writes the reference; any version, commit, dirty-tree, font or input
failure stops the sequence. The output records per-file hashes for all six
oracle sources.

### 3. Candidate adapter

```powershell
cargo build --manifest-path experiments\2026-11-12-c05-linear-axes\Cargo.toml --locked --offline `
  -p gx-candidate-adapter
experiments\2026-11-12-c05-linear-axes\target\debug\gx-candidate-adapter.exe `
  --scenes experiments\2026-11-12-c05-linear-axes\scenes.json `
  --output output\2026-11-12\c05-candidate\candidate.json `
  --overwrite
```

The build comes first so the binary that runs is the one the locked build
produced. Exit `0` writes the candidate; `1` means a schema, identity, product
or reject mismatch. The adapter captures product, adapter, input and lock
digests before the solve loop and again afterwards; any difference aborts
before the output file is created. A reject whose category differs from
`scenes.json` fails the adapter run instead of being recorded.

The candidate's `product.source_files_sha256` is an explicit 16-file subset of
the product (manifest plus the modules compiled through `solve::axes`), not the
whole source tree. `executable_sha256` is a content-correlation record over the
pre-run captures; read-time file hashes do not prove which bytes the running
binary was compiled from.

### 4. Comparison

```powershell
cargo run --manifest-path experiments\2026-11-12-c05-linear-axes\Cargo.toml --locked --offline `
  -p axis-compare -- compare `
  --scenes experiments\2026-11-12-c05-linear-axes\scenes.json `
  --oracle output\2026-11-12\c05-oracle\oracle.json `
  --candidate output\2026-11-12\c05-candidate\candidate.json `
  --out output\2026-11-12\c05-compare\report.json
```

Exit codes: `0 MATCH`, `2 DIFF`, `3 NOT_RUN`, `4 FAIL_STRUCTURE`,
`5 REVIEW_REQUIRED`. The report always carries `acceptance: NOT_CLAIMED` and
`thresholds: PROPOSED_NOT_FROZEN`.

### 5. Negative cases

```powershell
cargo run --manifest-path experiments\2026-11-12-c05-linear-axes\Cargo.toml --locked --offline `
  -p axis-compare -- negative `
  --scenes experiments\2026-11-12-c05-linear-axes\scenes.json `
  --oracle output\2026-11-12\c05-oracle\oracle.json `
  --candidate output\2026-11-12\c05-candidate\candidate.json `
  --out output\2026-11-12\c05-negative\negative.json
```

Exit `0` means every designed status was observed; `4` means a case differed or
had no mutation target. Before any mutation the command runs the unmutated
candidate through the same path; that positive control must be `MATCH`. A
fixture that is already `DIFF` reports `NOT_RUN`, evaluates no case, and exits
`4`. Each case must then show a diff location or issue code that the control
did not contain. A negative run passing only proves these mistakes are
detectable.

## Static checks performed

```text
cargo check   --manifest-path experiments/2026-11-12-c05-linear-axes/Cargo.toml --offline --all-targets
cargo clippy  --manifest-path experiments/2026-11-12-c05-linear-axes/Cargo.toml --offline --all-targets -- -D warnings
cargo fmt     --manifest-path experiments/2026-11-12-c05-linear-axes/Cargo.toml --all -- --check
python        ast.parse(all six oracle source files)      # static parse only
python        json.load(scenes.json, negative-mutations.json)
```

## Not run

- Product `c05_axes_contract` test.
- Official oracle execution and `fig.canvas.draw()`.
- Candidate adapter execution.
- Any comparison or negative-case execution.
- Unit tests, including the `negative.rs` positive-control regressions
  (compiled only), benchmark, GPU, image generation or acceptance runner.
- Threshold freezing.

## Boundary

Label anchors are transform outputs, not glyph boxes. Correct anchors do not
prove correct fonts, text bboxes, baselines, layout or offset-text placement.
Full text and glyph rendering belongs to C06. `MATCH` is a statement about the
compared slice fields only; it is not C05 acceptance, and it is not evidence
that fonts or images match.
