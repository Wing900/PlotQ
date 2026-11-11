# GPU line experiment entry

Unified execution now uses `cargo accept run` with `acceptance/standards/gpu-line-v1.json` and explicit execution flags. `paired.rs` and `validation/paired_agg.py` consume identical pre-generated points/views for static/pan/update pairs. These new producers have been built/linted, not executed. The existing independent results below retain their original scope. See `docx/10-unified-acceptance.md` for the fixed protocol and pending approval gates.

Status: **first 2D GPU line validated on real DX12; 23-frame Agg comparison REVIEW_REQUIRED; window capture and performance measured.**

This directory is the experiment entry for the product route in
`src-core/gx-engine/src/render/line/`. It contains no product algorithm.

## Files

- `src/main.rs`: smoke caller; draws two lines in one frame, reads back a PNG.
- `src/bin/validation.rs`: 20-case / 23-frame validation renderer; reuses line
  objects across frames and recreates the offscreen target on size changes.
- `src/bin/rejections.rs`: real-DX12 typed rejection checks for transparency,
  Round cap/join, duplicate LineId, target mismatch, precision and stale plans.
- `src/bin/perf.rs`: Release offscreen performance probe for static, pan/zoom
  and full-update workloads with stamped draw and explicit readback.
- `validation/cases.json`: shared case manifest (20 cases, 23 frames).
- `validation/official_agg_validation.py`: locked Matplotlib 3.11.2/Agg reference
  generator for the shared frames.
- `validation/compare_validation.py`: diff images, whole-image/ROI metrics and
  `REVIEW_REQUIRED`/hard-failure summary.
- `official_agg_baseline.py`, `official_agg_benchmark.py`: preserved original
  official reference scripts.

## Executed commands

```powershell
cargo run -p gx-gpu-line --bin validation --locked -- `
  experiments/2026-11-11-gpu-line/validation/cases.json <new-run-dir>

$env:MPLCONFIGDIR = "<run>/.mplconfig"
.venv-baseline\Scripts\python.exe `
  experiments\2026-11-11-gpu-line\validation\official_agg_validation.py <run>

.venv-baseline\Scripts\python.exe `
  experiments\2026-11-11-gpu-line\validation\compare_validation.py <run>

cargo run -p gx-gpu-line --bin rejections --locked -- <new-run-dir>

cargo build --release -p gx-gpu-line --locked
output\build\cargo\release\perf.exe static 4096 5 20 <output.json>
output\build\cargo\release\perf.exe pan 4096 5 20 <output.json>
output\build\cargo\release\perf.exe update 4096 5 20 <output.json>

cargo run -p gx-window-demo --locked -- --bench 120 --points 4096
```

Window capture uses `experiments/gx-window-demo/verify-window.ps1`; it captures
animation, resize and minimize/restore with no application pixel readback.

## Results

- Offscreen: 20 cases / 23 frames; 0 hard ROI/dimension/identity failures;
  status `REVIEW_REQUIRED` because image thresholds are not frozen.
- Reference: Matplotlib 3.11.2/Agg. Candidate: Intel Iris Xe / DX12 /
  `Rgba8UnormSrgb` / MSAA4.
- `miter-limited-bevel` differs at the tip: GX uses `miter_limit=1.2` and
  falls back to Bevel; Matplotlib `Line2D` does not expose a miter limit.
- Rejections: transparency, Round cap/join, duplicate LineId, sample mismatch,
  precision and stale frame plans all return typed errors.
- Performance: 4096 points, warmup 5, measured 20, 3 rounds per workload.
  Static/pan report zero point scans, zero point/run-id uploads and zero buffer
  creations after warmup. Total vertices are 12N = 49152, 2 draw/run.
- No frozen thresholds and no fair historical paired baseline; no speedup or
  acceptance PASS is claimed.

Evidence:

- `reports/2026-11-11-gpu-line-validation.md`
- `output/2026-11-11/135234-gpu-line-validation-r3/`
- `output/2026-11-11/134552-gpu-line-rejections/`
- `output/2026-11-11/135000-gpu-line-perf-r2/`
- `output/2026-11-11/135219-gpu-line-window-r2/`
- `output/2026-11-11/135207-gpu-line-window-bench-release/`
