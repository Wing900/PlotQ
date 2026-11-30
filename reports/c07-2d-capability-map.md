# C07 Native Capability → Figure → Python Map

Checkpoint after multiAxes `0c211b0`, scatter-native preparation `499415d`, and native mixed-Figure Marker integration (see `c07-mixed-figure-marker.md`). A native primitive's existence does not grant Python support. Column statuses are independent; only cited tests were run. No C09/C10 declarations are reopened.

| Capability | Existing native authority | Ordered Figure integration | Standard Python connection | Default | Actual evidence / missing gate |
|---|---|---|---|---|---|
|Solid lines | `primitives/stroke`, owned Line2D/store | Stroke item, per-line independent LineView | `_LineAdapter` + standard setters | On for supported Line2D | Real render wheel36 product/35 binding at multiAxes; Figure12/selection3 native |
|Stroke AA | Existing sampled line pipeline | sample4 attachments, once-per-pass resolve | FigureRenderer creates Msaa4 | **4x**, no silent downgrade | Native Figure MSAA/recovery and real-wheel heart comparison; coverage AA was not invented in Python |
|Plain text | TextService + resident atlas/descriptor/store | Selective ordered Text items; legacy sample1 pipeline retained | Official Text layout + Rust metrics/glyphs | Supported plain regular font/quarter turns | Long-label sizing/rotation regions/lifecycle gate; arbitrary fonts/math/OR01 broader compatibility open |
|Rectangular backgrounds | Dedicated `primitives/rect` | Ordered Rect, linear premultiplication on sRGB target | Figure/Axes background descriptors | On | Fractional native alpha/order + product axes; this does **not** expose general Patch Artist |
|General fill | Existing `primitives/fill`, gpu-fill/earcut/depth rank | General Fill **not connected**; native pipeline Depth32Float | Filled axis-aligned Rectangle/bar/barh use separate existing Rect route; arbitrary Patch/fill_between unsupported | Rectangular bars on in render; general Fill off | Bar6 mandatory GPU PASS in render and scatter wheels; reports/c07-bars.md. No general fill acceptance transfer |
|Image | Rust-owned ImageSession/ImageScene; render includes gpu-image | Native ordered Figure, sample1/4; independent transforms/shared upload/abort/commit | **Standard AxesImage/imshow connected**, nearest scalar f32 Normalize + standard LUT, uint8 RGB/RGBA, official setters | On in render and scatter wheels | Same delivery wheel12 mandatory GPU/7 owned ABI +36 drawing/9scatter/9bar/15collections/36binding PASS; render-only12+7 PASS. Mixed native7 and legacy28 CPU/5 explicit GPU rerun. reports/c07-standard-imshow.md |
|Markers | MarkerScene/MarkerRenderer owns f64 data and separate revisions | Native ordered mixed Figure, independent transforms/shared upload token | **Optional scatter-feature standard PathCollection connected**, circle/square scalar geometry/uniform sRGB8 style | On when wheel built with scatter; render-only unchanged | Real wheel9 scatter/15 collection/36 original drawing/36 binding PASS; reports/c07-standard-scatter.md; Line2D markers and broader scatter semantics remain unsupported |

## Scatter-first decision

Next family: standard `Axes.scatter` returns official `PathCollection`; do not implement scatter by creating many Line2D objects or converting every point through Python loops. Start with circle/square, scalar size, uniform face/edge style on linear rectilinear axes; larger semantics require dedicated gates rather than silent truncation or defaults. This is a proposed first integration domain, not an exposed backend promise.

Existing MarkerScene owns points and stable owner/slot/generation handles, commits independent revisions, and lets view changes upload only transform uniforms. Reuse it. Missing connections:

