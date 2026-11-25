# C09 scatter Rust offscreen vs Matplotlib Agg timing

Intel Iris Xe / DX12, driver 31.0.101.4502; GX Release; Matplotlib 3.11.2 + Agg / NumPy 2.5.4 on the same machine. 512×512, 8 px nominal circle diameter, alpha 0.12, no marker edges/AA/depthshade/axes. Orthographic camera, 30° elevation, fixed azimuth or 2.5° per frame. 24 warmups and 120 measured frames per mode. Point generation and setup are excluded. GX includes draw through GPU completion; Agg includes `view_init` and `canvas.draw()`. Neither endpoint includes readback or display.

Both engines produced the same ordered f64 XYZ fingerprint: `b558b48efc316624` (10k), `2a468364175dbb88` (100k). Agg verified the projected bounds map to the same full canvas. Nominally matched workload does not imply equivalent rasterization: GX blends in linear light on an sRGB target, Agg differs, and exact NumPy ties are not implemented by GX. This is not an official leaderboard result.

| Workload | GX 1 | Agg 1 | GX 2 | Agg 2 | GX 3 | Agg 3 |
|---|---:|---:|---:|---:|---:|---:|
| 10k static | 1.073/1.599 | 45.357/121.942 | 0.906/1.542 | 43.242/96.893 | 0.891/1.048 | 40.488/75.893 |
| 10k rotate | 1.357/1.540 | 95.548/137.122 | 0.962/1.282 | 90.866/123.490 | 1.120/1.928 | 70.279/89.516 |
| 100k static | 1.353/2.711 | 422.379/444.452 | 3.710/4.590 | 1018.931/1182.468 | 3.388/4.136 | 1001.053/1213.339 |
| 100k rotate | 4.155/6.233 | 923.393/1137.324 | 5.907/6.842 | 1019.193/1190.225 | 6.039/7.489 | 1021.478/1262.203 |

Cells are p50/p95 in milliseconds. Pair order GX→Agg, Agg→GX, GX→Agg. Initial incomplete Agg attempt was discarded. Third Agg process hit a tool timeout after 100k static; 100k rotation was completed in a fresh process with the same sampling and verified fingerprint. Large Agg run-to-run variance, especially 100k static; no cross-system extrapolation or isolated stage attribution. Earlier GX 16.262 ms rotating p95 was not reproduced in these three sessions; they do not rule out recurrence. The GX benchmark exercised zero geometry uploads, zero cached index uploads and exactly 400,000 index bytes on 100k rotation.

Keep CPU f64 ordering as the baseline. Next validate overlap and true ties separately from timing; measure a complete chart with axes and labels before promising a window-frame budget.

```bash
export MPLCONFIGDIR="$(cygpath -aw output/c09-scatter3d-paired/mpl)"
.venv-baseline/Scripts/python.exe tools/c09_scatter3d_agg_probe.py
cargo test --release -p matplotlib-gx-core --offline --features gpu --test gpu_scatter3d_contract dense_translucent_frame_latency -- --ignored --nocapture
```

Raw local logs: `output/c09-scatter3d-paired/`.
