# GX-E6 report: baseline segmentation (E6.0)

Date: 2026-11-14. HEAD `37bf2d5`. Device: Intel Iris Xe, DX12, driver
31.0.101.4502, integrated. Run authorization granted at 19:32.

## Question

Where does the 5-6 ms CPU prepare of a 5000-line dense transparent frame go,
measured on the product path with the same endpoint the final measurement will
use?

## Answer

Prepare p50 is **5.10-6.72 ms** across four rounds and three scenes. `geometry`
owns **63%** of it, `validate` 15%, `reserve` 7%, `instances` 5%, `legacy` 2%,
`upload` 2%.

A frame that commits nothing still spends **2.98-3.13 ms** in `geometry`, which
puts most of that stage in per-line bookkeeping rather than point math.

## Measurements

### Dense, every endpoint replaced (the decisive scene)

| round | total p50 | total p95 | prepare p50 | geometry | validate | reserve | instances | legacy | upload |
|---|---|---|---|---|---|---|---|---|---|
| r0 | 8.383 ms | 13.773 ms | 5.835 ms | 3.701 | 0.858 | 0.381 | 0.288 | 0.138 | 0.127 |
| r1 | 8.746 ms | 15.951 ms | 6.568 ms | 4.013 | 0.985 | 0.422 | 0.397 | 0.145 | 0.137 |
| r2 | 8.328 ms | 15.203 ms | 5.945 ms | 3.726 | 0.853 | 0.391 | 0.347 | 0.136 | 0.127 |

### Control arm `c0` (identical product path, no probe read)

| round | total p50 | total p95 | prepare p50 |
|---|---|---|---|
| r0 | 8.377 ms | 15.443 ms | 5.811 ms |
| r1 | 8.620 ms | 15.945 ms | 6.724 ms |
| r2 | 8.352 ms | 14.650 ms | 6.031 ms |

`c0` and `e0` agree within the run-to-run spread, so the probe does not move the
number it measures.

### Static scene (nothing committed)

prepare p50 5.101 ms, geometry 2.977 ms, validate 0.867 ms, zero copies.

### Sparse scene (500 of 5000 lines change)

prepare p50 5.369 ms, geometry 3.125 ms, 2 copies.

## Correctness evidence

- 17-scene matrix on `e0` and on `c0`: `status=ok` on every row.
- `legacy_slots = 0` on every row (the batch draws every slot).
- `copies`: 2 for data frames, 1 for style frames, 0 for static frames.
- `data_changed` / `style_changed`: 5000/0 dense, 500/0 sparse10, 50/0
  sparse100, 0/5000 style, 0/0 static.
- `state-a == state-a2` within an arm and `state-a` identical across `c0` and
  `e0`, sha256 `0B166335B37158EBBF91F470DE3CD05046DBDC47C5CC4CAAE3C385FA8D977784`.
- GPU depth-route tests: 19 + 8 passed, 0 failed.

## Targets

| target | baseline | met |
|---|---|---|
| prepare p50 <= 1 ms | 5.10-6.72 ms | no |
| full frame p50 <= 2 ms | 8.33-8.75 ms | no |
| full frame p95 <= 3 ms | 13.77-16.78 ms | no |

## What the split says to do next

1. `geometry` is the only stage worth attacking first. It is 3.7 ms of which at
   least 3.0 ms survives a frame with no data change, so the per-line path
   (hash lookups, plan rebuild, run copy, point pack, shadow write, buffer
   handle clone) is the target, not the O(N) scan.
2. `validate` at 0.86 ms is two `HashSet`s plus a sort per frame and is
   independent of the mechanism work; it caps how far prepare can fall.
3. The 1 ms target cannot be reached by removing per-line work alone: even a
   perfect `geometry` leaves `validate` + `reserve` + `instances` + `legacy` +
   `upload` at about 1.8 ms. The plan's allocation (0.05 plan / 0.15 source /
   0.35 conversion / 0.25 descriptor / 0.20 other) is not reachable on this
   device without also removing the frame-level validation and the descriptor
   build.
4. Full-frame 2 ms is further away than prepare: `wait_ns` alone reaches
   1.1-8.2 ms on individual frames, so the GPU/sync side needs its own
   investigation after the CPU work.

## Raw evidence

- `output/2026-11-14/e6-baseline/`, `e6-baseline-c0/`, `e6-probe-cost/`,
  `e6-baseline-r1/`, `e6-baseline-c0-r1/`, `e6-baseline-r2/`,
  `e6-baseline-c0-r2/`
- `output/2026-11-14/e6-static-r0/`, `e6-sparse-r0/`
- `output/2026-11-14/e6-matrix-e0/`, `e6-matrix-c0/`
- `output/build/e6-check/ignored-all.log`
- `tmp/e6-cached-dense-prepare/e60-split.md`, `probe-cost.md`