1. **Target compatibility: native connected.** Legacy marker retains4x Rgba8Unorm+Depth32Float/encoded output. Figure MarkerRenderer::new_for_target uses sample1/4 sRGB/no-depth and shared shader coverage with linear output. Mixed-target tests pass.
2. **Per-collection transforms: native connected.** Additive FigureMarker supplies an independent transform per collection. Legacy shared-transform preparation delegates into the same internal implementation. View-only changes stage uniforms without point scans/uploads.
3. **Unified transaction/order: native connected.** Mixed Figure preflight validates full handles/index coverage; shared FrameUploads/token prepares all collections, ordered Rect/Stroke/Text/Marker pass submits once and commits or aborts both owners. Hardware tests include partial prepare failure→cold-equivalent retry. Broader simultaneous text/marker failures/in-flight saturation remain separate acceptance.
4. **Python ownership/schema: private ABI connected.** Optional bridge `scatter` feature exports Rust-owned CollectionSession with strict NumPy ownership, separate offset/style/geometry setters and optimistic commit revisions. Real-wheel15 required collection tests PASS; see `c07-owned-collection-boundary.md`. Native geometry changes no longer clone/scan points. FigureRenderer session authority/descriptors and official PathCollection adapter remain unconnected. Native sRGB8 colors and circle/square scalar geometry are explicit; masked/nonfinite coordinates are refused. Per-point/cmap/cycling semantics remain open.
5. **Actual product gate.** Real wheel scatter/update/removal/clear/multiple Axes/DPI/clips/error/close, plus visible example. No acceptance transfer from standalone native tests.

## Newly verified gaps / limits

- Historical `partial_overlap_composites_in_point_order` fixture used6px squares separated16px and sampled empty space, and changed both point order and collection color. Corrected fixture uses32px overlapping squares, identical red-face/blue-edge style, only point order changes; exact pixel assertions pass natively and in independent official Agg reference. Engine order was not changed.
- Official normalized MarkerStyle('^') bbox is1x1. Existing native `MarkerShape::visible_height` says1.5; independent reference pins the official fact. This helper/semantic discrepancy remains open; this checkpoint makes no triangle compatibility claim. Existing CPU tests repeating1.5 do not establish official parity.
- Scalar uniform native collection style is not per-point color/size support. Opaque red/blue samples alone would hide repeated sRGB transfer; new native target tests include midgray and half-alpha gray over white/red.
- Native marker library strict Clippy reports22 errors in unmodified3D/surface files; no exemptions. gpu-marker lib-test also warns about two unused existing FrameUploads test helpers. These are not full-library green gates.

MultiAxes selected archived logs normalize trailing whitespace; original raw logs under output remain untouched. Previous render-only rebuilt wheel is documented in `c07-mixed-figure-marker.md` (36 product/35 binding PASS). Latest optional scatter-feature ABI wheel is documented in `c07-owned-collection-boundary.md` (15 collection/36 product/36 binding PASS); gpu-marker remains absent from `render` alone but is enabled by `scatter`. Neither wheel connects standard Python scatter yet. Strict mixed gpu-marker,text library lint previously reported34 diagnostics in unmodified files; different feature combinations cannot be compared by raw count as baseline equality. Current bridge scoped strict render/scatter lint passes without claiming full-core green.

## Standard scatter checkpoint

FigureRenderer now binds the collection owner once, borrows typed frame authority, validates marker IDs/ranges and invokes the mixed native pass. Official PathCollection adapter uses strong offsets identity, scalar styles/geometry and independent affine offset transforms.9 required product methods pass; only finite/unmasked scalar circle/square profile accepted. Earlier “unconnected” descriptions above record prior checkpoints and are superseded for this bounded profile by reports/c07-standard-scatter.md. C07 overall open.

## Bounded bar borders

Centered solid miter rectangular border now connected with existing Rect strips.9 required bar product methods PASS; width_px <= min(display width,height), nondegenerate only, native linear-light alpha corners blend once. reports/c07-bar-borders.md supersedes prior border refusal only for this domain. General Fill remains unconnected.
