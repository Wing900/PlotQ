# Fill Spike S0: Source Review

Role A, task `fill`. Scope: simple convex/concave polygons plus non-crossing monotone bands, correct transparent fill, resident index when topology is legal; translate/scale/recolor must not re-triangulate.

This document is the S0 deliverable required by `docx/26-primitive-spike-execution-contract.md` §实现纪律 2: CPU/GPU split, supported subset, ABI, update table, resource owner, error and fallback strategy, plus the locked source table.

## 1. Locked algorithm sources

Both libraries are used as **reference and cross-check**, and `earcut` is the shipping tessellator for the general polygon arm. Versions are exact-pinned in `experiments/primitive-spikes/fill/Cargo.toml`; `Cargo.lock` is committed inside the experiment crate.

| Crate | Version | crates.io checksum (sha256) | Upstream repo | Commit | License |
|---|---|---|---|---|---|
| `earcut` | 0.4.12 | `beecb4bee051769371e9fd229b2168782e484bd50fc5f48e9ccce4172a0037d7` | `georust/earcut` | `a26280d9858108c16441248194a8e43f1c32be12` | MIT OR Apache-2.0 |
| `lyon_tessellation` | 1.0.23 | `fd4872650e70dc907dd4f7ebc449d7d657a0d2658e423b2e724970870bbbf75b` | `nical/lyon` | `c3e869fa385876552972bf88402c815718e6e2cd` | MIT OR Apache-2.0 |
| `lyon_path` | 1.0.19 | `5c463f9c428b7fc5ec885dcd39ce4aa61e29111d0e33483f6f98c74e89d8621e` | `nical/lyon` | same commit | MIT OR Apache-2.0 |
| `lyon_geom` | 1.0.20 | `4336502e29e32af93cf2dad2214ed6003c17ceb5bd499df77b1de663b9042b92` | `nical/lyon` | same commit | MIT OR Apache-2.0 |
| `float_next_after` | 1.0.0 | `8bf7cc16…` | transitive | n/a | MIT/Apache-2.0 |
| `num-traits` | 0.2.19 | `071dfc06…` | transitive | n/a | MIT OR Apache-2.0 |
| `arrayvec` | 0.7.8 | `d3fb67a6…` | transitive | n/a | MIT OR Apache-2.0 |
| `euclid` | 0.22.14 | `f1a05365…` | transitive | n/a | MIT OR Apache-2.0 |

Reference copies and licenses are stored under `tmp/primitive-spikes/a/sources/`:

| File | sha256 |
|---|---|
| `earcut-rs-LICENSE-MIT` | stored |
| `earcut-rs-LICENSE-APACHE` | stored |
| `lyon-LICENSE-MIT` | stored |
| `lyon-LICENSE-APACHE` | stored |
| `earcut-src.rs` (earcut 0.4.12 `lib.rs`) | `f3701f8fb8e3f83a1457f7f758ead399bb5ac14fbadd06f49e203dfae15b54f3` |
| `lyon-fill.rs` (lyon 1.0.23 `fill.rs`) | `f681e95b8f6ddb69d1e09ec332836cf46437f5f8956394461fe23a8cd55cb727` |

`earcut`'s own README states its handling of complex input is not guaranteed correct for every case. That is why the candidate validates input itself (`src/candidate/topology.rs`) and never delegates rejection to the tessellator.

## 2. CPU / GPU split

The split follows the product's own layering: CPU owns geometry and validation, GPU owns rasterisation and ordering.

**CPU (`src/candidate/`)**

