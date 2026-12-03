# Native complex fixed-location selection

The direct provider and the existing Axis declaration adapter now preserve both
components of complex fixed locations. Their result remains a view of the
original source array, with its dtype, byte order and writeability. Unbinned
requests return the original object and do not invoke `raise_if_exceeds`.

The core magnitude/reduction stage distinguishes scalar and SIMD source loops.
The SIMD formula follows the pinned NumPy 2.5.4
[complex absolute implementation](https://github.com/numpy/numpy/blob/v2.5.4/numpy/_core/src/umath/loops_unary_complex.dispatch.c.src).
Process metadata declares fused versus separate arithmetic. The bridge retains
the source storage's native byte order, alignment and stride classification;
it does not infer these from its contiguous transport copy. Windows long complex
storage retains its scalar loop despite sharing binary64 component size.
The NumPy BSD license is retained at
`src-core/gx-numeric-runtime/native/NUMPY-LICENSE.txt`.

Scalar warnings are published between native stages. A bounded, temporary
selection object retains the current and candidate array views. After a warning
callback, the next stage rereads mutable source data; replacing `locator.locs`
affects later candidate slices while the current winner retains its original
array identity. Exceptions discard the continuation. No Figure cache, old
numeric solver, or runtime source patch is introduced.

## Evidence and scope

The initial hypot-only candidate `b317f6d` fixed the original imaginary-component
loss but failed 1,872 of 8,332 expanded comparisons. Near-equal magnitudes exposed
SIMD rounding differences, and negative binary32 strides exposed scalar warning
behavior. These failures remain recorded with their original artifact identity.

Candidate `8ad416a` is checked from a clean checkout, with the additional callback
driver at `f76d2b3` (runtime source identical). Two independent official 3.11.2
process profiles each compare 17,364 dtype/bin/storage cases and 144 warning
cases. Values, aliases, read-only state, warning order and callback mutations
match. The profiles are `X86_V3` and `baseline(X86_V2)`. Product and CPU-only
checks and exact wheel/log identities are recorded in the companion acceptance
JSON when complete.

This closes the complex provider defect. It does not activate the standalone
`FixedLocator.tick_values` source replacement. Object arrays, arbitrary subclass
callbacks and noninteger bin declarations still need direct-entrypoint contracts.
The whole C2/C7 scheduling and cutover work, remaining capabilities and C8/C9
resource/performance acceptance remain open.
