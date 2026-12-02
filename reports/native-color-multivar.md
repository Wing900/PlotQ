# Native typed multivariate color composition

The shared CPU color authority now implements `MultivarColormap.__call__` through a static source recipe. Each component callback returns a current RGBA declaration. Native accumulation immediately updates the first callback array before the next callback runs. No alternate Python numerical composition remains in this method.

`color::typed` retains bool, signed/unsigned 8/16/32/64-bit integers, and binary16/32/64 floats. Integer transport is exact through `i128`. Promotion, same-kind assignment, weak Python scalar opacity, wrapping integer arithmetic, bool clipping promotion, and byte conversion are separate reusable policies. `color::composition` applies those policies; the Python bridge handles ndarray declarations and explicit mutable-array writeback. Bivar can reuse both modules without coercing uint64 or low-precision floats to f64.

The first RGBA object remains the result when clipping is disabled. Clipping produces independent output while preserving the un-clipped first RGBA mutations. Subtractive mode publishes before `get_bad`; mutable RGBA and mask declarations are reread after that callback. Explicit colormap masks preserve their source storage, including Multivar's observable in-place OR into the first masked input. Per-component callbacks retain their original order. Invalid alpha and bytes-without-clip retain mutations made before their failure.

The shared byte converter follows pinned NumPy 2.5.4 Windows float-to-uint8 conversion through an int32 intermediate. LUT, explicit ColorTable byte queries, and RGB passthrough now reuse it. Finite values outside int32 conversion range, NaN, and infinities convert to zero; ordinary out-of-range values wrap after truncation. Source multiplication precision is retained.

## Evidence

- 1,440 independently generated NumPy arithmetic, assignment, and cast cases; all three new core aggregates pass.
- All seven core color test aggregates pass.
- 478 independent Matplotlib 3.11.2 Multivar cases pass against the direct provider and a separately compiled original-sdist static facade wheel. Cases include the 12-by-12 dtype matrix, additive/subtractive modes, alpha, byte output, cached callback arrays, callback-visible accumulation, and weak scalar precision/error behavior.
- Seven observable-boundary tests pass against the static source wheel: source mask sharing, combined input-mask mutation, LUT/RGB byte casts, un-clipped object identity, callback mask edits, and poisoned old NumPy clip dispatch.
- Three empty-LUT regression groups pass. CPU strict Clippy passes.
- Artifact and fixture hashes are recorded in `native-color-multivar-checks/manifest.json`; the exact captured source manifest remains alongside the built source. Product version gx.9 identifies this interim snapshot only with its SHA.

## Remaining work

Bivar initialization, coordinate clipping/indexing, and typed LUT lookup remain upstream. Non-real/object arrays, ndarray-subclass numerical override dispatch, and arbitrary malformed private callback results are outside this validated real-ndarray composition domain and remain compatibility work. Exception classes are checked; all exception text is not yet compared. Floating-error events (`np.seterr`, warning/call/log/print/raise) await the shared native diagnostics module; no full warning-semantic claim is made here. No implicit size cap was added.
