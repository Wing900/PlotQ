# Short-line instancing experiment

Date: 2026-11-13, revised 2026-11-14
Plan: `docx/15-short-line-instancing-experiment.md`
Package: `experiments/2026-11-13-short-line-instancing/`
Output: `output/2026-11-13/000603-short-line-instancing/` (timing matrix),
`output/2026-11-14/capture/` and `output/2026-11-14/barrier/` (revision evidence)

## Verdict

**GO.** The single-owner short-line instancing hypothesis holds on every axis the plan asked
for, with large margin. The 2026-11-14 revision adds the evidence the root review asked for:
a real three-way support classification, a mixed batch/legacy command stream, a two-state
image check, and a resource-lifecycle trace.

- `c0`, `e1` and `e2` produce **byte-identical images** on 27 of 27 captured scenes where the
  support ranges overlap, plus `mixed-barrier` where the command stream interleaves batches and
  legacy commands.
- `e2` collapses 10 000 draws per frame to 1 on the 5000-artist scenes, and to 7 on the
  9-artist mixed-barrier scene where 3 artists take the legacy path.
- Paired `e2/c0` p50 ratio on the decisive scene `short-n5000-transparent-static` is **0.217**
  against a 0.80 threshold. All 12 main scenes pass.
- p95 ratio on the decisive scene is **0.364** against a 1.05 threshold.
- 8 of 8 rounds improved on every 5000-artist scene; the plan asked for 4 of 5.

Sample accounting across the recorded set: **445 rows, 386 `ok`, 59 `rejected`**. Every
rejection is an honest refusal, not a failure: 48 are `c0-opaque` on a transparent scene in
the main matrix, 10 are targeted `c0-opaque` runs on transparent scenes, and 1 is
`dash-reject` under `c0` where the product depth route has no dash pipeline.

One caveat, measured on 2026-11-14 with a counting allocator: the pack phase allocates
**9 times and 1 200 288 bytes per frame** on a static frame where it uploads nothing. Zero
upload bytes is a GPU-side property. The CPU-side container churn is still there and the
product integration must reuse those containers. See "CPU allocation on a static frame".

## Support range

The revised code classifies every artist into one of three classes before any GPU work:

| class | meaning | rendering |
|---|---|---|
| `Instanced` | inside the instanced slice | one instance descriptor in the batch stream |
| `Legacy(reason)` | outside the instanced slice, inside the depth route | one command per artist, drawn as 2-point segments at its painter rank |
| `FrameReject(reason)` | outside the depth route | the whole frame is rejected before any upload or encoder |

`Instanced` requires all of:

- exactly two points, both finite, distinct
- Butt cap, no dash
- style alpha in `[0, 1]`
- `width_points > 0`

`FrameReject` is currently only `dash`: the depth route refuses the whole frame when any
artist requests a dash pattern. `Legacy` covers `point_count`, `non_finite`, `zero_length`,
`cap`, `alpha` and `width`.

A frame with any `FrameReject` artist returns `status = "rejected"` with the reason string and
writes no image. Nothing is silently dropped: a `Legacy` artist that produces no segments
(for example a zero-length line) emits no command, and that is reported through the
`supported` / `legacy` counters rather than being hidden.

The product's `c0` accepts longer polylines, so `degenerate` and `self-n1-transparent-static`
diverge from `e1`/`e2` by design; the deltas are quantified under Image comparison.

## Identity

Captured per run in the `identity` block of every result row.

| field | value |
|---|---|
| adapter | Intel(R) Iris(R) Xe Graphics |
| backend | Dx12 |
| device type | IntegratedGpu |
| driver | 31.0.101.4502 |
| target | 640 x 480, DPI 100 |
| sample count | 4 (MSAA4) |
| color format | `Rgba8Unorm` (MSAA4) + `Rgba8Unorm` resolve |
| depth format | `Depth32Float` |
| GPU timestamps | supported (`TIMESTAMP_QUERY`, `TIMESTAMP_QUERY_INSIDE_ENCODERS`) |
| max storage binding | 134 217 728 B |
| max buffer size | 268 435 456 B |
| shader hash | `84b6335a91034f267bf3e81acd80d0076fff20cc1b13b5a42befb31614988685` |
| driver hash | `32be28796bed6a0604ae4396bd8b7b957d6adde8a5b6a4b0511b52c1f2ee21c5` |
| scene hash (`single-artist-color`) | `57a99833aeb55a2fff696f5ac49d4f07b06e192fa2314111b6f9b85ee8b6a05c` |

