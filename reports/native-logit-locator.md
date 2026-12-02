# Native probability locator

`solve/axis/logit.rs` implements the standard LogitLocator probability decade
sequence, major subsampling and complementary minor positions, central decimal
minor ticks, zoomed MaxN fallback and domain nonsingular expansion. Input bins
are resolved by the caller; the automatic capacity is at least two. Typed
`LogitInterval` exposes the no-probability-data warning separately from values.
The implementation reuses MaxNLocator and TickBudget; it does not allocate a
renderer or call Python.

The unchanged Matplotlib 3.11.2 oracle generates 480 cases over major/minor,
bin counts, minimum-positive declarations, inverted/cross-boundary/degenerate
views and narrow probability intervals. Tests compare domain expansion and
warning flags exactly, array length/order exactly and values at relative 3e-13.
Additional guards cover initial nonfinite views, explicit resource budgets and
invalid minimum-positive declarations. Source/fixture hashes are recorded in
`tests/fixtures/logit-locator-oracle/manifest.json`. Two tests and strict core
library Clippy pass.

This component does not complete builtin ticker integration. Inherited mutable
MaxN configuration, formatter families, frontend axis composition and standard
query dispatch still need closure. No new Scale support or performance result
is claimed. Upstream identity/license follow the existing Matplotlib notice.
