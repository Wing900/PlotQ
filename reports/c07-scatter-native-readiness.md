# C07 Scatter Native Target Preparation

**Status: NATIVE_MARKER_TARGET_PREPARATION_PASS. Python scatter remains NOT_IMPLEMENTED.**

MultiAxes delivery committed separately as `0c211b0`; its raw36-product/35-binding/23-reference evidence is unchanged. This checkpoint begins the next2D family through the existing Marker primitive, without changing the Python backend/render feature or claiming a mixed Figure acceptance.

## Existing native baseline and corrected fixture

Before production changes, `gpu_marker_contract`:20 CPU PASS,10 ignored; explicitly running all10 ignored GPU cases yielded9 PASS/1 FAIL. Original failure: `partial_overlap_composites_in_point_order`, both sampled pixels white.

The fixture used `s=36,dpi=72` (6px side), centers48/64 (16px apart) and sampled x56. No squares overlap there. It also changed the entire collection from red to blue together with point order, so even nonwhite colors would not isolate ordering.

Corrected fixture:32px squares (`s=1024`), centers48/64, identical red fill/blue6pt edge in both scenes. Swap only point order. At x50/y64 the later square's blue edge covers the earlier square's red face, while the reverse order yields red. Native exact assertions `[0,0,255,255]` and `[255,0,0,255]` PASS; independent official Agg fixture asserts the same facts. No production point-order code was changed. Corrected baseline10/10 GPU PASS before new pipeline code. Original logs retained.

## Additive target API

`primitives/marker/pipeline.rs` now provides:

```rust
pub fn create_pipeline_for_target(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    color_format: wgpu::TextureFormat,
    depth_format: Option<wgpu::TextureFormat>,
    sample_count: u32,
) -> Result<wgpu::RenderPipeline, MarkerError>;
```

It reuses one pipeline builder and the existing descriptor/storage layout, geometry and coverage functions. `None` depth admits the Figure-style color-only pass; explicit Some(depth) uses existing LessEqual/depth-write behavior. No alternate sample count or format is substituted.

Legacy `create_pipeline(device,layout,color,depth,samples)` retains its original `fs_main` shader entry and depth state. MarkerRenderer::new is unchanged and still creates the old depth pipeline. No resource-cache/upload/scene coordinator behavior was altered.

### Color contract is part of target compatibility

Legacy marker scene target is4x Rgba8Unorm, holding encoded-sRGB premultiplied bytes. Figure target is Rgba8UnormSrgb, expecting linear premultiplied fragment output before automatic sRGB transfer. Merely deleting depth would encode color twice.

`marker.wgsl` now shares `shade` across two entrypoints: original fs_main returns encoded premultiplied RGB; new fs_linear returns linear premultiplied RGB. The target factory selects fs_linear for an sRGB attachment. Existing coverage, alpha application and face/edge order remain shared; no formula was rewritten to compensate reference pixels.

## TDD / real device evidence

Raw logs `output/c07-scatter-native/`; selected archive `reports/c07-data/scatter-native-*` (trailing whitespace normalized in archived text only).

- New tests first failed compilation at missing `create_pipeline_for_target` (E0432), captured in depthless-red.
- **2 explicit hardware tests PASS** on Intel Iris Xe/DX12 for sample1 and sample4, actual sRGB target, depth attachment absent. Buffers use existing64-byte InstanceDescriptor/CollectionUniform encoders and existing point format; real shader draws and readbacks, not pipeline creation alone.
- Each sample mode tests opaque128-gray and128-gray alpha128: gray alone over white, red→gray and gray→red order. Expected approx128 opaque,205 half-gray over white, `[205,93,93]` half-gray over red and exact-red reverse (2byte RGB tolerance). These follow sRGB decode→linear source-over→encode; pure red/blue would hide repeated transfer.
- Unequal uniform depths0.1/0.9 deliberately conflict with depth sorting: depthless output follows draw order. Background outside the marker stays white; target resolve/readback succeeds at4x. This is not an exhaustive shape/AA-edge/image parity test.
- Final old marker **20 CPU PASS**, **10 explicitly run GPU PASS**. Ignored cases in the default CPU invocation are not counted as successful GPU tests.
- Existing Figure12 + resident selection3 mandatory hardware PASS; core all-features compile PASS. All unchanged Figure product support remains separately tied to the previously built multiAxes wheel; no new Python wheel was built because gpu-marker is still absent from Python render feature.
- Official reference catalog **25 PASS**, in independent Agg process (23 earlier plus2 marker methods). Product has no Agg fallback.
- Strict `cargo clippy -p matplotlib-gx-core --features gpu-marker --lib --no-deps -- -D warnings` is **NOT GREEN**,22 diagnostics in unchanged3D/surface files; exact locations archived, no new exemptions. No full-HEAD control comparison was run in this checkpoint. The gpu-marker lib-test build also reports two unused existing FrameUploads test helpers. No claim of whole-library lint cleanliness.

## Boundaries and remaining work

See `c07-2d-capability-map.md` for bottom-layer→Figure→Python→default→evidence mapping. It documents why Image/Fill/Marker existence does not equal standard Python support.

**Still missing:** MarkerRenderer target configuration, per-collection independent transforms, mixed Rect/Stroke/Text/Marker Figure transaction/order, resource recovery/resize ownership, typed Rust/NumPy collection store, official PathCollection adapter, real-wheel scatter updates/removal/multiAxes/close and an actual scatter image. Native scene scalar size/style does not implement per-point sizes/colors or masked/nonfinite offset semantics.

An independent official fact also exposes `MarkerShape::visible_height(^)` helper disagreement: native helper/tests say1.5*k, official normalized path bbox height is1*k. This was not repaired here and is not a validated triangle contract; first proposed Python scatter domain is circle/square until the triangle geometry/extent/budget path is separately audited. No silent substitution.

C07 overall open; C09/C10 closed declarations unchanged. No dependency/download/environment/unsafe policy changes. Native execution/self-review only; independent reviewer unavailable. Plans are execution records, not product acceptance grants.

## Reproduce

```bash
cargo test -p matplotlib-gx-core --features gpu-marker --test gpu_marker_contract --locked --offline
cargo test -p matplotlib-gx-core --features gpu-marker --test gpu_marker_contract --locked --offline -- --ignored --test-threads=1
cargo test -p matplotlib-gx-core --features gpu-marker --lib depthless_marker_target --locked --offline -- --ignored --test-threads=1 --nocapture
```

Precommit source HEAD and hashes of changed source/evidence are in `scatter-native-evidence.json`; no evidence rewritten to imply a clean committed-source build. Runtime logs name actual backend/sample formats. Final commit follows evidence collection.
