# C4 scientific families and native bridge

This increment replaces `frontend/numeric_math.py`'s official vector-parser
call with `FigureRenderer.measure_scientific`. It keeps the restricted grammar
and regular output-glyph face. It does not complete C4 axis composition,
plain multiline/rotated text layout, or C7 frontend migration.

## Resource and policy ownership

`ScientificFamily` expresses all six builtin font-set policies: DejaVu Sans,
DejaVu Serif, STIX, STIX Sans, Computer Modern and custom. A family selects
the same constants as pinned Matplotlib 3.11.2. Nonconstant quad metrics are
resolved from declared metric faces; custom x-height comes from the primary
regular glyph `x`. DejaVu's quad uses its italic `m`, which can differ from
the primary regular face even though every output glyph uses the primary.

`FontRole::Metrics` adds resources to the existing TextService FontSystem.
The declared shaping fallback family list excludes this role. Exact database
IDs are bound at source load by file/index; duplicate SHA/index/family entries
share the loaded resource. This avoids selecting the regular face when an
italic metrics face has the same family name. No second font database or
independent font-byte cache is created.

The Python frontend resolves configured font filenames and passes file
identity records and ordered metric-glyph declarations. Its small identity
memo contains paths, stat fingerprints, digests and metadata, never font
bytes or measured metrics. The native service validates all digests before
atomically replacing its resource manifest. Unchanged manifests reuse the
same service and its existing caches. Changed declarations invalidate native
text resources; the MetricsRenderer identity also changes so Matplotlib's
outer metrics memo cannot retain the previous policy's dimensions. Existing
font-height caching remains tied to that renderer lifecycle.

The native scientific output stays glyph-only. The compatibility vector
record retains dimensions, glyph codepoint/index/size/origin, and empty rects;
its unused Python font-object slot is `None`. The renderer consumes the native
service's bound glyph face. Unsupported syntax produces the existing
UnsupportedProfileError boundary. No Python MathText fallback exists.

## Original-domain edge cases

Custom italic fonts without `m` still have admitted numeric outputs, because
only the quad metric changes its face. The native declared candidate chain
preserves these cases: CM uses cmmi10 `m`, STIX uses regular `m`, STIX Sans
uses its virtual-font character and style selected by mathtext.default.
With fallback disabled, the custom Roman currency symbol supplies the metric;
if absent, its `.notdef` advance is the final explicit candidate. Quad metrics
use horizontal advance directly and allow zero advance, without requiring an
ink bounding box. This avoids rejecting a metrics-only empty glyph.

No builtin family is rejected by a new class whitelist. Custom font filenames
remain configurable; the supplied matrices cover canonical DejaVu, CM and
STIX resources, not every possible external font file or malformed font.
The old arbitrary-MathText and nonregular-output-glyph restrictions remain.

## Evidence

Independent generators import official Matplotlib 3.11.2 and no GX code:

- `scientific_family_audit.py`: 96 original-profile observations; all admitted.
- `scientific_family_oracle.py`: 7,168 cases, 29,568 glyphs, six builtin
  families, custom Sans/Serif metric policies, four mathtext.default values,
  four sizes, four DPI values and 16 numeric expressions.
- `scientific_fallback_oracle.py`: 756 cases, 3,528 glyphs; missing `m`, four
  fallback modes, seven mathtext.default values, three sizes and three DPI.
- `scientific_bridge_oracle.py`: 136 independently frozen real-wheel cases.

Combined with the earlier default matrix, native scientific tests cover
8,974 layouts and 37,380 glyphs, plus 672 exact unhinted font metrics. Box
dimensions match exactly; glyph origins and sizes use absolute 2e-12 tolerance.
Font licenses and hash manifests accompany the metric-font fixtures.

Executed checks:

- `cargo test --locked --offline -p matplotlib-gx-core --features text --lib text::scientific`: five tests pass.
- `cargo test --locked --offline -p matplotlib-gx-core --features text --test gx_t1_text_contract`: 32 pass.
- `cargo clippy --locked --offline -p matplotlib-gx-core --features text --lib -- -D warnings`: pass.
- `cargo check --locked --offline -p matplotlib-gx-python --features render,window`: pass.
- A debug wheel built with locked/offline render/window features was unpacked
  into `output/scientific-wheel-site`; the 136-case Python bridge gate passes
  while `_mathtext.Parser.parse` is patched to fail on every invocation.
- `test_native_scientific.py`: two tests pass, including unchanged-policy
  renderer reuse and changed-policy outer-metrics invalidation.
- `test_math_log_product.py`: all eight existing real-wheel product tests pass.
  Wheel and source hashes are retained in `native-scientific-bridge-wheel.json`.

The broader render/window strict Clippy command is blocked by 32 existing
warnings in GPU text/surface modules, outside this increment. It is not
reported as passing. The wheel evidence records its actual build identity;
it does not imply that unrelated concurrent work was already committed.

No timing improvement is claimed. Plain `Text._get_layout`, multiline line
spacing, alignment and quarter-turn geometry still run on the existing route.
Their next native solver should consume the same TextService products and
font-resource revision, rather than create another font or metrics cache.
