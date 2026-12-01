# C07 Two-dimensional Completion Implementation Plan

> **For agentic workers:** Execute natively task by task with the already approved method. No delegation/reviewer tool is available; report self-review honestly. Steps use checkbox syntax.

**Goal:** Complete the originally required common 2D Artist families and their creation/update/removal workflows, with a single real-wheel integrated acceptance catalog rather than primitive-only milestones.
**Architecture:** Official Matplotlib objects, processed Paths, ScalarMappable and container children remain authoritative. Reuse native LineSession, FillSession, MarkerScene and the ordered Figure transaction. Extend native marker attributes for vector sizes/colors instead of Python point loops or per-point Artists.
**Tech Stack:** Matplotlib3.11.2 / NumPy2.5.4 / CPython3.12 baseline; PyO3 / Rust / wgpu30; existing offline build tools only.
**Spec:** reports/c07-python-drawing-design.md section4 later phases; docs/superpowers/plans/2026-11-27-c07-python-drawing-integration.md final mainline phases.

## Global Constraints
- Official public API/return objects/setters/layout; no new user drawing API, monkeypatch, Python user-point loops, implicit readback or product Agg fallback.
- No arbitrary count caps; checked integer/device/memory limits only. Keep legacy entrypoints and existing render-only behavior unless explicitly feature-expanded and tested.
- CARGO_INCREMENTAL=0, locked/offline; existing build venv only, fresh wheel extraction and process PYTHONPATH; baseline inventories equal before/after.
- Keep unrelated experiments/2026-11-20-gx-text-core-route/. No dependency install/download.
- Shared normal Figure one pass/submit; prepare failure preserves pixels; success is submission, not completion. Explicit RGBA for image assertions only.

## Completion checklist (locked families, no claim of all Matplotlib edge cases)
1. Lines: solid line, steps, circle/square/triangle markers, marker-only and markevery selection; setters, nonfinite gaps, clipping, reversed/shared axes and DPI. Dashed styles remain explicit open until implemented/tested.
2. Scatter: vector sizes and uniform/vector/cmap colors, edges/linewidths, finite/masked omission under official semantics; stable/view-only residency; no per-point Artist decomposition.
3. Patches/Paths: official Polygon and simple linear PathPatch face/boundary; supported PolyCollection regions; native ownership and setters. Curves/compound holes/self-intersection remain separately visible gaps, never silently filled.
4. Containers: real hist, stairs/step, errorbar, stem, stackplot and boxplot smoke+update using their actual children. Primitive support alone is insufficient; every named function requires product pixels/returns/lifecycle coverage. If a child needs unsupported geometry/style, the row stays OPEN.
5. Existing bar/barh, fill_between/x and imshow retained; one mixed figure exercises families together and rollback/recovery.
6. General grid images/contour, legend/colorbar, nonlinear axes, math/annotation, hatching/complex paths are tracked independently. Original spec explicitly separates complex legend/colorbar and nonlinear/custom projections; contour/pcolor/pie are not silently added as completed. Any unresolved required common-family row prevents a 2D-complete declaration.

## Review Focus
- Marker sampling uses original official vertices, not duplicated step vertices; NaN marker centers omitted without reconnecting line gaps (Task1).
- Array colors follow official ScalarMappable/masks and same overlap order; no grouping/reordering by style (Task2).
- Path CLOSEPOLY placeholder is not a real vertex; holes/curves refuse until supported (Task3).
- Collection child removal/clear releases all native handles, including line markers and multi-path owners (Task3/4).
- Failure after one CPU setter succeeds must remain retryable while submitted pixels stay unchanged; stable style/view frames do not reaccept vertex data (all tasks).

