# C07 Image Figure Target Preparation Implementation Plan

**Goal:** Make existing Image pipeline capable of Figure's depthless sRGB sample1/4 targets, retaining legacy encoded/depth behavior.
**Architecture:** Add `create_pipeline_for_target(device,layout,format,depth:Option<TextureFormat>,sample_count)` with a shared builder. Original create_pipeline remains encoded-premultiplied fs_main + Depth32Float Less/write. New sRGB path decodes authored encoded-premultiplied texels/LUT by unpremultiply → sRGB decode → linear premultiply, with alpha zero safe. Sampling/nearest/normalization/LUT index logic remains shared. This is native target preparation, not Python imshow support or mixed Figure acceptance.
**Tech Stack:** Existing Rust/wgpu30/WGSL/offline locked dependencies.
**Spec:** reports/c07-2d-capability-map.md; existing image shader/request/scene contracts, Figure TARGET_FORMAT.
**Execution:** Native/self-review already authorized, independent reviewer unavailable.

## Constraints / Review focus
- Preserve legacy encoded Rgba8Unorm factory behavior even when supplied an explicit target format, as with Marker legacy compatibility.
- Preserve sample count/format/depth exactly; no silent downgrade; target constructor rejects invalid configurations through wgpu validation.
- Existing image texture stores premultiplied encoded RGBA8. Decode AFTER unpremultiplication; avoid double transfer and alpha-squared. Low-alpha integer quantization is a known retained storage limit, not recovered precision.
- GPU tests include directRGBA and scalarGPU/LUT, opaque midgray, transparent saturated channels, half-alpha over white/red, global alpha, order with different depth, origins/extent reversals and nearest sampling where applicable.
- Default ignored hardware tests must explicitly execute; CPU test pass alone is not GPU evidence. No new install/download/system/baseline edits or unsafe allowance.
- RESIDENT_CACHE_LIMIT256 is an existing eviction cache, not a public image-count cap; do not add arbitrary data caps.

## Tasks
- [x] Run legacy image CPU and explicit GPU baseline, preserve failures if any.
- [x] Add explicit sample1/4 low-level image target tests using actual pipeline/bindings/textures/readback. Capture missing new factory red.
- [x] Implement additive target factory and shared shader color-domain conversion. Retain old entrypoint/transfer/depth and all sampling logic.
- [x] Run new2 hardware tests, legacy image CPU/GPU, Figure/mixed Marker regressions and all-features compile; scoped changed-file lint report without claiming full-core lint green.
- [x] Archive raw logs/current source hashes/status and bounded report; selective commit. Update capability map honestly: Image Figure/Python still unconnected. Next stage image renderer transaction/per-image transforms and mixed Figure before typed NumPy/AxesImage adapter.

## Explicit non-goals

No new ImageRenderer lifecycle API until its transaction path is integrated/tested; no Python wheel rebuild presented as imshow support; no image demo through fake Rect pixels. General fill, C07 overall, mandatory3D, export/window/interaction remain separate.

## Executed checkpoint

NATIVE_IMAGE_TARGET_PREPARATION_PASS.2 explicit target GPU methods (sample1/4, direct/scalar, spatial origin/reversal and alpha/order subcases) PASS. Legacy28 CPU/5 explicit GPU, Figure12/mixedMarker5/selection3 PASS. all-features/gpu-only and bridge scoped strict lint pass. Core gpu-image strict library lint24 diagnostics in unchanged files, no full-HEAD comparison. ImageRenderer lifecycle/mixed Figure/Python imshow still unconnected. No wheel rebuild or product image acceptance claimed. See reports/c07-image-target-preparation.md and archived source/log hashes.
