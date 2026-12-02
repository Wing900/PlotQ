# Scalar color callback and dtype boundaries

This batch follows `native-color-domain.md`. It closes float16 normalization and the audited empty/all-masked autoscale cases, and fixes publication after user callbacks. Image/RGB/LUT initialization and the previously recorded facade mutation boundaries remain separate work.

## Callback transaction

`ScalarMapping.prepare` creates a CPU-owned `ScalarSource`. `resolve_limits` computes only automatic limits. The frontend publishes limits through the official properties, allowing their callbacks to run. It writes a field only if the norm object and that field still match the captured declaration; a callback's new bound is preserved. It then captures the actual norm, array, colormap and alpha declaration again. A changed declaration takes one final native solve without further bound writes. Nested synchronization also disables bound writes through a weak reentrancy set. There is no retry loop.

The native color owner is constructed after the callback phase. Failed computations preserve previously accepted colors. The independent official oracle covers a callback that changes vmax to 10 when automatic vmin arrives, checking both final RGBA and callback event order. A second contract reenters synchronization from each bounds callback and verifies exactly two notifications and final color consistency.

## Numerical and error boundaries

The CPU crate uses the already locked `half` 2.7.1 implementation, and rust-numpy enables its half feature. `Precision::F16` retains binary16 storage rounding in the existing normalization/LUT algorithms. No Python conversion to float32 or separate float16 algorithm is used.

Automatic range resolution now preserves missing bounds for empty affine data. Empty PowerNorm and TwoSlopeNorm raise TypeError; scale-derived norms resolve their empty finite domain to zero. Fully masked reduction and CenteredNorm's mirrored setters retain the observed baseline behavior, including center=3 producing limits (6, 0) and ValueError. The bounds phase is separate from numeric validation, so callbacks can observe the same declared limits before a failing calculation.

The independent Matplotlib 3.11.2 / NumPy 2.5.4 generator now contains 780 normalized values, 1560 exact RGBA comparisons and 40 automatic-range/error cases. Wheel-level tests cover 100 dtype/norm/alpha combinations plus callback, source-lifetime and atomic-failure contracts.

## Validation

`output/color-boundaries-wheels/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl` was unpacked unchanged to `output/color-boundaries-site`. With that site and `tests/python` on PYTHONPATH, the baseline interpreter passed `test_native_scalar_colors`, `test_native_quiver_product`, and `test_math_engine_product`: 21/21. `cargo test --locked -p matplotlib-gx-core --lib color::` passes its aggregate oracle test; CPU bridge Clippy with `--no-deps -D warnings` passes. Builds set `CARGO_INCREMENTAL=0`.

Logs and artifact/source hashes are in `native-color-boundary-checks`. These hashes attest this working batch and its test wheel, not an entire clean-checkout repository build. The unexported `color/table.rs` draft belongs to subsequent LUT work and is excluded from this batch.
