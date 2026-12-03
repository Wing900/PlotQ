# Native Affine2D rotation

The gx.19 source recipe replaces the executable body of `Affine2D.rotate`.
The provider preserves the two independent argument conversions, captures the
matrix after both conversions, unpacks its existing `tolist()` snapshot, and
publishes invalidation only after all six writes succeed. The matrix object,
storage dtype and bottom row retain their original identity and semantics.

System sine and cosine run through the existing scoped numeric runtime.
Real matrix arithmetic uses the core affine rotation module. Builtin complex
and integer elements use source-ordered native scalar operations; writes stay
at their original boundaries so read-only arrays, narrowing conversions,
assignment hooks and failures preserve partial-state behavior. Foreign scalar
overloads remain explicit host callbacks. No previous rotate solver is retained
in the assembled source method.

This is matrix rotation cutover only. Other matrix mutations, matrix composition
and inversion, opaque scalar implementations, complete native Figure dependency
dispatch and the remaining C0–C9 acceptance remain open.

## Reference and evidence

The pinned Matplotlib 3.11.2 archive and per-symbol inventory freeze the original
rotation method. `tools/affine_rotation_oracle.py` records bytes, storage,
identity, inverse-cache retention, invalidation, conversion/assignment callbacks,
warnings and exceptions in an independent official environment. Its 586 cases
include real/complex arrays, nonfinite values and distinct NaN payloads.

Python 3.12 complex sum, difference and product operation ordering was checked
against [CPython v3.12.1 complexobject.c](https://raw.githubusercontent.com/python/cpython/v3.12.1/Objects/complexobject.c),
lines 23–55, SHA-256
`9259f0c0d411abd31ca914b08609b1a089149769dd5997ff2e40623480104c92`.
The first candidate had three complex NaN sign differences. The scoped C scalar
operations correct those differences without relaxing byte equality.
Two further Windows cases change floating rounding mode from a matrix write
callback. Bulk calculation is restricted to exact binary64 ndarray storage;
overloaded or narrowing writes compute the next expression only after the
previous write and any callback complete.
Foreign multiplication return values retain their own operator protocol;
integer and boolean results are not coerced to binary64.

`tests/python/native_affine_rotation_product.py` compares cold, changed-marker,
changed-style/range and stable GX frames against the preceding gx.18/native
wheel pair. The scene uses the existing supported marker/rectangle profiles;
it does not claim arbitrary rotated rectangles or custom markers are supported.
Its direct standard API guard forbids Python sine/cosine, and its GX path records
actual native rotation bridge calls. The integration manifest records final
artifact identities and completed checks; this design note alone is no gate.

The general marker-path suites also ran: 10 tests have 29 error outcomes in both
the preceding gx.18/`1fee850` pair and the final gx.19 pair. Their broader profiles
and `create_path_collection` remain absent; they are retained as unresolved
capability-inventory evidence. The migration's original `17f9634` frontend also
restricts line markers to the canonical profile. This checkpoint makes no
all-tests or complete-capability claim.
