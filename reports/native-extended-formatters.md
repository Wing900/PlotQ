# Native formatter extension (partial C4 / C7)

2026-12-03. Adds independent native engineering-prefix and logit labels, shared
scalar offset/precision reuse, explicit locale grouping and MathText/TeX numeric
presentation, and percent/brace numeric template parsing. No Python ticker or
string-formatting implementation is called by these native solvers.

CPU query_axis publishes formatter_state separately from labels. Scalar/Eng
set_locs publishes offset, _orderOfMagnitude and _format only for nonempty locs;
Log publishes coefficient selection; Logit publishes selected minor locations.
The explicit offset operation consumes current_offset/current_order and does
not reselect numerical state when view limits change. Query state stays pure.
Only IndexLocator consumes its data interval; empty Axes data bounds no longer
invalidate unrelated locator requests.

Independent official Matplotlib 3.11.2 fixtures cover 2680 declarations and 19440
exact labels, offset strings, and state. Scalar locales include repeated and
terminated grouping, comma escaping, Unicode minus and TeX. Template fixtures
cover precision, signs, alignment, exponent spelling, nested position precision,
integer position bases, conversions and field-only Unicode-minus replacement.
The frozen-fixture actual CPU wheel check and strict core Clippy pass; evidence
records wheel/source identity without claiming a clean integration checkout.

Remaining compatibility work before enabling the pending tick source recipes:
- Typed FixedLocator inputs and integer values beyond f64 exact range; float32/
  float16 repr and decimal input semantics. value_type metadata currently preserves
  float64 versus Python-float repr only; it is not full typed data ownership.
- Full template error categories, non-C locale n formatting, extended numeric
  attributes and all format-language corner cases; current fixtures establish
  the listed tested syntax, not complete Python formatting equivalence.
- Existing Scalar state across empty set_locs and direct single-value queries,
  Eng inherited locale mutations, and all mutable locator/formatter setters.
- dates/category/units builtin domains and draw-side grammar for Logit/Eng text.

C4/C7 remain incomplete. These CPU/wheel checks do not establish full product
cutover or the end-to-end GPU-completion performance gate.


## Typed tick increment

Fixed integer declarations now enter Rust as i128 values, preserving all signed
and unsigned NumPy 64-bit inputs. Fixed subsampling uses original integer
magnitudes (including NumPy signed-minimum abs overflow semantics), then returns
exact integer values. Numeric templates and repr consume those integers directly.
The frontend forwards the source array and dtype metadata without an N-value
Python conversion. Float16/32 repr selects the shortest round-tripping decimal
with the pinned NumPy scalar notation thresholds.

Expanded checks: 2808 formatter cases / 19968 labels, including 128 integer
subsampling/format cases; all finite float16 bit patterns plus seeded float32
samples, totaling 75457 exact repr outputs. 48 Axis update-provider cases and 54
locator-provider cases pass on the same wheel. Strict core Clippy passes.
`native-typed-ticker-checks` records wheel identity and results.

This closes the listed typed template and repr gap, not all typed ScalarFormatter
arithmetic or FixedLocator array alias/identity semantics. Format-language errors,
locale n, direct calls and remaining domain-specific tickers remain open.


## FixedLocator alias and nonfinite semantics

Native fixed selection now returns phase/stride metadata. The standard provider
returns the original declaration ndarray when bins is None and a basic slice
view when subsampling. Caller edits, dtype and read-only flags retain their
standard meaning. NaN-containing candidate phases follow reference min/selection
behavior; Inf and empty inputs retain standard fixed-locator behavior.

52 independent alias/mutation/readonly/nonfinite declarations, 2808 formatter
cases and four existing BasicLocator core tests pass; strict core Clippy passes.
Evidence: `native-fixed-locator-checks`. FixedLocator alias semantics are closed
for these declarations; typed Scalar arithmetic and the other formatter/API
obligations above remain open.


## Scalar / Logit storage precision and public state

Source precision moved to `numeric::Precision`; the public `color::Precision`
path remains a re-export, and color arithmetic is unchanged. Scalar normalization,
precision selection and Logit label spacing now round at source precision.
Strong NumPy view limits and weak Python view scalars remain explicit declarations;
source promotion and float16 overflow/NaN during decimal rounding follow the
reference behavior. Common logarithm helpers evaluate at source precision.

The provider preserves the original `_locs` input alias for ordinary formatters,
copies it for Logit, preserves Logit's mutable `_labelled` set identity, and
leaves LogFormatter's ignored locs state untouched. Automatic offsets retain
NumPy scalar promotion semantics for subsequent standard direct calls.

3296 independent formatter declarations, 21788 exact labels and eight expected
errors pass on the actual CPU wheel; 19 public formatter state cases pass.
Strict core Clippy passes. `native-ticker-precision-checks` records artifact
identity. This extends typed Scalar/Logit coverage; it does not close all format
errors, typed Eng fixed-offset behavior, failure-time partial formatter state,
direct public native entry points or the remaining date/category domain work.
