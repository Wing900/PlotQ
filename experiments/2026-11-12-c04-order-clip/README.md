# C04 order + clip cross-module preparation

Status: **executed; both comparisons REVIEW_REQUIRED**. This directory contains
the statically checked scene inputs, the four image entry points and the two
runs recorded on 2026-11-12. The current opaque run
(`output/2026-11-12/203553-c04-order-clip-final`) produced 10 reference
images, 11 negative controls and 10 candidate images; the current composite run
(`output/2026-11-12/203553-c04-composite-final`) produced 7 reference images,
3 negative controls and 7 candidate images. Both comparisons report
`hard_failures: []` and `thresholds: null`; neither is a PASS and no threshold
or baseline is approved.

The paired performance entry ran once: `output/2026-11-12/210628-c04-composite-paired`
holds 5 alternating rounds for each of `composite-alpha` and `composite-geometry`
at the `update_and_draw_to_render_target_completion` endpoint with zero pixel
readback on both sides. That run is retained as a **historical measurement with
asymmetric update actions** and is not a fair speedup: Agg replaced data/path for
every artist on the alpha workload while PlotQ committed only geometry changes.
Both entries now derive a change mask from the frozen workload and record
per-frame update counts; the runner rejects any asymmetry. Re-measurement awaits
explicit authorization. See `reports/2026-11-12-c04-performance.md`. No
performance threshold, baseline or memory budget is approved.

The first pair of runs (`195949-c04-order-clip-run4`, `200124-c04-composite-run5`)
is kept as history. Those images were rendered with `lines.scale_dashes=False`,
which disabled the official line-width scaling on the reference side; every dash
frame in them is superseded. The current runs use the official default and
record `dash_units` in the reference identity. The worst dash frame moved from
MAE 2.7546 to 0.0990.

## Layout

Two layers live here. The first records GC and derived clip rectangles; the
second produces real pixels on both sides from one neutral input.

| Path | Role |
| --- | --- |
| `Cargo.toml` | Standalone package named `plotq-core` so the spec's `use plotq_core::...` resolves. Not a workspace member. |
| `src/lib.rs` | Includes `src-core/plotq-core/src/draw/mod.rs` by `#[path]`, so the spec compiles against the real `draw::{order,frame,clip}` declarations. |
| `scenes/order-clip-scenes.json` | Neutral inputs for the logical layer: slot/kind/zorder/insertion/style/points/clip, expected order, expected action per slot, ROI and blank invariants, typed-error paths. |
| `reference/agg_clip_reference.py` | Earlier official entry. Records the exact `gc.cliprect` Matplotlib hands to `RendererAgg::set_clipbox` and derives the integer box. Writes no image, and is **not** pixel verification. |
| `scenes/image-scenes.json` | Neutral inputs for the image layer. 10 scenes, 10 image frames, 1 logical scene. Owns canvas, DPI, colours, widths, cap/join, background, clips, ROIs and negative controls. |
| `reference/check_scenes.py` | Static checker for both scene files. Recomputes draw order and scissor per slot, validates ROI bounds and control sensitivity. Accepts `image-scenes.json` and `composite-scenes.json`. No product import, no image. |
| `scenes/composite-scenes.json` | Neutral inputs for the transparent composite layer. 5 scenes, 7 image frames. Same schema shape plus per-artist `alpha`; negative controls `duplicate_blend`, `insertion_order_painted`, `missing_clear`. |
| `reference/agg_image_reference.py` | Official Matplotlib 3.11.2 / Agg PNG entry. Consumes `image-scenes.json` independently of the driver. |
| `gx-driver/` | Standalone Rust package with three binaries: `c04-order-clip-driver` drives `OffscreenRenderer::draw_frame_ordered`, `c04-composite-driver` drives `draw_frame_composite` + `export_composite_scene` and writes `candidate/state-checks.json`, `c04-composite-paired` is the release-only timing candidate. |
| `scenes/timing-alpha.json`, `scenes/timing-geometry.json` | Frozen paired-benchmark inputs: 5 artists, 640x480 MSAA4, 5 warmup + 40 measured frames; frames alternate between the two declared states and each side derives its change mask before timing. |
| `benchmark/make_timing_inputs.py` | Generates the two frozen inputs; an existing file is verified, never rewritten. |
| `benchmark/run_paired.py` | Alternating 5-round paired runner and statistics; refuses to overwrite, enforces zero readback, candidate identity, and identical change masks plus per-frame data/path/alpha update counts. |
| `reference/paired_agg_composite.py` | Agg side of the paired benchmark. Imports `build_artist` from `agg_image_reference.py` and stops at `canvas.draw()`. |
| `compare/compare_c04_images.py` | Comparison entry. Writes diff images, whole-image and per-ROI metrics, and the negative-control sensitivity report. |

