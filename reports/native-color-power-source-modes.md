# Power iterator modes

NumPy's binary32/binary64 ndarray power selects specialized loops when the exponent has zero stride after broadcasting. This includes a scalar exponent and a length-one exponent array broadcast across multiple selected bases. A length-one base and length-one exponent instead use the general power loop. Binary16 retains its binary32-working general loop.

The shared native power primitive now accepts this iterator-mode declaration. Zero/one exponents use fill/copy; minus one uses reciprocal; one half uses square root; two uses square. Each computes its value once and records the status of that actual operation. General powers retain the existing working-precision evaluation/classification. This fixes exact-subnormal square/reciprocal warnings and the one-ULP difference between general pow and the square-root loop at the largest finite input.

PowerSelection derives the exponent stride from both the exponent declaration and selected-buffer size. Inverse reciprocal preserves an array exponent's shape so later dispatch retains the same source mode. No Python numerical power fallback is used.

## Evidence

756 fixed NumPy cases compare numerical result bits (excluding NaN payloads) and error flags for binary16/32/64 across scalar and elementwise exponent declarations. All pass. Another 216 full PowerNorm forward/inverse cases compare a seven-value buffer and two distinct length-one buffers with scalar and length-one array exponents. All pass through both direct provider and gx.12 static source with `numpy.power` poisoned.

All eleven core color aggregates, the Normalize/PowerNorm 675-case suite, inverse 303-case suite, standard facade regression and strict CPU Clippy pass. Artifact and fixture hashes are recorded in the checks manifest.

## Remaining scope

The mode declaration is for ndarray ufunc loops. NumPy scalar-operator power has separate semantics and must retain its own source-mode declaration when integrated. Signaling-NaN payload transport, general exponent broadcasting beyond the existing single-element gamma domain, Bivar operation scheduling and remaining LUT/transform diagnostics are separate work.
