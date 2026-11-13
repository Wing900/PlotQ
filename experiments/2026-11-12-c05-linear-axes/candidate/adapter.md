# Candidate adapter contract

Status: wired to `solve::axes` and statically checked; not executed. The crate
`crates/gx-candidate-adapter` calls the product's `solve_axes` directly. The
adapter contains no locator, formatter, DPI or placement algorithm, and it
never imports the oracle.

## Invocation

```powershell
cargo build --manifest-path experiments\2026-11-12-c05-linear-axes\Cargo.toml --locked --offline `
  -p gx-candidate-adapter
experiments\2026-11-12-c05-linear-axes\target\debug\gx-candidate-adapter.exe `
  --scenes experiments\2026-11-12-c05-linear-axes\scenes.json `
  --output output\2026-11-12\c05-candidate\candidate.json `
  --overwrite
```

Exit codes: `0` file written, `1` usage, IO, identity or product failure. The
adapter refuses to overwrite an existing output without `--overwrite`. Build
with `--locked` first so the binary and the hashed lock come from the same
resolution; the adapter hashes the lock bytes it finds on disk and compares the
capture before and after the solve loop.

## Input mapping

Every input field is decoded with `deny_unknown_fields`; a schema addition
fails the run instead of being ignored.

| Input | Product | Notes |
|---|---|---|
| `canvas.width_px`, `height_px`, `dpi` | `Canvas::new` | DPI is finite and positive; `pt*dpi/72` happens once, inside `AxesRequest::new` |
| `axes_rect_px` | `AxesRect::new` | `[left, bottom, width, height]`, physical pixels, bottom-left origin |
| `x.limits`, `y.limits` | `AxisRange::new` | caller order is preserved; reversed ranges are legal |
| `locator.nbins` | `AxisConfig::nbins` | the frozen locator defaults are checked against the input; other locators are refused, never echoed |
| `tick.direction`, `length_pt`, `width_pt`, `pad_pt` | `TickStyle` | `length_pt = 0` is a legal degenerate tick; negatives are rejected by the product |
| `tick.labelsize_pt` | `LabelStyle::font_size_pt` | must be positive |
| `formatter.use_offset` | `LabelStyle::offset_mode` | `auto` / `disabled` / `fixed` |
| `formatter.scientific` | `LabelStyle::scientific` | forwarded |
| `formatter.power_limits` | `LabelStyle::power_limits` | forwarded unchanged; `(k, k)` forces the exponent |
| `formatter.offset_threshold` | `LabelStyle::offset_threshold` | forwarded unchanged; `0` keeps the formatter's `0.1` threshold |
| `frozen.rcparams["axes.unicode_minus"]` | `LabelStyle::unicode_minus` | read from the frozen block, never hardcoded |

The frozen block is also checked for the conventions the adapter claims to
execute: physical pixels, bottom-left origin, `pt * dpi / 72` once, outward
0 pt spines, bottom/left major ticks and labels, disabled minor ticks and grid,
`center` / `center_baseline` tick label alignment, and no DPR. A mismatch stops
the run before any scene is solved.

## Output mapping

For every solved scene the adapter emits `status: "solved"` and:

- `canvas_px`, `dpi`, `figure_bbox_px` from the validated canvas.
- `axes_rect_requested_px`, `axes_rect_actual_px` and `axes_bbox_px` from the
  requested rectangle and `AxesSolution::bbox`.
- Four spines from `AxesSolution::spines`, each `visible: true`,
  `position: {kind: "outward", amount_pt: 0.0}` and two endpoints.
- `x` and `y` from `AxisSolution`: `requested_limits` echo the input,
  `effective_limits` come from `AxesSolution`, `locator`, `tick_style` and the
  formatter switches echo the input, and `offset`, `offset_value`,
  `order_of_magnitude` come from `OffsetText`.
- Every located tick, including undrawn ones. `loc`, `drawn`, `label_text`
  come from `TickSolution`; geometry, label anchor and `ha`/`va` exist only for
  drawn ticks. `tick1_visible` and `label1_visible` are `true` for every
  located tick, matching the configured artists in this slice.

Values are display pixels with a bottom-left origin and `+y` up. No unit is
converted in the adapter.

