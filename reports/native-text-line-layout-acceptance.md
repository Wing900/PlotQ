# C4 native line composition and drawing bridge

The drawing extractor now uses native line composition for plain, scientific
and mixed multiline labels. It preserves the existing quarter-turn domain,
horizontal/vertical/multiline alignment, and default/anchor/xtick/ytick
rotation modes. C4 axis composition and C7 public-query migration remain open.

## Ownership and numerical contract

`text/line_layout.rs` is a pure box solver. Inputs are line width/height/descent,
font ascent/descent/gap, line spacing and alignment/rotation options. It
preserves upstream trigonometric rounding at quarter turns, suppresses the
font line gap for a single line, expands each line according to normal or
fixed-multiple spacing, then returns bounds, per-line baselines and the
rotated unrotated-box corner. Empty strings are represented by one zero line.
Nonfinite geometry, unsupported rotations and allocation failure are typed
errors. Finite zero/negative line-spacing multipliers follow the same formula.

`TextService::layout_plain` reuses existing `Arc<ShapedText>` entries for its
nonempty lines; repeated text and duplicate lines share those same handles.
There is no independent full-text layout cache. Font-wide OS/2 typographic
metrics (then hhea) are extracted once while the verified font resource is
loaded. The service scales that immutable metadata with the same arithmetic
order as the old Python hook; missing metadata uses the existing `lp` shape
measurement. Resource revision and font lifetime remain owned by TextService.

The PyO3 `layout_text` bridge accepts declarative plain/scientific line kinds
and options. Plain metrics use the existing native line shape cache;
scientific metrics and glyphs use the previously accepted restricted solver.
Scientific glyph vectors are returned with the layout and consumed directly
by drawing extraction, avoiding a second scientific-layout request per line.
`MetricsRenderer._get_font_height_metrics` now delegates to the same native
resource, replacing its Python SFNT-unit cache.

## Independent and composed evidence

`tools/plain_text_layout_oracle.py` requires official Matplotlib 3.11.2,
imports no GX code, supplies explicit independent line/font metrics, and
freezes official `Text._get_layout` outputs. Its 1,008 cases cover every
alignment/quarter-turn/rotation-mode combination plus empty strings, empty
lines, trailing lines and varied line spacing. JSON/Rust fixtures and source
hashes are in `tests/fixtures/plain-text-layout-oracle`.

The native solver matches bounds, line metrics, positions and text-box corner
within absolute 2e-12 for all frozen cases. A separate native ownership test
checks pointer identity of repeated line products, unchanged shaping-call
count on repeat requests, and exact DejaVu OS/2 units (1556, -492, 410; 2048
units per em). Both native line-layout tests pass.

The real-wheel gate in `test_native_text_layout.py` compares 2,160 combinations
against official `Text._get_layout` using the same native line-metric inputs.
That composed comparison is distinct from the independent pure-solver oracle.
It includes mixed scientific/plain lines, escaped dollars, empty lines,
fractional point size and DPI. It patches the Python MathText parser to fail.
A second gate patches a drawn Artist's `_get_layout` to fail and verifies
native extraction still succeeds, then compares all RGBA pixels against the
old official layout route for four quarter turns. The final wheel passes 16
tests: these two gates, two scientific gates, eight log-product contracts,
fixed-axis decoration updates, changing-numeric-text/cold equivalence,
annotation updates and 3D reversed-limit/resized-label behavior. The wheel
hash and source identities are recorded in `native-text-line-layout-wheel.json`.

The final core text strict Clippy check passes, as do render/window compilation
and all 32 existing text-resource contracts. A final rebuild initially hit
disk exhaustion. Cargo's package-scoped clean removed this task's reproducible
core build artifacts; a subsequent build with incremental compilation disabled
completed and produced the wheel used by the final 16-test gate.

## Remaining Python work and limits

Automatic wrapping (`_get_wrapped_text`), Artist preprocessing, absolute
transform extraction, and the remaining scientific glyph rotation in the
frontend are still separate migration obligations. Public Text bbox queries
and axis queries can still call official `_get_layout`; the drawing extractor
has switched to the native product without claiming those calls vanished.
Annotations and axis/tick composition need their complete C7 owner routing.

No speedup is claimed. The acceptance matrix uses finite metrics and spacing;
extreme nonfinite Artist-property behavior is not a parity claim. General
MathText, TeX and arbitrary-angle drawing remain outside the original declared
profile. Core text Clippy and render/window compilation are checked separately
from unrelated preexisting GPU Clippy warnings.