The spec file itself lives at `tests/unit/c04_order_clip.rs` because it ships
with the product tests. It is registered as `c04_order_clip_contract` in
`src-core/plotq-core/Cargo.toml`.

## The image layer

`scenes/image-scenes.json` is the single source of truth. Both entries read it
and neither derives geometry from the other.

- **Units.** Artist points and clip rectangles are display pixels, origin
  bottom-left, `+y` up, matching `Artist.get_transform()` output. The frame is
  physical pixels, origin top-left, `+y` down. Every expected scissor is
  `[x, y, width, height]`, half-open.
- **Line width.** Points on both sides. PlotQ computes `pt / 72 * dpi`; Matplotlib
  applies the same convention. Dash pattern and offset are also points on both
  sides: `lines.scale_dashes=True` (the official default) multiplies them by the
  line width, then the backend converts with `dpi / 72`. PlotQ's
  `LineDash::scale` applies those same two steps, so the two sides measure the
  same period. `False` would compare a scaled pattern against an unscaled one.
- **Container.** The Figure owns every Artist directly through
  `Figure.add_artist`. `FigureBase.draw` paints `figure.patch` first, then a
  stable zorder sort over that one child list, which is exactly the order the
  file declares. No Axes, so no Axes-added clipping.
- **Transform.** `IdentityTransform` everywhere. A display pixel stays a display
  pixel.
- **Clip.** `Artist.set_clip_box(Bbox.from_extents(...))` in display pixels,
  against the same integer rectangle PlotQ resolves.
- **Scissor arithmetic**, identical on both sides: clamp to the canvas, add 0.5,
  floor; normalize reversed edges first; empty when `right <= left` or
  `bottom <= top`.

Negative controls are rendered **on the reference side**, at
`reference/<scene>/frame-<i>/negative/<control>.png`. A scene has to prove it can
detect the error it names. The comparison entry counts changed pixels inside the
named ROI and fails when the count is below `min_changed_pixels`.

The driver pre-checks the product's resolved order, per-slot outcome and scissor,
and its drawable count against the declared block **before** drawing anything. A
mismatch aborts the run instead of writing a wrong image.

## Commands

These ran on 2026-11-12. Every write is create-new, so each run needs its own
directory.

```powershell
$stamp = '<new stamp>'

# 0. static scene consistency (safe, no image, no product code)
cd experiments/2026-11-12-c04-order-clip
python reference/check_scenes.py scenes/image-scenes.json
python reference/check_scenes.py scenes/composite-scenes.json

# 1. official reference images, from the locked venv
cd ../..
$env:MPLCONFIGDIR = "output/2026-11-12/$stamp/mpl"
.venv-baseline/Scripts/python.exe `
  experiments/2026-11-12-c04-order-clip/reference/agg_image_reference.py `
  experiments/2026-11-12-c04-order-clip/scenes/image-scenes.json `
  --run "output/2026-11-12/$stamp" `
  --source-commit d6632875f603fb08002d4449da7655cc1d91ed57

# 2. PlotQ candidates, same file, same run directory
cd experiments/2026-11-12-c04-order-clip/gx-driver
cargo run --offline --jobs 2 --bin c04-order-clip-driver -- `
  ../scenes/image-scenes.json "../../../output/2026-11-12/$stamp" `
  --source-commit d6632875f603fb08002d4449da7655cc1d91ed57

# 3. comparison
cd ../../..
.venv-baseline/Scripts/python.exe `
  experiments/2026-11-12-c04-order-clip/compare/compare_c04_images.py `
  experiments/2026-11-12-c04-order-clip/scenes/image-scenes.json `
  --run "output/2026-11-12/$stamp"