| Module | Responsibility | Lines |
|---|---|---|
| `request.rs` | Input types (`FillColor`, `FillView`, `ClipRect`, `DisplayRect`), `Tessellator`/`FillArm` enums, 14 typed `FillError` variants, `srgb_to_linear` identical to `render/primitives/stroke/instanced/classify.rs` | 392 |
| `topology.rs` | Normalisation (closing point, adjacent duplicates, short-edge merge, winding), self-intersection detection, band split at NaN samples and crossings | 424 |
| `mesh.rs` | `Mesh`, `tessellate_earcut`, `tessellate_lyon`, `BandMesh` fixed template | 437 |
| `precision.rs` | Anchor selection (bbox centre), error budget `max_local * 2^-24`, `DEFAULT_BUDGET_PX = 0.05`, local `f32` encoding | 150 |
| `resources.rs` | Resident GPU buffers, revision tracking, `PrepareStats` counters | 375 |
| `pipeline.rs` | Bind group layout, render pipeline, `FillUniform` and depth mapping | 235 |
| `encode.rs` | Per-artist scissor + uniform + draw encoding into a borrowed pass | 123 |

**GPU**

One render pass, one clear, one submit per frame. Depth comes from the uniform (`1 - (rank + 1) / 65536`), so several artists share one pass; `Less` with depth write prevents intra-artist double blending.

**Driver (`src/driver/`, experiment only)**

| Module | Responsibility |
|---|---|
| `device.rs` | Adapter/device/queue, MSAA4 `Rgba8Unorm` + resolve, `Depth32Float`, uniform buffer, submit, wait, readback |
| `compare.rs` | Agg-vs-candidate metrics and negative-control detection |
| `scenes.rs` | The 12 correctness scenes and the shared view |
| `agg.rs` | Shells out to the installed Matplotlib Agg |
| `lock.rs` | `tmp/primitive-spikes/gpu.lock` create-new lock with owner record |

The candidate never creates a surface, device, queue or encoder, never submits, waits or reads back. The driver owns the transaction. This is the contract's "candidate primitive 仅借用它们" rule.

## 3. Supported subset

**Supported**

- Closed straight-edge rings, convex and concave, either winding
- Repeated closing point, adjacent duplicate points, short edges (merged below 1e-3 px)
- Uniform colour, opaque and alpha
- Rectangular clip (scissor)
- Monotone-in-x band with NaN gaps and crossings, split into runs
- Multiple translucent artists in painter order

**Typed reject (first round)**

- Zero-area ring (`ZeroArea`)
- Self-intersecting ring (`SelfIntersecting`)
- Non-finite coordinate (`NonFiniteCoordinate`)
- Fewer than three distinct points (`Degenerate`)
- Band length mismatch, band too short, band crossing when split is not requested
- Precision budget exceeded (`PrecisionBudget`)
- Storage buffer limit exceeded (`LimitExceeded`)

**Not implemented, not claimed**

- Holes
- Curved path fill
- General stencil route
- Non-monotone band

The research context asks the report to record whether a mature candidate supports holes and self-intersection. `earcut` supports holes through a flattened ring plus hole indices; this spike does not wire that path and does not claim it.

## 4. ABI

Matches the product's stroke instanced descriptor ABI so the two primitives can share a pass.

| Item | Value |
|---|---|
| Colour format | `Rgba8Unorm`, MSAA4, single-sample resolve |
| Depth format | `Depth32Float`, `Less`, depth write on, `Discard` store |
| Blend | `PREMULTIPLIED_ALPHA_BLENDING` |
| Cull | none |
| Uniform block | 64 bytes, one block per artist, bound with `BufferBinding { offset: 0, size: 64 }` |
| Point buffer | `STORAGE | COPY_DST`, 8 bytes per vertex (`f32` x 2, local to anchor), expanded to triangle order |
| Index buffer | `INDEX | STORAGE | COPY_DST`, `u32` |
| Vertex shader | Reads `points[vertex_index]`, adds `u.anchor`, maps to NDC with `u.depth` |
| Fragment shader | Writes `vec4(rgb * alpha, alpha)` from authored sRGB; no conversion |
| Depth from rank | `1 - (rank + 1) / 65536` |

Two deliberate deviations from a naive indexed draw, both measured rather than assumed:

