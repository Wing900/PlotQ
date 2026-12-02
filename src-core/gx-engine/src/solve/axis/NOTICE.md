# Logarithmic tick semantics attribution

The native `log_locator.rs` / `log_formatter.rs` implementation follows and
adapts the algorithms in local Matplotlib 3.11.2 `matplotlib/ticker.py`:
`LogLocator` (lines 2399–2639), `LogFormatter.set_locs` (lines 993–1068),
`LogFormatterMathtext.__call__` (lines 1154–1189),
`LogFormatterSciNotation._non_decade_format` (lines 1197–1207), and
`_is_close_to_int` (lines 2395–2396). Exact file SHA-256:
`49d4586a18a4488387411b168d8064bb60e1f59d478e139965e2f7cef509e2ad`.
Line intervals are navigational; the hash fixes the full source identity.

Copyright (c) 2012- Matplotlib Development Team; All Rights Reserved.
Copyright (c) 2002-2011 John D. Hunter; All Rights Reserved.

The complete installed Matplotlib license is retained in
[LICENSE-matplotlib.txt](LICENSE-matplotlib.txt).

Changes: algorithms are expressed as device-independent Rust values and pure
methods. Global rcParams, Axis objects and NumPy arrays become explicit
parameters and owned vectors. Caller-provided tick capacity, minimum positive
data and classic-mode selection replace Python callbacks. Resource ceilings
and numeric failures return typed `AxisError` values. Upstream warning/error
cases are recorded by an independent oracle; numerical and label fixtures do
not load Matplotlib in the Rust test process. Shared nonsingular/view-limit
logic lives in `interval.rs` and is reused by native range owners.