Three separate hashes, each with a narrow scope:

- `shader_hash` is SHA-256 of `instanced.wgsl` alone.
- `driver_hash` is SHA-256 over all eight driver source files, each prefixed by its name, a
  NUL byte and its length. It covers `main.rs`, `batch.rs`, `descriptors.rs`, `metrics.rs`,
  `pipeline.rs`, `png.rs`, `renderer.rs`, `workload.rs`. It does not cover `Cargo.toml`,
  `Cargo.lock` or the built binary; the identity manifest covers those.
- `scene_hash` is a canonical byte encoding of every scene field that can change a pixel:
  id, mode, semantic, width, height, dpi, background, `alt_view`, artist count, and per
  artist zorder, alt zorder, insertion index, base and alt points, colors, widths, cap, join,
  dash (intervals, offset, cap, join, miter), clip and alt clip. For the lifecycle mode it
  hashes the step script instead: every step's label, artist count, target size and action.

Scene definitions are frozen in `src/workload.rs` and match
`tmp/render-scheduling-experiments/validation-c/inputs/` where ids overlap, so these rows are
directly comparable with the earlier scheduling experiment.

## Main matrix

12 scenes x 4 arms x 8 rounds (3 screening + 5 confirmation), one process per cell, arm order
rotated per round. 384 runs, 5.9 minutes.

`--warmup 3 --frames 20`. `--verify` on round 0 only.

Accounting across the whole recorded set (main matrix plus targeted scenes): **445 rows, 386
`ok`, 59 `rejected`**. The main matrix alone is 384 rows: 336 `ok`, 48 `rejected`. All 48 are
`c0-opaque` on a transparent scene, where the depth route refuses the frame.

### 5000 artists

| scene | arm | p50 ms | p95 ms | draws/frame | e2/c0 |
|---|---|---|---|---|---|
| short-n5000-opaque-static | c0 | 18.53 | 29.33 | 10000 | |
| short-n5000-opaque-static | e1 | 5.78 | 10.96 | 5000 | |
| short-n5000-opaque-static | e2 | 1.55 | 7.20 | 1 | 0.084 |
| short-n5000-opaque-update | c0 | 122.10 | 131.88 | 10000 | |
| short-n5000-opaque-update | e1 | 7.38 | 12.24 | 5000 | |
| short-n5000-opaque-update | e2 | 3.58 | 9.83 | 1 | 0.029 |
| short-n5000-transparent-static | c0 | 20.11 | 26.57 | 10000 | |
| short-n5000-transparent-static | e1 | 6.58 | 11.70 | 5000 | |
| short-n5000-transparent-static | e2 | 4.14 | 9.88 | 1 | 0.206 |
| short-n5000-transparent-update | c0 | 118.89 | 131.22 | 10000 | |
| short-n5000-transparent-update | e1 | 9.02 | 16.07 | 5000 | |
| short-n5000-transparent-update | e2 | 6.50 | 10.87 | 1 | 0.055 |

### 2000 artists

| scene | arm | p50 ms | p95 ms | draws/frame | e2/c0 |
|---|---|---|---|---|---|
| short-n2000-opaque-static | c0 | 6.88 | 12.89 | 4000 | |
| short-n2000-opaque-static | e1 | 1.85 | 8.42 | 2000 | |
| short-n2000-opaque-static | e2 | 0.70 | 3.26 | 1 | 0.102 |
| short-n2000-opaque-update | c0 | 45.94 | 53.47 | 4000 | |
| short-n2000-opaque-update | e1 | 2.64 | 8.00 | 2000 | |
| short-n2000-opaque-update | e2 | 1.75 | 7.34 | 1 | 0.038 |
| short-n2000-transparent-static | c0 | 7.78 | 11.13 | 4000 | |
| short-n2000-transparent-static | e1 | 2.07 | 8.51 | 2000 | |
| short-n2000-transparent-static | e2 | 1.07 | 7.51 | 1 | 0.138 |
| short-n2000-transparent-update | c0 | 46.82 | 51.41 | 4000 | |
| short-n2000-transparent-update | e1 | 2.68 | 8.13 | 2000 | |
| short-n2000-transparent-update | e2 | 1.79 | 8.20 | 1 | 0.038 |

