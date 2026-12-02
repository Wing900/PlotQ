# Native symmetric-log and asinh tick selection

The independent CPU locator declarations in `solve/axis/symmetric.rs` consume
raw views and configuration. They do not require a matching scale, axis object,
renderer, or Python solver. This preserves the ability to attach these locators
to a linear or logarithmic axis during the subsequent frontend cutover.

`SymmetricalLogLocator` implements signed decades, the central zero tick,
linear-only intervals, ordered/duplicate multipliers and stride selection.
`AsinhLocator` implements directed uniform transformed-space sampling, zero
insertion, logarithmic/decimal rounding, multiplier expansion, deduplication,
linear fallback and the separate axis-call symmetry policy. Negative nonzero
widths follow the official direct-locator behavior. Shared `TickBudget` checks
workspace/output capacity and uses fallible allocation; no implicit tick ceiling
is introduced. Invalid derived finite arithmetic returns typed errors.

The unchanged Matplotlib 3.11.2 environment generates 1,350 symmetric-log and
2,880 asinh cases with `tools/symmetric_locator_oracle.py`. The source and fixture
SHA-256 values are frozen in `tests/fixtures/symmetric-locator-oracle/manifest.json`.
Coverage includes reversed/zero-width/cross-zero views, repeated multipliers,
base 2/10, decimal rounding, narrow/wide linear regions, zero/one sample counts,
axis-call symmetry and upstream zero-division errors. Successful arrays retain
exact lengths/order and compare at relative 3e-13; no native output generates
the reference. Three tests and strict core library Clippy pass.

This is component acceptance. Symlog locator view-limit rounding, LogitLocator,
additional boundary configurations, builtin date/unit tickers and frontend
integration remain open. Existing scale admission is unchanged. No complete C4
or C7, image equivalence or performance claim is made here. The fixed upstream
license attribution follows the existing Matplotlib notice in the repository.