```

Point the same three steps at `scenes/composite-scenes.json` and
`--bin c04-composite-driver` for the transparent path. The driver package needs
`--bin` because it now holds three binaries.

## Paired benchmark (Phase 4)

Endpoint: `update_and_draw_to_render_target_completion`. The candidate timer
spans the artist commit, `draw_frame_composite` and `wait_for_last_draw(10 s)`;
the baseline timer spans the artist update and `canvas.draw()`. Neither side
reads a pixel inside the loop, encodes a PNG or presents a window.

Both sides derive a per-artist change mask from the frozen workload before
timing starts and update only the fields that actually change. The alpha
workload must perform zero data/path replacements and five alpha updates per
measured frame; the geometry workload updates the four lines and the one path,
with zero alpha updates. Each record stores `change_mask` and per-frame
`update_counts`; the runner rejects a round unless the two sides match.

```powershell
# frozen inputs (existing files are verified, not rewritten)
.venv-baseline/Scripts/python.exe experiments/2026-11-12-c04-order-clip/benchmark/make_timing_inputs.py

cargo build --release --offline --jobs 2 `
  --manifest-path experiments/2026-11-12-c04-order-clip/gx-driver/Cargo.toml `
  --bin c04-composite-paired

.venv-baseline/Scripts/python.exe experiments/2026-11-12-c04-order-clip/benchmark/run_paired.py `
  --run output/2026-11-12/<new-stamp>-c04-composite-paired --rounds 5
```

Each measured candidate frame asserts five drawn layers, no skipped layer, no
buffer rebuild, and the workload's update shape: alpha-only frames upload no
geometry, geometry frames expand the curve exactly once. Both sides record
`pixel_readback_bytes=0` / `readback_calls=0`, and the runner rejects any other
value. A `--verify-png` export outside the loop supplies the scene-agreement
check between the two sides.

Historical measurement (`210628`, asymmetric update actions): `composite-alpha`
speedup median 0.257 (0.239–0.276), `composite-geometry` 0.135 (0.119–0.147),
scene agreement MAE 0.1622 / SSIM 0.9994. The numbers are kept for traceability
and are not a fair speedup; no number exists yet for the symmetric protocol.
No threshold is assigned.

### Compile and lint checks that did run

```powershell
# spec package (draw modules only, no render module)
cd experiments/2026-11-12-c04-order-clip
cargo check --tests --offline
cargo clippy --tests --offline -- -D warnings
rustfmt --edition 2024 --check src/lib.rs ../../tests/unit/c04_order_clip.rs

# driver: verified twice, once against the clean base export and once against
# the live working tree (both compiled and linted clean at handoff time)
cd gx-driver
cargo check --offline
cargo clippy --offline --all-targets -- -D warnings

# python static syntax
cd ..
python -m py_compile reference/agg_image_reference.py reference/check_scenes.py compare/compare_c04_images.py
```

`cargo test` and `pytest` are deliberately absent: this round prepares entry
points, it does not run them.

## Output layout

```text
<run>/
  reference/run.json
  reference/<scene>/frame-<i>/reference.png
  reference/<scene>/frame-<i>/baseline-identity.json
  reference/<scene>/frame-<i>/negative/<control>.png
  reference/<scene>/frame-<i>/negative/<control>.json
  candidate/run.json
  candidate/<scene>/frame-<i>/candidate.png
  candidate/<scene>/frame-<i>/gx-render.json
  candidate/logical/<scene>.json
  compare/<scene>/frame-<i>/diff.png
  compare/<scene>/frame-<i>/metrics.json
  comparison.json
  comparison.md
```

Records carry `source_commit` as a caller-supplied label, plus
`source_identity` (`content-tree/1`): the SHA-256 of the product source tree
(104 files), the driver program tree (8 files), the lockfile and the scene input,
captured before and after the run with `verified=unchanged`. The comparison
entry treats a missing or changing identity as a hard failure. Records also carry
the SHA-256 of every image, the Matplotlib version and file path, backend, pinned
`rc_params` (including `lines.scale_dashes` and `dash_units`), the PlotQ renderer
identity, resolved order, per-slot action and scissor, and the prepare
statistics.

## Status vocabulary

