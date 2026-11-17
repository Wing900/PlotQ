# Primitive Spike: Marker Collection Instancing / SDF

Role B of the three-way primitive spike. Base commit
`170cc75eaecfbcc238cf1add50ee244884b0cd3c`. Run directory
`output/marker-handoff`. Evidence companions: `tmp/primitive-spikes/b/algorithm-sources.md`
(S0) and `tmp/primitive-spikes/b/source-review.md` (S0b).

## 1. Capability slice

One Collection stores many points. Circle, square and triangle markers draw in
batches. Position is per point; Style is uniform per Collection or per point. A
View-only change scans zero points and uploads zero point bytes.

Round one supports exactly three shapes. An arbitrary Matplotlib `Path` marker
is a typed reject (`MarkerError::UnsupportedShape`).

## 2. S0: algorithm sources

| source | version | licence | what was taken |
|---|---|---|---|
| Rougier, "Antialiased 2D Grid, Marker, and Arrow Shaders", JCGT 3(4) 2014 | paper text | paper code licence unstated; Listing 22 (ellipse) is CC BY-NC-SA 3.0 and excluded | signed-distance convention (negative inside), per-shape distance functions, coverage profile |
| VisPy `vispy/visuals/markers.py` | v0.14.4 | BSD-3-Clause | `t = max(0.5*v_edgewidth - u_antialias, 0)`, edge feather |
| deck.gl `scatterplot-layer` | 10.0.0-alpha.1, `gitHead 13ace64` | MIT | `SMOOTH_EDGE_RADIUS 0.5` |
| Matplotlib | tag `v3.11.2`, HEAD `d3ca9172` | PSF-based | `_CollectionWithSizes.set_sizes` scale `sqrt(s)*dpi/72`, `markers.py` shape paths, `_iter_collection` draw order |

`sqrt(s) * dpi / 72` is the single scale entry point. Per-shape geometry, all in
units of `k = sqrt(s)*dpi/72`:

| shape | path (Matplotlib) | half-extent | area |
|---|---|---|---|
| circle | unit circle × 0.5 | `k/2` | `pi/4 k²` |
| square | `(0,0)..(1,1)` with a `-0.5` translate | `k/2` | `k²` |
| triangle `^` | `(0,0.5), (-0.5,-0.5), (0.5,-0.5)` | `k/2` both axes | `k²/2` |

The triangle is equilateral in *height only*: apex `+k/2`, base `-k/2`. An
earlier draft used a 1.5×-tall triangle, which over-covered by 3.18×.

## 3. S1: three arms

| arm | geometry | instance source | one draw per |
|---|---|---|---|
| M0 mesh | per-shape triangle mesh, indexed | storage pull | shape run |
| M1 SDF | 4-vertex quad, fragment SDF | storage pull | Collection |
| M2 vertex-buffer | same quad and shader | vertex attributes | Collection |
| M2 storage | same quad and shader | storage pull | Collection |

M1 and M2 share one shader body; `marker.wgsl` and `marker_vertex.wgsl` differ
only in where the instance record comes from, so the comparison isolates the
read path.

### 3.1 Arm agreement (circle scene, one marker)

| metric | M0 | M1 |
|---|---|---|
| triangles | 23 | 2 |
| vertex invocations | 24 | 4 |
| bounding-box waste | 0.28 | 1.72 |

M0 wins on rasterised area and loses on vertex work. M1 vs M2-vertex-buffer and
M1 vs M2-storage both render **identical** images.

### 3.2 Coverage and MSAA4

Continuous SDF coverage is compared against Agg's area coverage on MSAA4
`Rgba8Unorm` with a single-sample resolve. Alpha is multiplied into the encoded
colour exactly once, and the export divides by alpha exactly once
(`demultiply` clamps a channel to alpha before dividing). No Stroke Rank Depth
dedup runs inside one Collection: all markers of a Collection share one rank
and one depth value.

## 4. S2: correctness

Twelve scenes, all PASS, all compared against a Matplotlib Agg reference.

| scene | candidate covered | reference covered | interior mismatch | boundary mismatch |
|---|---|---|---|---|
| circle | 1372 | 1364 | 0.0000 | 0.0284 |
| square | 1764 | 1764 | 0.0000 | 0.0000 |
| triangle | 882 | 882 | 0.0000 | 0.0228 |
| outlined | 1508 | 1489 | 0.0012 | 0.0658 |
| subpixel | 0 | 0 | 0.0000 | 0.0000 |
| tiny | 4 | 4 | 0.0000 | 0.0000 |
| huge | 31428 | 31396 | 0.0000 | 0.1261 |
| large-offset | 0 | 0 | 0.0000 | 0.0000 |
| negative-size | 0 | 0 | typed reject | — |
| non-finite | 0 | 0 | typed reject | — |
| overlap | 10052 | 10064 | 0.0003 | 0.0328 |
| interleaved | 9800 | 9800 | 0.0000 | 0.0000 |

Every interior mismatch is at or below 0.12%. The remaining boundary
difference is the AA convention: Agg's cached square bitmap snaps axis-aligned
edges to full coverage, while its circle and slanted edges feather over one
pixel. The shader reproduces both rules per shape.

### 4.1 Negative controls

Eight controls fire: seven geometric (marker scale doubled) and one
transparency (the two translucent markers drawn in the opposite order, which
changes the overlap colour while leaving the covered area alone). A comparison
that passed a corrupted frame would be worthless evidence, so the count is the
proof the comparator is not blind.

### 4.2 Typed rejects

