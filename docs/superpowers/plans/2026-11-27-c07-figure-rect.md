# C07 Figure Rect Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Composite rectangular Figure/Axes backgrounds in the existing typed Stroke/Text painter sequence.

**Architecture:** Inline `FigurePrimitive::Rect(FigureRect)` uses display-pixel bounds and authored straight sRGB RGBA. A small depthless rect primitive shares one instanced buffer and pipeline, encoding into the Figure's existing pass. Existing depth-based general FillRenderer is unchanged: it hard-codes Depth32Float, sample count and rank semantics incompatible with this pass. Use mapped-at-creation buffers (safe wgpu API), reuse the last buffer when packed rects are unchanged, no queue writes/submits inside the primitive.

**Tech Stack:** Rust, existing wgpu/WGSL; no new dependency, unsafe forbidden.

**Spec:** `reports/c07-python-drawing-design.md`, main plan Task2 in `docs/superpowers/plans/2026-11-27-c07-python-drawing-integration.md`.

## Global Constraints

- Preserve official Python object semantics; no Python changes in this slice.
- Rust-first; workspace unsafe_code = "forbid" unchanged.
- No default line/point/rect quantity cap; validate integer arithmetic and actual device buffer limits.
- Ordinary draw does not wait or read pixels; test readback is explicit. No GUI.
- Current Figure profile remains sample_count1. Rect colors blend in linear light on Rgba8UnormSrgb, matching the current ordinary offscreen target, not the separate encoded-space depth target.
- One pass/clear and one draw-bearing submission; historical upload recovery extra submission remains tracked separately.

## Review Focus

- Invalid/nonfinite/reversed bounds and invalid color refuse before changing successful target pixels.
- Empty/outside-target rectangles draw nothing; huge finite bounds clamp geometrically before float32 conversion.
- Fractional alpha and overlapping rects follow premultiplied source-over in linear space; opaque-background pixel assertions use an explicit analytical sRGB reference.
- Text/line pipeline switches and independent rect clips cannot leak vertex-buffer or scissor state.
- Identical frame buffers reuse; updated frames retain in-flight ownership through wgpu handles without overwriting prior buffers.

---

### Task 1: Typed depthless Rect integration and required-hardware contracts

**Files:**
- Modify `src-core/gx-engine/src/render/chart/figure/{mod.rs,types.rs,prepare.rs}` for FigureRect and pure validation/packing.
- Create `src-core/gx-engine/src/render/primitives/rect/{mod.rs,rect.wgsl}` for shared pipeline/buffer and selected-instance encoding.
- Modify `src-core/gx-engine/src/render/primitives/mod.rs` and `src-core/gx-engine/src/render/backends/offscreen/{renderer.rs,mod.rs,figure.rs}` for persistent primitive state, preparation before the pass and ordered draws.
- Extend `tests/unit/c07_figure_frame.rs` and `reports/c07-figure-integration.md`.

**Interfaces:** `FigureRect { bounds: [f64;4], color: [f32;4] }` (x0,y0,x1,y1 display pixels; finite ordered bounds; zero extent legal; straight sRGB color finite in [0,1]); `FigurePrimitive::Rect(FigureRect)`. Existing FigureFrame fields unchanged. Receipt adds actual rectangle draw count and packed buffer bytes (zero on cache reuse). RectRenderer owns no encoder, target or queue.

- [x] Add mandatory GPU tests: three-kind order/ID independence; 50% red-over-blue analytical pixels in both orders; clip/empty/full restoration; empty/offscreen/huge bounds; invalid inputs preserve old pixels and allow recovery; unchanged-frame reuse and updated color.
- [x] Run `cargo test -p matplotlib-gx-core --features gpu-fill,text --test c07_figure_frame_contract --locked --offline -- --nocapture`; archive missing Rect red.
- [x] Implement safe typed validation and depthless pipeline; static six-vertex rectangle expansion from per-instance NDC bounds; linearized RGBA output premultiplied once. Validate packed size versus max_buffer_size, u32 draw range; no rank limit. All invalid descriptors validated before GPU mutation. Cache equality includes target-dependent packed NDC data.
- [x] Run new tests, selective text target, line/frame/clip and fill regressions; all-feature, gpu/text without depth, CPU text-only and GPU-only checks. Scoped strict Clippy remains compared against33 historical messages, no allowances.
- [x] Record honest limitations and commit independent Rect slice. No Task2 completion claim; resize, global one-submit recovery and native publication-risk investigation remain pending.

## Execution result

Rect slice verified:9 mandatory Figure GPU cases,3 selective text GPU cases,74 existing line/frame/clip CPU cases,3 fill CPU cases and4 explicitly executed fill hardware cases PASS. See reports/c07-figure-integration.md for all commands/logs and limitations. Historical strict Clippy33 messages and resident publication failures remain unresolved. No fresh independent reviewer available; self-check only.
