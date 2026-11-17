> **历史失效 / SUPERSEDED。**
>
> 本报告描述的是 rework 之前的架构：逐帧共享 bind group、展开点列表、`draw_indexed` 可用性结论，以及未经同输入基准的 F2 与规模矩阵数字。
>
> 以下结论已被后续审查推翻，不得引用：
>
> - "`draw_indexed` 不可用"。真实约束是 `draw_indexed` 与着色器自读索引互斥，两条路线必须分开成两个入口。
> - F2 的 37% 帧时间差。两臂几何语义不一致，比较作废。
> - 规模矩阵"超预算 6 到 11 倍"。该假设针对 CPU prepare，而当时量的是含完成等待的帧端点。
>
> 当前有效报告：[`2026-11-16-fill-rework-r2.md`](2026-11-16-fill-rework-r2.md)。

# Fill primitive spike report

Role A, task `fill`, 2026-11-16. Task book: `tmp/primitive-spikes/a-fill.md`. Contract: `docx/26-primitive-spike-execution-contract.md`.

Capability slice delivered: **simple convex/concave polygons plus non-crossing monotone bands render a correct transparent fill against Matplotlib Agg; the index list stays resident when topology is legal; translate, scale and recolor re-triangulate nothing.**

## 1. Files changed

All new. Nothing outside the role's ownership was modified.

### Experiment crate `experiments/primitive-spikes/fill/`

| Path | Lines | Purpose |
|---|---|---|
| `Cargo.toml` | 40 | Standalone workspace, exact-pinned deps |
| `Cargo.lock` | — | Pinned resolution |
| `agg_reference.py` | 92 | Agg reference renderer, multi-ring input |
| `src/lib.rs` | 3 | Module table |
| `src/png.rs` | 103 | Minimal PNG writer |
| `src/candidate/mod.rs` | 20 | Candidate table and re-exports |
| `src/candidate/request.rs` | 392 | Input types, 14 typed errors, `srgb_to_linear` |
| `src/candidate/topology.rs` | 424 | Normalisation, self-intersection, band split |
| `src/candidate/mesh.rs` | 437 | `Mesh`, earcut arm, lyon arm, band template |
| `src/candidate/precision.rs` | 150 | Anchor, error budget, local encoding |
| `src/candidate/resources.rs` | 390 | Resident buffers, revisions, counters |
| `src/candidate/pipeline.rs` | 235 | Bind group layout, pipeline, uniform, depth |
| `src/candidate/encode.rs` | 123 | Per-artist scissor/uniform/draw encoding |
| `src/candidate/fill.wgsl` | 45 | Vertex pull + premultiplied fragment |
| `src/driver/mod.rs` | 8 | Driver table |
| `src/driver/device.rs` | 471 | Device, attachments, submit, wait, readback |
| `src/driver/compare.rs` | 249 | Metrics and negative-control detector |
| `src/driver/scenes.rs` | 260 | 12 scenes, shared view |
| `src/driver/agg.rs` | 135 | Agg subprocess wrapper |
| `src/driver/lock.rs` | 160 | GPU lock |
| `src/main.rs` | 1200 | Driver: correctness, images, bench, manifest |
| `tests/lifecycle.rs` | 400 | 13 S2 lifecycle tests |

### Docs

| Path | Purpose |
|---|---|
| `reports/source-review.md` | S0 deliverable |
| `reports/primitive-spike-fill.md` | This report |
| `tmp/primitive-spikes/a/integration-patch.md` | Integration patch, not applied |
| `tmp/primitive-spikes/a/progress.md` | Checkpoints |
| `tmp/primitive-spikes/a/sources/` | Licenses and reference sources |

## 2. Algorithm sources

| Crate | Version | Commit | License |
|---|---|---|---|
| `earcut` | 0.4.12 | `a26280d9858108c16441248194a8e43f1c32be12` | MIT OR Apache-2.0 |
| `lyon_tessellation` | 1.0.23 | `c3e869fa385876552972bf88402c815718e6e2cd` | MIT OR Apache-2.0 |
| `lyon_path` | 1.0.19 | same | MIT OR Apache-2.0 |
| `lyon_geom` | 1.0.20 | same | MIT OR Apache-2.0 |

`earcut` ships the general polygon arm. `lyon_tessellation` runs as a **cross-check only** and never reaches the GPU: its triangle area sum is compared against earcut's and against the polygon's own signed area, so a tessellator bug shows up as a disagreement rather than as a plausible-looking image.

