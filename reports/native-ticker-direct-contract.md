# Numeric ticker direct-entry migration

2026-12-03. Partial implementation; pending recipes are not an accepted full cutover.

The native `ticker_query` is a pure declaration query. It creates no Figure, registry, session or cache. Existing Figure `query_axis` uses the same formatter kernels.

Published-state primitives now separate single-label rendering from selection: Scalar consumes current format/offset/order; Engineering uses the published offset or independent engineering notation; Log consumes current coefficient selection; Logit consumes current locations and minor selection. An independent 486-case Matplotlib 3.11.2 fixture verifies direct calls, including changing the view after set_locs without reselection. The final actual CPU wheel passed all 486 cases. Static numeric methods remain pending.

Contracts required before enabling static numeric recipes:

- Preserve official `__call__` dispatch to overridden `tick_values`, formatter hooks and explicit user callbacks. Batch shortcuts must not bypass those extension points.
- Preserve direct tick_values without an Axis. Fixed returns the original array when nbins is None, and a view when subsampled; Linear presets retain their object identity. Null, empty Linear, symlog linear-range and zoomed minor Logit may return lists.
- Asinh direct tick_values excludes the symmetry adjustment performed by __call__. Index consumes its explicit endpoints, while __call__ reads the data interval. AutoMinor tick_values retains NotImplementedError.
- Scalar/Engineering set_locs first publishes the original locs reference; Logit copies locs then clears the existing labelled set. Errors in later stages must retain those earlier mutations. Log set_locs ignores its argument and publishes only sublabels.
- Formatter.format_ticks keeps set_locs then ordered individual calls, including partial state on a failing label. Direct format_data, format_data_short and get_offset have different presentation and callback contracts.
- Direct StrMethod position may be None, signed or another explicitly supplied object; the existing batch usize position is insufficient. Typed NumPy/Python scalar repr and large integer values remain distinct.
- Preserve native warnings and NumPy geterr/geterrcall ordering through the shared diagnostics publication boundary being developed separately. MAXTICKS is a warning, not an implicit rejection budget.

Category format_ticks keeps mapping construction, last duplicate replacement and user text conversion at the metadata boundary. Native code owns ties-to-even rounding and numeric lookup. Integer mapping keys and input ticks use canonical decimal identity without an i128 ceiling. NaN and infinity retain distinct Python error types. Iterator consumption stops at the first failing value. Static category wheel 3.11.2+gx.11 passed 69 independent cases, including custom numeric __round__ callbacks, conversion exception identity and iterator stop position. Custom hash/equality and rounding stay at explicit user extension boundaries. Numeric builtin keys and values use native round/lookup.

Remaining numeric static methods, failure-state matrices, locator aliases/dtypes and source-wheel guards are tracked as unfinished C4/C7 work. Date/timezone remains a separate domain.


Reproduce with baseline Python: `tools/ticker_direct_oracle.py capture --fixture tests/fixtures/ticker-direct.json`, then `check --fixture ... --site <GX-wheel-site> --report reports/native-ticker-direct.json`. Category uses `tools/category_oracle.py capture --fixture tests/fixtures/category-ticker.json`, then `check --fixture ... --site <GX-wheel-site> --static-site <Matplotlib-gx.11-site> --report reports/native-category-ticker.json`. Both sites are unmodified wheel extractions. GX native SHA-256 is `b82e9822fbacd9911ad95d628ac22b843a6ebea095f62b34d15bdb8f2e3ab4e2`; source-wheel SHA-256 is `53d047c6fd8c70a24824ee1c46e774dfb9e79f4b3cc8608520e4bafbe1301f18`.

Category lookup prepares one ephemeral HashMap per declaration in O(categories), then performs expected O(1) lookup per numeric tick. Single-value convenience APIs wrap that same product. No persistent cache or owner was added. Final HashMap revision passed all 69 static category cases and 486 direct formatter cases; CPU strict clippy passed.
