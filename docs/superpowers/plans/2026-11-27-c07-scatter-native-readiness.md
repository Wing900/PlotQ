# C07 Scatter Native Readiness Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Verify the existing native Marker implementation on hardware and prepare an additive depthless sampled-pipeline path needed by standard scatter integration.

**Architecture:** Reuse existing marker shape/style/revision/upload/shader machinery. Preserve the legacy depth pipeline contract; add an explicit optional-depth constructor rather than change global defaults. No Python scatter support is claimed by this preparatory checkpoint.

**Tech Stack:** Rust/wgpu30, gpu-marker, Intel Iris Xe/DX12, existing offline Cargo lock.

**Spec:** `reports/c07-python-drawing-design.md`, `reports/c07-multiaxes.md`, `docx/31-native-primitives-closure.md`; next2D family is standard Axes.scatter/PathCollection.

## Global Constraints
- No new dependencies/downloads, unsafe allowances or Python environment changes.
- Existing public MarkerRenderer::new and create_pipeline keep their depth/sample4 behavior.
- Product Figure retains ordered rect/stroke/text sample4 with one submit; do not route it through single-transform SceneFrame or a text-final overlay.
- No Python loops over user points; future scatter must own typed NumPy data in Rust.
- Native execution/self-review only; no available subagent/reviewer interface. Preserve unrelated experiments.

## Review Focus
- Marker device tests are historically ignored: explicitly run them; no skip may become a pass.
- Depthless pipelines must match sample1/sample4 pass attachments; test real encoding without depth.
- Legacy depth path must still produce its existing pixels/counters after an additive constructor.
- Shader/color/AA semantics remain unchanged; no silent alternate shape or forced alpha fallback.
- No render-feature or Python-support statement may advance without mixed-Figure integration and real wheel evidence.

### Task1: Capabilities and original native evidence
**Files:** Create `reports/c07-2d-capability-map.md`; raw/archive `output/c07-scatter-native/` and `reports/c07-data/scatter-native-*`.
**Interfaces:** existing `MarkerScene`, `MarkerGeometry`, `MarkerStyle`, `MarkerDraw`, `SceneFrame` and `draw_scene_depth`.
- [x] Record bottom-layer→Figure→Python→default→regression status for stroke/text/rect/fill/image/marker.
- [x] Execute `cargo test -p matplotlib-gx-core --features gpu-marker --test gpu_marker_contract --locked --offline` and explicit `-- --ignored --test-threads=1`; archive real results before pipeline changes. If failures occur, diagnose before building atop them.

### Task2: Additive depthless pipeline compatibility
**Files:** Modify `src-core/gx-engine/src/render/primitives/marker/pipeline.rs` and `marker.wgsl`; test in `src-core/gx-engine/src/render/primitives/marker/pipeline_tests.rs`. Add independent `tests/python/test_c07_marker_reference.py` for overlap and normalized geometry facts.
**Interfaces:** retain `create_pipeline(device,layout,color,depth,samples)` with original fs_main; add `create_pipeline_for_target(device,layout,color,Option<depth>,samples)` and shared internal builder. Export only where existing module visibility requires it. Do not change resource staging yet.
- [x] Write failing hardware tests that use the new function with depth=None at sample1/4, bind existing valid storage buffers, draw actual markers and resolve/read pixels. Run to capture missing API red.
- [x] Implement existing shader/pipeline creation once with optional depth; legacy wrapper passes Some(depth). Source inspection also requires a linear-premultiplied fragment entry for sRGB Figure targets, retaining the encoded legacy entry. Opaque midgray and half-alpha gray over white/red test transfer exactly once and painter order.
- [x] Run new depthless hardware tests plus legacy marker CPU and explicit device contracts. No image parity/performance claims.
- [x] Run core feature compile and scoped lint; record diagnostics rather than add exemptions.
- [x] Archive report/evidence, self-review and commit only the bounded preparatory work. Mixed Figure per-collection transforms and Python scatter remain a subsequent plan.

## Executed results

20 native Marker CPU/10 explicit legacy GPU/2 new depthless sample1/4 tests PASS; independent official reference25 PASS; Figure12/selection3 PASS, all-features compile PASS. Strict gpu-marker library lint retains22 diagnostics outside modified files; no full-HEAD control comparison and no blanket baseline-clean claim. Original GPU9/1 failure was a non-overlapping/changing-color fixture; corrected32px identical outlined squares isolate point order and agree with official Agg pixels. Native triangle visible_height helper disagrees with official normalized bbox; remains open and excluded from proposed initial Python circle/square scope. See `reports/c07-scatter-native-readiness.md` and capability map. Only native target preparation; Python scatter is NOT_IMPLEMENTED. Plan execution does not grant broader product acceptance.