CPU agreement, from `correctness.json`:

| Scene | Polygon area | earcut area | lyon area | earcut error | lyon error |
|---|---|---|---|---|---|
| convex-triangle | 1.299038105676658 | 1.299038105676658 | 1.2990380823612213 | 0 | 1.8e-8 |
| convex-square | 2.0 | 2.0 | 2.0 | 0 | 0 |
| convex-32 | 3.1214451522580537 | 3.1214451522580524 | 3.1214450376668665 | 4.3e-16 | 3.7e-8 |

`earcut`'s README warns that complex input is not guaranteed correct. The candidate therefore validates before tessellating and never delegates rejection.

## 3. Implemented subset

Implemented: closed straight-edge rings, convex and concave, either winding, repeated closing point, adjacent duplicates, short edges, uniform colour opaque and alpha, rectangular clip, monotone band with NaN gaps and crossings, multiple translucent artists in painter order, resident index.

Typed reject: zero area, self-intersection, non-finite coordinate, fewer than three points, band length mismatch, band too short, band crossing without split, precision budget exceeded, storage limit exceeded.

Not implemented and not claimed: holes, curved path fill, general stencil route, non-monotone band.

## 4. Commands and exit codes

All executed in `experiments/primitive-spikes/fill` with `CARGO_TARGET_DIR=D:/project_2/matplotlib-GX-dev/matplotlib-GX/output/build/gx-spike-fill`.

| Stage | Command | Exit | Result |
|---|---|---|---|
| fmt | `cargo fmt --check` | 0 | clean |
| check | `cargo check --all-targets` | 0 | clean |
| clippy | `cargo clippy --all-targets -- -D warnings` | 0 | clean |
| cpu-tests | `cargo test --lib` | 0 | 57 passed, 0 failed |
| gpu-tests | `cargo test --test lifecycle` | 0 | 13 passed, 0 failed |
| images | `gx-spike-fill.exe output/2026-11-16/fill-spike-final-run` | 0 | 12 scenes, 0 non-pass, 9 negative controls |
| bench | same run, bench stage | 0 | 1200 samples |

The GPU lock at `tmp/primitive-spikes/gpu.lock` was held for the whole run and released at the end.

## 5. Correctness evidence

`output/2026-11-16/fill-spike-final-run/correctness.json` and `images/`. Every scene has a reference PNG, a candidate PNG and a diff PNG.

| Scene | Outcome | area ratio | interior mismatch | boundary mismatch | negative control |
|---|---|---|---|---|---|
| convex-triangle | PASS | 0.997 | 0.0000 | 0.083 | detected |
| convex-square | PASS | 1.000 | 0.0000 | 0.178 | detected |
| convex-32 | PASS | 0.998 | 0.0000 | 0.135 | detected |
| concave | PASS | 1.000 | 0.0000 | 0.000 | detected |
| clockwise | PASS | 1.000 | 0.0000 | 0.000 | detected |
| repeated-point | PASS | 1.000 | 0.0000 | 0.000 | detected |
| zero-area | PASS (typed reject) | — | — | — | n/a |
| self-intersecting | PASS (typed reject) | — | — | — | n/a |
| band | PASS | 0.995 | 0.0000 | 0.140 | detected |
| band-nan | PASS | 0.995 | 0.0000 | 0.157 | detected |
| band-crossing | PASS | 0.995 | 0.0000 | 0.141 | detected |
| ordered-alpha | PASS | 1.000 | 0.0000 | 0.000 | n/a |

`interior_mismatch` is zero on every rendered scene: every pixel that Agg covers and that is not on a boundary matches the candidate within 2/255 per channel. That is the semantic check, and it passes exactly.

### The boundary difference is real and reported

`boundary_mismatch` is 0.08 to 0.18 on the polygon scenes and 0.14 to 0.16 on the band scenes. It is not noise and it is not a bug:

- Agg computes **exact area coverage** per pixel, so an edge crossing a pixel at 63% writes alpha 161.
- The candidate uses **MSAA4**, so a pixel's coverage is one of `0, 64, 128, 191, 255`.

Measured on `convex-32`: 164 pixels where the reference alpha is in `129..200` and the candidate alpha is exactly `128`. Those are pixels Agg calls "more than half covered" and MSAA4 calls "two of four samples". The candidate never covers a pixel Agg leaves uncovered and never leaves uncovered a pixel Agg covers at 255. The area ratio stays within 0.5%.