### 500 artists

| scene | arm | p50 ms | p95 ms | draws/frame | e2/c0 |
|---|---|---|---|---|---|
| short-n500-opaque-static | c0 | 1.85 | 7.19 | 1000 | |
| short-n500-opaque-static | e1 | 0.66 | 5.22 | 500 | |
| short-n500-opaque-static | e2 | 0.42 | 3.07 | 1 | 0.230 |
| short-n500-opaque-update | c0 | 11.89 | 16.84 | 1000 | |
| short-n500-opaque-update | e1 | 1.07 | 6.92 | 500 | |
| short-n500-opaque-update | e2 | 0.80 | 4.84 | 1 | 0.068 |
| short-n500-transparent-static | c0 | 1.84 | 6.85 | 1000 | |
| short-n500-transparent-static | e1 | 0.74 | 6.64 | 500 | |
| short-n500-transparent-static | e2 | 0.47 | 2.95 | 1 | 0.254 |
| short-n500-transparent-update | c0 | 11.80 | 16.66 | 1000 | |
| short-n500-transparent-update | e1 | 1.11 | 6.63 | 500 | |
| short-n500-transparent-update | e2 | 0.89 | 6.68 | 1 | 0.075 |

### Per-round paired ratios, decisive scene

`short-n5000-transparent-static`, median of 20 samples per round:

| round | c0 ms | e2 ms | ratio |
|---|---|---|---|
| 0 | 18.19 | 2.95 | 0.162 |
| 1 | 18.74 | 4.82 | 0.257 |
| 2 | 20.25 | 4.20 | 0.208 |
| 3 | 19.79 | 5.37 | 0.271 |
| 4 | 20.60 | 4.63 | 0.225 |
| 5 | 19.76 | 3.91 | 0.198 |
| 6 | 21.15 | 4.67 | 0.221 |
| 7 | 22.39 | 4.79 | 0.214 |

Median ratio 0.217, all 8 rounds improved, p95 ratio median 0.364.

## Where the time goes

`short-n5000-transparent-static`, median of 8 rounds, ms per frame:

| arm | pack | submit | wait | total |
|---|---|---|---|---|
| c0 | 3.27 | 8.88 | 3.40 | 18.89 |
| e1 | 0.66 | 1.10 | 7.85 | 10.19 |
| e2 | 0.54 | 0.15 | 2.62 | 3.44 |

`short-n5000-opaque-update`:

| arm | pack | submit | wait | total |
|---|---|---|---|---|
| c0 | 4.76 | 20.90 | 84.69 | 121.97 |
| c0-opaque | 7.11 | 40.44 | 98.98 | 159.92 |
| e1 | 0.71 | 1.04 | 4.99 | 9.62 |
| e2 | 0.70 | 0.13 | 2.00 | 5.45 |

The win is in `submit` (draw encoding) and `wait` (GPU execution). `pack` is also lower
because the experiment caches prepared points across frames while the product re-runs
`prepare_frame_experimental` every frame.

### Timing semantics

Every result row carries a `timing_semantics` block naming what each stage measures.

| stage | product arms (`c0`, `c0-opaque`) | experiment arms (`e1`, `e2`) |
|---|---|---|
| `pack` | product pack, including its own uploads | descriptor packing only |
| `submit` | `Queue::submit` alone | `Queue::submit` alone |
| `encode` | derived: product draw total minus pack and submit | `encode` plus `encoder.finish()` |
| `wait` | CPU block until submission complete | CPU block until submission complete |

`encoder.finish()` was moved out of `ExperimentRenderer::submit` into the caller's encode
timer, so both arms time the same boundary: `Queue::submit` alone. `wait` is a CPU block that
includes driver and scheduling cost; it is not GPU execution time. GPU timestamps were not
resolved for the recorded matrix.

### Counter provenance

