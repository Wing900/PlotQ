# C07 Centered Miter Bar Borders

**Status: BOUNDED_MITER_RECT_BORDER_PASS. C07 part3 remains OPEN.**

## Delivered profile

Standard Rectangle/bar/barh can now show centered solid miter borders, including uniform transparency, hollow fill, negative dimensions, width/color/geometry Setter updates and rectangular clipping. Existing Rect pipeline is reused; no new native code, ABI, GPU shader, dependency or user-point loop. Point linewidth converts once through Figure DPI/72. Face emits first, then four disjoint strips partition the miter ring; corners are owned once, preventing double alpha blending. Whole Artist remains at its official zorder in the single Figure pass.

Bounded domain: axis-aligned nondegenerate geometry; visible border width in pixels <= min(display width, display height), miter join/default butt cap, solid line, antialiasing enabled, snap=None/False. Rotation/shear, hatch/effects/filters/rasterization, dashes, custom join/cap, snap=True, nonfinite width, degenerate or overly thick borders explicitly refuse. No-border zero dimensions retain prior behavior. Bounds are ordered after official transforms, so negative dimensions/reflected affine scales are handled.

The width restriction follows a real official Agg probe: a stroke wider than the rectangle produces self-intersection, which a simple rectangular ring does not reproduce. No silent outer-box approximation. Automatic Agg snapping (snap=None) is not replicated; native4x MSAA retained. Fractional-edge pixel parity is not claimed. General Fill/Patch/fill_between remains unconnected.

## TDD and reference

Plan docs/superpowers/plans/2026-11-27-c07-bar-borders.md. Independent official Agg test `test_c07_rectangle_border_reference.py` verifies centered10px miter edge extent and one alpha application at interior/exterior corners. It runs separately, never imported in product processes. Agg uses encoded-space blending (black alpha.5 over white gives127); native existing linear-light target blending gives188. Geometry/single-compositing semantics are compared, not false RGB identity.

Previous bar wheel:9 tests run,3 new border tests error on unsupported borders;1 updated old diagnostic test fails because the previous wheel did not reject invisible dashed borders. Remaining5 pass. All failures retained in red.log; do not report9 new runtime regressions. Existing visible-edge refusal fixture was replaced by unsupported dashes now that ordinary borders are supported.

Final required --bars artifact gate9 methods PASS/0 skip, pinning original6 and new3 exact identities:
- Half-alpha hollow edge/corners expected188 with white interior and exterior; red face plus black alpha edge expected188,0,0; corner no double-blend; explicit clip removes exterior edge.
-100→200DPI width scales once; negative width/height normalizes bounds; linewidth Setter and hollow fill pixels.
- Overthick/zero-width geometry/round join/AA-off/snap=True refusal preserves old frame, hidden invalid Artist draws, correction recovers byte-identical pixels.

Same real scatter-feature wheel: **9 bar /36 original drawing /9 scatter /15 collection /36 binding PASS**, zero skips, baseline distribution inventory unchanged. Independent Agg reference1 PASS. No new native regression/lint run this round because native sources unchanged; prior native acceptance is historical, not a new full-library green claim. Safe wheel extraction/hash/fresh output/required identities retained. Source precommit HEAD dae9adb with dirty state and current runtime/test SHA256 archived; no clean-source wheel claim.

Wheel output/c07-bar-borders/wheels/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl SHA256 `ebbbd98125e568e9c00eadf722e589e85987764c1ccbce0d2ff7e54bea943542`; native SHA256 `c6566d6f1f2bcc862c447df4ebe0c2ea237714282923e712a2713b7c74a87939`. Existing CPython3.12.1/Matplotlib3.11.2/NumPy2.5.4 environments only; locked offline build, process-local extracted artifact, no baseline installation or upgrade. Source has no scatter-specific border dependency, but a separate rebuilt render-only wheel was not run for this border checkpoint (previous no-border render wheel had6 PASS).

## Visible result

examples/c07_bar_borders.py → output/c07-bar-borders/example/{first,updated}.png,1080x480. Updated image inspected: left signed filled bars with opaque dark/red borders, right hollow translucent horizontal bars. Standard linewidth/height/face/edge setters produce109136 changed channel bytes, latest1submit/1command buffer, closed=True. PNG is explicit readback saved by Pillow, not savefig/GUI acceptance. Raw logs untouched under output; archived text reports/c07-data/bar-borders-* normalizes trailing whitespace/final empty lines only.

## Remaining

General polygons/fill_between and images, broader scatter, required3D, file output/window/interaction remain independent next steps. This increment completes ordinary bounded bar styling, not all Rectangle stroke semantics. Native/self-review only; independent reviewer unavailable. C09/C10 declarations and core backpressure/OOM/device/lint risks unchanged.
