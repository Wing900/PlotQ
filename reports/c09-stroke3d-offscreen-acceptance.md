# C09.2 offscreen frame acceptance

Scope: one resident opaque 3D polyline through Rust `OffscreenRenderer::{set_line3d,draw_line3d,remove_line3d}`. Existing retained target, clear/resolve, submission completion and explicit readback are reused. This does not cover the window surface, mixed 2D/3D frames, Python, axes, or the full C09 contract.

Correctness passed on Intel Iris Xe / DX12: three hardware contracts, including the public entry at 1× and 4× MSAA; A→B→A reproduces the image, invalid replacement/camera leaves old output untouched, and remove/reinstall works. Existing 18 2D stroke contracts passed. The release probe requires the receipt to report zero geometry upload and an 80-byte camera write for each measured frame.

Three Agg→GX pairs. Same 512×512 helix, 2 px butt/miter, AA off, 48 warmup and 240 measured frames. Milliseconds; each cell is p50/p95. Agg is Matplotlib 3.11.2 + Agg with path simplification disabled. GX is Release using completion wait, no readback or display in the endpoint.

| Edges | GX 1 | GX 2 | GX 3 | Agg 1 | Agg 2 | Agg 3 |
|---:|---:|---:|---:|---:|---:|---:|
| 4,000 | 1.703/2.249 | 0.939/8.329 | 0.658/3.486 | 1.570/2.924 | 1.561/3.568 | 1.641/2.393 |
| 10,000 | 2.025/2.851 | 0.989/7.749 | 0.775/1.753 | 2.433/3.516 | 2.579/4.551 | 2.389/4.184 |
| 100,000 | 5.429/9.243 | 2.821/9.735 | 1.698/2.360 | 15.570/57.931 | 19.456/60.056 | 16.938/59.660 |

100k won both percentiles in all three pairs. 4k p95 fell behind Agg in two pairs and did not recover the old prototype consistently. Large cross-run variability affects both engines; no isolated cause. Correctness passes for the offscreen slice; the 4k performance gate remains open and these measurements do not enter the formal leaderboard.

Reproduce as in [scale probe](c09-stroke3d-scale.md); the current GX example calls the public offscreen API. Raw local receipts: `output/c09-stroke3d-product/`.
