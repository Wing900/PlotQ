# Masked Asinh source stages

MaskedArray Asinh and inverse Asinh now use the shared native divide/unary/multiply pipeline. Source mask composition, safe-division domain and signed-width absolute rules run in core/bridge batch stages. Storage recovery uses native boolean-by-integer selection, native arithmetic and a selected-copy cast query. Python retains array shape/dtype metadata, MaskedArray wrapping and the original operation/publication ordering. There is no Python element loop and no old numerical ufunc call.

Division suppresses divide/invalid locally, then merges nonfinite/domain and source masks. Its masked-data multiplication and addition execute under the enclosing policy, including the original swallowed-error recovery boundary. Unary wrapping preserves subclass, fill value, hard-mask and shared-mask metadata. NumPy scalar left multiplication has its distinct ufunc wrapping path; Python scalar left multiplication uses masked arithmetic storage recovery. Callback mutations to source data/mask/width and global error policy remain visible at the corresponding source stage.

Selected copies preserve unchanged raw storage. Half/single widening uses the shared codec. The new direct `half_storage::pack_double` converts binary64 to binary16 without a binary32 intermediate; it reuses the nearest-even shift primitive and preserves NaN payload/signaling storage. It reports finite overflow and inexact tiny conversion flags without manufacturing another math evaluation. Existing `cast_float` contracts remain unchanged.

## Verification

- 7,392 official Matplotlib/NumPy cases: raw and full Transform entrypoints, seven dtypes, normal/extreme/SNaN values, vector/scalar/matrix/empty, masks including nomask, nine width prototypes, plain inputs with masked widths, forward/inverse. Exact data bytes, dtype/shape, scalar/sentinel identity class, mask/nomask, fill/hard/shared-mask flags and diagnostic messages.
- 112 independent callbacks: source mask/data and mutable width mutation, immutable width replacement, policy/callback/buffer changes and exceptions. Source callback contexts and later operation state are exact.
- Two Python contracts: selected-copy values/status across nine floating dtype pairs and three selections; shared helper guard forbids old masked divide/multiply, unary and copyto while preserving a MaskedArray subclass.
- Direct binary64-half: 190,476 official midpoint-neighbor, overflow, NaN and signed-zero records, exact bits/status. Existing 190,472 binary32-half records, all half storage roundtrips, and eight rounding/pending-flag FENV modes pass together.
- Native integer-minimum domain test checks the finite quotient case where source wrapping absolute changes mask classification.
- Plain-stage regressions: 1,764 values, 96 callbacks and 720 transform override cases pass.
- CPU `--no-default-features` strict Clippy passes.

Development and validation occurred in an isolated worktree based on acda299 with the frozen Asinh plain dependency copied in. The source manifest distinguishes the migration files from that dependency. No installed Matplotlib files were changed. Other builtin transform transcendental diagnostics remain separate work; this increment closes the staged MaskedArray Asinh path rather than claiming all C3 computations.