`FAIL` is reserved for identity, dimension, declared-ROI and
scene-sensitivity failures. A frame missing one of its two images makes the whole
comparison `INCOMPLETE`. Nothing ran at all gives `NOT_RUN`. A frame that clears
every hard check stays `REVIEW_REQUIRED`. There is no `PASS`, and `thresholds` is
`null` in `comparison.json`.

## Coverage map: composite scenes

| Scene | Req | What it pins |
| --- | --- | --- |
| `composite-solid-round-dash-curve` | 1 | Solid, round-capped dash, cubic curve and one clipped translucent line in a single composite frame. |
| `composite-translucent-interleave` | 1 | 4 lines, alpha 0.5/1.0/0.35/0.8, slot 3 zorder 0.5 so paint order `[3,0,1,2]` differs from insertion order. Controls `duplicate_blend`, `insertion_order_painted`. |
| `composite-alpha-zero-and-empty` | 3 | Frame 0 alpha-0 plus opaque; frame 1 empty on the same renderer. Control `missing_clear` renders frame 0's artists into the empty frame. |
| `composite-clip` | 3 | Off-canvas clip plus an empty clip band in the same frame. |
| `composite-dash-appears` | 7 | Frame 0 without dash, frame 1 with it; the first dash enters the composite route on an already-running executor. |

Recorded metrics: the weakest frame is now
`composite-translucent-interleave` (MAE 0.2924, max 64, SSIM 0.9981);
`composite-dash-appears` frame 1 is MAE 0.0990 / max 41 / SSIM 0.9999 after the
dash units were aligned. The empty frame is exact (MAE 0).

## Coverage map: image scenes

| Scene | Req | What it pins |
| --- | --- | --- |
| `interleaved-line-path-line` | 1 | 6 Artists, Line/Path/Line interleave, zorder 3.0/2.5/2.0/1.0/1.0/−1.5, order `[2,1,3,0,5,4]`, 5 scissors, 5 ROIs. Controls `paths_first_then_lines`, `ties_reversed`. |
| `same-zorder-and-negative-zorder` | 2 | Three zorder 5.0 differing only by `insertion_index` over a zorder −5.0 60 pt grey base. Controls `insertion_index_ignored`, `zorder_ignored`. |
| `clip-unclipped-empty-clip` | 3 | scissor → unclipped → empty → scissor in one frame. Controls `previous_scissor_leaks`, `empty_drawn_unclipped`. |
| `filtered-invisible-and-empty` | 4 | 5 slots, 2 invisible, clip table keeps all 5 rows. Control `unfiltered_clip_table_zip`. |
| `all-empty-after-nonempty` | 5 | Frame 0 non-empty, frame 1 all Empty on the same renderer; whole-frame `background` ROI. Control `empty_frame_skips_clear`. |
| `half-pixel-reversed-outside-thin` | 6 | `.49/.5/.51`, reversed bounds, off-canvas, 0.2 px and 0.5 px thin, 4 ROIs. |
| `half-pixel-resize-dpi200` | 6 | 1280×960 at 200 dpi, same display rect ⇒ `[20,860,1,90]`. Resize plus DPI in one frame. |
| `wide-round-dash-curve-one-clip` | 7 | 18 pt Round, 12 pt dashed Round, 16 pt cubic curve, one clip each. Controls `cap_disc_bleeds_outside_clip`, `dash_bleeds_left_of_clip`, `curve_bleeds_above_clip`. |
| `zero-clip-sentinel-divergence` | 10 | All-zero rect is PlotQ `Empty` and Agg full canvas. ROI `sentinel_divergence_band` declares `expect: expected_divergence` with `gx_expect: background`, `reference_expect: foreground`. |
| `stale-plan-and-foreign-renderer` | 8 | `image: false`. 10 typed-error and value probes, plus two `not_available` gap entries. |

Requirement 9 is carried by the controls themselves, one per failure mode:

| Error | Control |
| --- | --- |
| Wrong order (grouped by kind) | `paths_first_then_lines` |
| Wrong tie-break | `ties_reversed`, `insertion_index_ignored`, `zorder_ignored` |
| Scissor not restored | `previous_scissor_leaks` |
| Empty drawn as unclipped | `empty_drawn_unclipped` |
| Missing clear | `empty_frame_skips_clear` |
| Filtered clip table shift | `unfiltered_clip_table_zip` |
| Stroke bleeds outside the box | `cap_disc_bleeds_outside_clip`, `dash_bleeds_left_of_clip`, `curve_bleeds_above_clip` |

