# C06 text product adapter contract

Status: draft. The adapter is wired to `text::TextService` (GX-T1) and
statically checked; nothing has been executed. The crate
`crates/gx-text-candidate-adapter` calls the product's `measure` /
`measure_handle` / `raster` directly. The adapter contains no font system,
shaper, rasterizer, DPI or placement algorithm of its own, and it never
imports the oracle.

This is the B-side adapter of the parallel C06 round. It owns the neutral
input, the candidate mapping and the identity blocks. It does not modify the
product crate, the shared Cargo root, acceptance standards, render code, C04
files or C05 files. Shared `render` changes the adapter needs go through the
sole integrator.

## Slice scope

Ordinary single-line labels under a locked font manifest and fixed DPI:
tick labels, axis labels and a figure title. The adapter exercises shaping,
metrics, ink bounds, baseline, subpixel buckets, glyph identity and the
shape/raster cache status. GPU drawing, glyph atlas upload, rotation,
multi-line wrapping beyond the single-line path, automatic layout
(tight/constrained), offset-text placement and image comparison are out of
scope for this slice and belong to later C06 stages or the integrator.

## Invocation

```powershell
cargo build --manifest-path experiments\2026-11-16-c06-text\Cargo.toml --locked --offline `
  -p gx-text-candidate-adapter
experiments\2026-11-16-c06-text\target\debug\gx-text-candidate-adapter.exe `
  --scenes experiments\2026-11-16-c06-text\scenes.json `
  --manifest experiments\2026-11-16-c06-text\font-manifest.json `
  --output output\2026-11-16\c06-candidate\candidate.json `
  --overwrite