| input | rule |
|---|---|
| marker other than `o`, `s`, `^`, or a `Path` | `UnsupportedShape` |
| `s < 0`, NaN, Inf | `InvalidSize` |
| position NaN or Inf | `NonFinitePosition` |
| alpha outside `[0,1]`, non-finite channel | `InvalidStyle` |
| local coordinate above the `f32` budget | `PrecisionBudget` |
| point count above the storage limit | `LimitExceeded` |

The precision guard is `max_local * 2^-24` against a 0.01 px budget, and
`sqrt(s)*dpi/72` gets its own `size_px * 2^-24` guard.

## 5. S2: lifecycle

| trace | result |
|---|---|
| grow 1k → hold → shrink 100 → regrow 2k | capacity 65536 → 131072, one buffer creation per growth, zero upload on hold and shrink |
| A → B → A | third image identical to the first |
| reorder | exchanging the two Collections' ranks changes the overlap colour |
| multi-clip | two Collections with disjoint scissor rectangles in one pass |
| resize 400² → 200² → 400² | attachments recreated, device, queue and pipelines kept |
| abort / retry | a retried prepare with unchanged revisions uploads zero bytes |
| cold rebuild | a fresh device renders the scene identically |

Slot reuse is present: a later step that fits the resident capacity keeps the
buffer and only advances the uniform slot.

## 6. S3: benchmark

Four counts × two layouts × two sizes = 16 configurations. Four workload
groups: `static`, `view`, `style`, `data`. Five rounds × 30 samples per arm per
round, 20 warmup frames. GPU exclusive (the run holds
`tmp/primitive-spikes/gpu.lock`).

### 6.1 Pooled timings (ns, all 16 configurations pooled)

| group | baseline p50 | baseline p95 | candidate p50 | candidate p95 |
|---|---|---|---|---|
| static | 70800 | 20047700 | 70900 | 20076700 |
| view | 165500 | 322900 | 163700 | 321300 |
| style | 18774000 | 151445800 | 18891500 | 151047300 |
| data | 19890600 | 167843200 | 20040200 | 169184100 |

### 6.2 Prepare cost by group (candidate, p50)

| points | static | view | style | data |
|---|---|---|---|---|
| 1k | 93 µs | 0.2–0.4 µs | 0.1 ms | 0.09–0.15 ms |
| 10k | 0.3–0.6 ms | 0.4–1.1 µs | 0.3–0.6 ms | 0.28–0.63 ms |
| 100k | 2.3–4.5 ms | 1.2–1.5 µs | 2.3–4.5 ms | 2.4–4.9 ms |
| 1M | 19–45 ms | 1.5–2.2 µs | 19–45 ms | 19.7–45.3 ms |

### 6.3 Challenge budget

1M-point View Prepare ≤ 0.2 ms with zero point upload: **met**. Measured
1.5–2.2 µs with `view_zero_instance_upload` true on all four 1M
configurations. The anchor is chosen once at build time and cached on the
Collection, so a View-only frame traverses zero points.

### 6.4 Upload bytes

| group | instance bytes | uniform bytes |
|---|---|---|
| static | 0 | 0 |
| view | 0 | 0 (uniform unchanged) |
| style | 64 B × points | 0 |
| data | 64 B × points | 0 |

Position-only and Color-only uploads are counted separately
(`candidate_position_upload_bytes`, `candidate_color_upload_bytes`).

## 7. Limitations

- **The Agg reference comes from Matplotlib 3.10.8**, not the pinned 3.11.2.
  The 3.11.2 checkout at `matplotlib/` is not importable (no `_version.py`,
  missing `_c_internal_utils`). `run.json` records the actual version. The
  formulas quoted in S0 come from the 3.11.2 source.
- **A per-point colour change rewrites full 64-byte descriptors.** The
  capability slice asks for a colour-only upload; this ABI cannot do it
  cheaply, because a 16-byte write at stride 64 needs one `write_buffer` per
  point, which is worse than one full rewrite. The four-stream design in
  `streams.rs` is the intended product shape and is implemented and unit
  tested, but the benchmark exercises the descriptor path. This is the one
  capability-slice item not met by the measured design.
- **No GPU timestamps.** The spike requests no `TIMESTAMP_QUERY` feature, so
  completion is a CPU wait endpoint, not a GPU duration.
- **The 1M runs fit the Intel Iris Xe storage limit**, so no capacity rejection
  was exercised. `capacity_limited` is false on every configuration.
- **Boundary mismatch up to 12.6% on the huge scene** is the AA convention
  described in 4.2, not a coverage error; interior mismatch is 0.
- **M0 draws fill only.** The mesh arm does not implement stroke layering.

## 8. Integration

The candidate modules map onto `render/primitives/marker/` with the same split
as the stroke route: `request`, `shape`, `precision`, `streams`, `resources`,
`pipeline`, `encode`, plus three WGSL files. 3418 lines including doc comments
and unit tests.

`UploadSource::InstanceDescriptors` already exists in the product, so the
integration patch adds no new upload kind. The patch is
`tmp/primitive-spikes/b/integration.patch`; the needs note is
`tmp/primitive-spikes/b/integration-needs.md`.

One product rule must match: `min_uniform_buffer_offset_alignment` is 256 on
this adapter, so each Collection needs its own aligned uniform slot rather than
a packed 64-byte one.

## 9. Reproduce

```text
cargo fmt
cargo check --release
cargo clippy --release --all-targets
cargo test --release
cargo run --release -- output/<run>
python tools/gx-spike-audit/audit.py --task marker --manifest output/<run>/handoff.json
```
