# C07 Native Mixed Figure Images

**Status: NATIVE_MIXED_FIGURE_IMAGES_PASS. Python AxesImage/imshow remains unsupported.**

## Delivered contract

`FigurePrimitive::Image(u32)` indexes `FigureImages.requests`. Each `FigureImage` borrows full `ImageHandle` identity, an `ImageDraw` (extent, alpha, display clip) and its own `LinearTransform`. `FigureResources` holds optional image and marker authority; `OffscreenRenderer::draw_figure_with_resources(frame,service,resources)` supports both in the same transaction. Existing `FigureFrame` literals, `draw_figure` and `draw_figure_with_markers` remain valid; old entrypoints explicitly reject Image references without authority. Receipt adds optional native ImageStats.

Both authorities and all item clips/coverage are preflighted before renderer initialization or transaction preparation. Unknown indices, missing authority, foreign/stale handles, repeated request/index/handle and unreferenced requests reject. Duplicate handles are deliberately rejected because one resident params uniform cannot represent two simultaneous per-image transforms in one pass. Item clip and ImageDraw clip are resolved through existing clip machinery and intersected as integer target scissors. This preserves empty/scissor semantics and prevents a preceding primitive's scissor from leaking.

A dedicated cached `figure_image` ImageRenderer uses the additive explicit-target constructor with Rgba8UnormSrgb, no depth and the Figure's actual sample count. Legacy `ImageRenderer::new` still creates the old encoded/depth target pipeline. Image payload and LUT textures, dirty regions, params ABI, resident cache, nearest sampling and upload collector are reused.

Image preparation records texture/params writes into the stroke plan's **shared FrameUploads before compute/upload flush**. Rect, Stroke, Text, Marker and Image then encode in caller order in one color pass/clear, resolving sample4 once. One Queue::submit publishes the line plan and both native resident owners; a parked recovery prefix may add a second command buffer to the same submit. No ordinary draw wait/readback or Python callback is added. On prepare/encode error line, marker, image and text owners abort. ImageStats matrix/LUT/params bytes remain per-image; texture_copies/staged_texture_bytes/texture_ops observe the shared collector, not a separate image-only queue.

## Two actual defects exposed and fixed

1. **Signed view transforms:** old `quad_ndc` rejects nonpositive spans with `empty target`, despite LinearTransform accepting reversed axes. First runtime gate had2 failures on reverse-X views. Accept nonzero signed spans; build_params orders screen bounds and XORs view reversal with extent reversal, independently per axis. Existing positive-view formulas retain their result. New hardware spatial matrix uses directRGBA and scalar/LUT, both origins, independent reverse X/Y views and extent reversals, four distinct texels and sample1/4. This is geometry/orientation evidence, not arbitrary nonlinear transforms or full noninteger Agg parity.
2. **Omitted image LUT publication:** old ImageRenderer::commit updates every cached entry, even an image omitted from the frame. An omitted image's changed LUT could be recorded as resident without upload; restoring it reports lut_bytes0 and displays stale colors. New test fails with actual0/expected20. Commit now filters current scene owner and resident last_used==current frame; omitted entries never publish revisions/LUT shadows. Restored scalar image stages LUT20 bytes, zero matrix bytes and renders green. Abort remains conservatively invalidating all cached data/LUT/params, so this is correctness, not a cache efficiency claim.

## Actual tests

Hardware: Intel Iris Xe / DX12 / driver31.0.101.4502. All mandatory integration methods explicitly execute; no skip-as-pass.