```

Exit codes: `0` file written, `1` usage, IO, identity or product failure.
The adapter refuses to overwrite an existing output without `--overwrite`.
Build with `--locked` first so the binary and the hashed lock come from the
same resolution; the adapter hashes the lock bytes it finds on disk and
compares the capture before and after the measure loop.

`--manifest` is the locked `FontManifest` source (files, SHA-256, face
indices, fallback order). The adapter loads it once, builds the
`TextService`, and never touches OS fonts. A manifest whose digests do not
match the bytes on disk stops the run before any scene is measured.

## Input mapping

Every input field is decoded with `deny_unknown_fields`; a schema addition
fails the run instead of being ignored.

| Input | Product | Notes |
|---|---|---|
| `label.text` | `TextService::measure(text, style)` | exact string; line breaks rejected by the product |
| `label.style.font_size_pt` | `TextStyle::font_size_pt` | finite, positive; typographic points |
| `label.style.dpi` | `TextStyle::dpi` | finite, positive; `physical_px = pt * dpi / 72` happens once inside `TextStyle::physical_px` |
| `label.style.weight` | `TextStyle::weight` | OpenType `usWeightClass`; positive |
| `label.style.italic` | `TextStyle::italic` | forwarded |
| `label.style.wrap` | `TextStyle::wrap` | `none` or `width` with finite positive `width_px` |
| `label.role` | not forwarded | recorded for evidence only: `tick` / `axis_label` / `title` |
| `frozen.font_manifest_sha256` | compared to `--manifest` file digest | mismatch stops the run |
| `frozen.rcparams["font.family"]` | checked `["sans-serif"]` | read from the frozen block, never hardcoded |
| `frozen.rcparams["font.sans-serif"]` | checked against manifest primary family | the primary face's family name must appear first |
| `frozen.rcparams["axes.unicode_minus"]` | checked `true` | Unicode minus is the only minus form in this slice |
| `frozen.display_units` | checked `physical_pixels` | no DPR applied |
| `frozen.origin` | checked `bottom_left` | `+Y` up |

The frozen block is also checked for the conventions the adapter claims to
execute: physical pixels, bottom-left origin, `pt * dpi / 72` once, no DPR,
locked font manifest with SHA-256 verification, no OS font scan, single-line
label path. A mismatch stops the run before any scene is measured.

## Output mapping

For every measured label the adapter emits `status: "measured"` and:

- `text`: the exact label string echoed from the input.
- `style`: `font_size_pt`, `dpi`, `weight`, `italic`, `wrap` echoed from the
  input; the adapter never rewrites a style it did not forward.
- `font_revision`: `TextService::font_revision()` at measure time; part of
  every shape cache key.
- `style_key`: `StyleKey` fields (`font_revision`, `font_size_px_bits`,
  `weight`, `italic`, `wrap`) so a consumer can tell a 10 pt tick label from
  a 14 pt title even when the strings match.
- `shape_cache_status`: `hit` / `miss` / `evicted` from `ShapeCacheStatus`;
  a repeated measure of the same `(text, style)` must report `hit`.
- `shaping_calls_before`, `shaping_calls_after`: `TextService::shaping_calls()`
  captured around the measure call. A hit must leave the counter unchanged;
  a miss must increment it by exactly one. This is the proof that a cache hit
  performs no shaping.
- `glyphs`: every `GlyphPlacement` in visual order. Each entry carries
  `face_index`, `glyph_id`, `x`, `y` (baseline-relative, `+Y` up),
  `advance_px`, `x_bucket`, `y_bucket` and `ink` (`null` for blank glyphs).
  No glyph is dropped, reordered or re-rounded.
- `faces`: distinct `face_index` values present, from `ShapedText::faces()`.
- `used_fallback`: `ShapedText::used_fallback`; `true` means a fallback face
  shaped at least one cluster. A missing-glyph regression must be visible.
- `metrics`: `advance_px`, `ink` (`null` when no glyph has ink),
  `ascent_px`, `descent_px`, `line_height_px`, `baseline_px`,
  `glyph_count` from `TextMetrics`.
- `ink_bounds`: `InkBounds` (`min_x`, `min_y`, `max_x`, `max_y`) or `null`
  when `metrics.ink` is `None`. Reported separately from `advance_px` so
  clipping and pen movement are not conflated.

Values are physical pixels in PlotQ display space (bottom-left origin, `+Y` up).
No unit is converted in the adapter. `physical_px` is the only conversion and
it happens once inside the product's `TextStyle::physical_px`.

For every rasterized glyph the adapter emits a `rasters` entry:

- `face_index`, `glyph_id`, `font_size_px`, `weight`, `x_bucket`, `y_bucket`,
  `flags` echoing the `RasterKey` inputs.
- `status`: `hit` / `miss` / `evicted` from `RasterStatus`.
- `width_px`, `height_px`: bitmap dimensions from `RasterImage`.
- `raster_cache_stats`: `bytes`, `entries`, `evictions` from
  `RasterCacheStats` after the call.

The adapter does not emit pixel bytes; the comparator checks dimensions and
cache status, not bitmap contents. Image comparison belongs to a later C06
stage with GPU drawing.

## Rejects

For every input reject the adapter clones the base scene, applies the JSON
Pointer overrides, builds a `TextStyle` and requires the product to reject it
with exactly the named category. An accepted reject, a different category, or
an unmapped error stops the run. Categories map from `TextError`:

| Product error | Category |
|---|---|
| `InvalidFontSize` (non-finite or non-positive size/DPI) | `invalid_font_size` |
| `InvalidWrapWidth` (non-finite or non-positive width) | `invalid_wrap_width` |
| `MultiLineText` (label contains `\n` or `\r`) | `multiline_text` |
| `MissingGlyph` (no face covers a character) | `missing_glyph` |
| `InvalidManifest` (malformed manifest) | `invalid_manifest` |
| `FontUnreadable` (file missing or unreadable) | `font_unreadable` |
| `FontHashMismatch` (SHA-256 mismatch) | `font_hash_mismatch` |
| `FontFaceMissing` (no face at requested index) | `font_face_missing` |
| `CacheCapacity` (shape cache full) | `cache_capacity` |
| `RasterBudget` (bitmap exceeds pixel limit) | `raster_budget` |
| `UnknownGlyph` (glyph index not in face) | `unknown_glyph` |

Non-finite numbers spelled as `"nan"` / `"inf"` / `"-inf"` are decoded before
the product call and classified by the same table; they are the only
pre-product classification.

## Identity

The candidate records:

- `scenes_sha256`: SHA-256 of the raw `scenes.json` bytes.
- `manifest_sha256`: SHA-256 of the `font-manifest.json` bytes; must match
  `frozen.font_manifest_sha256`.
- `product`: name, version, `null` git fields, `manifest_scope:
  "c06_executed_subset"`, and a per-file SHA-256 map of the explicit product
  subset: `Cargo.toml`, `lib.rs`, `text/mod.rs`, `text/types.rs`,
  `text/service.rs`, `text/glyph.rs`, `text/metrics.rs`, `text/cache.rs`,
  `text/fonts.rs`, `text/raster.rs`, `text/error.rs`. This is the subset
  compiled through `text::TextService`, not the whole product source tree.
- `adapter`: name, version and the SHA-256 of the adapter's own source
  manifest.
- `lock_sha256`: SHA-256 of the experiment workspace `Cargo.lock`.
- `provenance`: four `{before, after, changed}` pairs for the product
  manifest, adapter sources, input bytes and lock bytes. Both captures are
  taken around the measure loop; any difference aborts the run before the
  output file is created, so a written candidate carries `changed: false`
  everywhere. A fifth pair covers `manifest_sha256` before and after.
- `executable_sha256`: SHA-256 of the canonical
  `product=…\nadapter=…\nlock=…\nmanifest=…\n` string built from the pre-run
  captures. This is a content-correlation record. Read-time file hashes do
  not prove the running binary was compiled from those bytes, and this field
  does not claim that.
- `runtime_checks`: measured and rejected counts, plus shape/raster cache
  hit/miss/eviction totals aggregated across all scenes.

Hashing uses the workspace `sha2` dependency (`sha2 0.10.9`), which resolves
offline from the existing registry cache. The adapter keeps one narrow helper
over `Sha256`; it carries no second hash implementation.

## What the adapter must not do

- Compute expected values from the official oracle.
- Copy shaper, rasterizer, font-metric or placement math into the adapter.
- Drop, reorder or re-round glyphs; the product's `ShapedText` is the only
  glyph source.
- Build a second `FontSystem` or call `fontdb::Database::load_system_fonts`;
  the service owns the only font system.
- Convert `anchor_px` from C05 into text boxes; label anchors are a C05
  transform output, not a glyph placement.
- Emit pixel bytes; bitmap contents belong to a later image-comparison stage.
- Echo a configuration it did not forward to the product.
- Draw to a GPU target, upload an atlas, or record a render pass; those are
  the integrator's responsibility.

## Comparator

```powershell
cargo run --manifest-path experiments\2026-11-16-c06-text\Cargo.toml --locked --offline -- `
  -p text-compare -- compare `
  --scenes experiments\2026-11-16-c06-text\scenes.json `
  --oracle output\2026-11-16\c06-oracle\oracle.json `
  --candidate output\2026-11-16\c06-candidate\candidate.json `
  --out output\2026-11-16\c06-compare\report.json
```