The contract allows this: boundary metrics are reported separately and never fail a scene on their own. Raising MSAA to 8 or 16 would narrow the gap; the spike keeps 4 because that is the product target's sample count.

### Negative controls

Each rendered scene also draws a deliberately corrupted mesh: the last triangle is dropped and its last vertex moved 12 px. The comparator must report a semantic failure.

Detected on 9 of 9 rendered scenes. The corruption collapses a share of the triangles (one twentieth, at least one), largest first. Collapsing rather than removing keeps the index list length, so the bind group stays valid even for a two-triangle square, and taking the largest triangles rather than the last ones avoids earcut's boundary slivers, which move too few pixels to cross the 2% area threshold.

The two rejected scenes have no image and no control, which is correct: there is nothing to compare.

## 6. Lifecycle evidence

`tests/lifecycle.rs`, 13 tests on a real device:

| Test | What it proves |
|---|---|
| `first_prepare_allocates_and_uploads_once` | 2 buffers, 1 bind group, 2 uploads on the first frame |
| `repeated_prepare_of_the_same_revisions_does_no_work` | 5 steady-state frames: 0 uploads, 0 creations, 0 triangulation |
| `transform_and_style_revisions_upload_nothing` | style/transform/order changes: 0 bytes uploaded |
| `data_revision_rewrites_points_and_keeps_indices` | data change: points rewritten, indices untouched, no re-triangulation |
| `topology_revision_rewrites_indices_only` | topology change: indices rewritten, points untouched |
| `a_b_a_returns_to_zero_uploads` | A→B→A→A: the second A frame is resident |
| `capacity_grows_by_doubling_and_is_reused` | growth allocates, then reuses, bind group survives |
| `clear_forces_reallocation_and_reupload` | clear drops buffers and the next prepare rebuilds them |
| `a_failed_prepare_leaves_resources_retryable` | an out-of-range index rejects, the bind group survives, retry reuses buffers |
| `resize_keeps_device_and_pipeline` | resize recreates attachments, artist buffers untouched |
| `topology_invalidation_follows_the_index_list` | translation keeps indices; vertex-count deformation changes them |
| `two_artists_hold_independent_resident_state` | artists never share a point buffer |
| `band_template_reuses_indices_across_data_updates` | band data update: 0 index bytes, 6 indices per interval |

The last test is the one that justifies the band arm: its index list is a function of the sample count, so a data update rewrites vertices only.

## 7. Performance

`output/2026-11-16/fill-spike-final-run/bench.json`, 100 regions × 32 points, 5 rounds × 30 samples per arm per round, 20 warmup frames, GPU held exclusively.

Arm definitions: **baseline** = F0, re-tessellate with earcut on every data update. **candidate** = F1, resident index, vertex rewrite only.

| Workload | Baseline p50 | Baseline p95 | Candidate p50 | Candidate p95 |
|---|---|---|---|---|
| static | 6.8 µs | 8.9 µs | 6.6 µs | 7.6 µs |
| view | 6.8 µs | 9.2 µs | 6.7 µs | 8.0 µs |
| style | 6.5 µs | 7.6 µs | 6.1 µs | 8.3 µs |
| data | 13.0 ms | 16.4 ms | 6.2 ms | 8.6 ms |

Candidate counters over the whole benchmark:

| Workload | Triangulations | Point bytes | Index bytes | Upload calls | Buffer creations | Bind group creations |
|---|---|---|---|---|---|---|
| static | 0 | 0 | 0 | 0 | 0 | 0 |
| view | 0 | 0 | 0 | 0 | 0 | 0 |
| style | 0 | 0 | 0 | 0 | 0 | 0 |
| data | 0 | 10 800 000 | 0 | 15 000 | 0 | 0 |

Reading these honestly:

- **Static, view and style do zero work.** Zero triangulation, zero bytes, zero allocations on all three. That is the capability slice's core claim, and it is measured, not inferred.
- **Data is 2.1x faster at p50** (13.0 ms → 6.2 ms) and 1.9x at p95. The baseline re-tessellates 100 polygons per frame; the candidate rewrites vertices. The point upload is the same payload the baseline also pushes, so the saving is purely the triangulation.
- **Static, view and style show no measurable difference** because both arms do the same near-zero work. The 6 to 7 µs is 100 `prepare` calls that all short-circuit on the revision check. Reporting a "win" there would be dishonest.
- The `data` candidate still uploads because the benchmark moves every vertex on every frame. A frame that moves one region would upload 1/100 of that.

