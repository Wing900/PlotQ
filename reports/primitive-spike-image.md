# Image Primitive Spike: C (rework round 2)

2026-11-16. Base commit `170cc75eaecfbcc238cf1add50ee244884b0cd3c`.
Crate: `experiments/primitive-spikes/image`. Run root:
`output/2026-11-16-primitive-spike-image`. Source fingerprint: `65d13da121ce0c6cfe01e97b11864478b82c6f3172e156a26b268c19dc3a8953`.

This round answers `reports/2026-11-16-fill-image-review.md`. Three P1
defects were real and are fixed. A fourth finding reversed itself: the
previous round said bilinear could not reproduce Agg at all, and the
measured answer is that it reproduces Agg on every opaque pixel at this
geometry. That correction is section 2, and bilinear still stays
experimental for the narrower reasons given there. Nothing here is marked
PRODUCT: the review's verdict stands and this handoff is for re-review.

## 1. What changed and why

### 1.1 CPU RGBA arm kept stale colours on a style change (review P1)

`prepare` rewrote only the LUT when `style_dirty`. The `Rgba8Cpu` texture
holds *mapped* RGBA, and the shader's DIRECT branch never reads the LUT, so
after a norm or colormap change I0 kept rendering the old colours while I1
moved. The two arms stopped computing the same function, which is exactly
what an A/B is supposed to detect.

Fix: `cpu_remap = path == Rgba8Cpu && style_dirty && !rebuilt` forces a
full-texture repack, reported as `PrepReport.remapped`. The arm is now a
pure function of `(data, norm, LUT)`.

**Retracted claim:** "both arms upload zero matrix bytes and are equivalent
on style". The LUT arm moves zero matrix bytes on a restyle; the pre-mapped
arm must repack its whole texture. The arms have different invalidation keys
and the report now says so.

### 1.2 Under/over decided after integer truncation (review P1)

`quantize` truncated first and tested negatives afterwards, so `t = -0.01`
with `bins = 8` produced `-0.08 -> truncate -> 0` and landed in bin 0.
matplotlib `colors.py:829` computes `mask_under = xa < 0` **before** the
cast. CPU `scale1` additionally skipped the clip for infinities while the
GPU clamped them.

Measured on the locked 3.11.2 baseline to settle the argument rather than
reason about it: `t = -0.01` maps to `[255, 0, 255, 255]`, the under
sentinel. The previous test asserted bin 0 and was wrong.

Fix: `mask_under`/`mask_over` are computed on the pre-truncation `xa`; the
WGSL decides with float comparisons before any `i32` cast, so an infinity
cannot be poisoned by the cast; `scale1` always clamps, so `np.clip` folds
`+Inf`/`-Inf` on both arms. Tests now assert both sides of every interior bin
edge, small negatives, and `+-Inf` with and without clip.

### 1.3 Bilinear had no correct reference, and quad addressing assumed fullscreen

Two defects, both real, found by building the references the review asked
for.

`data_scale` was derived from full NDC `[-1, 1]` and never inverted
`quad_ndc`, so a sub-rectangle quad sampled the wrong image range. Fixed with
the derivation now written at `pipeline.rs::build_params`:

```
s      = (ndc - x0) / (x1 - x0)           in [0, 1] across the quad
corner = s * cols                        nearest form, floor() picks the texel
centre = (s * cols - cols / P) ...       lerp form, see below
```

The second defect was subtler and only visible against a real bilinear
reference: the lerp modes sampled in corner space while texel centres sit at
half-integers, and the partial-quad inset was twice too large. A lerp sample
must land at `(px + 0.5) * cols / P - 0.5`; the shader was landing at
`px * cols / P`. Every bilinear pixel was half a texel off, which reads as a
full-step colour difference on this fixture. The inset is now per-mode
(`half` for nearest/direct, `0.5` for lerp) and
`lerp_modes_sample_at_texel_centres_nearest_at_corners` pins both coordinates
for every pixel of a 64x32 target.

New independent references:

- `render_reference_scalar_bilinear`: interpolate the scalar field, then
  quantize (`interpolation_stage='data'` semantics).
- `render_reference_rgba_bilinear`: map, then interpolate in premultiplied
  RGBA (`interpolation_stage='rgba'` semantics).
- `render_reference_rgba8_user`: nearest pick plus one alpha multiply, for the
  caller-supplied RGBA8 contract.

### 1.4 Baseline version