Alpha scenes live in `scenes/composite-scenes.json` and use the experimental
`draw_frame_composite` entry; the opaque files keep `draw_frame_ordered`.

## Coverage map: logical scenes

| Scene | Requirement |
| --- | --- |
| `interleaved-line-path-line` | 1: kind interleave, equal and negative zorder, wrong group-by-kind is visible |
| `clip-requests-misaligned` | 2: misplaced, short and duplicated request lists produce typed errors |
| `small-unclipped-empty-rect` | 3: small, unclipped, empty, other rect; no inherited scissor |
| `filtered-requests` | 4: filtered items do not shift clip rows |
| `all-empty-frame-clears` | 5: all-empty frame still clears; no residue from the previous frame |
| `half-pixel-reversed-outside-thin` | 6: `.49/.5/.51`, reversed, outside, sub-pixel thin, DPI change |
| `stale-plan-across-frames` | 7: `TargetMismatch` on resize, `StaleSlot` on same-size reorder, generation pending |
| `wide-round-one-clip-per-artist` | 8: body, join and cap share one action for a wide Round stroke |

## Why no scene-file case in `tests/unit/c04_order_clip.rs`

The scene file is JSON, and the spec package has no dependency table at all, so
parsing it there would mean adding `serde_json` to the product crate. The same
contract is already enforced twice: `reference/check_scenes.py` checks the file
statically, and the driver checks the resolved plan against the file before it
writes a pixel. The 13 existing cases cover the contracts with literals that
cannot drift from the product.

## Known gaps

- Pixel expectations now have images and metrics, and both comparisons stay
  `REVIEW_REQUIRED`. No threshold, baseline or ROI is approved; a clean frame is
  never promoted to PASS.
- The remaining composite divergence is concentrated in AA edges, not dash
  periods: MAE 0.1905 on `composite-solid-round-dash-curve` and 0.0990 on
  `composite-dash-appears` frame 1. That is the measured state, not an accepted
  tolerance.
- The paired benchmark is a measurement entry, not an acceptance gate: it has
  no `min_speedup` and no memory budget. The 2026-11-12 run (`210628`) is a
  historical, update-action-asymmetric measurement (0.257 and 0.135); the
  symmetric protocol is implemented and awaits an authorized re-run. The
  5-artist scene does not cover the planned small/dense and static/pan/update
  matrix.
- Present-device failure injection is still NOT_RUN. The
  post-compute/pre-submit abort/retry contract is covered by the ignored DX12
  test `render::offscreen::composite::tests::abort_after_compute_retries_dash_and_curve_to_the_control_image`,
  which compares exported content against a control frame.
- `LineError::StaleFramePlan` and `LineError::PlanTargetMismatch` are not
  reachable through `OffscreenRenderer`: `draw_frame_ordered` prepares and
  encodes in one call and the `LineRenderer` field is private. The split itself
  is public on `render::line::LineRenderer`, so a future regression needs either
  a second device or a small owner-side accessor. Scene 8 records the gap
  instead of faking a case.
- At base `d663287`, `LineFramePlan` carries `frame_id` and `target` but no
  renderer identity, so a plan from another renderer instance with a coincident
  generation and size validates. The uncommitted working tree already closes
  this with `LineRendererInstance` and `LineError::PlanInstanceMismatch`.
  Confirm which tree lands before writing the scene-8 regression.
- The official entry's integer box for the earlier GC entry is derived from the
  published C++ body (`src/_backend_agg.h:1205`), because PyPI Matplotlib exposes
  no `set_clipbox` binding. `gc.cliprect` itself is observed from the real
  `Artist.draw` path.
- `Line2D` has no public miter limit, so every scene keeps corner angles shallow
  enough that no limit can trigger. A future miter scene needs a product
  accessor.
- MSAA is fixed at 4 samples. Sample-count dependence of the scissor edge is
  untested.
- Cap spelling differs: PlotQ `square` equals Matplotlib `projecting`. The driver
  and the reference entry each map their own side.