`anchor_px` is the only derived field. `TickGeometry` exposes `segment` and
`label_anchor`; the spine point follows from the product's documented endpoint
order: `out` and `in` start on the spine, `inout` spans half either side, so
its midpoint is the spine point. This is arithmetic on the solved segment, not
a second placement implementation.

## Rejects

For every input reject the adapter clones the base scene, applies the JSON
Pointer overrides, builds a request and requires the product to reject it with
exactly the named category. An accepted reject, a different category, or an
unmapped error stops the run. Categories map from `AxesError`:

| Product error | Category |
|---|---|
| `EmptyCanvas` | `non_positive_canvas` |
| `InvalidDpi` (finite) | `non_positive_dpi` |
| `InvalidDpi` (non-finite) | `non_finite_dpi` |
| `InvalidAxesRect` (non-finite value) | `non_finite_axes_rect` |
| `InvalidAxesRect` (non-positive size) | `non_positive_axes_size` |
| `AxesRectOutsideCanvas` | `axes_outside_canvas` |
| `AxisError::NonFiniteRange` | `non_finite_limit` |
| `DegenerateRange` | `zero_span_limit` |
| `InvalidStyleParameter("tick_length")` | `negative_tick_length` |
| `InvalidStyleParameter("tick_width")` | `negative_tick_width` |
| `InvalidStyleParameter("tick_pad")` | `negative_tick_pad` |
| `InvalidStyleParameter("label_fontsize")` | `non_positive_labelsize` |
| `Axis(InvalidParameter("nbins"))` | `zero_nbins` |
| Tick direction outside `in/out/inout` | `invalid_tick_direction` |

Negative canvas dimensions and non-finite numbers spelled as `"nan"` / `"inf"`
/ `"-inf"` are decoded before the product call and classified by the same
table; they are the only pre-product classification.

## Identity

The candidate records:

- `scenes_sha256`: SHA-256 of the raw `scenes.json` bytes.
- `product`: name, version, `null` git fields, `manifest_scope:
  "c05_executed_subset"`, and a per-file SHA-256 map of the explicit 16-file
  product subset: `Cargo.toml`, `lib.rs`, `solve/mod.rs`, `solve/axes/*`,
  `solve/axis/*`, `solve/transform/mod.rs` and `model/mod.rs`. This is the
  subset compiled through `solve::axes`, not the whole product source tree.
- `adapter`: name, version and the SHA-256 of the adapter's own source
  manifest.
- `lock_sha256`: SHA-256 of the experiment workspace `Cargo.lock`.
- `provenance`: four `{before, after, changed}` pairs for the product manifest,
  adapter sources, input bytes and lock bytes. Both captures are taken around
  the solve loop; any difference aborts the run before the output file is
  created, so a written candidate carries `changed: false` everywhere.
- `executable_sha256`: SHA-256 of the canonical
  `product=…\nadapter=…\nlock=…\n` string built from the pre-run captures.
  This is a content-correlation record. Read-time file hashes do not prove the
  running binary was compiled from those bytes, and this field does not claim
  that.
- `runtime_checks`: solved and rejected counts.

Hashing uses the workspace `sha2` dependency (`sha2 0.10.9`), which resolves
offline from the existing registry cache. The adapter keeps one narrow helper
over `Sha256`; it carries no second hash implementation.

## What the adapter must not do

- Compute expected values from the official oracle.
- Copy locator, formatter or placement math into the adapter.
- Drop out-of-range located ticks or rewrite their `drawn` flags.
- Convert label anchors into text boxes; glyph and layout evidence belongs to
  C06.
- Echo a configuration it did not forward to the product.

## Comparator

```powershell
cargo run --manifest-path experiments\2026-11-12-c05-linear-axes\Cargo.toml --locked --offline -- `
  compare `
  --scenes experiments\2026-11-12-c05-linear-axes\scenes.json `
  --oracle output\2026-11-12\c05-oracle\oracle.json `
  --candidate output\2026-11-12\c05-candidate\candidate.json `
  --out output\2026-11-12\c05-compare\report.json
```

The comparator never prints PASS. `MATCH` only means the compared fields agree
within the proposed tolerances for this slice; it does not accept C05, an
image, or a performance claim.
