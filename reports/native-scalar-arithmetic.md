# Native scalar arithmetic prerequisite

The native scalar leaf evaluates already resolved, same-dtype operands for
addition, subtraction and multiplication. It retains integer scalar overflow
events, independent complex products, half storage conversion, NaN payloads
and the caller's floating rounding mode. It shares the existing typed storage,
numeric runtime and diagnostic publication modules. Array SIMD/FMA arithmetic
remains a separate existing protocol.

This is a prerequisite for ordered affine matrix mutations. It does **not**
replace `Affine2D.translate`, `scale` or `skew`. Operand promotion, mixed-type
scalar-versus-ufunc dispatch, weak Python arguments, object operators and
source-ordered matrix callbacks still require integration. The interface accepts
zero-dimensional storage whose dtype has already been resolved; calling it for
every pair of arbitrary Python values would be incorrect. Bool subtraction has
no arithmetic loop and is rejected as an invalid leaf declaration.

The default integer mode records the pinned Windows NumPy compiler fallback.
`absolute_guard` preserves its asymmetric signed-minimum warnings;
`checked` explicitly selects compiler-intrinsic overflow semantics. Floating
NaN register priorities are also pinned Windows wheel behavior. Other source
builds require independent validation before declaring this protocol equivalent.

## Evidence

Implementation: `49b5930`; source notice and rounding coverage: `ed5f794`.
The untouched render wheel at `ed5f794` has the identical native extension bytes
as the numerically verified `49b5930` wheel. Its 76 Python provider files match
the clean checkout. All 13 declared notices match the wheel metadata/archive.

- 31,952 independent NumPy scalar comparisons match result type, dtype, exact
  bytes and warning order/message.
- 30,000 additional comparisons match across four Windows rounding modes;
  each mode remains unchanged after evaluation.
- Four ABI checks cover read-only, unaligned and swapped storage; separate
  diagnostic publication; forbidden host NumPy arithmetic; and invalid inputs.
- Existing GX affine integration retains four exact frames, 345,600 pixels and
  26 native rotation calls. This is regression evidence, not scalar cutover.
- CPU-only compilation passes. Render Clippy retains 31 pre-existing warnings
  and no warnings in the new files; strict warning-free acceptance is open.

The first candidate `342c4bc` had 297 differences. Nine were signed-64 multiply
warning differences; the remaining 288 were NaN operand selection. The failed
report remains in the evidence directory. No tolerance or warning comparison
was removed to obtain the final match.

`native-scalar-arithmetic-integration-acceptance.json` records hashes, artifact
identities, commands and exact validation scope. The complete C0–C9 migration,
full capability inventory, performance target and final acceptance remain open.

Source references and the retained BSD license are documented in
`src-core/gx-engine/src/numeric/typed/NOTICE.md`. The independently captured
official environment uses NumPy 2.5.4 and Python 3.12.1.