Every row carries `counter_sources`, a list of `{name, wired, source}` entries. `wired: false`
marks a counter that is structurally zero because the arm has no code path for it, as opposed
to a measured zero. For example, `descriptor_upload_bytes` is `wired: false` on the product
arms and `point_upload_bytes` on the experiment arms reflects the shared point buffer.

## Static hot-frame behaviour

On `short-n5000-opaque-static` and `short-n5000-transparent-static`, `e1`/`e2` report
`descriptor_upload_bytes = 0` and `point_upload_bytes = 0` on measured frames, with
`buffer_creations = 0` and `bind_group_creations = 0`. The plan's static-frame requirement
holds.

On update scenes, `e2` uploads 320 000 descriptor bytes (5000 x 64) and 80 000 point bytes
(5000 x 2 x 8) per frame. `c0` reports `frame_upload_bytes = 520 000` on the same scene,
which is the product's whole-frame total (points, run ids, uniform, dash, curve). The
experiment now reports the point-only figure separately, so the two numbers are comparable:
`c0` uploads 80 000 point bytes and 440 000 other bytes; `e2` uploads 80 000 point bytes and
320 000 descriptor bytes.

### CPU allocation on a static frame

Zero upload bytes does not mean zero CPU work. A counting global allocator
(`--features alloc-count`, separate binary) measured the pack phase on
`short-n5000-transparent-*`, 20 measured frames after 3 warm-up frames:

| scene | frame | pack allocations | pack bytes | upload bytes |
|---|---|---|---|---|
| transparent-static | e2 | 9 | 1 200 288 | 0 |
| transparent-update | e2 | 5 009 | 1 240 288 | 400 000 |

The static figure is per frame, not amortised: 180 allocations over 20 frames, 24 005 760 bytes
over 20 frames. The pack phase rebuilds seven containers from scratch on every frame —
`order`, `styles`, `zorders`, `clips`, `data_revisions`, `descriptors`, `slots` — plus the
command vector, and then overwrites the cached copies in `ExperimentState`. Nothing is reused
across frames even when the frame is static and the previous contents were identical.

The update figure adds exactly 5000 allocations and 40 000 bytes: one `Vec<(u32, u32)>` per
artist from `state.point_runs.push(prepared.runs().iter().map(...).collect())`, 8 bytes each
because a 2-point line has a single run. That is a per-artist heap allocation inside the
per-artist loop.

Allocation counts come from a different binary than the timing matrix, so only the counts are
comparable, never the timings. The report's timing tables remain from the default binary.

## Image comparison

`c0 : e1 : e2` byte-identical on every scene where the support ranges overlap, re-verified on
2026-11-14 against the recorded 2026-11-13 captures: **27 of 27 overlapping images are
byte-identical**.

Re-verified scenes: `short-n500`, `short-n2000`, `short-n5000` (all four variants each),
`pan-scale`, `reorder`, `overlap`, `clip-change`, `single-artist-alpha`, `single-artist-color`,
`single-artist-width`, `single-artist-data`, `subpixel`, `tiny-n1-opaque-static`.

Divergences, all explained by the legacy segment path:

| scene | pair | differing px | off edge | max delta | cause |
|---|---|---|---|---|---|
| degenerate | c0 : e1/e2 | 118 | 0 | 241 | 4 zero-length lines emit no command; 12 legacy artists draw as 2-point segments with no join geometry |
| self-n1-transparent-static | c0 : e1/e2 | 186 | 0 | 82 | the 256-point polyline splits into 255 segments; joins and caps are lost |
| dash-reject | all arms rejected | | | | product depth route has no dash pipeline; `e1`/`e2` reject the frame with reason `dash` |

The revised `degenerate` delta is **118 px** (was 2 692 px in the 2026-11-13 report). The
difference is the new legacy path: instead of dropping the 16 unsupported artists, `e1`/`e2`
now draw each of them as a chain of 2-point segments at its painter rank. Only join and cap
geometry is lost, which is a few pixels per artist.

The revised `self-n1` delta is **186 px** (was 11 164 px). Same cause: the 255 segments cover
the stroke body exactly; only the joins between segments differ.

