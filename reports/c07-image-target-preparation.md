# C07 Image Figure Target Preparation

**Status: NATIVE_IMAGE_TARGET_PREPARATION_PASS. Python imshow remains NOT_IMPLEMENTED.**

## Why this step exists

Existing native ImageRenderer/ImageScene own image data, normalization/LUT/nearest sampling, dirty regions, uploads and rollback. Their old pipeline writes encoded-premultiplied RGBA to Rgba8Unorm with Depth32Float Less/write. Current Figure uses Rgba8UnormSrgb with no depth, actual sample1/4 attachments and ordered drawing. Reusing the old pipeline directly would violate attachment and color-domain contracts.

Additive `image::create_pipeline_for_target(device,layout,format,Option<depth>,sample_count)` and `create_bind_layout` exports provide explicit target compatibility. Shared internal builder retains requested format/sample count/depth. New None-depth pipeline follows draw order; Some-depth retains old Less/write behavior. Invalid sample3 is rejected, never silently reduced.

Original create_pipeline remains its existing encoded-premultiplied fs_main with Depth32Float; ImageRenderer::new is unchanged. No old depth route moved to new semantics. New factory selects fs_linear only for sRGB attachment formats; non-sRGB remains encoded. No ImageRenderer lifecycle, mixed Figure or Python bridge feature change yet.

## Color-domain conversion

One shared `shade_encoded` keeps the old texel selection, norm/clip/NaN/sentinel/LUT and collection-alpha logic. Existing resident directRGBA/LUT textures contain **encoded premultiplied** u8 channels. For sRGB targets, unpremultiply by combined alpha, decode sRGB straightRGB, then multiply by combined alpha exactly once. Alpha<=0 returns zero, including malformed saturated RGB with zero alpha. Decoding the already premultiplied bytes would darken semi-transparent image data; decoding twice would brighten opaque midgray.

Resident8-bit premultiplication is lossy at low alpha. Dividing those bytes cannot recover original straight values; this step does not claim exact straight-RGBA float fidelity or change legacy storage. Nearest-only behavior remains explicit; no bilinear/filter/colormap product support is granted.

## Tests and actual hardware

Plan docs/superpowers/plans/2026-11-27-c07-image-target-preparation.md. Raw output/c07-image-target/ logs unchanged; archives reports/c07-data/image-target-* normalize trailing whitespace/final empty lines only.

- Pre-change legacy image baseline28 CPU PASS /5 default ignored;5 explicit GPU PASS, no skip-as-pass. No baseline fixture changes needed.
- New red: missing create_pipeline_for_target import E0432; actual test code otherwise compiles after implementation.
- **2 explicitly executed hardware target methods PASS**: sample1 and sample4 on Intel Iris Xe/DX12 driver31.0.101.4502. Each uses actual pipeline/layout/uniform ABI and resident-format textures, one color-only pass, optional resolve, submit and explicit readback. Both directRGBA8 and scalarGPU/LUT arms exercised.
- Opaque128gray outputs128; half-alpha premult64/alpha128 over white≈205 and over red≈205,93,93; opaque128gray with globalalpha.5 also≈205 over white; zero-alpha saturated input leaves background; reverse order yields red. Deliberately different depths0.1/0.9 prove no-depth order, tolerance2 RGB at interior and outside clear/alpha255 checks.
- Additional spatial subcases: distinct2x2 red/green/blue/midgray, both direct/scalar paths, Lower/Upper origins and independently reversed X/Y extents; all four interior texels exactly match expected channels at both target samples. Nearest boundary/noninteger-ratio exhaustive proof remains in historical CPU/legacy tests, not re-established by this2x2 integer-scale fixture.
- Post-change legacy image28 CPU /5 explicit GPU PASS; original Figure12 /mixed Marker Figure5 /selection3 PASS with image+marker+fill+text features. Core all-features check and bridge scatter scoped strict all-targets no-deps lint PASS.
- Core strict gpu-image library lint **NOT GREEN**:24 diagnostics, all in unchanged scene/3D/surface files. This feature set differs from marker-only22 and mixed-marker/text34; no same-feature full-HEAD comparison, no historical-count equality claim. Baseline already warns irrefutable scene pattern and unused scene token; lib-test adds unused existing FrameUploads helpers. No new lint exemptions.

Tests use Queue::write_texture for low-level fixture setup. They do **not** exercise ImageRenderer staging, FrameUploads integration/recovery or the mixed Figure transaction with images. They are attachment/color/sampling gates only, not upload throughput/performance/device-loss acceptance.

## Scope and next connection

No Python wheel rebuilt; latest Python product remains the earlier bounded bar-border wheel. Standard Axes.imshow still explicitly rejected. No image GUI/demo/fake Rect-pixel implementation and no claims of Python image support. No installation/download/dependency/unsafe/system/baseline changes.

Next: ImageRenderer explicit target configuration and prepare/abort/commit lifecycle with shared Figure FrameUploads, independent transform per image and ordered Rect/Stroke/Text/Marker/Image items. Then Rust-owned typed NumPy image session and official AxesImage adapter, actual wheel pixels/set_data/extent/origin/clim/cmap/profile rejections. Existing cache limit256 is a residency eviction limit, not a public cap on total image count.

C07 part3 remains open. General Fill, broader scatter, required3D, output/window/interaction and core backlog/OOM/device/lint risks remain separate. C09/C10 closed declarations unchanged. Native/self-review only; no independent reviewer interface.

Evidence records precommit HEAD a98405e plus dirty source and SHA256/runtime/raw-log identities, not a clean-source product run.

```bash
cargo test -p matplotlib-gx-core --features gpu-image --lib depthless_image_target --locked --offline -- --ignored --test-threads=1 --nocapture
cargo test -p matplotlib-gx-core --features gpu-image --test gpu_image_contract --locked --offline
cargo test -p matplotlib-gx-core --features gpu-image --test gpu_image_contract --locked --offline -- --ignored --test-threads=1
```
