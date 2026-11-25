# C09 experimental scatter baseline

Intel Iris Xe / DX12, Release, 512x512, opaque 4 px circles, orthographic, 24 warmups + 120 measured frames per size/mode. Full latency includes camera solve, cache/CPU f64 depth ordering, queue writes, draw submission and exact completion wait. No pixel readback in measurements. Source positions and colors stay resident. Static frames still write the camera uniform but neither rebuild the permutation nor upload indices.

| Points | Mode | Frame p50 range (ms) | Frame p95 range (ms) | CPU depth + sort p50 (ms) | Index bytes/frame |
|---:|---|---:|---:|---:|---:|
| 10,000 | static | 0.987–1.505 | 1.293–2.494 | <0.001 | 0 |
| 10,000 | rotate | 1.055–1.493 | 1.313–3.750 | 0.224–0.239 | 40,000 |
| 100,000 | static | 3.369–5.608 | 4.934–7.548 | <0.001 | 0 |
| 100,000 | rotate | 6.339–9.240 | 8.135–11.702 | 2.673–2.948 | 400,000 |

Three runs. The synthetic cloud repeats every 1009 points; tie density and overdraw are controlled by this generator, so do not generalize to real-world scatter distributions. Two opaque coincident markers exchange the top pixel as the camera reverses; readback is isolated to that check. Depth ties use descending source ID, which does not reproduce general NumPy ties. No clip/depthshade/transparent-scatter or Matplotlib compatibility/leaderboard claim.

```bash
cargo run --release -p matplotlib-gx-core --offline --features gpu --example scatter3d_probe
```

## Follow-up: non-repeating cloud and translucent witness

Same DX12 hardware, release build, dimensions and sampling protocol. The opaque benchmark uses a fixed-seed cloud with distinct source x intervals; no periodic position duplication. The pipeline enables source-over blending, but only the two-marker witness uses translucent colors. Three runs:

| Points | Mode | Frame p50 range (ms) | Frame p95 range (ms) | CPU depth + sort p50 (ms) | Index bytes/frame |
|---:|---|---:|---:|---:|---:|
| 10,000 | static | 0.398–0.649 | 0.846–1.026 | <0.001 | 0 |
| 10,000 | rotate | 0.628–0.743 | 0.919–1.076 | 0.218–0.237 | 40,000 |
| 100,000 | static | 0.809–0.837 | 1.037–1.153 | <0.001 | 0 |
| 100,000 | rotate | 3.837–4.170 | 4.569–5.101 | 2.665–2.691 | 400,000 |

`tools/c09_scatter_overlap.py` freezes official Matplotlib 3.11.2 painter indices and center pixels in `tests/fixtures/c09-sort3d/overlap.csv`. At azimuths 0 and 180, GX produced the same center pixels with official indices and CPU-generated indices, each within 1 code value per channel of Agg. This witness has distinct depths, no marker edges and depthshade disabled; it does not establish NumPy tie parity, broader visual parity, or dense translucent performance.

Decision: keep the CPU f64 control as the next integration baseline. Establish product rendering and broader compatibility fixtures before investing in GPU precision refinement. No Agg timing comparison was performed for scatter.
