# C07 Native Capability → Figure → Python Map

Checkpoint after multiAxes `0c211b0` and scatter-native preparation. A native primitive's existence does not grant Python support. Column statuses are independent; only cited tests were run. No C09/C10 declarations are reopened.

| Capability | Existing native authority | Ordered Figure integration | Standard Python connection | Default | Actual evidence / missing gate |
|---|---|---|---|---|---|
|Solid lines | `primitives/stroke`, owned Line2D/store | Stroke item, per-line independent LineView | `_LineAdapter` + standard setters | On for supported Line2D | Real render wheel36 product/35 binding at multiAxes; Figure12/selection3 native |
|Stroke AA | Existing sampled line pipeline | sample4 attachments, once-per-pass resolve | FigureRenderer creates Msaa4 | **4x**, no silent downgrade | Native Figure MSAA/recovery and real-wheel heart comparison; coverage AA was not invented in Python |
|Plain text | TextService + resident atlas/descriptor/store | Selective ordered Text items; legacy sample1 pipeline retained | Official Text layout + Rust metrics/glyphs | Supported plain regular font/quarter turns | Long-label sizing/rotation regions/lifecycle gate; arbitrary fonts/math/OR01 broader compatibility open |
|Rectangular backgrounds | Dedicated `primitives/rect` | Ordered Rect, linear premultiplication on sRGB target | Figure/Axes background descriptors | On | Fractional native alpha/order + product axes; this does **not** expose general Patch Artist |
|General fill | Existing `primitives/fill`, gpu-fill/earcut/depth rank | **Not connected**; native pipeline Depth32Float | Patch/bar/fill_between unsupported | Off | Native historical fill4 GPU/3CPU evidence retained; no new broad fill verification this round |
|Image | Existing ImageScene/ImageRenderer, gpu-image | **Not connected**; pipeline Depth32Float | AxesImage/imshow unsupported | Off | Old source has resource/upload/normalization machinery; this round did not run image GPU/visual acceptance |
|Markers | Existing MarkerScene/MarkerRenderer, gpu-marker; owned f64 points, separate data/style/shape revisions | **Not connected yet**; old renderer assumes depth route/shared transform | PathCollection/scatter and Line2D markers still rejected | Off | This round20 CPU +10 explicit GPU PASS after documented fixture correction; new low-level depthless sRGB pipeline sample1/4 PASS2. Not a mixed Figure or Python acceptance |

## Scatter-first decision

Next family: standard `Axes.scatter` returns official `PathCollection`; do not implement scatter by creating many Line2D objects or converting every point through Python loops. Start with circle/square, scalar size, uniform face/edge style on linear rectilinear axes; larger semantics require dedicated gates rather than silent truncation or defaults. This is a proposed first integration domain, not an exposed backend promise.

Existing MarkerScene owns points and stable owner/slot/generation handles, commits independent revisions, and lets view changes upload only transform uniforms. Reuse it. Missing connections:

1. **Target compatibility.** Legacy marker uses4x `Rgba8Unorm`+Depth32Float and encoded premultiplied output. Figure uses sample1/4 `Rgba8UnormSrgb` without depth. New `create_pipeline_for_target` handles optional depth and chooses linear-premultiplied shader output for sRGB attachments; original factory/shader entry retains legacy behavior. This round validates the low-level pipeline, not MarkerRenderer's staging/target lifecycle.
2. **Per-collection transforms.** MarkerRenderer::prepare currently consumes one LinearTransform for a whole scene. Figure must associate independent transforms with collections, including different Axes, shared/reversed limits and clips. Do not change all Figure items to a single global transform.
3. **Unified transaction/order.** Prepare all collections before opening the one Figure pass; use the existing FrameUploads owner/token/abort/recovery/commit lifecycle. Interleave marker draw slots with Rect/Stroke/Text; do not make text an unconditional final overlay or submit separately per Axes.
4. **Python ownership/schema.** Add a Rust-owned collection store/typed NumPy boundary and private PathCollection adapter only after native mixed-order tests. Offset/size/style revisions must preserve stable/style-only zero-coordinate-copy behavior. Official masking/nonfinites/cycling/colormap behavior must be supported deliberately or refused explicitly.
5. **Actual product gate.** Real wheel scatter/update/removal/clear/multiple Axes/DPI/clips/error/close, plus visible example. No acceptance transfer from standalone native tests.

## Newly verified gaps / limits

- Historical `partial_overlap_composites_in_point_order` fixture used6px squares separated16px and sampled empty space, and changed both point order and collection color. Corrected fixture uses32px overlapping squares, identical red-face/blue-edge style, only point order changes; exact pixel assertions pass natively and in independent official Agg reference. Engine order was not changed.
- Official normalized MarkerStyle('^') bbox is1x1. Existing native `MarkerShape::visible_height` says1.5; independent reference pins the official fact. This helper/semantic discrepancy remains open; this checkpoint makes no triangle compatibility claim. Existing CPU tests repeating1.5 do not establish official parity.
- Scalar uniform native collection style is not per-point color/size support. Opaque red/blue samples alone would hide repeated sRGB transfer; new native target tests include midgray and half-alpha gray over white/red.
- Native marker library strict Clippy reports22 errors in unmodified3D/surface files; no exemptions. gpu-marker lib-test also warns about two unused existing FrameUploads test helpers. These are not full-library green gates.

MultiAxes selected archived logs normalize trailing whitespace; original raw logs under output remain untouched. Latest product artifact is still the multiAxes wheel documented in `c07-multiaxes.md`. This preparatory core change is not in a newly rebuilt Python wheel, and gpu-marker remains absent from the Python render feature.
