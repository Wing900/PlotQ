# C07 Ordered Figure + Resident Marker Collections

**Status: NATIVE_MIXED_FIGURE_MARKER_PASS. Python scatter remains NOT_IMPLEMENTED.**

## Delivered native interface

Additive `OffscreenRenderer::draw_figure_with_markers(frame,service,FigureMarkers {scene,requests})` uses the existing FigureFrame and its Rect/Stroke/Text order, plus cfg-gated `FigurePrimitive::Marker(u32)`. `FigureMarker { handle, transform }` supplies an independent LinearTransform per collection. Original FigureFrame fields/literals and `draw_figure(frame,service)` remain valid; the latter explicitly refuses Marker items without authority. Receipt adds optional cfg-gated MarkerStats, reporting actual encoded draws/upload categories, not GPU completion.

MarkerRenderer gains explicit target constructor and independent-view preparation. Legacy depth MarkerRenderer::new and shared-transform SceneFrame prepare retain their entrypoints. Both routes run one internal collection layout/ledger/upload algorithm; no alternate point packing or new Python point loop. A preparation context bundles device/queue/uploads/token/scene/size without adding argument-count lint exceptions.

## Transaction / ownership

1. Figure metadata validates ordinary references and all clips. Marker authority preflight validates index coverage, unique full handles, owner/slot/generation through MarkerScene, and exactly-once requests before GPU preparation. Omitted collections require omission from the supplied requests too.
2. Existing text and stroke preparation run; Marker staging borrows the stroke plan's shared FrameUploads and FrameToken. Each collection maps its stable anchor once and writes its own scale/viewport uniform. View-only updates do not walk its points.
3. One ordered color pass interleaves marker ordinals with Rect/Stroke/Text, no depth attachment; sample4 resolves once. Marker owns scissor state for each collection. There is no per-Axes clear/pass/submit or forced final marker/text overlay.
4. One Queue::submit commits the stroke uploads and Marker ledger under the same token; text retains its existing finish/publication diagnostics. Fallible marker preparation or later encoding errors abort stroke/text and marker owners. Previous pixels survive pre-submit refusal; next marker prepare invalidates aborted facts and reuploads needed data. Existing recovery prefix ordering remains unchanged; one submit may contain two command buffers.

Marker renderer remains owned by each OffscreenRenderer and is reused across size changes because size lives in collection uniforms. Target sample count is fixed by renderer configuration; original resize semantics invalidate readback until a new successful frame. No new global owner or cache.

## Real hardware / TDD

Raw `output/c07-mixed-marker/`; selected evidence `reports/c07-data/mixed-marker-*` (archived whitespace normalized, raw logs unchanged).

Initial red captured missing FigureMarker/FigureMarkers/Marker variant/draw API/receipt fields. It also exposed two test-authoring mistakes: nonexistent ClipRect::new (correct API is from_display_pixels), and Rust exponent literal `1.e12` (corrected1.0e12). Compilation-only failures are not counted as runtime regressions.

**New mandatory hardware target:5 PASS,0 skip** on Intel Iris Xe/DX12. The first three tests exercise sample1 and sample4 subcases; fixture constructor fails if hardware unavailable. Coverage:

- Two collections with same data coordinates but opposite transforms land at32px vs96px; reverse painter order changes overlap ownership. One clear/pass/submit receipt pinned. Stable frame upload_bytes=0. View-only change: point_bytes=points_scanned=0 and uniform_bytes=64. Style-only change: no point upload. New single-point data revision scans1 and stages8 point bytes; empty then restored points draw correctly. Opaque128-gray interior verifies sRGB target integration.
- Rect before/after markers changes actual overlap pixels. Text before/after marker changes rendered image. This pair proves actual interleaving, not text-final overlay; it does not establish all text metrics/OR01 compatibility.
- Stroke and Marker reverse order yield exact red/blue interior pixels at both sample counts. Duplicate index/handle, foreign scene, missing authority, unknown index, omitted request and removed/stale handle all refuse without replacing successful pixels.
- Partial prepare failure: first collection stages a style change; second uses a finite transform whose large display anchor violates the existing precision budget. Previous pixels survive; retry with valid transforms equals a cold renderer **byte-for-byte**. This test has no labels; simultaneous text/marker/stroke staged failure and every recovery fallback are not exhaustively covered.
- Rectangular clip, resize-invalid readback, successful resized frame, and empty selection clearing background pass. Resize test asserts dimensions/readback; it is not a dedicated pixel-position proof at every new target dimension.

## Regressions and feature boundaries

- Existing Figure12 / resident selection3 mandatory GPU PASS with gpu-marker enabled.
- Legacy marker20 CPU PASS; its10 default-ignored device cases explicitly rerun:10 GPU PASS. The previously corrected real-overlap fixture remains unchanged this round.
- Existing Figure recovery4 explicitly run PASS (sample1/4,PerLine/SharedArena). These do not constitute a full new Marker saturation/native-write fallback matrix.
- all-features and gpu-only compilation PASS. Python bridge render all-targets `--no-deps -D warnings` PASS.
- Core strict gpu-marker,text library lint **NOT GREEN**:34 diagnostics, all in unmodified files. This feature combination differs from the prior marker-only22 and gpu,text33; counts must not be presented as same-feature baseline equality. No full-HEAD control comparison run. The shared fixture module also warns about unused latin_only in this new integration target; no warning exemption added.
- Rebuilt current Python render wheel: **36 existing product PASS /35 binding PASS**, no skipped product tests, baseline inventory unchanged. This checks original line/multiAxes ABI/feature compatibility, not scatter. Python render feature still does not enable gpu-marker, and no PathCollection adapter was added.

Wheel SHA256 `6a357a67dff199000d2b94fea9bdbaa8d08b6bf760d211830a9e4099bc58eb04`; native SHA256 `dedcab6231fe05929f0d0df5fbf80b3304af36273a6a26698c0ef7893a7a2e92`. Wheel evidence records precommit HEAD499415d plus dirty source, without rewriting it as a clean committed build. Native evidence archives hashes/actual logs separately.

## Remaining scope

Next: Rust-owned collection/NumPy ABI and private official PathCollection adapter, independent data/style/shape revisions, uniform circle/square scalar-size first profile, real wheel scatter/update/limits/removal/clear/close/multiAxes and actual visible output. Existing native triangle visible_height discrepancy remains tracked; per-point colors/sizes, masking/nonfinites, colormaps and arbitrary markers require deliberate contracts rather than silent approximations.

No new GUI/export/3D features, no product Agg fallback, no dependency/download/baseline installation or unsafe change. Core in-flight refusal/device loss/OOM and broader historical image/fill/OR01 acceptance remain independent; C07 overall open and C09/C10 closed declarations unchanged. Self-review only; independent reviewer interface unavailable.

## Reproduce

```bash
cargo test -p matplotlib-gx-core --features gpu-marker,text --test c07_figure_marker_contract --locked --offline -- --test-threads=1
cargo test -p matplotlib-gx-core --features gpu-marker,gpu-fill,text --test c07_figure_frame_contract --test c07_resident_selection_contract --test gpu_marker_contract --locked --offline
cargo test -p matplotlib-gx-core --features gpu-marker,text --test gpu_marker_contract --locked --offline -- --ignored --test-threads=1
```