Agg now renders through `locked .venv-baseline (task-required 3.11.2)`
(matplotlib **3.11.2**, python 3.12.1), the
same version whose source was verified. The earlier report's "runtime
3.10.8, semantics verified against 3.11.2" is retracted: source verification
is not a substitute for running the locked version.

## 2. Bilinear versus Agg: the correction

The previous round reported that Agg's rgba stage is an area-weighted
resampler that no four-tap bilinear can reproduce, and marked bilinear
experimental on that basis. That explanation was wrong. Re-measuring with
the fixed mapping and split comparison buckets gives a different and much
simpler picture.

At this geometry (8x16 -> 64x32, a 4x2 magnification) the locked baseline
does two different things depending on the stage:

- `stage='data'`: collapses to the discrete LUT: 8x16->64x32 bilinear 'data' yields 9 distinct colours, the same 8 bins plus the bad sentinel.
- `stage='rgba'`: real interpolation of mapped RGBA: 367 distinct colours on the same fixture.

Comparing each mode against an independent texel-centre CPU reference:

| Mode | Opaque pixels | Mismatches | Translucent mismatches |
|---|---|---|---|
| nearest (upper) | 2016 | 0 | 0 |
| scalarbilinear (upper) | 1952 | 0 | 0 |
| rgabilinear (upper) | 1952 | 0 | 96 |
| nearest (lower) | 2016 | 0 | 0 |
| scalarbilinear (lower) | 1952 | 0 | 0 |
| rgabilinear (lower) | 1952 | 0 | 96 |

**Every opaque pixel matches in all three modes, at both origins.** The
only divergence is 96 translucent pixels in the rgba rows, and it is a
compositing artifact rather than a filtering difference: Agg writes an
opaque PNG composited over the figure facecolor, so a translucent pixel's
RGB is a blend with white, while the candidate emits straight premultiplied
RGBA. Verified directly: computing the expected `rgb * a + white * (1 - a)`
composite reduces that bucket's worst difference from 224 to 63, and the
residual comes from the alpha ramp crossing 0 inside the NaN neighbourhood.

So the previous "impossible by construction" claim is retracted. What is
actually true is narrower, and it is why bilinear stays experimental:

- At integer magnification the data stage collapses to the discrete LUT, so
  a data-stage bilinear match here cannot validate any interpolation rule.
  Any implementation picking the enclosing texel scores the same.
- The rgba-stage match is real and does validate the texel-centre rule at
  this geometry, but one 4x2 case does not establish behaviour under
  non-integer scaling, which is where a filter rule actually differs.
- A product mode needs a stated filter rule and validation across
  downscaling and non-integer ratios. That work is not done here.

The gate model keeps the three meanings apart:

```rust
enum GateKind { Hard, Review, Experimental }
```

`15` hard rows (supported contract), `4` review rows
(negative controls), `2` experimental rows. `semantic_failures`
covers hard rows only; experimental rows are neither passes nor failures,
and `comparison_status` cannot be PASS while a hard row fails.

## 3. Support matrix

| Dimension | Supported | Experimental / rejected (typed) |
|---|---|---|
| Grid | regular `rows x cols`, row-major | non-rectilinear (pcolormesh) rejected |
| Element | `f32` scalar; `u8` premultiplied RGBA8 supplied by the caller | `f64` element width rejected; `f64` extent anchors are a separate axis |
| Interp | `Nearest`, validated against Agg at integer AND non-integer ratios | `ScalarBilinearPreCmap`, `RgbaBilinearPostCmap` **experimental** on the scalar path; on either RGBA-resident path they are rejected (`UnsupportedPathInterp`) instead of silently rendering nearest |
| Origin | `Upper`, `Lower` | n/a |
| Extent | any `[l, r, b, t]`, including reversed axes | n/a |
| Norm | `vmin`, `vmax`, `clip` (folds `+-Inf`), `vmin == vmax -> bin 0` | `vmin > vmax` -> `VminAboveVmax` |
| Missing | NaN -> bad bin (transparent); `+Inf`/`-Inf` -> over/under | separate mask channel rejected |
| Alpha | scalar in `[0, 1]`, premultiplied exactly once | outside `[0, 1]` rejected |
| LUT | `(bins + 3)` rows, 1 texel wide, encoded premultiplied | bin count outside range rejected |
| Input kinds | scalar+norm+LUT; caller RGBA8 bytes | wrong-length RGBA8 -> `Rgba8LengthMismatch`; scalar on the RGBA8 path -> `ScalarInputForRgba8Path`; zero-sized dims -> `EmptyData` on BOTH paths; `rows*cols*4` overflow -> `PayloadSizeOverflow` |

