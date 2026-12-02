# Typed native bivariate color mapping

Four standard source methods now declare work to the shared CPU color authority: `BivarColormapFromImage.__init__`, `SegmentedBivarColormap._init`, `BivarColormap._clip`, and `BivarColormap.__call__`. The implementation separates typed table construction, masked coordinate clipping, and typed lookup/opacity publication in `color::bivariate`.

FromImage copies RGB(A) data, converts only uint8 to binary32/255, and retains every other validated real dtype, including uint64 and non-native byte order. Three-channel alpha uses the same storage. SegmentedBivar preserves the original four-corner bilinear arithmetic order and publishes binary64 RGBA. Initialization accepts empty dimensions and N=0 where the upstream operation accepts them.

Square, ignore, circle, and circleignore policies retain coordinate dtype and explicit masks. Circular operations reproduce masked-array promotion to binary64, intermediate masked data, and invalid-power fill behavior before assigning back to the input dtype. Float coordinate scaling retains binary16/32/64 precision. Indices retain integer precision; explicit masks suppress NaN inference in the same way as upstream, including IndexError for an unmasked NaN when another entry supplies an explicit mask. Different coordinate shapes retain upstream broadcasting/index failure boundaries.

The bridge invokes dynamic `_init` and `_clip` callbacks, copies input coordinates before mutation, reads the current mutable LUT on every call, and preserves output storage. Opacity and bytes use the common typed policies. Native ndarray writeback now handles empty zero-stride views without constructing an invalid Rust mutable view and still rejects read-only storage.

## Verification

- 192 independent table, 144 masked coordinate, and 120 typed lookup cases pass in three Rust aggregate tests.
- 656 unchanged-Matplotlib public API cases pass against both the direct provider and an independently compiled original-sdist gx.12 source wheel. The suite covers six LUT dtypes, five coordinate dtypes, four domain shapes, byte/alpha paths, masks, scalar/empty/mismatched shapes, and 24 dense 256-point circle/mask/precision samples.
- Six static boundary groups pass: source copy/dtype/byte order, mutable LUT and explicit clip callback, empty strides, explicit-mask NaN error, read-only empty writeback, and poisoned old NumPy clip/linspace guards.
- 478 Multivar cases pass again in both provider and static environments. CPU strict Clippy passes.
- `native-color-bivariate-checks/manifest.json` records binary, source-manifest, recipe, and fixture SHA values. gx.12 is an interim snapshot; its SHA identifies the exact artifact.

## Remaining boundaries

The public `lut` circular display mask, resampling grid generation, slicing/export helpers, complex/object data, ndarray-subclass numerical overrides, and exact exception-text parity remain separate migration work. Floating-error policy publication awaits integration with the now available shared native diagnostics module. This batch verifies values, dtype, tested mutation/callback semantics, and error classes; it does not claim full warning or arbitrary extension parity. No implicit element limit was introduced.
