# CPU axis declaration queries

`NativeFigureSession.query_axis` dispatches raw locator/formatter declarations to
the existing `solve::axis` components. It returns locations, labels and the offset
string. No numerical implementation or second cache lives in the Python bridge.
The shared Figure input owner remains borrowed throughout argument conversion;
reentrant setters are refused and queries leave input revisions unchanged.

Current declarations cover twelve locator families (fourteen tested configurations)
and eight formatter families, including all four logarithmic styles. Explicit
resource budgets flow to the core locators. Formatter offset/scientific/Unicode
policy, locator steps/pruning/data intervals/presets, minimum-positive values and
resolved automatic tick capacity are explicit inputs.

A release CPU-only wheel was unpacked unchanged into `output/axis-cpu-site-final`.
It exports NativeFigureSession and has no FigureRenderer symbol. Two tests pass:
112 locator/formatter combinations compare locations and exact strings/offsets
with the fixed official 3.11.2 environment, and failure/reentrancy/close checks
preserve input identity. Official MaxN tick and Scalar formatting entry points
are poisoned while executing native queries. CPU bridge strict Clippy passes.
The working-wheel hash is recorded in `native-axis-query-wheel.json`; this is
integration evidence, not a clean-checkout whole-repository identity claim.

This ABI does not yet replace standard Axis methods. Tick-space calculation,
warning delivery, remaining formatter/locale/math options, inherited mutable
locator options and complete axis furniture still need integration. Unsupported
native declarations fail explicitly; callers must not use that to narrow the
previously accepted standard API domain. There is no Python numerical fallback
inside this query. Existing component fixtures remain the independent arithmetic
acceptance authority.