Validation is shared: `validate_layout` runs for both entry points, so a
second entry point cannot drop a check the first one has. That was a real
defect, not a hypothetical: `validate_rgba8` used to check only norm, alpha
and length, so `dims = (0, 0)` with `pixels = []` passed and reached
texture creation.

Nearest sampling is a texel-CENTRE rule derived from the locked sources:
`agg_span_image_filter.h` initialises the filter offset to 0.5,
`accurate_interpolator_affine_nn::coordinates()` truncates with `int()`, and
`image.py::_resample` documents that truncation picks the right pixel on an
exact edge and flips data plus transform so the left pixel wins for
`interpolation='nearest'`. Composing those gives
`ceil((p + 0.5) * src / dst) - 1`, measured on 13 ratios and compared
against Agg's own render byte-for-byte.

Quantization contract, frozen against 3.11.2 `colors.py`:
`xa = t * N`; `xa == N -> N - 1`; `mask_under = xa < 0`;
`mask_over = xa >= N`; both **before** the truncating cast; `mask_bad` for
masked-or-NaN applied last; lookup via `lut.take(..., mode='clip')`.

## 4. Two input contracts, deliberately separate

I0 (scalar data mapped to RGBA) does **not** cover "the user hands us an
RGBA8 image". They are different APIs with different invalidation keys:

| Contract | Entry point | Caller owns | Invalidated by |
|---|---|---|---|
| scalar + norm + LUT | `prepare(&[f32])` | numbers | `(data, norm, LUT)` |
| premultiplied RGBA8 | `prepare_rgba8(&[u8])` | final colours | `(pixels)` |

`DataPath::Rgba8User` has its own validation (exact `rows * cols * 4`
length), never consults the norm or LUT, and rejects scalar data on that
path instead of silently normalizing it. The device frame `i2-rgba8-user` is
a hard gate; `negative-rgba8-short-payload` proves a wrong length is rejected
rather than padded.

## 5. S1 correctness

`frames/frames.json`. Target 64x32, source 8x16, `field(8,16,42)` with
planted NaNs, `vmin=0`, `vmax=1`, frozen 8-bin ramp LUT with under/over/bad
sentinels.

| Frame | Gate | Result | Max diff | Violations |
|---|---|---|---|---|
| `i0-rgba8-cpu` | hard | PASS | 0 | 0 |
| `negative-yflip` | review | detected | 255 | 1952 |
| `i1-alpha-050` | hard | PASS | 1 | 0 |
| `negative-double-premultiply` | review | detected | 64 | 2016 |
| `i1-scalar-gpu` | hard | PASS | 0 | 0 |
| `negative-lut-off-by-one` | review | detected | 255 | 1504 |
| `i2-rgba8-user` | hard | PASS | 0 | 0 |
| `i2-rgba8-user-alpha-050` | hard | PASS | 1 | 0 |
| `negative-rgba8-short-payload` | review | detected | n/a | n/a |
| `i1-nearest-3to5` | hard | PASS | 0 | 0 |
| `i1-nearest-5to3` | hard | PASS | 0 | 0 |
| `i1-nearest-3to7` | hard | PASS | 0 | 0 |
| `i1-nearest-partial-quad-3to5` | hard | PASS | 0 | 0 |
| `i1-clip-off-gpu` | hard | PASS | 0 | 0 |
| `i1-clip-off-cpu` | hard | PASS | 0 | 0 |
| `i1-clip-on-gpu` | hard | PASS | 0 | 0 |
| `i1-clip-on-cpu` | hard | PASS | 0 | 0 |
| `i1-clip-cross-arm` | hard | PASS | 0 | 0 |
| `i1-origin-lower` | hard | PASS | 0 | 0 |
| `i1-scalar-bilinear` | experimental | recorded | 0 | 0 |
| `i1-rgba-bilinear` | experimental | recorded | 1 | 0 |

Hard gate: **0 semantic failures** across
`15` hard rows. Negative controls detected:
**4**.

The `i1-alpha-050` frame's single unit of difference is the u8 -> unorm ->
u8 round trip and sits inside the comparator's tolerance of 1.

### Experimental rows, recorded not gated

- `i1-scalar-bilinear`: `max_abs_diff=0`, `violations=0` against its own same-semantics reference.
- `i1-rgba-bilinear`: `max_abs_diff=1`, `violations=0` against its own same-semantics reference.