- **7 mixed Image Figure GPU methods PASS**, combined gpu-image,gpu-marker,gpu-fill,text features. Actual sample1 and sample4 subcases in order/residency, partial-prepare recovery, spatial matrix, and all-five-primitives interleave methods. Remaining authority, clip/resize and omitted-LUT methods use sample4.
- Direct RGBA opaque midgray, independent views, Rect order; stable upload0; view-only params80 bytes/no matrix; one-pixel data update4 bytes; norm-only style zero matrix/LUT.
- Missing/foreign/stale/duplicate/unreferenced authority errors retain full previous RGBA. Clip intersection checks three outside points. Empty selection clears. Different scene owner cannot alias old slot. Resize invalidates old readback and reuses resident data on next frame.
- Two-image partial preparation: first data/alpha change stages, second NaN alpha rejects; previous RGBA intact, corrected retry equals cold byte-for-byte at samples1/4.
- All-five-primitives method includes actual text glyphs and resident Marker/Stroke/Rect/Image in the same pass. Moving opaque image before/after the other four changes expected red/green/yellow pixels and blue text presence. Receipts assert1 clear/pass/submit/buffer. Marker style staged before Image NaN refusal; retry including text/line/marker/image equals cold byte-for-byte at samples1/4. This one failure ordering is not every possible cross-product.
- **6 methods PASS** without gpu-marker/gpu-fill (gpu-image,text); combined-only interleave method is cfg-absent, not falsely counted as7.
- Legacy Image contract28 CPU PASS /5 default ignored; **5 explicitly executed GPU PASS**. Image library40 CPU PASS /2 default ignored, followed by explicit target pipeline2 GPU PASS.
- Existing Figure12 /mixed Marker5 /selection3 PASS; actual existing recovery4 GPU PASS. Recovery4 fixtures have no new image-specific forced saturation; image+recovery stress remains open.
- all-features and gpu-only core checks PASS. Python bridge scatter scoped strict all-target/no-deps lint PASS (compile/lint compatibility, no new Python product execution).
- Core combined-feature all-target strict lint remains **FAIL**: compiler summaries34 library /71 lib-test diagnostics, all collected paths outside this round's changed production files. Integration-target lint is not certified because the dependency library fails. Counts from distinct feature sets/build targets are not a same-baseline comparison. Existing fixture `latin_only` unused warning retained; no new lint allow was added to production.

Raw `output/c07-mixed-images/` logs unchanged; archived text under `reports/c07-data/mixed-images-*` only strips trailing whitespace/final blank lines. Initial red includes missing APIs plus fixture borrow/color/resize/clip constructor mistakes; those compile diagnostics are not32 runtime product failures. gpu-002 records genuine reverse-view failure, gpu-003 four passing methods, gpu-004 genuine omitted-LUT failure, gpu-005 seven passing methods. Evidence JSON records precommit HEAD962f90c plus dirty source and SHA256s; no clean-source/wheel claim. Native self-review, no independent reviewer interface.

## Boundaries and next task

No Python image session, NumPy ownership ABI or official AxesImage adapter yet; no Python wheel rebuilt, no imshow demo claimed. Existing public Python domain remains bounded line/scatter/bar/bar-border support. Next is Rust-owned image session, typed frame schema and official AxesImage frontend; only after fresh wheel GPU gates may `imshow` be advertised.

Audit also found legacy ImageScene::insert hard-caps slots at65536. This task neither adds a cap nor grants an unbounded image-count claim. Replace that inherited arbitrary limit with checked integer/device/memory accounting before exposing the new Python image session. Cache256 is a resident eviction threshold, a different mechanism. Wider dtype/colormap/normalization/mask/interpolation domains, precision at very low alpha, noninteger texel-center/Agg parity, true saturation/device-loss/OOM remain separate gates.

C07 parts1/2 retain bounded first versions; part3 advances to native image composition, general Fill and broader2D remain open. Required3D and output/window/interaction still open. C09/C10 declarations unchanged.

```bash
cargo test -p matplotlib-gx-core --features gpu-image,gpu-marker,gpu-fill,text --test c07_figure_image_contract --locked --offline -- --test-threads=1 --nocapture
cargo test -p matplotlib-gx-core --features gpu-image,text --test c07_figure_image_contract --locked --offline -- --test-threads=1
```
