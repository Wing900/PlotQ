# C4 restricted scientific layout acceptance

Status: native pure-function foundation, default DejaVu Sans profile verified.
Frontend remains unchanged. C4 layout integration and C7 are incomplete.

## Contract and ownership

`TextService::layout_scientific` borrows the existing verified primary font
bytes and returns immutable vector box dimensions and positioned glyphs.
`scientific/grammar.rs`, `metrics.rs` and `layout.rs` separate syntax, font
metrics and box arithmetic. No additional font database, general MathText
parser, Python fallback or independent layout cache is introduced. The caller
owns retained results and invalidation.

The accepted syntax exactly follows `frontend/numeric_math.py`: a
`$\mathdefault{...}$` numeric body, optional `\times` numeric base and optional
numeric superscript. ASCII hyphens normalize to U+2212. Repeated signs and
punctuation remain legal where the original grammar admits them; this is not
a conventional decimal-number parser. Superscripts shrink original metrics
by 0.7, and vector output preserves upstream baseline and ceiling rules.

The current service requires DejaVu Sans regular, weight 400, no wrap or
italic style. The verified oracle font has SHA-256
`3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22`.
Acceptance for other font revisions is unmeasured. `ScientificParameters`
separates x-height, quad, script spacing and superscript constants from glyph
identity. Metrics can be em ratios, pixels from a declared metrics face, or
glyph metrics from the bound face. Parameters are explicit inputs, not a
claim that every MathText font family is already integrated.

Output allocation uses `try_reserve_exact`; there is no 24-character fast-path
ceiling. Invalid numeric sizes and nonfinite parameters return `NumericLimit`;
allocation failure returns `Allocation`. FreeType-style 26.6 point/bounding-box
and 16.16 advance quantization is reproduced from TrueType design metrics.

## Independent evidence

`tools/scientific_math_oracle.py` imports official Matplotlib only, requires
3.11.2, calls the unchanged vector parser with `NO_HINTING`, and rejects
multi-face glyph output or rectangles. It records source/font/fixture hashes
in `tests/fixtures/scientific-oracle/manifest.json`. Fixture bytes use UTF-8/LF
and `.gitattributes` prevents checkout conversion of the hashed Rust file.

The frozen matrix contains 25 expressions × 7 sizes × 6 DPI values:
1,050 layouts, 4,284 glyphs and 672 unhinted metrics. Sizes are
1, 6, 7, 10, 10.1, 13 and 24 pt; DPI values are 72, 96, 100, 123.4, 150 and 192.
It covers ordinary numbers, signs, decimal punctuation, multiplication,
positive/negative/fractional exponents and legal unusual punctuation.
Metrics and final box dimensions match exactly; glyph positions and sizes
match within absolute 2e-12. This matrix is evidence for the declared profile,
not a proof over every representable point size or DPI.

Executed with the isolated native target `output/build/log-axis`:

- `cargo check --locked --offline -p matplotlib-gx-core --features text`: pass.
- `cargo clippy --locked --offline -p matplotlib-gx-core --features text --lib -- -D warnings`: pass.
- `cargo test --locked --offline -p matplotlib-gx-core --features text --lib text:: -- --nocapture`: 3 pass, 0 fail. Includes exact metrics, vector oracle and unsupported-grammar/style rejection. The service shaping-call count stays zero.
- `cargo test --locked --offline -p matplotlib-gx-core --features text --test gx_t1_text_contract`: 32 pass, 0 fail; existing font identity, shaping, cache and raster ownership contracts remain valid.

The direct optional `ttf-parser` dependency uses the already locked 0.25.1;
the lockfile adds its core-package dependency reference without changing
resolved versions. Two existing service lint issues were cleaned up: the ink
memo key now has a type alias, and cache miss insertion returns its computed
value directly instead of using `expect`.

## Remaining acceptance work

- `math_fontfamily` values `dejavuserif`, `stix`, `stixsans`, `cm` and `custom`
  can change constants or metric faces while emitting the same regular glyph
  face. The old frontend accepts these when its output face check succeeds.
  Native family resolution and their independent oracle matrices remain open.
- Nondefault `mathtext.default`, custom font mappings, font revisions and
  explicitly supplied parameter policies need their own acceptance evidence.
- Multiline layout, rotation, alignment, axis labels, scientific offset text,
  figure layout, FigureState invalidation, GPU glyph adaptation and frontend
  routing are outside this delivered pure-function foundation.
- No runtime speedup or GPU image equivalence is claimed. Timing and GPU
  comparisons are pending. C7 may switch only when the original support domain
  has native coverage; it may not silently reject these remaining cases.

See [remaining builtin ticker scope](native-builtin-ticker-remaining.md).