Both experimental rows agree with their same-semantics CPU reference to
within 1 unit, and section 2 shows they also match Agg on every opaque
pixel at this geometry. The gate stays experimental because one integer
4x2 case does not validate a filter rule under non-integer scaling and
downscaling, which is where rules actually diverge.

### Negative controls

- **Y flip** on an asymmetric field.
- **LUT off-by-one** as true re-indexing: each exact LUT row colour becomes
  the next row, top bin stepping into the `under` sentinel.
- **Double premultiply** moved to the `alpha = 0.5` frame. On opaque frames
  multiplying premultiplied RGB by alpha again is an identity, so the old
  control was vacuous.
- **Short RGBA8 payload**: the typed reject must fire.

## 6. Agg comparison

`agg/agg_comparison.json`, `nearest_pass = True`,
interpreter `locked .venv-baseline (3.11.2)`.

| Frame | Gated | Opaque px | Opaque mism | Opaque max | Translucent mism | Translucent max |
|---|---|---|---|---|---|---|
| `agg-upper-nearest.png` | True | 2016 | 0 | 0 | 0 | 0 |
| `agg-upper-scalarbilinear.png` | False | 1952 | 0 | 0 | 0 | 0 |
| `agg-upper-rgabilinear.png` | False | 1952 | 0 | 1 | 96 | 224 |
| `agg-lower-nearest.png` | True | 2016 | 0 | 0 | 0 | 0 |
| `agg-lower-scalarbilinear.png` | False | 1952 | 0 | 0 | 0 | 0 |
| `agg-lower-rgabilinear.png` | False | 1952 | 0 | 1 | 96 | 224 |

### Nearest at non-integer ratios: device against Agg itself

| Case | Mismatched pixels | Max abs diff | Pass |
|---|---|---|---|
| `device-vs-agg-nearest-3to5` | 0 | 0 | yes |
| `device-vs-agg-nearest-5to3` | 0 | 0 | yes |
| `device-vs-agg-nearest-3to7` | 0 | 0 | yes |

These compare the **device** output against Agg's own PNG at the same
geometry, so the sampling rule is adjudicated externally. A CPU
reference written from the same formula cannot prove compatibility with
Agg; this table can, and it is the comparison the review asked for.
The rule itself is recorded in `agg_note.json` two ways: the source
derivation (`measured.nearest_rule_source`) and the measured index
sequence for 13 ratios (`nearest_indices`), which
`reference::nearest_source_index` reproduces in a unit test.

Only the two nearest frames are gated. Bilinear rows are compared against
their own same-semantics CPU reference with `gated: false` and `pass: null`,
so a mismatch cannot masquerade as a pass and a match cannot masquerade as
support. `pass: null` is the serialized form of "no claim made",
deliberately distinct from `false`.

Fully transparent reference texels are counted separately as
`transparent_bad_pixels`: the candidate draws nothing and Agg shows its
figure facecolor, so comparing them carries no information. They are never
silently counted as matches.

## 7. S2 lifecycle

`frames/lifecycle.json`, every event carrying its own pass flag.

| Step | Measured | Pass |
|---|---|---|
| `initial` | `rebuilt=True`, `textures_created=2` | n/a |
| `view-only` | `matrix_bytes=0`, `textures_created=0`, `write_texture_calls=0` | yes |
| `style-only` | `lut_rebuilt=True`, `textures_created=1`, `matrix_bytes=0` (LUT arm) | yes |
| `dirty-rect` | `matrix_bytes=36` = `expected_bytes=36` | yes |
| `dirty-overlap-merged` | `regions=1`, `matrix_bytes=256` | yes |
| `resize-rebuild` | generation 4 -> 5, `rebuilt=True` | n/a |
| `staging-arm` | `buffer_copy_calls=1`, `staging_bytes=2048`, `write_texture_calls=0` | n/a |
| `in-flight` | `regions` a=1, b=1 | n/a |
| `staging-abandoned` | `staging_arm=True`, `staging_pending=True` | n/a |
| `abort-retry` | `retried=True`, `regions=1`, `matrix_bytes=512` | yes |
| `staging-committed` | `retried=False`, `staging_pending=False` | yes |
| `abort-retry-pixels` | `max_abs_diff=0`, `violations=0` | yes |
| `delete-reuse` | `rebuilt=True`, generation 8 -> 9, `pixels_match=True` | yes |
| `cpu-style-remap` | `remapped=True`, `matrix_bytes=512`, `cycle_identical=True`, `cross_arm_match=True` | yes |
| `scalar-style-zero-matrix` | `matrix_bytes=0`, `lut_uploaded=True` | yes |

