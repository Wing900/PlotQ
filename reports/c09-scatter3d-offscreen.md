# C09 experimental Rust offscreen scatter acceptance

The single-collection offscreen entry installs positions/colors separately, then submits a circle frame to the retained target. Camera-only frames upload no geometry. Static depth-order hits upload zero indices; 100k rotating points upload 400,000 bytes. Alpha composites in linear light through the shared sRGB target. This differs from the Agg overlap probe's encoded-space blend.

DX12 pixel contract passed at 1x and 4x MSAA: equal-depth colored overlap under the explicit descending-source-ID rule, rotation A→B→A, cache hits, transactional replacement, and removal. Exact NumPy tie behavior, Matplotlib masking/depthshade, mixed frames, Python and window paths remain open.

Release, Intel Iris Xe/DX12, 512×512, AA off, 8 px translucent circles with alpha 0.12, unique seeded cloud, 24 warmups + 120 measured frames per size/mode. Samples include draw plus completion wait and omit readback. Each cell is p50/p95 in ms.

| Size and mode | Run 1 | Run 2 | Run 3 |
|---|---:|---:|---:|
| 10k static | 1.837/9.158 | 0.842/1.038 | 1.049/1.228 |
| 10k rotate | 1.198/1.520 | 1.156/1.331 | 1.224/1.452 |
| 100k static | 4.356/4.994 | 4.598/5.404 | 3.320/3.996 |
| 100k rotate | 6.607/16.262 | 6.083/6.935 | 5.694/6.779 |

No paired Agg performance comparison. The 100k rotating p95 approached the entire 60 Hz budget in one run. Avoid claiming sufficient headroom for a complete chart; measure with axes/labels later. Raw local receipts: `output/c09-scatter3d-product/`.

```bash
cargo test -p matplotlib-gx-core --offline --features gpu --test gpu_scatter3d_contract scatter_overlap_lifecycle_and_cache -- --ignored
cargo test --release -p matplotlib-gx-core --offline --features gpu --test gpu_scatter3d_contract dense_translucent_frame_latency -- --ignored --nocapture
```

## Official equal-depth overlap witness

Pinned Agg permutations and center pixels are in `tests/fixtures/c09-sort3d/tie-overlap.csv`. Repeated generation gives the same bytes. The DX12 contract compares original source ordering with a reindexed diagnostic copy whose actual permutation is asserted to match Agg, then measures both with the same GPU pipeline.

| Fixture | Agg RGBA | GX with official order | GX current tie policy |
|---|---|---|---|
| 2 equal-depth markers | [127,63,0,255] | [187,136,0,255] | [187,136,0,255] |
| 32 markers in two depth classes | [63,127,0,255] | [136,187,0,255] | [187,136,0,255] |

The 32-marker case isolates two colored alpha-0.5 points in one depth class; all other colors have alpha zero. The same-pipeline A/B demonstrates a visible tie-order failure independently of the known blend-space difference. This is a regression witness, not a production tie fix. The current path stays experimental. Next compatibility gate: replay full collection permutations (not per-group sorts), then address blend parity separately. Complete-chart timing remains unmeasured.

```bash
cargo test -p matplotlib-gx-core --offline --features gpu --test gpu_scatter3d_contract official_tie_order_can_change_overlap_pixels -- --ignored --nocapture
```