### Task1: Standard line markers and step paths
**Files:** frontend/artists/line2d.py; new frontend/artists/linemarker.py; frontend/{semantics,backend}.py; tests/python/test_2d_c07_product.py.
**Interfaces:** `_LineMarkerAdapter.sync(dpi)->collection_id`, `.close()`; marker descriptors reuse CollectionSession and original Line2D.get_xydata, line descriptors use official get_path including drawstyle.
- [x] Add real-wheel tests for plot('-o'), marker-only square/triangle, step marker positions, markevery, NaN gaps, stable/style/data updates and removal.
- [x] Run against previous delivery wheel to record unsupported-marker red.
- [x] Implement exact official MarkerStyle recognition, original Path sampling and strong identities, no user-point Python loop; preserve standalone adapter marker rejection unless explicitly opting into shared canvas marker dispatch.
- [x] Run real-wheel tests, prior drawing/scatter gates and scoped checks.

### Task2: Native vector scatter attributes
**Files:** marker/{scene,descriptor,marker.wgsl,resources/*}; gx-python/src/collections.rs; frontend/artists/pathcollection.py; _native.pyi; same product tests.
**Interfaces:** optional native per-point sizes/styles, one ordered instanced draw/collection; style-only attributes revision independent of resident point coordinates; official update_scalarmappable yields final face/edge arrays.
- [x] Add vector size/color/width, cmap/clim/mask, overlap ordering and invalid-length rollback tests.
- [x] Record red; implement checked layout with per-point attributes, shared FrameUploads and token commit/abort, uniform path untouched.
- [x] Run native marker and real-wheel product tests including style/view residency and retry.

### Task3: Official linear paths and collections
**Files:** new frontend/artists/paths.py and linecollection.py; reuse fillbetween shared synchronization with accepted exact types; frontend/{semantics,backend}.py; same product tests.
**Interfaces:** retain per-Path native handles; native fill descriptor plus line descriptors for boundary; collection cycles styles in official region order; no loop over vertices in Python.
- [x] Add ax.fill, Polygon.set_xy, simple PathPatch.set_path and LineCollection setters tests; known unsupported compound/curved path and rollback cases.
- [x] Record red and implement linear code/closure validation and session liveness/ownership release.
- [x] Run product tests and fill/bar regressions; keep unimplemented path classes visible in checklist.

### Task4: Integrated 2D container gate and delivery
**Files:** tools/c07_drawing_check.py (--two-d required exact identities); examples/c07_2d_gallery.py; reports/c07-2d-capability-map.md; reports/c07-2d-completion.md.
- [x] Add actual standard hist/step/errorbar/stem/stackplot/boxplot product tests; support required child types before claiming function support.
- [x] Run one fresh scatter wheel all existing catalogs plus new integrated2D catalog; render-only feature gate separately. Check baseline inventories and extracted native identities.
- [x] Generate first/updated gallery, explicit RGBA image/color assertions; inspect via image tool and open Edge. If model cannot view attachment, disclose that limitation.
- [x] Run locked all-features and scoped bridge lint, separate inherited full-core lint; archive raw logs/hash source and artifacts, update capability statuses and selective commit. Declare completion only if all required rows have acceptance evidence; otherwise list exact remaining rows.

## Executed common-family delivery

COMMON_2D_LINEAR_FAMILIES_PASS:16 mandatory integrated GPU methods on scatter+separate render delivery wheels; same scatter wheel original36/scatter9/fill8/bar9/imshow12+7owned/collection15/binding36 PASS. Native Figure12/Image7/Fill4/Marker6 GPU; Marker48CPU+2ignored NOT_RUN, dash12CPU. scoped bridge render+scatter strict lint/all-features pass; full-core lib FAIL34 in unchanged diagnostic paths, no same-feature HEAD control. Extra audit reproduced/fixed first Polygon corner join, added opaque-edge refusal and float markevery official comparison. Figure dash device-bound opt-in replaces old8million/1million fixed generation caps while retaining old entrypoints; real f32 phase/segment budget remains, fixed16 pattern ABI still explicit, no million-point hardware stress claimed. Image tool cannot display to model; Edge final gallery opened, visual acceptance not claimed. Full2D/C07 remain OPEN: curves/compound holes/contour/pcolor/pie/arbitrary markers/transparent user strokes/complex legend-colorbar/nonlinear axes not completed. Source/log/artifact/inventory evidence reports/c07-data/2d-*. Native self-review only; no independent reviewer. Initial red8 predates implementation; later expanded cases/bug reds not misreported as a complete native TDD-red sequence.
