# Continuous built-in autoscale solve

`solve/range/body.rs` owns the continuous work after locator expansion and
sticky selection: scale domain limiting, forward transformation, transformed
margin arithmetic, inverse transformation and sticky replacement. It reuses
the existing typed margin and sticky kernels. The direct transform-margin
protocol also uses the same native kernel, including the 3D setter's
skip-nonfinite behavior.

The standard autoscale facade sends this body as one declaration for built-in
f64 scale transport with scalar margins. This replaces three Python/native
round trips (`limit`, `transform_margin`, `clamp`) with `solve_body`.
The body returns ordered numeric diagnostics and sticky replacement metadata;
the host publishes diagnostics before reading view-limit rounding parameters
and retains the original sticky scalar objects and dtypes.

User transforms, non-f64 endpoint declarations and array margins retain their
existing explicit callback/dtype transport over native numerical stages.
Locator expansion/warnings, shared summaries, rounding and setter callbacks
remain outside this continuous step. The Figure-owned shared range registry
and complete native range dependency dispatch are still unfinished. No frame
time or whole-frame migration completion is inferred from the call-count change.

`tests/python/native_autoscale_body.py` checks all five built-in scales,
positive/negative/float32 margins, sticky scalar identity, diagnostic modes,
and rejection of the split helper calls on the merged route. The existing
frozen official autoscale fixture supplies the independent transaction oracle.