### Abort/retry is now tested rather than assumed

A staging prepare writes into a caller-owned encoder. If that encoder is
dropped without submitting, the `copy_buffer_to_texture` calls never execute
and the texture still holds the previous frame. The preparer therefore
carries `staging_uncommitted`: `commit_staging()` after a successful submit,
`abort_staging()` when the frame is discarded, and the next prepare re-uploads
everything (`PrepReport.retried`). The three lifecycle steps prove all three
outcomes, and `abort-retry-pixels` proves the recovered frame is byte
identical to the pre-abort baseline rather than half-written.

### Pre-submit vs post-submit resource state

`prepare` still swaps the resident and clears `first_prepare`/`style_dirty`
immediately; there is no product submit transaction in the spike. The
commit/abort pair above is the spike's own mechanism and settles nothing
about the product's: it is **not** a claim that the product
Pending -> Submit/Commit -> Retirement loop exists, and the spike's
abort policy is not evidence for the product's.

## 8. S3 performance

`bench/benchmark_summary.json`. 5 rounds,
30 samples per arm per round,
20 warmup, GPU exclusive under
`tmp/primitive-spikes/gpu.lock`, Intel(R) Iris(R) Xe Graphics (Dx12).

Timing scope, verbatim from the summary: cpu_ns covers prepare (normalize/colormap/dirty planning/pack) plus encode; GPU completion time is excluded from these numbers.

### Data-path CPU work (p50, ms)

| Size | 1% base | cand | 10% base | cand | full base | cand | full ratio |
|---|---|---|---|---|---|---|---|
| 256x256 | 0.149 | 0.215 | 0.235 | 0.177 | 1.095 | 0.297 | 3.69x |
| 1024x1024 | 0.401 | 0.183 | 1.591 | 0.370 | 15.802 | 2.395 | 6.60x |
| 4096x4096 | 2.914 | 0.769 | 23.442 | 4.804 | 250.071 | 43.648 | 5.73x |

The gain grows with updated area, which is the expected shape: I0's cost is
proportional to updated texels because every one runs the colormap on the
CPU, while I1's cost is a memcpy of raw bits. At 1% dirty on 256^2 the arms
are indistinguishable, and the spike does not claim a win there.

**Scope, stated plainly:** the 4096^2 full-update figure is CPU prepare plus
encode, with GPU completion excluded. It is a directional result about CPU
work, and it is not a whole-frame speedup.

### Static / view / style (p50, ms)

| Size | static base | cand | view base | cand | style base | cand |
|---|---|---|---|---|---|---|
| 256x256 | 0.099 | 0.089 | 0.094 | 0.080 | 1.174 | 0.141 |
| 1024x1024 | 0.122 | 0.081 | 0.096 | 0.095 | 15.188 | 0.157 |
| 4096x4096 | 0.169 | 0.094 | 0.124 | 0.085 | 245.032 | 0.179 |

The scalar arm moves zero matrix bytes on all three workloads. The CPU arm
now repacks on the style workload, which is the fix from section 1.1 showing
up in the numbers: a style change on the pre-mapped arm is real work, not a
LUT swap.

### Challenge budget: LUT/norm prepare <= 0.1 ms, still missed

Style p50 at 4096^2 is **0.179 ms** (baseline
245.032 ms). The budget is missed. What the spike can defend is the
narrower claim: on the LUT arm a same-bin-count restyle moves zero matrix
bytes, so no pixel data crosses the bus. The remaining cost is prepare-time
bookkeeping (params build, dirty planning, counter plumbing).

This is reported as a miss.

### Row padding

- Width 16, 4 B/texel: a packed row is 64 B; the staging arm pads to 256 B,
  staging 2048 B for 512 B of payload (4x, `staging-arm` lifecycle event).
- Width 4096, 4 B/texel: a row is 16384 B, already a multiple of 256, so
  staging and queue arms move identical bytes and padding costs nothing.

A product texture upload must pick the arm by width or accept the padding.

### I2: per-rect versus merged

`dirty-multi` with 8 scattered rects: merged holds `regions = 1` where
per-rect issues 8 writes. The win is call count and signal clarity, not wall
time, at these rect sizes.

## 9. Visualization

Under `output/2026-11-16-primitive-spike-image/images/`:

- `mosaic-correctness.png`: gated rows only (nearest upper/lower, user
  RGBA8 input), the CPU reference, Agg, and the three diff panels. Bilinear
  appears as an annotation carrying its three measured facts; no bilinear
  image is drawn as a match.