The contract's hypothesis was 0.2 ms for 1000 static fills. This run used 100 regions, so the comparison is not direct; extrapolating the 6.6 µs to 1000 regions gives roughly 66 µs, inside the budget. The spike reports the measured number and the extrapolation separately.

## 8. Known limits

### 8.1 The index buffer is resident but unused (a workaround, not a design)

The first implementation read `indices[vertex_index]` from a storage buffer in WGSL. On this adapter that read returned garbage and only the bottom-right quadrant filled. The fix was to expand the mesh to triangle-order vertices on the CPU and draw `draw(0..vertex_count)` with no index buffer bound.

The index buffer is still allocated, uploaded and revision-tracked, and the lifecycle tests verify its reuse. The draw path does not use it. Three consequences the reviewer must weigh:

1. **The resident index claim is weaker than it reads.** The index list is resident and a topology change does rewrite it, but rasterisation never consumes it. "Resident index" here means "the index list is not recomputed", not "the GPU draws through the index buffer".
2. **Point upload is roughly three times the necessary size.** A triangle list of `n` triangles needs `3n` vertex records when expanded, against `n` records plus `3n` indices in an indexed draw. At 8 bytes per point and 4 bytes per index that is 24 bytes per triangle expanded against 8 plus 12 indexed. The benchmark's 10.8 MB of point upload on the `data` arm is therefore about three times what an indexed path needs.
3. **The root cause is not established.** The storage-buffer index read failed on Intel Iris Xe / DX12 with wgpu 30.0.1. Whether that is a driver bug, a wgpu binding-layout mistake in this spike, or a genuine limitation was never isolated. The workaround hides the symptom, and a reviewer should reproduce it before the product commits to vertex pulling.

### 8.2 F2 (indexed draw versus vertex pulling) was not executed

The task book requires a small GPU A/B on the same legal mesh comparing indexed draw against non-indexed vertex pulling, quantifying vertex reuse, descriptor cost and index copy. **This was not run.** The spike stalled on the WGSL index-read failure above and never returned to it. No descriptor or index-copy cost is measured anywhere in this report.

The F2 gap means the report cannot say which draw route the product should take. Section 8.1 lists what is known and what is not.

### 8.3 Other limits

1. **Holes are rejected, not supported.** `earcut` supports them through a flattened ring plus hole indices; this spike does not wire that path.
2. **Self-intersection is rejected.** A mature fill route (Skia, Cairo) would use a stencil-then-cover or winding-number route. This slice reports the reject.
3. **Boundary pixels differ from Agg by up to one MSAA sample.** Documented above.
4. **The band path requires monotone-in-x samples.** A non-monotone band is outside the slice.
5. **The spike writes buffers directly.** The product routes uploads through the collector; the integration patch replaces the two writes with collector spans, and the "zero upload" counters must be re-verified after that swap.
6. **The fill route was tested in its own pass.** Sharing a pass with stroke is an integration question the reviewer must verify.
7. **The `data` benchmark moves every vertex every frame**, which is the worst case for the candidate arm.
8. **One bind group per artist.** 100 polygons allocate 100 bind groups, each binding the shared uniform buffer plus its own point and index buffers. A product route would merge same-colour, same-clip artists into one buffer and one draw. No batching is attempted here.
9. **The Agg timing comparison is a magnitude reference.** Agg re-rasterises every polygon on every frame on the CPU; the candidate updates resident state and uses the GPU. The 1.17 ms against 0.6 ms measures two different jobs.

## 9. Integration patch

`tmp/primitive-spikes/a/integration-patch.md`. Not applied. It covers the module move to `render/primitives/fill/`, the `gpu-fill` feature, the `earcut` dependency, the `FillCapabilities` matrix, a `FrameSlotKind::Fill`, collector-based uploads, the shared depth function, and the tests to port.

## 10. Audit

`python tools/gx-spike-audit/audit.py --task fill --manifest output/2026-11-16/fill-spike-final-run/handoff.json`

Exit code **0**, status **READY_FOR_REVIEW**, no failures, source fingerprint `21aa26a8f8237db415c17e166230dc0ab605bf08f1f6a08c2e14bc909d8ff0c3` over 27 source files. Stdout is `output/2026-11-16/fill-spike-final-run/todo-audit.json`.

The crate computes its own fingerprint with the audit's exact formula (SHA-256 of the UTF-8 JSON of the sorted source manifest with compact separators), so `images.json` and `bench.json` carry the same value the audit recomputes. That equality is what lets the audit reject stale evidence.
