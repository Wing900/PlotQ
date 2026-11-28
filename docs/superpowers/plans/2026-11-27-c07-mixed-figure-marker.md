# C07 Mixed Figure Marker Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Reuse resident native Marker collections inside one ordered Rect/Stroke/Text/Marker Figure pass with independent transforms and atomic failure/retry.

**Architecture:** Add optional gpu-marker Figure types and an additive draw_figure_with_markers entry; preserve existing FigureFrame literals and draw_figure. Prepare markers through the stroke plan's shared FrameUploads/token before command encoding, then commit/abort through both native owners. Legacy depth SceneFrame remains unchanged.

**Tech Stack:** Rust/wgpu30; gpu-marker,text; real Intel Iris Xe/DX12 sample1/4. Existing `create_pipeline_for_target` and owned MarkerScene.

**Spec:** `reports/c07-2d-capability-map.md`, `reports/c07-scatter-native-readiness.md`. Native stage only; Python PathCollection remains next.

## Global Constraints
- No dependencies/downloads/unsafe exceptions or baseline installation.
- Existing FigureFrame field layout and legacy marker public factory/depth route stay valid.
- One clear/pass/Queue::submit; recovery may still use two command buffers.
- No per-point CPU remapping on view/style changes; use existing scene revisions/uniforms.
- Native self-review only; unavailable subagent skills/interfaces are not claimed. Preserve unrelated experiments.

## Review Focus
- Different collection transforms and reverse axes must land in independent display boxes: exact interior pixel tests.
- Marker/rect/stroke/text order must interleave, not become a final overlay: reversed order images.
- Unknown/duplicate/foreign/stale handles/indexes and omitted requests reject before staging, preserving pixels.
- Failure after text/marker/line preparation must abort all owners; retry matches a cold renderer.
- Stable/style/view/resize/hide/readd behavior must respect residency, generation and upload counters; real sample1/4 attachment compatibility.

### Task1: Independent-transform primitive preparation
**Files:** Modify `marker/resources/mod.rs`; add primitive frame request and target constructor without changing existing `prepare` signature.
**Interfaces:** new `MarkerFrameRequest { handle, draw, depth, transform }`; `prepare_transformed(...,items:&[MarkerFrameRequest],size)`; legacy prepare maps shared transform through an iterator into one internal preparation routine.
- [x] Write mixed Figure test target first, capture missing new typed API red.
- [x] Implement additive `new_for_target` and per-collection transform preparation, keeping one layout and ledger/upload path.
- [x] Run legacy20 CPU/10 explicit GPU and new Figure gate after Task2 wiring; no extra point walk on view-only changes.

### Task2: Ordered Figure integration and hardware evidence
**Files:** Create `render/chart/figure/markers.rs`, `backends/offscreen/figure_markers.rs`; modify Figure types/prepare, offscreen renderer/figure; test `tests/unit/c07_figure_marker.rs`, register Cargo target.
**Interfaces:** `FigureMarker {handle,transform}`, `FigureMarkers {scene,requests}`; cfg-gated FigurePrimitive::Marker(u32); additive `draw_figure_with_markers(frame,service,markers)`; receipt optional marker stats. Existing draw_figure rejects marker items without a source.
- [x] Implement complete preflight of indexes/handles/uniqueness/reference coverage and clip validation before mutation.
- [x] Prepare marker resources using shared line plan/token, encode slots at exact painter position, commit only after submit; abort both owners on any failure.
- [x] Test sample1/4 mixed order, independent and reversed views, clip/background restoration, stable/view/style changes, errors/retry, resize and empty selections. Require hardware (no skip fallback).
- [x] Run existing Figure12/selection3, legacy Marker20/10, recovery4, feature compile boundaries and bridge strict lint; record existing core lint separately.
- [x] Archive exact red/green evidence and source identity, self-review, document native-only status and commit.

## Executed checkpoint

NATIVE_MIXED_FIGURE_MARKER_PASS.5 mandatory hardware methods PASS (sample1/4 subcases), existing Figure12/selection3/Marker20 CPU+10 explicit GPU/recovery4 PASS. Rebuilt existing Python wheel36 product/35 binding PASS, inventory unchanged; no Python scatter support claimed. Actual independent-view preparation uses MarkerPrepareContext and an iterator-backed shared implementation, retaining legacy signature and avoiding new lint exceptions. Strict core gpu-marker,text lint34 diagnostics in unmodified files; no same-feature control comparison. Tests cover staged marker failure/cold-image retry without labels, not exhaustive simultaneous text/stroke/marker failure or saturation. Shared fixture warns unused latin_only, recorded without exemption. Initial red includes corrected fixture constructor/exponent syntax mistakes. See reports/c07-mixed-figure-marker.md for source/artifact identity and exact boundaries. Native/self-review only. Overall C07 remains open; next bounded stage Rust/NumPy collection ownership + official PathCollection adapter.
