# C07 Minimal Standard Scatter Rendering Implementation Plan

> **For agentic workers:** Native execution already authorized. No independent reviewer interface is available; self-review only.

**Goal:** Render official Axes.scatter circle/square PathCollections through the existing mixed native Figure pass and provide real-wheel pixels.

**Architecture:** Optional scatter feature retains existing render-only profile. FigureRenderer binds a CollectionSession owner token once and borrows the session through a typed optional frame authority field. Marker descriptors reference monotonic collection IDs and independent ranges; Rust converts these to FigureMarker requests and uses draw_figure_with_markers, with original Rect/Stroke/Text ordering unchanged. Private PathCollection adapter caches official offsets by strong identity, synchronizes scalar geometry/uniform colors, and never loops Python over user points.

**Tech Stack:** Existing Rust/wgpu/PyO3/NumPy and Matplotlib3.11.2, locked offline wheel builds.

**Spec:** reports/c07-owned-collection-boundary.md; reports/c07-mixed-figure-marker.md

## Constraints / Review Focus

- Circle/square only, scalar size, uniform native sRGB8 colors; explicitly reject per-point sizes/colors, scalar-mapped data, masked/nonfinite offsets, paths/effects/hatches/dashes/custom sheared marker transforms. Ordinary scatter's all-false MaskedArray is unwrapped only after checking its mask on changed offsets. Empty scatter accepted.
- Offset and marker transforms retain official authority; independent affine x/y ranges support shared/reversed/multiple axes. No Python point mapping, Agg fallback, hidden GPU readback/wait or new public plotting API.
- Hidden collections retain identity; actual removal frees scene entry, close frees all. Sessions cannot be swapped even when numeric IDs overlap. Existing render-only wheels still reject scatter explicitly.
- Failed unsupported draws preserve previous same-target pixels; new target disallows old readback. Adapter validates before setters; separate setters are not advertised as a single session transaction.
- Stable/style-only/geometry-only/view-only frames do not copy user coordinate arrays to Rust. Direct array in-place editing without setters is outside first profile.

## Tasks

- [x] Add mandatory real-wheel product tests for official return type/pixels, stable/update receipts, mixed order/clip, reversed/shared Axes, hidden/remove/close, bad profile refusal/retry, and native foreign/closed authority.
- [x] Capture failure against current owned-collection wheel, no skips.
- [x] Expose crate-private collection handle/scene/liveness and Arc owner. Add FigureRenderer.bind_collections(session), optional FrameDescription.collections authority and marker descriptor {kind,id,ranges,clip}. Require bound owner; parse/validate before frame. Route through mixed native pass and expose upload counters in receipt.
- [x] Add frontend/artists/pathcollection.py for exact official PathCollection, canonical normalized circle/square paths, scalar geometry, uniform colors, offset-identity caching. Validate all profile semantics before synchronization; retain successful cache per individual setter for retry safety.
- [x] Connect backend lifecycle and semantics traversal, optional scatter feature only; existing render-only behavior preserved.
- [x] Build fresh scatter wheel, run collection15, original binding/product plus new mandatory product tests, scoped strict lint and native mixed regression. Gate adds required new method names with feature opt-in to avoid breaking render-only wheel acceptance.
- [x] Produce standard API multiAxes scatter PNGs and inspect actual readback; archive honest source/dirty/artifact evidence, update status docs and selective commit. C07 overall open, no broadened fill/image/3D/GUI claims.

## Executed checkpoint

Integrated standard scatter delivered with the owned collection ABI in this commit.9 required real-GPU scatter /36 original product /15 collection ABI /36 binding PASS; render-only wheel36 original product PASS. Native Figure12/mixed5/selection3/Marker20 CPU+10 explicit GPU/recovery4 PASS. Scoped bridge strict render/scatter lint and default/all-features checks PASS. Raw diagnostics and compile-authoring corrections retained. See reports/c07-standard-scatter.md for exact artifact identity, source dirty status, restricted profile, and independent open risks. Native/self-review only. No full-core lint/whole-Matplotlib or broader scatter acceptance.