`c0-opaque` differs from `c0`/`e1`/`e2` on every opaque scene. The cause is the MSAA resolve
domain: the depth route encodes sRGB in the fragment shader and resolves encoded values into
an `Rgba8Unorm` target; the opaque route writes linear values into an `Rgba8UnormSrgb` target
and lets hardware encode after resolving.

The maximum observed channel delta is **64** over the full matrix and **241** on the
degenerate join pixels. The 64 figure is the theoretical maximum over the eight palette
colours and all coverages, **63.6**, at `(255, 127, 14)` channel 2, coverage 0.736. On sparse
scenes every differing pixel sits on an antialiased edge (`0 off edge`). On dense scenes the
off-edge count rises because a pixel between two overlapping strokes has no white neighbour,
so the edge detector cannot see it; the delta distribution stays smooth and bounded by 64.

## Mixed batch/legacy barrier

`mixed-barrier` is 3 bands of (2-point line, 3-point polyline, 2-point line), 9 artists. The
painter order interleaves instanced and legacy artists, so the command stream is forced to
alternate between `Batch` and `Legacy` commands.

| arm | draws | supported | legacy | batch commands | legacy commands |
|---|---|---|---|---|---|
| c0 | 18 | 9 | 0 | 0 | 0 |
| c0-opaque | 18 | 0 | 0 | 0 | 0 |
| e1 | 9 | 6 | 3 | 6 | 3 |
| e2 | 7 | 6 | 3 | 4 | 3 |

`e2` merges adjacent instanced artists into 4 batches while leaving the 3 polylines as
separate legacy commands at their painter positions. `c0 : e1 : e2` are **byte-identical** on
this scene, so the mixed command stream is pixel-correct.

`mixed-barrier-dash` adds one dashed artist. All four arms reject: `c0` with
`artist slot 9 requests dash; depth has no dash pipeline`, `c0-opaque` with
`unsupported transparency`, `e1`/`e2` with `frame-reject: dash`. No image is written.

## Two-state image check

`--capture-states` renders three frames outside the timing loop: `state-a` (base state),
`state-b` (alternate state), `state-a2` (base state again). The invariant is that
`state-a` and `state-a2` are byte-identical, proving the renderer is deterministic across a
state transition, and that `state-b` differs wherever the alternate state changes a pixel.

Result across 8 scenes x 4 arms: **27 of 27 valid runs have `state-a == state-a2`**. The 5
missing runs are `c0-opaque` on transparent scenes, honestly rejected.

| scene | A==A2 | A==B | B differing px | max delta |
|---|---|---|---|---|
| single-artist-color | yes | no | 149 | 224 |
| single-artist-alpha | yes | no | 149 | 216 |
| single-artist-width | yes | no | 191 | 216 |
| single-artist-data | yes | no | 149 | 216 |
| reorder | yes | no | 1 149 | 121 |
| clip-change | yes | no | 722 | 121 |
| pan-scale | yes | no | 10 985 | 121 |
| overlap | yes | yes | 0 | 0 |

`overlap` sets `artist.base` and `artist.alt` to the same points, so `A==B` is by design.

## Resource lifecycle

`--lifecycle` runs a fixed 47-step script on one renderer: grow 0 to 512 artists in 64-artist
steps, hold 512 four times, shrink to 0, regrow to 512, peak at 1024, settle, resize to
320x240 and back, abandon one encoder, reject one encode, submit twice without waiting, wait
once, and render a final frame.

Result: `status = "ok"`, `converged = true`. The 512-artist frame before the shrink and the
512-artist frame after the regrow have the same SHA-256, so buffer reuse does not change a
pixel.

| measurement | value |
|---|---|
| steps | 47 |
| buffer growths | 6 |
| peak point capacity | 16 384 B |
| peak descriptor capacity | 65 536 B |
| rejected encodes | 1 (step 42, `reject-encode`) |
| recovered steps | 1 (step 43, `double-submit-a`) |
| capacity shrinks | 0 |

Growth locations match the predicted `grow_bytes` behaviour exactly: 3 growths during the
initial grow (n=128, n=192, n=320), 0 during the hold and shrink, 0 during the regrow, 2 at
the peak (n=576 grows both buffers), and 0 after. Capacity never shrinks, which is the
intended arena behaviour.

