# Shared native logarithmic formatter styles

The four builtin logarithmic formatter families now share the existing native
minor-label selection, base/coefficient handling and resource policy. The new
`LogFormatter` selects Plain, Exponent, Mathtext or Scientific output explicitly;
`LogFormatterSciNotation` retains its prior API. Explicit linear-threshold inputs
also reproduce symlog minor selection without relying on a Python transform.

Plain/exponent output preserves the official absolute-value convention, view-
dependent precision, exponent spelling and Unicode minus behavior. Math styles
preserve signed powers, fractional exponents, min_exponent and scientific
mantissas. The rendering grammar remains a separate text-service contract.

The independent fixed Matplotlib 3.11.2 generator freezes 3,456 configurations
and 82,944 exact labels across four styles, base 2/10, optional symlog thresholds,
minor thresholds including infinity, directed/degenerate/cross-zero views,
labelOnlyBase, min_exponent and Unicode minus. Exact string comparisons pass,
as do the earlier 17,408 scientific-label and locator references. Shared code
retains no Python callback or formatter fallback. Core strict Clippy passes.
Source and fixture hashes are in `tests/fixtures/log-formatter-styles`.

This closes additional pure formatter families; standard Axis dispatch,
Eng/Logit/format-string/locale families, complete layout and C7 deletion still
require implementation. No frontend or performance completion is implied.
