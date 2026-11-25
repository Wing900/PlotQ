# C09.2 scale probe: GPU block scan and indirect draw

Same single-helix scenario and timing boundary as [the original paired probe](c09-stroke3d-paired-probe.md). Three sequential Agg→GX pairs. Release GX on Intel Iris Xe/DX12, Matplotlib 3.11.2 + Agg on the same host. Per-run p50/p95 in milliseconds.

| Edges | GX 1 | GX 2 | GX 3 | Agg 1 | Agg 2 | Agg 3 | GX resident bytes |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 4,000 | 1.447/2.298 | 1.392/1.639 | 1.572/2.234 | 1.299/1.597 | 1.311/1.504 | 1.287/1.524 | 320448 |
| 10,000 | 2.012/3.075 | 1.337/1.648 | 1.897/2.765 | 1.827/2.237 | 1.849/2.204 | 1.833/2.276 | 800824 |
| 100,000 | 5.332/9.326 | 4.965/9.142 | 3.859/5.567 | 14.336/18.579 | 14.203/28.401 | 13.873/15.794 | 8006448 |

Requested resident buffer bytes include original positions, projected edges, compaction scratch, uniforms and indirect args; exclude target and allocator/driver overhead. At 100k the paired p50 ratio Agg/GX was 2.69–3.59. At 10k performance was mixed. At 4k the new path lost to both Agg and the original prototype measured earlier; no cause was isolated. A fused single-workgroup indirect small-input experiment also failed to recover 4k in a subsequent three-pair session and was discarded. The sessions were not interleaved A/B, so the result does not isolate the indirect draw or extra dispatch costs.

DX12 pixel regression: retained joins across both edge-block and block-prefix chunk boundaries, no NaN bridge, clipped butt termination, and a reused buffer on an all-hidden frame draws nothing. Both GPU contract tests and all 18 existing 2D stroke contracts passed. Not a production leaderboard result.

To reproduce, use the original probe commands with `--edges 4000 10000 100000` on the Agg script; the current GX example runs these sizes by default.