The `reject-encode` step passes a command range one past `descriptors_len` and confirms the
encoder rejects the frame before building it. The next step succeeds and reports
`recovered: true`. The `double-submit` pair submits 448 and then 512 descriptors without an
intervening wait, then waits once; both frames complete because `Queue::write_buffer` is
ordered relative to `Queue::submit`.

The lifecycle driver rebuilds `Line2D` objects with fresh `LineId`s every step, so the
`LinePreparer` cache is always cold. That is deliberate — it is real churn — but lifecycle
numbers are not comparable to timing numbers.

## Targeted scenes

15 scenes, 4 arms, 1 round, `--verify`. 60 runs.

| scene | c0 | c0-opaque | e1 | e2 | note |
|---|---|---|---|---|---|
| pan-scale | ok | rejected | ok | ok | transparent |
| single-artist-color | ok | ok | ok | ok | |
| single-artist-alpha | ok | rejected | ok | ok | transparent |
| single-artist-width | ok | ok | ok | ok | |
| single-artist-data | ok | ok | ok | ok | |
| reorder | ok | rejected | ok | ok | transparent |
| overlap | ok | rejected | ok | ok | transparent |
| subpixel | ok | ok | ok | ok | |
| clip-change | ok | rejected | ok | ok | transparent |
| degenerate | ok | ok | ok | ok | support range |
| dash-reject | rejected | rejected | rejected | rejected | all arms reject; no image |
| lifecycle | ok | rejected | ok | ok | transparent |
| cross-n16-transparent-static | ok | rejected | ok | ok | transparent |
| denseoverlap-n32-transparent-static | ok | rejected | ok | ok | transparent |
| self-n1-transparent-static | ok | rejected | ok | ok | support range |
| mixed-barrier | ok | ok | ok | ok | mixed command stream |
| mixed-barrier-dash | rejected | ok | rejected | rejected | dash rejects the frame |

Small scenes (n <= 32) show `e2` slightly slower than `c0` (ratio 1.0 to 1.7). Fixed per-frame
overhead dominates at that size; the crossover is around 100 artists (`pan-scale`, 128
artists, ratio 0.596).

## Resource ceilings

| item | value |
|---|---|
| target bytes (MSAA4 colour + depth + resolve) | 11 059 200 |
| descriptor buffer at 5000 artists | 320 000 B |
| point buffer at 5000 artists | 80 000 B |
| max storage binding | 134 217 728 B |
| headroom at 5000 artists | 419x on descriptors, 1677x on points |

`buffer_creations` and `bind_group_creations` are 0 on every measured frame across the whole
matrix. Buffers reach their final size during warm-up and never grow again.

## NOT_RUN

- GPU timestamp queries. The adapter supports them and the code path exists behind
  `--gpu-timestamps`, but the matrix ran without it to keep the CPU endpoint clean. The GPU
  contribution is visible as `wait` and is reported there.
- Product test suite and acceptance runner. Out of scope for this experiment.
- Any scene with more than 5000 artists. The 65536 rank cap and the 128 MB storage binding
  both have large headroom but were not exercised at the limit.
- Windows D3D12 validation layers. The pipeline is created inside a validation error scope
  and reports clean, but the layers were not enabled for the timing runs.
- The allocation counter (`--features alloc-count`) is absent from the recorded matrix, because
  the counting allocator changes the binary and the default binary must stay byte-identical to
  the one that produced the recorded results. Four single-scene runs on 2026-11-14 closed the
  gap; see "CPU allocation on a static frame". Those runs are outside the matrix and their
  timings are not comparable.

## Productization recommendation

See `reports/2026-11-14-short-line-instancing-integration-design.md` for the descriptor ABI,
the `Batch`/`Legacy` command stream, arena reuse, the `commit_submission` protocol, and where
the support predicate lives in the product.

## Raw results

`output/2026-11-13/000603-short-line-instancing/` contains `summary.json`, `identity.json`,
per-run JSON under `runs/`, captured RGBA/PNG under `images/`, and plots under `plots/`.
`output/2026-11-14/capture/` and `output/2026-11-14/barrier/` contain the revision evidence
described above. `output/2026-11-14/alloc/` contains the four allocation-counter runs.
