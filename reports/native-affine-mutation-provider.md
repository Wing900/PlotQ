# Ordered affine mutation provider checkpoint

The translate and scale providers in `facade_affine.py` now enter the shared
native scalar dispatcher. Each source assignment captures its matrix before
reading the element and publishing arithmetic diagnostics, then writes to that
captured matrix. The following assignment rereads `transform._mtx`. Invalidation
occurs only after all writes succeed. Scale preserves the `sy is None` rule.

`tools/affine_mutation_oracle.py` independently captures official Matplotlib
3.11.2 behavior and compares 1,240 provider cases: real, complex, signed and
unsigned matrix storage; mixed scalar parameters; nonfinite values; read-only
failure; and ndarray assignment hooks that replace the active matrix. It records
bytes, matrix identity, inverse-cache state, invalidation, warning order and
errors. All cases match.

Evidence files are `C:/Windows/Temp/gx-scalar-dispatch/mutation-reference.json`
and `mutation-provider.json`. Validation loaded the current provider explicitly
with importlib against the untouched native wheel from `f8f59a9` and gx.19 source
wheel. It did not modify either wheel or the installed official package.
This is provider-level development evidence, not clean packaged source-cutover
acceptance. The oracle does not cover the complete historical argument domain.

The source recipe still replaces rotate only. Array operands, object-held
builtin values and explicit custom operators remain necessary before activating
translate/scale. The shared scalar dispatcher currently rejects those inputs;
no public capability restriction is introduced by this unactivated provider.
Skew, matrix composition/inversion and the full C0–C9 acceptance remain open.

## Builtin object scalar prerequisite

Commit `4304f66` adds shared arbitrary-precision signed integer addition and
multiplication and a builtin scalar bridge. The provider now accepts exact
Python bool/int/float/complex pairs from object-backed matrix elements without
delegating their arithmetic to Python operators. Foreign and array operand
protocols are still pending; the static source recipe remains unchanged.

CPU compilation passed. An independent generated Rust harness compared 1,456
integer operations against Python, including inputs up to 4,036 bits. Its source
and executable are retained in `C:/Windows/Temp/gx-affine-builtin/`.
`tools/builtin_binary_oracle.py` additionally compared the untouched render wheel
built from the clean `4304f66` checkout against official Python builtin arithmetic:
3,528 cases, zero differences in result type, integer value, floating/complex
bytes and exceptions. Reference and report are `reference.json` and
`build/oracle.json` in that directory; the build log and untouched wheel are
under `build/`. These prerequisite checks do not establish complete mutation
cutover, array/custom-operator support or whole-product acceptance.