The comparator never prints PASS. `MATCH` only means the compared fields agree
within the proposed tolerances for this slice; it does not accept C06, an
image, or a performance claim.

Comparison groups (state is independent; one does not cancel another):

| Group | Fields | Proposed judgement | Unit / basis |
|---|---|---|---|
| identity | `scenes_sha256`, `manifest_sha256`, `font_revision`, `lock_sha256` | exact equality | content-correlation anchors |
| style echo | `font_size_pt`, `dpi`, `weight`, `italic`, `wrap` | exact equality | adapter must echo what it forwarded |
| text | `text` per label | string exact equality | no locale, no MathText, no TeX |
| metrics | `advance_px`, `ascent_px`, `descent_px`, `line_height_px`, `baseline_px`, `glyph_count` | absolute, proposed `0.5 px` | font-metric output; cosmic vs Agg use different shapers, so sub-pixel agreement is not expected at this stage |
| ink | `ink_bounds` (`min_x`, `min_y`, `max_x`, `max_y`) or `null` | absolute, proposed `0.5 px`; both-null must match | ink union; `None` vs a box is `DIFF` |
| glyphs | `glyph_id`, `face_index`, `x`, `y`, `advance_px`, `x_bucket`, `y_bucket` | `glyph_id` exact; positions absolute, proposed `0.5 px` | different shapers may place glyphs sub-pixel differently; bucket must agree when position agrees |
| cache | `shape_cache_status`, `shaping_calls` delta, `raster status` | exact on the candidate's own internal consistency (hit leaves `shaping_calls` unchanged) | the oracle does not report cache status; this group is candidate-only structural |

Tolerance state is fixed at `PROPOSED_NOT_FROZEN`. The comparator outputs
`MATCH`, `DIFF`, `FAIL_STRUCTURE`, `NOT_RUN`. `MATCH` only means the compared
slice fields agree within the proposed tolerances; it is not C06 acceptance
and is not evidence that images or performance match.

With no candidate the comparator outputs `NOT_RUN` and produces no empty
`PASS`. Missing identity, scene/label/glyph dimension mismatch, `drawn`-style
flags inconsistent with glyph presence, or a cache hit that incremented
`shaping_calls` are all `FAIL_STRUCTURE`. Numeric excess is `DIFF`; text
inequality is `DIFF`.

## Boundary with C05

C05 outputs label anchors as transform results. Correct anchors do not prove
correct fonts, glyphs, text bboxes, baselines or layout. This adapter
consumes the label strings and styles C05 declared frozen; it does not
consume C05 anchor geometry as a placement input. A `MATCH` here is a
statement about text shaping and metrics only; it is not C05 acceptance, and
C05 `MATCH` is not evidence that text matches.

## Not run

- Official oracle execution (`fig.canvas.draw()` and Agg text extraction).
- Candidate adapter execution.
- Any comparison or negative-case execution.
- GPU text drawing, glyph atlas upload, image generation.
- Threshold freezing.
- Multi-line wrapping, rotation, automatic layout, offset-text placement.

## Status words

```text
MATCH           compared fields agree within proposed tolerances; not acceptance
DIFF            at least one identity, text, metric, ink or glyph field exceeds tolerance
FAIL_STRUCTURE  identity, schema, dimension or cache-consistency failure
NOT_RUN         missing candidate or not executed; never treated as PASS
```
