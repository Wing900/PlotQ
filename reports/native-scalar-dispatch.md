# Builtin scalar dispatch for ordered native mutations

`frontend/numeric_scalar_stages.py` resolves exact builtin NumPy scalars and
Python weak numeric arguments. Class identity selects this protocol without
reading properties on foreign objects. NumPy supplies dtype/casting metadata
and storage conversion; resolved arithmetic enters `numeric_scalar_binary`.

The declaration distinguishes scalar loops, zero-dimensional ufunc loops and
the builtin Python complex forward slot that consumes a NumPy float64. It
preserves Windows longdouble/longlong type identities even when storage sizes
coincide. Scalar integer overflow, generic integer wrapping and Python complex
diagnostic behavior remain distinct.

Weak conversions complete first. Ufunc error policy is then captured before
strong buffered casts. A cast callback can change the live policy or callback;
the arithmetic event retains its captured policy. A conversion exception
prevents arithmetic. Scalar widening retains the half-to-single-to-double
conversion boundary used by the source.

Complex ufunc multiplication declares its source CPU loop from the existing
`numeric_source_modes` module. X86_V3 uses the shared fused kernel; baseline
X86_V2 and extended storage use their explicit independent-product sequences.
The native core owns rounding, operation status and NaN register priority for
each declared mode. The scalar operator loop remains independent of these
ufunc SIMD targets.

## Verification boundary

`tools/numeric_scalar_dispatch_oracle.py` compares 69,351 operator cases per
CPU profile against independent NumPy 2.5.4 processes. It records result class,
dtype, exact bytes, warning order/messages, exceptions and callback traces.
Cases include both operand directions, weak huge integers, storage aliases,
distinct signaling/quiet NaNs, 4,000 randomized mixed input pairs and callbacks
that replace error policy/callbacks or stop a cast.

`native_scalar_dispatch_contract.py` additionally guards native ABI entry,
forbids public NumPy arithmetic calls, rejects foreign declarations without
property access and proves weak-cast failure precedes arithmetic. The existing
resolved-leaf, rounding-mode and affine product checks remain relevant shared
code regression checks. Exact executed results and artifact hashes belong to
`native-scalar-dispatch-integration-acceptance.json`.

The clean `f8f59a9` render wheel passes both CPU profiles: 138,702 mixed
operator comparisons, plus 31,952 resolved-leaf and 30,000 rounding-mode
regression comparisons, with zero differences. Seven ABI/provider tests pass;
four GX affine frames retain all 345,600 pixels and observe 26 native rotation
calls. CPU-only compilation passes. Render Clippy retains its 31 existing
warnings and no warnings in the changed files. All 77 packaged Python providers
and 13 declared notices match the clean source bytes.

This component does not activate the Affine2D mutation source methods. Array
arguments, object-held builtin values, explicit foreign operators and ordered
matrix read/write/invalidation remain integration work. In particular,
translate and scale reread `_mtx` before each source write; skew retains its
local matrix and `tolist()` snapshot. An adapter must preserve those boundaries.
The full C0–C9 migration and the 5 ms whole-frame target remain open.
