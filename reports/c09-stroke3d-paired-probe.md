# C09.2 paired prototype: 3D polyline rotation

Single opaque white helix on black, 512×512, 2 px butt/miter, no antialiasing or axes/labels. Four turns; fixed world and display bounds; 240 azimuths spaced by 1.5° after 48 warm-up frames. Three sequential Agg→GX pairs on the same host. GX runs Release on Intel Iris Xe / DX12 (31.0.101.4502). Agg uses the pinned Matplotlib 3.11.2 / NumPy 2.5.4 wheel with path simplification disabled.

## Measurements

Milliseconds. Each cell shows p50 / p95 for one run. GX measures camera update through render-target GPU completion (one wait per frame); Agg measures `view_init` through `canvas.draw()` return. No readback, present or vsync. Independent probe implementations validate matching viewport transforms but do not imply pixel-identical rasterization.

| Source edges | GX 1 | GX 2 | GX 3 | Agg 1 | Agg 2 | Agg 3 |
|---:|---:|---:|---:|---:|---:|---:|
| 100 | 0.393 / 0.609 | 0.500 / 1.485 | 0.522 / 0.816 | 0.919 / 1.265 | 0.911 / 1.167 | 0.900 / 1.247 |
| 1,000 | 0.430 / 0.641 | 0.512 / 0.798 | 0.688 / 0.981 | 0.994 / 1.354 | 0.991 / 1.268 | 0.997 / 1.289 |
| 4,000 | 0.774 / 0.973 | 0.763 / 1.526 | 0.756 / 1.052 | 1.283 / 2.136 | 1.282 / 1.607 | 1.290 / 1.704 |

At 4,000 edges, median latency ratio Agg/GX is 1.66–1.71 across pairs. At 100 edges, GX p95 is worse in one of three pairs. Neither production performance nor any stage bottleneck follows from this data. GX uses a bounded single-workgroup compactor and draws capacity-sized runs; no stage timings are included here. Keep outside the formal leaderboard until production frame wiring and visual parity gates exist.

## Reproduce from GX root (Bash on Windows)

```bash
cargo build --release -p matplotlib-gx-core --offline --features gpu --example stroke3d_probe
mkdir -p output/c09-stroke3d
export MPLCONFIGDIR="$(cygpath -aw output/c09-stroke3d/mpl)"
for i in 1 2 3; do
  .venv-baseline/Scripts/python.exe tools/c09_stroke3d_agg_probe.py
  output/build/cargo/release/examples/stroke3d_probe.exe
done
```
