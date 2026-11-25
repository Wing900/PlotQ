# C09.2 4k controlled A/B

Release, Intel Iris Xe / DX12, identical renderer, 512×512 target, resident geometry, camera, stroke and wait endpoint. A/B order changes at every angle. Two process launches, three batches each; per batch 48 warmups and 240 measured frames per route. Diagnostic readbacks precede timing: all five camera poses were byte-identical between routes and nonblank on both launches. The direct reconstruction is enabled only by `test-hooks`; production still uses the block scan and indirect draw.

| Launch/batch | Direct p50/p95 (ms) | Indirect p50/p95 (ms) |
|---|---:|---:|
| 1/1 | 0.764 / 0.986 | 0.618 / 0.947 |
| 1/2 | 0.820 / 1.010 | 0.654 / 0.957 |
| 1/3 | 0.932 / 1.075 | 0.761 / 1.105 |
| 2/1 | 0.748 / 0.945 | 0.573 / 0.801 |
| 2/2 | 0.743 / 0.906 | 0.564 / 0.814 |
| 2/3 | 0.820 / 1.111 | 0.590 / 0.753 |

Indirect lowered p50 in all six batches (18–28%) and p95 in five. This comparison changes both the scan and the draw route, so it does not isolate either stage. It does not include Agg or close the external cross-run leaderboard gate. The earlier noninterleaved sessions are not evidence for shipping a 4k direct fallback.

```bash
cargo run --release -p matplotlib-gx-core --offline --features gpu,test-hooks --example stroke3d_ab
cargo test -p matplotlib-gx-core --offline --features gpu --test gpu_projection3d_contract -- --ignored
```
