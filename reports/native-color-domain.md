# Shared scalar color domain audit

Baseline: local Matplotlib 3.11.2, NumPy 2.5.4. This is an implementation progress record, not product acceptance.

## Existing product acceptance

`frontend/artists/axesimage.py` explicitly accepts exact `Colorizer`, exact `Normalize`, and exact `ListedColormap` or `LinearSegmentedColormap` for scalar images. Its discrete LUT has 2–4096 regular bins; bounds must be finite and ordered. RGB/RGBA input uses uint8, and scalar image alpha must be finite scalar in [0,1]. The image renderer already has resident scalar textures, LUT textures and GPU linear normalization. That renderer-specific resource contract should remain reusable.

`quiver.py`, `quadmesh.py`, `paths.py`, and vector `pathcollection.py` call official `update_scalarmappable` without a norm/colormap whitelist. They therefore inherit built-in and user-defined Norm, Colormap and Colorizer behavior whenever resulting colors satisfy their existing renderer profile. Migrating them cannot introduce the image whitelist or reject custom callbacks. Built-in exact types can dispatch to the native numerical owner; custom classes, FuncNorm functions and multivariate callback behavior need an explicit Python callback boundary.

## Shared native representation

The new device-independent `color` module separates normalization (`NormSpec`, automatic bound resolution), numeric precision and masking (`Sample`), float coordinates versus exact integer indices (`Lookup`), and straight RGBA rows (`ColorLut`). Image-specific premultiplication, GPU allocation and 4096-bin limits do not belong in the shared LUT representation. The existing image `LutSpec` remains unchanged pending a deliberate bridge to its GPU resource encoding.

Built-in variants: Normalize, CenteredNorm, TwoSlopeNorm, PowerNorm, LogNorm, SymLogNorm, AsinhNorm, BoundaryNorm and NoNorm. Integer NoNorm values enter `Lookup::Index` directly and retain unsigned 64-bit range through i128. BoundaryNorm casts to int16 after region interpolation. FuncNorm and user classes remain outside this enum.

Important upstream behavior: float32 normalization preserves in-place rounding; SymLog/Asinh masked-array arithmetic can promote to float64; TwoSlope interpolation always returns float64. SymLog float32 endpoint rounding can select an over color. A nonempty explicit mask overrides automatic NaN detection in Colormap, allowing an unmasked NaN to select the first row. BoundaryNorm sends NaN through digitize's final bin. Transparent-zero bad color suppresses supplied alpha; bytes=True truncates rather than rounds.

## Current evidence and remaining work

`tools/color_normalization_oracle.py` freezes 520 independently computed normalizations, and 1040 corresponding exact RGBA rows across nine algorithms (including both ascending and descending BoundaryNorm), two float dtypes, clip on/off, and absent/scalar alpha. `cargo test --locked -p matplotlib-gx-core --lib color::` passes the aggregate oracle test. Normalized floating values use dtype-dependent numerical tolerances; RGBA comparisons use exact equality. Core and CPU Python bridge Clippy with warnings denied pass.

The CPU `ScalarMapping` class is registered without a render feature. It holds copied scalar data and exact integer indices in native storage, shares that source across restyles, computes RGBA in Rust, and caches a compatibility ndarray on explicit `query_rgba`. Failed replacement calculations leave the previously accepted owner and ndarray unchanged.

`frontend/scalar_colors.py` now supplies shared declarations for Quiver, QuadMesh, PathCollection, and the other path collection adapters. Built-in mapping uses the native owner, while custom Norm/Colormap/Colorizer implementations retain their explicit Python callback. Compatible face/edge ndarray identity remains stable on hot frames. Style mutation through norm setters and cmap LUT changes is recognized; public `set_array` accepts new copied source/mask storage. The helper queries one ndarray per mapped revision; a later fixed-source facade should make this query lazy rather than requiring an ndarray before draw.

This batch does not establish full domain coverage. Float16 and raw RGB still use the existing built-in Python path; this is a temporary uncompleted migration boundary, not a final exemption. Image GPU LUT/normalization remains on its existing resource path. Empty automatic bounds, all-masked CenteredNorm, mutated BoundaryNorm internals, and direct mutation of getter-returned array/alpha storage need additional contracts and native/facade revision handling. The standard setters are covered; unannounced in-place writes through getters cannot yet invalidate native storage. LUT initialization still calls the official colormap initialization, then passes its discrete declaration to Rust. No performance or final API-compatibility claim is made.

The wheel-level tests cover 80 norm/dtype/alpha combinations with exact color equality, uint64 direct-index extremes, NaN clip bounds, legacy Normalize call guards, stable hot ndarray/owner identity, in-place norm property setters, custom callback invocation, invalid-norm atomicity, and `set_array` mask/caller-copy lifetime. Additional product coverage uses the existing Quiver and math-engine contracts. Final artifact hashes and logs live in `native-color-checks`.

Final frozen batch: `output/color-wheels-acceptance/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl`, unpacked unchanged into `output/color-acceptance-site`. `test_native_scalar_colors`, `test_native_quiver_product`, and `test_math_engine_product` pass 18/18. Two independent processes using `tools/quiver_pixel_reference.py` produce 36/36 exactly matching frames with the same native binary hash. The frozen reference adapter executes the original project geometry and official scalar mapping; it is not shipped in the wheel. `tools/color_evidence.py` records working-source and artifact hashes without claiming whole-repository clean-checkout provenance.
