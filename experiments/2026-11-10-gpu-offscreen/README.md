# Retired: GPU offscreen candidate and stroke-mesh benchmark

Status: **RETIRED 2026-11-11. Not applicable to the current GPU line route.**

This experiment generated offscreen candidates from the deleted CPU/lyon
stroke mesh and measured that mesh upload/draw path. Its Cargo target and Rust
benchmark source have been removed. Historical candidates, measurements and
reports remain in `output/` and `reports/`; they cannot prove the new GPU line
pipeline correct or faster.

What was deleted:

- `Cargo.toml`, `src/main.rs` and `src/benchmark.rs` for `gx-gpu-offscreen`;
- the old mesh-specific edge-attribution script;
- the old benchmark executable target.

What was preserved:

- the official Matplotlib/Agg benchmark caller, moved to
  `experiments/2026-11-11-gpu-line/official_agg_benchmark.py`;
- the frozen timing inputs under `tests/fixtures/stroke-timing-v1/`;
- historical `output/` artifacts and reports.

Replacement entry: `experiments/2026-11-11-gpu-line/README.md`. No GPU line
benchmark exists yet; the acceptance runner refuses to execute the retired
image/benchmark path.
