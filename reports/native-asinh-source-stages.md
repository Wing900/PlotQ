# Asinh source stages and standard camera queries

This increment routes plain Asinh and inverse-Asinh arrays through ordered native divide, unary, and multiply operations. Each arithmetic stage executes once and publishes its own floating-point diagnostics before the next stage reads mutable operands. The unary uses the verified runtime adapter; no old NumPy numerical expression is evaluated to obtain flags.

Python retains dtype/shape/broadcast metadata and source expression operand capture. A small-input preparation cast owns its copied buffer, preserving callback mutation semantics. The main ufunc error policy is captured before preparation casts, while its error callback is resolved at publication. NumPy scalar promotion is distinct from ndarray preparation: half/single promotion to double quiets a signaling NaN before scalar status capture. Array promotion retains the corresponding cast or arithmetic diagnostic. Native shared storage decoding preserves raw signaling bits until the relevant stage.

The source ordering rationale is visible in NumPy's `check_for_trivial_loop` and `_get_bufsize_errmask` in [ufunc_object.c](https://github.com/numpy/numpy/blob/main/numpy/_core/src/umath/ufunc_object.c), and callback lookup in [extobj.c](https://github.com/numpy/numpy/blob/main/numpy/_core/src/umath/extobj.c). These moving source links explain the mechanism; acceptance uses frozen independent results from the installed official NumPy 2.5.4 and Matplotlib 3.11.2.

Standard `Axes3D.get_proj` now reads and transforms each axis limits in source order. A callback from x transformation can change y limits before y is read. Native projection receives the transformed limits and continues to own the projection matrix computation. Query failures preserve the existing accepted `M` and `invM` objects. Standard inverse declarations read the existing object's fields directly, eliminating forward-transform construction and its hidden numeric constants. Explicit user hooks retain the existing dispatch contract.

## Acceptance

- 1,764 official Asinh forward/inverse cases: seven source dtypes, scalar and NumPy scalar, vector, strided, matrix and empty shapes; width prototypes and extreme/signaling-NaN values. Exact dtype, shape, scalar result prototype, bytes and diagnostic messages.
- 96 independent preparation/buffer/callback cases: mutable input and width, immutable attribute replacement, policy and callback replacement, buffer size change, callback exception, forward/inverse, small vector and buffered matrix paths.
- Four official standard camera cases: observed diagnostics, callback mutation of the next axis limits, floating error raise, callback raise. Matrices use the existing 3e-12 tolerance; state and events are exact.
- Inverse-constructor guard covering Log, SymLog, Asinh and Logit inverse objects.
- Regression: 720 override cases, 180 actual-Artist cases, four standard camera contracts (including the 60 frozen matrices), five override contracts, 50 diagnostic publisher subprocess cases.
- CPU strict Clippy passed with `--no-default-features -- -D warnings`.

The wheel is an unmodified extracted build of the parallel worktree. Its path and SHA-256 are recorded in the accompanying manifest; the root integration retains independent clean-checkout acceptance responsibility.

## Remaining scope

MaskedArray Asinh retains the existing native ScalarMapping path; its full staged mask/diagnostic semantics are not claimed by this increment. Other builtin transcendental scale diagnostics remain separate work. Retained affine-domain numerical paths and nonfinite custom viewport behavior are unchanged. The native promotion entry is private and supports arithmetic same-type/widening preparation, not a public general-purpose NumPy casting replacement. No additional registry or cache is introduced.
