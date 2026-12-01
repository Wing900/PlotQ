# C07 Standard fill_between Implementation Plan

> **For agentic workers:** Native execution/self-review, no independent reviewer interface.

**Goal:** Connect exact official FillBetweenPolyCollection to resident FillScene/native Figure using Rust-owned official path coordinates.
**Architecture:** render enables gpu-fill; FillSession owns collections of generational handles, optimistic monotonic IDs, and accepted payload counters. Adapter caches get_paths element identities and reads uniform face style. Native owns logical NumPy coordinates, simple-ring validation and triangulation; figure fill descriptors expand handles in official path order with one independent transform and clip.
**Tech Stack:** Existing PyO3/numpy/earcut/wgpu, Matplotlib3.11.2, locked/offline, CARGO_INCREMENTAL=0.
**Spec:** reports/c07-fill-target-preparation.md; mixed native Fill plan and C07 drawing design.

## Global Constraints
- No new public drawing API, Python vertex loop, Agg fallback, download/install or baseline mutation.
- Exact FillBetweenPolyCollection; finite simple nonzero-area paths, one uniform face color, no visible edge/hatch/effects/cmap/offsets/rotation/shear. Official where/step/interpolate paths consumed unchanged when simple. Empty collection legal; degenerate/self-crossing paths explicitly rejected.
- Remove inherited polygon point16384 cap, use checked indices/device/memory limits; O(N²) simple ring validation remains documented, no performance claim or new arbitrary cap.
- Preserve native old depth route, old Python line/scatter/bar/imshow profiles.

## Review Focus
- Multiple where regions and set_data change official path identity; stable/style/view no reacceptance of user vertices.
- Bad polygon cannot replace old payload; constructor/replace meshes staged before mutation, rollback provisional native handles on allocation/validation error.
- Missing/foreign/closed authority, optimistic conflict and stale removed handles reject.
- Native clip intersects Figure clip; painter order with other types, shared/reversed view, DPI resize.
- Hidden unsupported content is skipped, remove/clear/close release ownership; failed draw keeps old pixels.

## Task 1: Owned ABI + official adapter
**Files:** gx-python/{fills,rendering,lib}.rs/Cargo.toml; native FillMesh/FillScene API; frontend/artists/fillbetween.py, backend.py, semantics.py; _native.pyi; tools/c07_drawing_check.py; tests/python/test_fill_between_c07_product.py.
**Interfaces:** FillSession.create_collection(paths,color)->id; set_paths(id,expected_revision,paths); set_color; info/remove_collection/stats/close; renderer.bind_fills; kind=fill,id,ranges,clip; fill_geometry_bytes/parameter_bytes/draw_calls receipt.
- [x] Write real wheel GPU product tests and missing-feature red.
- [x] Implement owned path session and bridge to FigureFills, no Python per-point conversion.
- [x] Connect exact official FillBetween collection profile and retained identity adapter.
- [x] Add required --fills catalog and type stubs.
- [x] Fresh scatter wheel --fills and all existing product/boundary catalogs; native Fill+Figure regression, checks/scoped lint.
- [x] Official example inspect/open Edge, source/artifact/log/inventory evidence, bounded report and selective commit.

No arbitrary Polygon/PolyCollection/fill_between self-intersection/holes acceptance, no generic Patch support, full-core lint/fidelity/performance/3D/GUI/export remain separate.

## Executed checkpoint

Native mixed Fill4 real GPU /Figure12/Image7/Marker5, legacy3CPU+4explicit gpu-fill GPU (combined features5) PASS. Standard exact FillBetweenPolyCollection8 required wheel GPU methods PASS, same artifact12imshow+7imageABI/9scatter/9bar/36drawing/15collectionABI/36binding PASS. Separate render-only8 PASS with optional marker subcase absent, no skipped methods. Inventories unchanged after all gates. all-features/gpu-only and scoped bridge scatter/render strict lint pass; core combined strict library FAIL34 diagnostics in unchanged paths, no same-feature HEAD control. Source/log/artifact hashes and bounded report reports/c07-standard-fill-between.md archived. Example generated, image attachment returned but model rendering unavailable, Edge opened for human viewing; no human visual acceptance claim. No full C07/fidelity/performance/3D/window/export closure. Incremental disabled; build~3.5GiB, D~26GiB available.