- `bench-p50-p95.png`: per-size bars, solid p50 with a translucent band to
  p95, log scale.
- `upload-bytes.png`: measured 4096^2 write bytes against the 4 B/texel
  theoretical payload per dirty pattern.

## 10. Ownership and ABI

The candidate never creates a device, queue or surface, never submits work,
and never waits. The driver owns the GPU lock, the offscreen target, readback,
PNG writes, the Agg subprocess (outside the lock) and the comparator.
`prepare` borrows the encoder only to stage bytes; `encode_image` adds exactly
one `draw(0..6)` to a pass it is handed.

The upload boundary is `UploadAdapter` with two arms (`queue`, `staging`) and
real counters. It is explicitly not the product Upload Collector; see
`tmp/primitive-spikes/c/integration-needs.md` for the `TextureOperation`
extension, the open texture-abort policy question, and the two input
contracts.

## 11. Bugs this round found on device or by the new references

1. Under/over decided after truncation: small negatives landed in bin 0.
2. CPU arm kept stale colours across a style change.
3. Sub-rect quad sampled the wrong slice (`data_scale` assumed fullscreen).
4. Lerp modes sampled in corner space: every bilinear pixel half a texel off.
5. `stage='data'` at magnification >= 3 collapses to nearest, so the mode
   cannot be validated at this geometry at all.
6. Nearest sampled CORNERS, not pixel centres. The rules coincide at
   integer magnification, which is why the 4x2 frames passed; at 3->5,
   5->3 and 3->7 the old rule picked a different texel on every boundary
   pixel. Found by reading the locked Agg sources, then measured.
7. `validate_rgba8` skipped the zero-dimension check the scalar path had,
   so `dims = (0, 0), pixels = []` reached texture creation.

Defects 3, 4 and 6 were invisible to the previous suite: bilinear was only
compared against a nearest reference, and nearest was only compared against
a reference that shared its own formula. That is the concrete argument for
independent references and for an external oracle, and against gating a
mode on a comparison that cannot adjudicate it.

## 12. Limitations (each one open, not softened)

- `f64` **scalar data** is rejected. `f64` **image anchors** are a different
  axis: extent arithmetic is already f64, and rejecting f64 scalars says
  nothing about coordinate precision under large extents.
- Bilinear modes are experimental. They match Agg on every opaque pixel at
  this 4x2 geometry, but Agg's data stage collapses to the discrete LUT at
  integer magnification, so that match validates little, and the
  non-integer scaling and downscaling cases that would separate one filter
  rule from another are still unmeasured for bilinear.
- Nearest is the opposite case and is now measured: at 3->5, 5->3 and 3->7
  the DEVICE output is byte-identical to Agg's own render, and a partial
  quad at the same ratio matches Agg's crop. Bilinear has no equivalent
  external comparison, which is precisely the gap between the two modes.
- Bilinear on either RGBA-resident path is a typed reject, not a silent
  nearest fallback. Accepting it would have rendered nearest while
  reporting success.
- One image per frame; no batching, atlas, mipmaps or virtual texturing.
- `FLOAT32_FILTERABLE` is probed and printed; the scalar path uses
  `textureLoad` four-tap lerp, so no arm depends on filtered float sampling.
- LUT semantics assume one mutable colormap per resident image.
- The style prepare budget is missed.
- No product submit transaction: `prepare` publishes immediately.
- `DataPath::Rgba8Cpu` and `DataPath::Rgba8User` do not yet share a cache key
  story for a product-level resident.

## 13. Verdict

The three P1 correctness defects are fixed and each fix is pinned by
evidence that could have failed: pre-truncation bin decisions against
measured 3.11.2 output, an A->B->A style cycle that must be byte identical,
and two independent bilinear references that caught a half-texel sampling
bug the old suite could not see. Nearest sampling is now validated against
Agg itself at non-integer ratios, and the RGBA8 input contract, abort/retry,
delete/reuse and the pre/post-submit distinction have device evidence
instead of prose.

What this handoff does **not** claim: bilinear as a supported mode (it
matches Agg at this one geometry, which is too little to validate a filter
rule), arm equivalence on style (retracted: the arms have different
invalidation keys), or a whole-frame speedup (the 4096^2 number is CPU
prepare plus encode with GPU completion excluded). The style prepare budget
remains missed.

Next step is re-review. Integration work before product remains a texture
operation on the upload collector, device-scoped resident generation identity,
and an LUT lifetime independent of the data texture.
