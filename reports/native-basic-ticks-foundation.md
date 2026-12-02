# Native standard locator declarations

`BasicLocator` covers Null, Fixed, Linear (including presets), Multiple (including
offset), Index over the data interval, and AutoMinor over sorted unique major
locations. Linear and Multiple expose their own view-limit rounding rules;
other variants retain the standard nonsingular view rule. Declarations are
borrowed from native input ownership and introduce no renderer or cache.

The existing logarithmic allocation policy is now shared as `TickBudget`;
`LogTickBudget` remains its source-compatible alias. Default limits are disabled,
while explicit budgets, capacity overflow and allocation failures remain typed.
MultipleLocator reuses the existing edge tolerance and Python-compatible float
division helper instead of duplicating them.

Four tests cover 174 fixed Matplotlib 3.11.2 tick vectors, 204 view-limit cases
(including upstream exceptions), 64 AutoMinor cases, Fixed phase selection,
presets, optional budgets and logarithmic AutoMinor refusal. Count and order are
exact; numeric tolerance is `4e-14 * max(abs(expected), 1)`. The generator and
source/fixture hashes are `tools/native_basic_ticks_reference.py` and
`native-basic-ticks-reference.json`. Both new and logarithmic modules passed:

```text
cargo test --locked -p matplotlib-gx-core --lib solve::axis
```

Result: 10 passed. The standard frontend still requires declaration extraction,
all remaining builtin tickers/formatters, shared owner integration, minor-major
overlap removal and unified text/layout. These component results do not close C4.