1. **Expanded triangle-order vertices.** The first implementation read `indices[vertex_index]` from a storage buffer in WGSL and filled only the bottom-right quadrant: the storage-buffer index read returned garbage on this adapter. Expanding the mesh on the CPU and drawing `0..vertex_count` fixed it. The index buffer stays resident for the A/B comparison and for the product patch.
2. **Authored sRGB in the uniform.** The fragment multiplies by alpha with no colour-space conversion, because the target stores sRGB-encoded premultiplied bytes. Converting again washed every interior pixel.

## 5. Update table

`Revisions` carries five independent counters. Each one invalidates exactly what it names.

| Revision | Invalidates | Resident work avoided |
|---|---|---|
| `data` | Point buffer rewrite (expanded vertices) | No re-triangulation, no index upload |
| `topology` | Index buffer rewrite | No re-triangulation |
| `style` | Nothing geometric; colour lives in the uniform | No upload at all |
| `transform` | Nothing geometric; anchor and viewport live in the uniform | No upload at all |
| `order` | Nothing geometric; depth comes from rank | No upload at all |

The band arm is the only one that can claim a free topology update: its index list is a function of the sample count (`6` indices per interval, two triangles), so a band whose run count and sample count are unchanged reuses the index buffer and rewrites vertex bytes only.

`PrepareStats` reports `triangles_tessellated`, `point_upload_bytes`, `index_upload_bytes`, `upload_calls`, `buffer_creations`, `bind_group_creations`, `vertices_encoded`. Those counters are what the benchmark uses to prove "static zero triangulation", "view zero point upload" and "style zero upload", rather than inferring them from source.

## 6. Resource owner

| Resource | Owner | Lifetime |
|---|---|---|
| `wgpu::Device`, `Queue` | `FillDevice` (driver) | Whole run |
| Attachments (MSAA colour, resolved colour, depth) | `FillDevice` | Whole run, recreated on resize |
| Uniform buffer | `FillDevice` | Whole run, `64 * 4096` bytes |
| Bind group layout, pipeline | `FillDevice` | Whole run |
| Point buffer, index buffer, bind group | `FillResources` (per artist) | Artist lifetime, grown by doubling with a minimum of 256 bytes |
| `Earcut` scratch | Caller | Reused across calls |

Buffers grow by doubling and are never shrunk. A buffer recreation bumps `buffer_generation` and clears the corresponding resident revision, which forces a rewrite on the next prepare.

## 7. Error and fallback strategy

Every rejection is a typed `FillError` raised **before** any GPU state exists. The driver records the variant name and message in `correctness.json` and marks the scene `PASS` with expectation `rejects`.

Fallback rules:

- A band with a NaN sample splits into runs rather than rejecting; the runs are drawn as separate rings.
- A band with a crossing splits at the crossing sample when the caller allows it; otherwise `BandCrossing`.
- A ring that fails the precision budget is rejected, never silently downgraded to `f32` in data space. The local encoding keeps `f32` error inside `0.05` px.
- A buffer that would exceed the adapter's storage binding limit is rejected with the required and limit bytes.

No path silently drops geometry. The one place the comparator could hide an error is transparent-vs-transparent pixel differences, and that is handled explicitly: `differs` returns false when both pixels are below the coverage threshold.

## 8. What the reference is, and what it is not

Agg is invoked as a subprocess with display-space points, so both renderers share one coordinate mapping. It is the external reference for area, position and interior colour. It is **not** a byte-equality target: Agg computes exact area coverage while MSAA4 keeps four samples per pixel, so boundary pixels differ by construction and are reported as a separate metric that never fails a scene on its own.

The remaining boundary difference is a measured 0.5% area gap on band scenes and 164 edge pixels on `convex-32`, all of which are candidate alpha exactly `128` against reference alpha in `129..200`. That is the MSAA4 half-coverage rule meeting Agg's continuous coverage, and it is reported rather than tuned away.
