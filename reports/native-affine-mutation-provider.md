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
