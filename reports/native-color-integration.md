# Native LUT, RGB and image integration

This frozen batch follows `native-color-boundaries.md`. It completes the adapter-side built-in LUT initialization and RGB pass-through routes, and shares the color declaration decoder/LUT with resident images. Standard facade setters and query mutation authority remain explicitly separate C7 work.

## Implementation

`color/table.rs` constructs Listed and LinearSegmented tables from declarations. It owns sampling positions, gamma, segment search/interpolation, clipping, and under/over/bad rows. F16/F32/F64 segment declarations retain their intermediate arithmetic precision. The CPU `ColorTable` bridge exposes stable compatibility arrays and byte queries. `frontend/color_tables.py` parses color-language declarations and calls explicit external channel functions at native-generated positions; built-in `_init` and `_create_lookup_table` are not called during adapter initialization.

`color/rgb.rs` implements RGB/RGBA conversion, dtype retention, alpha behavior, NaN handling and channel masks. Both scalar mapping and RGB consume the same owned source decoder. `ScalarMapping.rgb` returns a native RGB owner with stable data/mask query identities. Float16, float32, float64 and uint8 behavior is frozen independently. Masked uint8 RGBA promotes to float64 and preserves masked channel backing values; RGB produces float32. Standard masked floating RGBA input-alpha side effects are reproduced in the native binding. Byte conversion and NaN-copy cases preserve the original source.

The shared collection helper routes exact built-in Colorizer RGB inputs to the native owner. QuadMesh hot frames compare owner/face-array identities and avoid repeated color conversion or `tobytes` scanning. External custom callbacks retain content-sensitive synchronization because they may return and mutate the same buffer. Native-mapped PathCollection colors are validated by native ingestion instead of scanning the full RGBA array again in Python.

AxesImage uses the shared native-generated LUT. Its existing resident scalar texture, GPU normalization and LUT-upload path remain in use. Raw scalar arrays and masks are ingested natively; conversion to float32, mask sentinels and infinity checks no longer execute as Python NumPy scans. RGB mask rejection also occurs natively. A typed `ImageProfileError` preserves the existing frontend UnsupportedProfileError boundary; invalid input leaves the accepted native image unchanged. The image profile itself remains unchanged: exact Normalize, supported built-in colormap classes, and uint8 RGB/RGBA.

## Evidence

- Three core aggregate tests pass: existing 780 normalization values / 1560 exact RGBA rows / 40 autoscale cases, plus 47 LUT initialization cases and 84 RGB data/mask/dtype/error cases from independent Matplotlib 3.11.2 / NumPy 2.5.4.
- LUT floating values use a 2e-14 absolute tolerance and compare byte channels exactly. RGB values, masks and dtypes compare exactly.
- The unmodified wheel in `output/color-complete-wheels` was extracted to `output/color-complete-site`. The 42-test run passes the three native color suites, private image contracts, imshow product contracts, grid product contracts and native Quiver contracts.
- Guards forbid official LUT initialization/mapping, the official RGB solver, Python image mask filling/finite scanning, and hot-grid native color-buffer conversion.
- Render-enabled bridge Clippy passes with `--no-deps -D warnings`. The captured dependency output contains eight unrelated missing-doc warnings in the concurrent logit formatter work; color code adds none.

`native-color-integration-checks` contains the terminal result summary, core/Clippy logs and artifact/source hashes. Hashes describe this working batch and its tested artifact; they do not attest a whole-repository clean-checkout build.

## Remaining facade boundaries

`LinearSegmentedColormap.set_gamma` still eagerly calls the official initializer before adapter synchronization; a fixed-source facade setter must delegate to the new native table constructor. User callback implementations, FuncNorm and custom Norm/Colormap/Colorizer classes retain their explicit callback boundary. Color string parsing remains declaration work in Python. Current standard getters require one compatibility ndarray per changed mapping; C7 should delegate lazily to the native queries and close unannounced writes through getter-returned storage. These remaining boundaries are not exceptions to final acceptance, and this batch makes no final performance claim.

The only shared `gx-python/src/lib.rs` additions from this batch are `mod color_table`, the CPU `ColorTable` registration, and the render-gated `ImageProfileError` registration. The exception is defined in `images.rs`; all referenced module files are included in the frozen file list.
