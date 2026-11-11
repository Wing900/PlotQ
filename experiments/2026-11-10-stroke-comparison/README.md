# Retired: CPU/lyon stroke geometry diagnostic

Status: **RETIRED 2026-11-11. Not applicable to the current GPU line route.**

This experiment validated the deleted `geometry/stroke` CPU/lyon tessellator
with tiny-skia CPU image diagnostics. Its Cargo target, Rust source and
mesh-specific analysis have been removed. Historical images and metrics remain
in `output/` and are referenced by the historical reports; they must not be
used as evidence that the new GPU line pipeline is correct or faster.

What was deleted:

- `Cargo.toml` and `src/main.rs` for `gx-stroke-comparison`;
- the old mesh generation/comparison executable;
- references to `StrokeMesh` and `StrokeGenerator` in the active workspace.

What was preserved:

- the frozen four-case inputs under `tests/fixtures/stroke-v1/`;
- the official Matplotlib/Agg baseline caller, moved to
  `experiments/2026-11-11-gpu-line/official_agg_baseline.py`;
- historical `output/` artifacts and reports.

Replacement entry: `experiments/2026-11-11-gpu-line/README.md`. The new GPU line
drawing path is not implemented yet; its draw calls return an explicit typed
"not implemented" error.
